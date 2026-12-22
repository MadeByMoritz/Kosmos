// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! Starting programs. Arguments always go over as a list, never through a
//! shell, and secrets only over standard input, so neither the log nor the
//! process list shows them.

use std::ffi::OsStr;
use std::io::{BufRead, BufReader, PipeReader, PipeWriter, Write};
use std::os::fd::AsRawFd;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use crate::state::Shared;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fault {
    pub code: String,
    pub detail: String,
}

pub type Result<T> = std::result::Result<T, Fault>;

pub fn fault(code: &str, detail: impl std::fmt::Display) -> Fault {
    Fault {
        code: code.to_owned(),
        detail: detail.to_string(),
    }
}

/// `io::Error` with a stable code and the path in question.
pub trait At<T> {
    fn at(self, code: &str, path: impl AsRef<Path>) -> Result<T>;
}

impl<T> At<T> for std::io::Result<T> {
    fn at(self, code: &str, path: impl AsRef<Path>) -> Result<T> {
        self.map_err(|e| fault(code, format!("{}: {e}", path.as_ref().display())))
    }
}

pub struct Run<'a> {
    log: &'a Shared,
    code: String,
    shown: Vec<String>,
    command: Command,
    input: Option<Vec<u8>>,
    quiet: bool,
    limit: Duration,
    progress: Option<(PipeReader, PipeWriter)>,
}

impl<'a> Run<'a> {
    pub fn new(log: &'a Shared, code: &str, program: &str) -> Self {
        let mut command = Command::new(program);
        command
            .env_clear()
            .env("PATH", "/usr/sbin:/usr/bin:/sbin:/bin")
            .env("LC_ALL", "C.UTF-8")
            .env("HOME", "/root");
        Self {
            log,
            code: code.to_owned(),
            shown: vec![program.to_owned()],
            command,
            input: None,
            quiet: false,
            limit: Duration::from_secs(3600),
            progress: None,
        }
    }

    /// The same program inside the new system.
    pub fn inside(log: &'a Shared, code: &str, target: &Path, program: &str) -> Self {
        let mut r = Self::new(log, code, "chroot");
        r.shown.clear();
        r.command.arg(target).arg(program);
        r.shown.push(format!("[ziel] {program}"));
        r.command
            .env("DEBIAN_FRONTEND", "noninteractive")
            .env("DEBCONF_NONINTERACTIVE_SEEN", "true");
        r
    }

    pub fn arg(mut self, a: impl AsRef<OsStr>) -> Self {
        self.shown.push(a.as_ref().to_string_lossy().into_owned());
        self.command.arg(a);
        self
    }

    pub fn args<S: AsRef<OsStr>>(mut self, args: impl IntoIterator<Item = S>) -> Self {
        for a in args {
            self = self.arg(a);
        }
        self
    }

    pub fn env(mut self, k: &str, v: &str) -> Self {
        self.command.env(k, v);
        self
    }

    pub fn dir(mut self, d: &Path) -> Self {
        self.command.current_dir(d);
        self
    }

    /// Never logged.
    pub fn input(mut self, text: impl Into<Vec<u8>>) -> Self {
        self.input = Some(text.into());
        self
    }

    /// Do not log the output, only the call.
    pub fn quiet(mut self) -> Self {
        self.quiet = true;
        self
    }

    pub fn limit(mut self, d: Duration) -> Self {
        self.limit = d;
        self
    }

    /// Opens a channel of its own and passes its number as `{option}{fd}`.
    /// What arrives there counts as output. `apt` makes its status channel
    /// non-blocking; shared with standard output, scripts of packages would
    /// fail to write as soon as the pipe is full.
    pub fn progress(mut self, option: &str) -> Result<Self> {
        let (from, to) = std::io::pipe().map_err(|e| fault(&self.code, e))?;
        rustix::io::fcntl_setfd(&to, rustix::io::FdFlags::empty())
            .map_err(|e| fault(&self.code, e))?;
        let fd = to.as_raw_fd();
        self.progress = Some((from, to));
        Ok(self.arg(format!("{option}{fd}")))
    }

    pub fn go(self) -> Result<()> {
        self.lines(|_| true).map(|_| ())
    }

    /// Standard output as text.
    pub fn read(self) -> Result<String> {
        self.quiet().lines(|_| true)
    }

    pub fn ok(self) -> bool {
        self.go().is_ok()
    }

    /// Runs to the end and hands every line of output to `each`, which says
    /// whether the line belongs into the log. Carriage returns count as line
    /// ends, as progress displays use them.
    pub fn lines(mut self, mut each: impl FnMut(&str) -> bool) -> Result<String> {
        self.log.line(format!("$ {}", self.shown.join(" ")));
        let mut child = self
            .command
            .stdin(if self.input.is_some() {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| fault(&self.code, format!("{}: {e}", self.shown[0])))?;
        // Our end for writing closes here, or reading would never end.
        let progress = self.progress.take().map(|(from, _)| from);
        if let (Some(mut pipe), Some(mut data)) = (child.stdin.take(), self.input.take()) {
            // A program that ends early closes the pipe; its exit code tells.
            let _ = pipe.write_all(&data);
            data.fill(0);
            std::hint::black_box(&data);
        }
        let (tx, rx) = mpsc::channel::<(bool, String)>();
        let mut readers = Vec::new();
        for (err, stream) in [
            (
                false,
                child
                    .stdout
                    .take()
                    .map(|s| Box::new(s) as Box<dyn std::io::Read + Send>),
            ),
            (
                true,
                child
                    .stderr
                    .take()
                    .map(|s| Box::new(s) as Box<dyn std::io::Read + Send>),
            ),
            (
                false,
                progress.map(|s| Box::new(s) as Box<dyn std::io::Read + Send>),
            ),
        ] {
            let Some(stream) = stream else { continue };
            let tx = tx.clone();
            readers.push(thread::spawn(move || {
                let mut r = BufReader::new(stream);
                let mut line = Vec::new();
                while let Ok(buf) = r.fill_buf() {
                    if buf.is_empty() {
                        break;
                    }
                    let n = buf.len();
                    for &b in buf {
                        if b == b'\n' || b == b'\r' {
                            if !line.is_empty() {
                                let _ = tx.send((err, String::from_utf8_lossy(&line).into_owned()));
                                line.clear();
                            }
                        } else if line.len() < 8192 {
                            line.push(b);
                        }
                    }
                    r.consume(n);
                }
                if !line.is_empty() {
                    let _ = tx.send((err, String::from_utf8_lossy(&line).into_owned()));
                }
            }));
        }
        drop(tx);
        let end = Instant::now() + self.limit;
        let mut out = String::new();
        let mut last: Vec<String> = Vec::new();
        loop {
            match rx.recv_timeout(Duration::from_millis(500)) {
                Ok((err, line)) => {
                    let keep = err || each(&line);
                    if !err {
                        out.push_str(&line);
                        out.push('\n');
                    }
                    if keep {
                        if !self.quiet {
                            self.log.line(line.clone());
                        }
                        last.push(line);
                        if last.len() > 6 {
                            last.remove(0);
                        }
                    }
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
                Err(mpsc::RecvTimeoutError::Timeout) => {}
            }
            if Instant::now() > end {
                let _ = child.kill();
                let _ = child.wait();
                return Err(fault(&self.code, format!("{}: timeout", self.shown[0])));
            }
        }
        for r in readers {
            let _ = r.join();
        }
        let status = child.wait().map_err(|e| fault(&self.code, e))?;
        if status.success() {
            Ok(out)
        } else {
            let detail = if last.is_empty() {
                format!("{}: {status}", self.shown[0])
            } else {
                format!("{}: {}", self.shown[0], last.join("\n"))
            };
            self.log.line(format!("! {} ({status})", self.shown[0]));
            Err(fault(&self.code, detail))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn output_input_and_failure() {
        let s = Shared::default();
        let out = Run::new(&s, "t", "cat").input("geheim\nzwei").read();
        assert_eq!(out.as_deref(), Ok("geheim\nzwei\n"));
        let f = Run::new(&s, "t.false", "sh")
            .args(["-c", "echo kaputt >&2; exit 3"])
            .go();
        assert_eq!(
            f.map_err(|f| (f.code, f.detail)),
            Err(("t.false".into(), "sh: kaputt".into()))
        );
        let log = s.status(0).log.join("\n");
        assert!(!log.contains("geheim") && log.contains("$ cat"));
    }

    #[test]
    fn progress_has_its_own_channel() {
        let s = Shared::default();
        let out = Run::new(&s, "t", "sh")
            .args(["-c", "echo done >/proc/self/fd/${0#--fd=}"])
            .progress("--fd=")
            .and_then(Run::read);
        assert!(out.is_ok_and(|o| o == "done\n"));
    }

    #[test]
    fn a_hanging_program_is_stopped() {
        let s = Shared::default();
        let t = Instant::now();
        assert!(Run::new(&s, "t", "sleep")
            .arg("30")
            .limit(Duration::from_millis(100))
            .go()
            .is_err());
        assert!(t.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn arguments_are_not_a_shell() {
        let s = Shared::default();
        let out = Run::new(&s, "t", "echo").arg("$(id); a && b").read();
        assert_eq!(out.as_deref(), Ok("$(id); a && b\n"));
    }
}
