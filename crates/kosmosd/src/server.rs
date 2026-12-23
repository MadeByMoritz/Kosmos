// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! The socket. Only root and the user of the front ends are let in; the
//! kernel says who is calling.

use std::fs;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::unix::fs::{chown, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;

use kosmos_core::check;
use kosmos_core::disks::generation;
use kosmos_core::plan::{Keyboard, Plan};
use kosmos_core::proto::{ErrorCode, Phase, Request, Response, Review, MAX_LINE, PROTOCOL};

use crate::run::{Fault, Run};
use crate::state::Shared;
use crate::{files, install, machine};

/// The last reviewed plan. An installation has to match all of it.
struct Reviewed {
    nonce: String,
    fingerprint: String,
    disks: String,
}

#[derive(Clone)]
struct Server {
    shared: Shared,
    reviewed: Arc<Mutex<Option<Reviewed>>>,
}

/// User and group id from `/etc/passwd`.
fn lookup(passwd: &str, name: &str) -> Option<(u32, u32)> {
    let line = passwd.lines().find(|l| l.split(':').next() == Some(name))?;
    let mut f = line.split(':').skip(2);
    Some((f.next()?.parse().ok()?, f.next()?.parse().ok()?))
}

pub fn serve(path: &Path, user: &str) -> io::Result<()> {
    let ids = lookup(&fs::read_to_string("/etc/passwd")?, user);
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let _ = fs::remove_file(path);
    let listener = UnixListener::bind(path)?;
    fs::set_permissions(path, fs::Permissions::from_mode(0o660))?;
    if let Some((_, gid)) = ids {
        chown(path, Some(0), Some(gid))?;
    }
    let server = Server {
        shared: Shared::default(),
        reviewed: Arc::default(),
    };
    for stream in listener.incoming().flatten() {
        let uid = rustix::net::sockopt::socket_peercred(&stream).map(|c| c.uid.as_raw());
        if !uid.is_ok_and(|u| u == 0 || ids.is_some_and(|(own, _)| own == u)) {
            continue;
        }
        let server = server.clone();
        thread::spawn(move || server.talk(stream));
    }
    Ok(())
}

fn nonce() -> io::Result<String> {
    let mut b = [0u8; 16];
    fs::File::open("/dev/urandom")?.read_exact(&mut b)?;
    Ok(b.iter().map(|b| format!("{b:02x}")).collect())
}

fn error(code: ErrorCode, detail: impl Into<String>) -> Response {
    Response::Error {
        code,
        detail: detail.into(),
    }
}

fn done(code: ErrorCode, r: Result<(), Fault>) -> Response {
    match r {
        Ok(()) => Response::Done,
        Err(f) => error(code, f.detail),
    }
}

impl Server {
    fn talk(&self, stream: UnixStream) {
        let Ok(mut out) = stream.try_clone() else {
            return;
        };
        let mut input = BufReader::new(stream);
        let mut greeted = false;
        loop {
            let mut line = Vec::new();
            match input
                .by_ref()
                .take(MAX_LINE as u64)
                .read_until(b'\n', &mut line)
            {
                Ok(n) if n > 0 && line.last() == Some(&b'\n') => {}
                _ => return,
            }
            let request = serde_json::from_slice::<Request>(&line);
            line.fill(0);
            std::hint::black_box(&line);
            let answer = match request {
                Ok(Request::Hello { protocol }) if protocol == PROTOCOL => {
                    greeted = true;
                    Response::Hello {
                        protocol: PROTOCOL,
                        version: env!("CARGO_PKG_VERSION").to_owned(),
                    }
                }
                Ok(r) if greeted => self.answer(r),
                _ => error(ErrorCode::Protocol, ""),
            };
            let Ok(mut text) = serde_json::to_vec(&answer) else {
                return;
            };
            text.push(b'\n');
            if out.write_all(&text).is_err() {
                return;
            }
        }
    }

    fn running(&self) -> bool {
        self.shared.status(u64::MAX).phase == Phase::Running
    }

    fn answer(&self, request: Request) -> Response {
        let log = &self.shared;
        match request {
            Request::Hello { .. } => error(ErrorCode::Protocol, ""),
            Request::Status { from } => Response::Status(log.status(from)),
            Request::Cancel => {
                log.cancel();
                Response::Done
            }
            // Everything else has to wait for a running installation.
            _ if self.running() => error(ErrorCode::Busy, ""),
            Request::Machine => match machine::read(log) {
                Ok(m) => Response::Machine {
                    machine: Box::new(m),
                },
                Err(f) => error(ErrorCode::Failed, f.detail),
            },
            Request::Keyboard { keyboard } => done(ErrorCode::Failed, set_keyboard(log, &keyboard)),
            Request::WifiScan => match machine::wifi_scan(log) {
                Ok(networks) => Response::Wifi { networks },
                Err(f) => error(ErrorCode::WifiFailed, f.detail),
            },
            Request::WifiConnect { ssid, password } => done(
                ErrorCode::WifiFailed,
                machine::wifi_connect(log, &ssid, &password),
            ),
            Request::Review { plan } => {
                speak(&plan);
                self.review(&plan)
            }
            Request::Install {
                plan,
                secrets,
                nonce,
                fingerprint,
            } => {
                let known = self
                    .reviewed
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .take();
                let fits = known.is_some_and(|r| {
                    r.nonce == nonce
                        && r.fingerprint == fingerprint
                        && plan.fingerprint() == fingerprint
                        && machine::read(log).is_ok_and(|m| generation(&m.disks) == r.disks)
                });
                if !fits {
                    return error(ErrorCode::Stale, "");
                }
                if !log.begin() {
                    return error(ErrorCode::Busy, "");
                }
                speak(&plan);
                let shared = log.clone();
                thread::spawn(move || install::run(&shared, plan, secrets));
                Response::Done
            }
            Request::Reboot => done(
                ErrorCode::Failed,
                Run::new(log, "power", "systemctl").arg("reboot").go(),
            ),
            Request::PowerOff => done(
                ErrorCode::Failed,
                Run::new(log, "power", "systemctl").arg("poweroff").go(),
            ),
        }
    }

    fn review(&self, plan: &Plan) -> Response {
        let m = match machine::read(&self.shared) {
            Ok(m) => m,
            Err(f) => return error(ErrorCode::Failed, f.detail),
        };
        let problems = check::check(plan, &m, None);
        let fingerprint = plan.fingerprint();
        let mut reviewed = self.reviewed.lock().unwrap_or_else(PoisonError::into_inner);
        *reviewed = None;
        let mut n = String::new();
        if !check::blocks(&problems) {
            match nonce() {
                Ok(fresh) => n = fresh,
                Err(e) => return error(ErrorCode::Failed, e.to_string()),
            }
            *reviewed = Some(Reviewed {
                nonce: n.clone(),
                fingerprint: fingerprint.clone(),
                disks: generation(&m.disks),
            });
        }
        Response::Review(Review {
            problems,
            nonce: n,
            fingerprint,
        })
    }
}

/// The text consoles of the installer. Orbit follows its own settings.
fn set_keyboard(log: &Shared, k: &Keyboard) -> Result<(), Fault> {
    use crate::run::{fault, At};
    let ok =
        check::plain_name(&k.layout) && (k.variant.is_empty() || check::plain_name(&k.variant));
    if !ok {
        return Err(fault("keyboard.name", "invalid"));
    }
    let path = "/etc/default/keyboard";
    fs::write(path, files::keyboard(k)).at("keyboard.write", path)?;
    Run::new(log, "keyboard.apply", "setupcon")
        .args(["-k", "--force"])
        .go()
}

/// The service is started without a language. Its texts (what is wrong with
/// a plan, what an installation reports) follow the plan, which carries the
/// language of the front end.
fn speak(plan: &Plan) {
    orbit_i18n::set_language(if plan.language == "de" {
        orbit_i18n::Language::German
    } else {
        orbit_i18n::Language::English
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_users() {
        let p = "root:x:0:0:root:/root:/bin/bash\nkosmos:x:999:998::/run:/bin/sh\n";
        assert_eq!(lookup(p, "kosmos"), Some((999, 998)));
        assert_eq!(lookup(p, "kosmo"), None);
    }

    fn server() -> Server {
        Server {
            shared: Shared::default(),
            reviewed: Arc::default(),
        }
    }

    fn talk(lines: &str) -> String {
        let (a, b) = UnixStream::pair().unwrap_or_else(|e| panic!("{e}"));
        let t = thread::spawn(move || server().talk(b));
        let mut a = a;
        a.write_all(lines.as_bytes()).ok();
        a.shutdown(std::net::Shutdown::Write).ok();
        let mut s = String::new();
        a.read_to_string(&mut s).ok();
        t.join().ok();
        s
    }

    #[test]
    fn nobody_skips_the_greeting() {
        assert!(talk("{\"do\":\"machine\"}\n").contains("\"code\":\"protocol\""));
        let s =
            talk("{\"do\":\"hello\",\"protocol\":1}\n{\"do\":\"status\",\"from\":0}\nkein json\n");
        assert_eq!(s.lines().count(), 3);
        assert!(s.contains("\"phase\":\"idle\"") && s.contains("protocol"));
        assert!(talk("{\"do\":\"hello\",\"protocol\":99}\n").contains("error"));
    }

    #[test]
    fn nothing_installs_without_a_review() {
        let plan = r#"{"version":1,"language":"de","locale":"de_DE.UTF-8","keyboard":{"layout":"de"},"timezone":"Europe/Berlin","hostname":"x","profile":"server","storage":{"target":{"kind":"whole-disks","disks":[]},"filesystem":"ext4"},"account":{"full_name":"","username":"x"}}"#;
        let s = talk(&format!(
            "{{\"do\":\"hello\",\"protocol\":1}}\n{{\"do\":\"install\",\"plan\":{plan},\"secrets\":{{}},\"nonce\":\"\",\"fingerprint\":\"\"}}\n"
        ));
        assert!(s.contains("\"code\":\"stale\""), "{s}");
    }

    #[test]
    fn the_texts_follow_the_language_of_the_plan() {
        orbit_i18n::add_catalog(kosmos_core::CATALOG_EN);
        let plan = |language: &str| -> Plan {
            let json = format!(
                r#"{{"version":1,"language":"{language}","locale":"de_DE.UTF-8","keyboard":{{"layout":"de"}},"timezone":"Europe/Berlin","hostname":"x","profile":"server","storage":{{"target":{{"kind":"whole-disks","disks":[]}},"filesystem":"ext4"}},"account":{{"full_name":"","username":"x"}}}}"#
            );
            serde_json::from_str(&json).unwrap_or_else(|e| panic!("{e}"))
        };
        speak(&plan("en"));
        assert_eq!(
            check::Problem::UserPassword.text(),
            "Please set a password for the user account."
        );
        speak(&plan("de"));
        assert_eq!(
            check::Problem::UserPassword.text(),
            "Bitte ein Passwort für das Benutzerkonto festlegen."
        );
    }
}
