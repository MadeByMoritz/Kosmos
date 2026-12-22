// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! Where the installation stands. Written by the worker, read by the
//! socket, and kept on disk line by line for a look after a crash.

use std::fs::File;
use std::io::Write;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use kosmos_core::proto::{Failure, Phase, Status, Step};

use crate::run::Fault;

/// Log lines kept for the front end.
const KEEP: usize = 4000;

#[derive(Default)]
struct Inner {
    status: Status,
    log: Vec<String>,
    /// Number of the first line in `log`.
    first: u64,
    cancel: bool,
    file: Option<File>,
}

#[derive(Clone, Default)]
pub struct Shared(Arc<Mutex<Inner>>);

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn log_to(&self, file: File) {
        self.lock().file = Some(file);
    }

    pub fn line(&self, text: impl Into<String>) {
        let text: String = text
            .into()
            .chars()
            .filter(|c| !c.is_control() || *c == '\t')
            .collect();
        let mut s = self.lock();
        if let Some(f) = s.file.as_mut() {
            let _ = writeln!(f, "{text}");
        }
        s.log.push(text);
        if s.log.len() > KEEP {
            s.log.drain(..KEEP / 4);
            s.first += (KEEP / 4) as u64;
        }
    }

    pub fn all_lines(&self) -> String {
        self.lock().log.join("\n")
    }

    /// `false` if one is running already.
    pub fn begin(&self) -> bool {
        let mut s = self.lock();
        if s.status.phase == Phase::Running {
            return false;
        }
        s.status = Status {
            phase: Phase::Running,
            step: Some(Step::Preflight),
            ..Status::default()
        };
        s.cancel = false;
        true
    }

    pub fn step(&self, step: Step) {
        {
            let mut s = self.lock();
            s.status.step = Some(step);
            s.status.part = None;
            s.status.detail.clear();
        }
        self.line(format!("== {step:?}"));
    }

    pub fn part(&self, part: f64) {
        self.lock().status.part = Some(part.clamp(0.0, 1.0));
    }

    pub fn detail(&self, text: &str) {
        text.clone_into(&mut self.lock().status.detail);
    }

    pub fn mutated(&self) {
        self.lock().status.mutated = true;
    }

    /// Something the user should know at the end. Takes a marked text.
    pub fn note(&self, text: &str) {
        self.line(format!("# {text}"));
        self.lock().status.notes.push(text.to_owned());
    }

    pub fn cancel(&self) {
        self.lock().cancel = true;
    }

    pub fn cancelled(&self) -> bool {
        self.lock().cancel
    }

    pub fn end(&self, phase: Phase, fault: Option<Fault>) {
        let mut s = self.lock();
        s.status.phase = phase;
        let step = s.status.step.unwrap_or(Step::Preflight);
        s.status.error = fault.map(|f| Failure {
            step,
            code: f.code,
            detail: f.detail,
        });
        if let Some(f) = s.file.as_mut() {
            let _ = f.sync_all();
        }
    }

    pub fn status(&self, from: u64) -> Status {
        let s = self.lock();
        let skip = from.saturating_sub(s.first) as usize;
        // One answer has to fit into a line of the protocol.
        let log: Vec<String> = s.log.iter().skip(skip).take(500).cloned().collect();
        let next = s.first + (skip.min(s.log.len()) + log.len()) as u64;
        Status {
            log,
            next,
            ..s.status.clone()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_log_continues_where_it_was() {
        let s = Shared::default();
        s.line("a\x1b[31m");
        s.line("b");
        let one = s.status(0);
        assert_eq!((one.log, one.next), (vec!["a[31m".into(), "b".into()], 2));
        s.line("c");
        assert_eq!(s.status(2).log, ["c"]);
        assert!(s.status(99).log.is_empty());
        for i in 0..KEEP {
            s.line(i.to_string());
        }
        let late = s.status(0);
        assert!(!late.log.is_empty() && late.next > 500);
    }

    #[test]
    fn only_one_at_a_time() {
        let s = Shared::default();
        assert!(s.begin() && !s.begin());
        s.end(Phase::Failed, Some(crate::run::fault("x.y", "z")));
        assert_eq!(s.status(0).error.map(|e| e.code), Some("x.y".into()));
        assert!(s.begin() && s.status(0).error.is_none());
    }
}
