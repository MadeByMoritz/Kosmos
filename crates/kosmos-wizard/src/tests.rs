// SPDX-License-Identifier: LicenseRef-MOL-1.0
use kosmos_core::client::Client;
use kosmos_core::proto::Step;

use super::*;

/// A wizard with the answers of the demo service.
struct Session {
    w: Wizard,
    c: Client,
}

impl Session {
    fn new() -> Self {
        add_catalogs();
        let mut s = Self {
            w: Wizard::new(Language::German),
            c: Client::demo(),
        };
        s.settle();
        s
    }

    fn settle(&mut self) {
        for _ in 0..10 {
            let tasks = self.w.tasks();
            if tasks.is_empty() {
                return;
            }
            for t in tasks {
                let o = t.run(&self.c);
                self.w.done(o);
            }
        }
        panic!("the wizard keeps asking");
    }

    fn next(&mut self) {
        let before = self.w.current();
        self.w.forward();
        self.settle();
        if self.w.current() == before {
            // Warnings let the second click through.
            self.w.forward();
            self.settle();
        }
    }

    fn to(&mut self, page: PageId) {
        for _ in 0..PageId::ALL.len() {
            if self.w.current() == page {
                return;
            }
            if self.w.current() == PageId::Account {
                self.text("name", "Moritz Nickel");
                self.text("password", "sehr geheim");
                self.text("password-again", "sehr geheim");
            }
            if self.w.current() == PageId::Disks
                && self.w.whole.is_empty()
                && self.w.mode == Mode::Whole
            {
                self.w.set("disk", Value::Index(0));
            }
            let at = self.w.current();
            self.next();
            assert_ne!(at, self.w.current(), "{:?}", self.w.notices());
        }
        assert_eq!(self.w.current(), page);
    }

    fn text(&mut self, id: &str, t: &str) {
        self.w.set(id, Value::Text(t.into()));
    }
}

fn ids(p: &Page) -> Vec<&str> {
    p.fields
        .iter()
        .filter_map(|f| match f {
            Field::Radio { id, .. }
            | Field::Combo { id, .. }
            | Field::Check { id, .. }
            | Field::Input { id, .. }
            | Field::Button { id, .. } => Some(id.as_str()),
            _ => None,
        })
        .collect()
}

#[test]
fn a_mirror_from_start_to_end() {
    let mut s = Session::new();
    s.to(PageId::Storage);
    s.w.set("filesystem", Value::Index(2));
    assert_eq!(
        s.w.plan.storage.raid,
        Raid::Mirror,
        "two free disks suggest the mirror"
    );
    s.next();
    assert_eq!(s.w.current(), PageId::Disks);
    s.w.set("disk:/dev/nvme0n1", Value::On(true));
    s.w.forward();
    assert_eq!(s.w.current(), PageId::Disks, "one disk is no mirror");
    assert!(!s.w.notices().is_empty());
    s.w.set("disk:/dev/nvme1n1", Value::On(true));
    s.to(PageId::Summary);
    s.w.forward();
    assert_eq!(
        s.w.current(),
        PageId::Summary,
        "nothing starts without the confirmation"
    );
    let p = s.w.page();
    let red = p
        .fields
        .iter()
        .filter(|f| matches!(f, Field::Text(Tone::Danger, _)))
        .count();
    assert_eq!(red, 2);
    s.w.set("confirm", Value::On(true));
    s.w.forward();
    s.settle();
    assert_eq!(s.w.current(), PageId::Install);
    assert!(s.w.installing() && s.w.poll().is_some());
    assert!(
        s.w.secrets.user.is_empty(),
        "passwords are gone after the start"
    );
}

#[test]
fn going_back_takes_the_confirmation_away() {
    let mut s = Session::new();
    s.to(PageId::Summary);
    s.w.set("confirm", Value::On(true));
    s.w.back();
    s.settle();
    s.next();
    assert_eq!(s.w.current(), PageId::Summary);
    s.w.forward();
    s.settle();
    assert_eq!(s.w.current(), PageId::Summary);
}

#[test]
fn a_server_is_asked_less() {
    let mut s = Session::new();
    s.to(PageId::Profile);
    s.w.set("profile", Value::Index(1));
    s.next();
    assert!(!ids(&s.w.page()).iter().any(|i| i.starts_with("browser:")));
    assert!(s.w.plan.ssh.server);
    s.to(PageId::Summary);
    assert!(
        s.w.review.as_ref().is_some_and(|r| !r.nonce.is_empty()),
        "{:?}",
        s.w.notices()
    );
}

#[test]
fn different_passwords_stop() {
    let mut s = Session::new();
    s.to(PageId::Account);
    s.text("username", "moritz");
    s.text("password", "sehr geheim");
    s.text("password-again", "anders");
    s.w.forward();
    s.w.forward();
    assert_eq!(s.w.current(), PageId::Account);
    assert_eq!(s.w.notices().len(), 1);
}

#[test]
fn the_user_name_follows_until_it_is_typed() {
    let mut s = Session::new();
    s.text("name", "Jürgen Groß");
    assert_eq!(s.w.text_of("username"), Some("juergen"));
    s.text("username", "jg");
    s.text("name", "Jürgen");
    assert_eq!(s.w.plan.account.username, "jg");
}

#[test]
fn partitions_by_hand() {
    let mut s = Session::new();
    s.to(PageId::Storage);
    s.w.set("mode", Value::Index(2));
    s.next();
    s.w.set("mount:/dev/sda3", Value::Index(1));
    s.w.set("mount:/dev/sda1", Value::Index(3));
    let esp =
        s.w.mounts
            .iter()
            .find(|m| m.point == MountPoint::Efi)
            .cloned();
    assert_eq!(
        esp.map(|m| m.format),
        Some(false),
        "the ESP of Windows stays"
    );
    s.to(PageId::Summary);
    assert!(
        s.w.review.as_ref().is_some_and(|r| !r.nonce.is_empty()),
        "{:?}",
        s.w.notices()
    );
}

#[test]
fn free_space_next_to_windows() {
    let mut s = Session::new();
    s.to(PageId::Storage);
    s.w.set("filesystem", Value::Index(2));
    s.w.set("mode", Value::Index(1));
    assert_eq!(
        s.w.plan.storage.filesystem,
        Filesystem::Ext4,
        "ZFS needs whole disks"
    );
    s.next();
    s.w.set("disk", Value::Index(2));
    s.to(PageId::Summary);
    let p = s.w.page();
    assert!(!p
        .fields
        .iter()
        .any(|f| matches!(f, Field::Text(Tone::Danger, _))));
}

#[test]
fn a_failure_leads_back_to_the_summary() {
    let mut s = Session::new();
    s.to(PageId::Summary);
    s.w.set("confirm", Value::On(true));
    s.w.forward();
    s.settle();
    let status = Status {
        phase: Phase::Failed,
        step: Some(Step::Format),
        mutated: true,
        error: Some(kosmos_core::proto::Failure {
            step: Step::Format,
            code: "format.ext4".into(),
            detail: "mkfs.ext4: kaputt".into(),
        }),
        ..Status::default()
    };
    s.w.done(Outcome {
        request: "status",
        response: Response::Status(status),
    });
    let p = s.w.page();
    assert!(p.next.is_some() && p.lead.contains("nicht vollständig"));
    s.next();
    assert_eq!(s.w.current(), PageId::Summary);
    assert!(
        s.w.page().lead.contains("nicht vollständig"),
        "the summary does not say that nothing was changed: {}",
        s.w.page().lead
    );
}

#[test]
fn the_summary_says_that_nothing_was_changed_before_the_first_try() {
    let mut s = Session::new();
    s.to(PageId::Summary);
    assert!(s.w.page().lead.contains("nichts verändert"));
    s.w.set("confirm", Value::On(true));
    s.w.forward();
    s.settle();
    // A check before anything is written fails: the disks are as before.
    s.w.done(Outcome {
        request: "status",
        response: Response::Status(Status {
            phase: Phase::Failed,
            step: Some(Step::Preflight),
            mutated: false,
            ..Status::default()
        }),
    });
    s.next();
    assert_eq!(s.w.current(), PageId::Summary);
    assert!(s.w.page().lead.contains("nichts verändert"));
}

#[test]
fn a_second_try_asks_for_the_passwords_again() {
    let mut s = Session::new();
    s.to(PageId::Summary);
    s.w.set("confirm", Value::On(true));
    s.w.forward();
    s.settle();
    assert_eq!(s.w.current(), PageId::Install);
    s.w.done(Outcome {
        request: "status",
        response: Response::Status(Status {
            phase: Phase::Cancelled,
            step: Some(Step::Format),
            mutated: true,
            ..Status::default()
        }),
    });
    s.next();
    assert_eq!(s.w.current(), PageId::Summary);
    s.w.set("confirm", Value::On(true));
    s.w.forward();
    let sent = s.w.tasks();
    assert!(
        !sent.iter().any(|t| matches!(t.0, Request::Install { .. })),
        "nothing starts without a password"
    );
    assert_eq!(s.w.current(), PageId::Summary);
    assert!(s
        .w
        .notices()
        .iter()
        .any(|(tone, text)| *tone == Tone::Danger && text.contains("Passwörter")));

    // Typed in again, the second try starts.
    s.w.back();
    s.w.back();
    assert_eq!(s.w.current(), PageId::Account);
    s.to(PageId::Summary);
    s.w.set("confirm", Value::On(true));
    s.w.forward();
    let sent = s.w.tasks();
    let password = sent.iter().find_map(|t| match &t.0 {
        Request::Install { secrets, .. } => Some(secrets.user.clone()),
        _ => None,
    });
    assert_eq!(password.as_deref(), Some("sehr geheim"));
}

#[test]
fn the_hint_of_stopping_ends_with_the_installation() {
    let mut s = Session::new();
    s.to(PageId::Summary);
    s.w.set("confirm", Value::On(true));
    s.w.forward();
    s.settle();
    s.w.done(Outcome {
        request: "status",
        response: Response::Status(Status {
            phase: Phase::Running,
            step: Some(Step::Format),
            ..Status::default()
        }),
    });
    s.w.cancel();
    assert_eq!(s.w.notices().len(), 1, "the hint while the step runs");
    s.w.done(Outcome {
        request: "status",
        response: Response::Status(Status {
            phase: Phase::Cancelled,
            step: Some(Step::Format),
            mutated: true,
            ..Status::default()
        }),
    });
    assert!(
        s.w.notices().is_empty(),
        "nothing is being finished any more: {:?}",
        s.w.notices().iter().map(|n| &n.1).collect::<Vec<_>>()
    );
}

#[test]
fn every_text_is_translated() {
    orbit_i18n::check::assert_complete(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        CATALOG_EN,
    );
}
