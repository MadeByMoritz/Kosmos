// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! The installer for the terminal: the text console of the medium, a
//! serial line or SSH.

mod picture;
mod screen;
mod term;
mod view;

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use kosmos_core::client::Client;
use kosmos_core::proto::SOCKET;
use kosmos_wizard::{PageId, Wizard};
use orbit_i18n::{tr, Language};

use term::Terminal;
use view::{Act, View};

const CATALOG_EN: &str = include_str!("../i18n/en.toml");

fn main() -> ExitCode {
    kosmos_wizard::add_catalogs();
    orbit_i18n::add_catalog(CATALOG_EN);
    let mut language = orbit_i18n::resolve_from_env("system");
    orbit_i18n::set_language(language);
    let mut socket = PathBuf::from(SOCKET);
    let mut demo = false;
    let mut args = arguments().skip(1);
    while let Some(a) = args.next() {
        match (a.as_str(), args.len()) {
            ("--demo", _) => demo = true,
            ("--socket", 1..) => socket = args.next().unwrap_or_default().into(),
            ("--lang", 1..) => {
                language = if args.next().as_deref() == Some("de") {
                    Language::German
                } else {
                    Language::English
                };
            }
            ("--version", _) => {
                println!("Kosmos {}", env!("CARGO_PKG_VERSION"));
                return ExitCode::SUCCESS;
            }
            _ => {
                eprintln!(
                    "{}",
                    tr("Aufruf: kosmos-tui [--demo] [--socket PFAD] [--lang de|en]")
                );
                return ExitCode::from(2);
            }
        }
    }
    let client = if demo {
        Client::demo()
    } else {
        Client::connect(&socket)
    };
    match run(client, Wizard::new(language), demo) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("kosmos-tui: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run(client: Client, mut w: Wizard, demo: bool) -> std::io::Result<()> {
    let mut t = Terminal::open()?;
    let mut v = View::new();
    let (tx, rx) = mpsc::channel();
    let mut asked = Instant::now();
    let mut waiting = false;
    let mut size = (0, 0);
    loop {
        for task in w.tasks() {
            let (tx, client) = (tx.clone(), client.clone());
            thread::spawn(move || {
                let _ = tx.send((false, task.run(&client)));
            });
        }
        if !waiting && asked.elapsed() > Duration::from_millis(250) {
            if let Some(task) = w.poll() {
                waiting = true;
                asked = Instant::now();
                let (tx, client) = (tx.clone(), client.clone());
                thread::spawn(move || {
                    let _ = tx.send((true, task.run(&client)));
                });
            }
        }
        while let Ok((poll, o)) = rx.try_recv() {
            waiting &= !poll;
            let before = w.current();
            w.done(o);
            if w.current() == PageId::Install && before != PageId::Install {
                v.restart_slides();
            }
        }
        let now = t.size();
        if now != size {
            size = now;
            t.forget();
        }
        v.palette = t.depth().palette();
        t.show(v.draw(&w, size.0, size.1))?;
        if let Some(k) = t.key(Duration::from_millis(120))? {
            if k == term::Key::Ctrl('l') {
                t.forget();
                continue;
            }
            let done = w.current() == PageId::Done;
            if v.key(&mut w, k) == Act::Quit {
                return Ok(());
            }
            // Nothing restarts in the demo.
            if demo && done && w.busy() {
                return Ok(());
            }
        }
    }
}

/// The command line like `std::env::args`. That one ends the program with a
/// panic when an argument is not UTF-8; here such an argument arrives in a
/// readable form and is answered like any other unknown argument.
fn arguments() -> impl ExactSizeIterator<Item = String> {
    std::env::args_os().map(|argument| argument.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_text_is_translated() {
        orbit_i18n::check::assert_complete(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
            super::CATALOG_EN,
        );
    }
}
