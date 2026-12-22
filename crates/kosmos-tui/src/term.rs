// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! The terminal itself: raw mode, size and keys.

use std::io::{self, Read, Write};
use std::time::Duration;

use rustix::event::{poll, PollFd, PollFlags, Timespec};
use rustix::termios::{self, OptionalActions, Termios};

use crate::screen::{Depth, Screen};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Char(char),
    Enter,
    Escape,
    Tab,
    BackTab,
    Backspace,
    Delete,
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    PageUp,
    PageDown,
    F(u8),
    /// Ctrl and a letter.
    Ctrl(char),
}

pub struct Terminal {
    before: Termios,
    depth: Depth,
    last: Option<Screen>,
    pending: Vec<u8>,
}

impl Terminal {
    pub fn depth(&self) -> Depth {
        self.depth
    }

    pub fn open() -> io::Result<Self> {
        let stdin = rustix::stdio::stdin();
        let before = termios::tcgetattr(stdin)?;
        let mut raw = before.clone();
        raw.make_raw();
        termios::tcsetattr(stdin, OptionalActions::Flush, &raw)?;
        let var = |n: &str| std::env::var(n).unwrap_or_default();
        let depth = Depth::detect(&var("TERM"), &var("COLORTERM"));
        let mut t = Self {
            before,
            depth,
            last: None,
            pending: Vec::new(),
        };
        // Alternate screen, no autowrap.
        t.write(&format!("{}\x1b[?1049h\x1b[?7l", depth.setup()))?;
        Ok(t)
    }

    fn write(&mut self, s: &str) -> io::Result<()> {
        let mut out = io::stdout().lock();
        out.write_all(s.as_bytes())?;
        out.flush()
    }

    pub fn size(&self) -> (usize, usize) {
        match termios::tcgetwinsize(rustix::stdio::stdout()) {
            Ok(s) if s.ws_col > 0 && s.ws_row > 0 => (usize::from(s.ws_col), usize::from(s.ws_row)),
            // A serial line does not know its size.
            _ => (80, 24),
        }
    }

    pub fn show(&mut self, s: Screen) -> io::Result<()> {
        let text = s.diff(self.last.as_ref(), self.depth);
        self.last = Some(s);
        self.write(&text)
    }

    /// Draw everything again, after something else wrote to the terminal.
    pub fn forget(&mut self) {
        self.last = None;
    }

    /// The next key, or `None` after `wait`.
    pub fn key(&mut self, wait: Duration) -> io::Result<Option<Key>> {
        if let Some(k) = self.take() {
            return Ok(Some(k));
        }
        if self.ready(wait)? {
            self.fill()?;
        }
        if let Some(k) = self.take() {
            return Ok(Some(k));
        }
        // The rest of a sequence follows at once. A single escape does not.
        while !self.pending.is_empty() {
            if !self.ready(Duration::from_millis(40))? {
                let lone = self.pending[0] == 0x1b;
                self.pending.clear();
                return Ok(lone.then_some(Key::Escape));
            }
            self.fill()?;
            if let Some(k) = self.take() {
                return Ok(Some(k));
            }
        }
        Ok(None)
    }

    fn ready(&self, wait: Duration) -> io::Result<bool> {
        let stdin = rustix::stdio::stdin();
        let mut fds = [PollFd::new(&stdin, PollFlags::IN)];
        let t = Timespec {
            tv_sec: wait.as_secs() as i64,
            tv_nsec: i64::from(wait.subsec_nanos()),
        };
        match poll(&mut fds, Some(&t)) {
            Ok(n) => Ok(n > 0),
            // A new window size interrupts the wait.
            Err(rustix::io::Errno::INTR) => Ok(false),
            Err(e) => Err(e.into()),
        }
    }

    fn fill(&mut self) -> io::Result<()> {
        let mut b = [0u8; 256];
        let n = io::stdin().lock().read(&mut b)?;
        if n == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        self.pending.extend_from_slice(&b[..n]);
        Ok(())
    }

    fn take(&mut self) -> Option<Key> {
        loop {
            match parse(&self.pending) {
                Parsed::Key(k, n) => {
                    self.pending.drain(..n);
                    return Some(k);
                }
                Parsed::Skip(n) => {
                    self.pending.drain(..n);
                }
                Parsed::More => return None,
            }
        }
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        let _ = self.write(&format!(
            "\x1b[0m\x1b[?7h\x1b[?25h\x1b[?1049l{}",
            self.depth.teardown()
        ));
        let _ = termios::tcsetattr(rustix::stdio::stdin(), OptionalActions::Flush, &self.before);
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Parsed {
    Key(Key, usize),
    /// Not a key of ours.
    Skip(usize),
    More,
}

fn parse(b: &[u8]) -> Parsed {
    let Some(&first) = b.first() else {
        return Parsed::More;
    };
    match first {
        0x1b => escape(b),
        b'\r' | b'\n' => Parsed::Key(Key::Enter, 1),
        b'\t' => Parsed::Key(Key::Tab, 1),
        0x08 | 0x7f => Parsed::Key(Key::Backspace, 1),
        c @ 1..=26 => Parsed::Key(Key::Ctrl((b'a' + c - 1) as char), 1),
        0..=0x1f => Parsed::Skip(1),
        _ => {
            let n = match first {
                0..=0x7f => 1,
                0xc0..=0xdf => 2,
                0xe0..=0xef => 3,
                0xf0..=0xf7 => 4,
                _ => return Parsed::Skip(1),
            };
            match b.get(..n) {
                None => Parsed::More,
                Some(s) => match std::str::from_utf8(s).ok().and_then(|s| s.chars().next()) {
                    Some(c) => Parsed::Key(Key::Char(c), n),
                    None => Parsed::Skip(1),
                },
            }
        }
    }
}

fn escape(b: &[u8]) -> Parsed {
    match b.get(1) {
        None => Parsed::More,
        // F1 to F5 on the Linux console.
        Some(b'[') if b.get(2) == Some(&b'[') => match b.get(3) {
            None => Parsed::More,
            Some(c @ b'A'..=b'E') => Parsed::Key(Key::F(c - b'A' + 1), 4),
            Some(_) => Parsed::Skip(4),
        },
        Some(b'[') => {
            let Some(end) = b[2..].iter().position(|c| (0x40..=0x7e).contains(c)) else {
                return if b.len() > 32 {
                    Parsed::Skip(b.len())
                } else {
                    Parsed::More
                };
            };
            let n = end + 3;
            let digits: String = b[2..2 + end]
                .iter()
                .take_while(|c| c.is_ascii_digit())
                .map(|c| *c as char)
                .collect();
            let key = match (b[2 + end], digits.as_str()) {
                (b'A', _) => Key::Up,
                (b'B', _) => Key::Down,
                (b'C', _) => Key::Right,
                (b'D', _) => Key::Left,
                (b'H', _) | (b'~', "1" | "7") => Key::Home,
                (b'F', _) | (b'~', "4" | "8") => Key::End,
                (b'Z', _) => Key::BackTab,
                (b'~', "3") => Key::Delete,
                (b'~', "5") => Key::PageUp,
                (b'~', "6") => Key::PageDown,
                (b'~', d) => match d.parse::<u8>() {
                    Ok(f @ 11..=15) => Key::F(f - 10),
                    Ok(f @ 17..=21) => Key::F(f - 11),
                    Ok(f @ 23..=24) => Key::F(f - 12),
                    _ => return Parsed::Skip(n),
                },
                _ => return Parsed::Skip(n),
            };
            Parsed::Key(key, n)
        }
        Some(b'O') => match b.get(2) {
            None => Parsed::More,
            Some(c) => Parsed::Key(
                match c {
                    b'A' => Key::Up,
                    b'B' => Key::Down,
                    b'C' => Key::Right,
                    b'D' => Key::Left,
                    b'H' => Key::Home,
                    b'F' => Key::End,
                    b'P'..=b'S' => Key::F(c - b'P' + 1),
                    b'M' => Key::Enter,
                    _ => return Parsed::Skip(3),
                },
                3,
            ),
        },
        Some(_) => Parsed::Key(Key::Escape, 1),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(mut b: &[u8]) -> Vec<Key> {
        let mut out = Vec::new();
        loop {
            match parse(b) {
                Parsed::Key(k, n) => {
                    out.push(k);
                    b = &b[n..];
                }
                Parsed::Skip(n) => b = &b[n..],
                Parsed::More => return out,
            }
        }
    }

    #[test]
    fn keys_of_xterm_and_the_console() {
        assert_eq!(
            all(b"a\r\t\x7f"),
            [Key::Char('a'), Key::Enter, Key::Tab, Key::Backspace]
        );
        assert_eq!(
            all(b"\x1b[A\x1bOB\x1b[1;5C\x1b[Z"),
            [Key::Up, Key::Down, Key::Right, Key::BackTab]
        );
        assert_eq!(
            all(b"\x1b[[B\x1bOP\x1b[21~\x1b[24~"),
            [Key::F(2), Key::F(1), Key::F(10), Key::F(12)]
        );
        assert_eq!(all(b"\x1b[3~\x1b[5~\x1b[200~"), [Key::Delete, Key::PageUp]);
        assert_eq!(
            all("äß€".as_bytes()),
            [Key::Char('ä'), Key::Char('ß'), Key::Char('€')]
        );
        assert_eq!(all(b"\x03"), [Key::Ctrl('c')]);
    }

    #[test]
    fn halves_wait_for_the_rest() {
        assert_eq!(parse(b"\x1b"), Parsed::More);
        assert_eq!(parse(b"\x1b["), Parsed::More);
        assert_eq!(parse(&"ä".as_bytes()[..1]), Parsed::More);
        assert_eq!(parse(b"\xff"), Parsed::Skip(1));
    }
}
