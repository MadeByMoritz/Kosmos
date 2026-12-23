// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! The graphical installer, built with Orbit Kit.

mod shell;
mod widgets;

use std::path::PathBuf;
use std::process::ExitCode;

use kosmos_core::client::Client;
use kosmos_core::proto::SOCKET;
use kosmos_wizard::Wizard;
use orbit_i18n::{tr, Language};

const CATALOG_EN: &str = include_str!("../i18n/en.toml");

fn catalogs() {
    orbit_i18n::add_catalog(orbit_kit::CATALOG_EN);
    kosmos_wizard::add_catalogs();
    orbit_i18n::add_catalog(CATALOG_EN);
}

fn main() -> ExitCode {
    catalogs();
    let mut language = orbit_i18n::resolve_from_env("system");
    orbit_i18n::set_language(language);
    let mut socket = PathBuf::from(SOCKET);
    let (mut demo, mut window) = (false, false);
    let mut args = arguments().skip(1);
    while let Some(a) = args.next() {
        match (a.as_str(), args.len()) {
            ("--demo", _) => demo = true,
            ("--window", _) => window = true,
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
                    tr("Aufruf: kosmos-gui [--demo] [--window] [--socket PFAD] [--lang de|en]")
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
    match shell::run(client, Wizard::new(language), demo, !window) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("kosmos-gui: {e}");
            ExitCode::FAILURE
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
