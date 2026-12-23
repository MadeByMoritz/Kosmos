// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! `kosmosd` runs as root on the installation medium and does the work.
//! The front ends run without privileges and talk to it over a socket.
//!
//! For machines without anybody in front of them `kosmosd --apply` takes
//! the same plan from a file.

mod boot;
mod files;
mod install;
mod machine;
mod run;
mod server;
mod state;
mod storage;

use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

use kosmos_core::plan::{Plan, Secrets};
use kosmos_core::proto::{Phase, SOCKET};
use kosmos_core::{catalog, check};
use orbit_i18n::{tr, Language};

const CATALOG_EN: &str = include_str!("../i18n/en.toml");

fn usage() -> &'static str {
    "kosmosd [--socket PATH] [--user NAME]\n\
     kosmosd --machine\n\
     kosmosd --check PLAN\n\
     kosmosd --apply PLAN --secrets FILE --yes\n\
     kosmosd --catalog\n\
     kosmosd --live\n"
}

fn main() -> ExitCode {
    orbit_i18n::add_catalog(kosmos_core::CATALOG_EN);
    orbit_i18n::add_catalog(CATALOG_EN);
    orbit_i18n::set_language(orbit_i18n::resolve_from_env("system"));
    match start() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("kosmosd: {e}");
            ExitCode::FAILURE
        }
    }
}

fn read_json<T: serde::de::DeserializeOwned>(path: &str) -> Result<T, String> {
    let text = fs::read(path).map_err(|e| format!("{path}: {e}"))?;
    serde_json::from_slice(&text).map_err(|e| format!("{path}: {e}"))
}

fn start() -> Result<(), String> {
    let mut args = arguments().skip(1);
    let mut socket = PathBuf::from(SOCKET);
    let mut user = String::from("kosmos");
    let (mut apply, mut only_check, mut secrets, mut yes) = (None, None, None, false);
    while let Some(a) = args.next() {
        let mut value = || args.next().ok_or_else(|| usage().to_owned());
        match a.as_str() {
            "--socket" => socket = value()?.into(),
            "--user" => user = value()?,
            "--apply" => apply = Some(value()?),
            "--check" => only_check = Some(value()?),
            "--secrets" => secrets = Some(value()?),
            "--yes" => yes = true,
            "--catalog" => {
                print_catalog();
                return Ok(());
            }
            "--live" => {
                print_live();
                return Ok(());
            }
            "--machine" => {
                let m = machine::read(&state::Shared::default()).map_err(|f| f.detail)?;
                println!(
                    "{}",
                    serde_json::to_string_pretty(&m).map_err(|e| e.to_string())?
                );
                return Ok(());
            }
            "--version" => {
                println!("Kosmos {}", env!("CARGO_PKG_VERSION"));
                return Ok(());
            }
            _ => return Err(usage().to_owned()),
        }
    }
    if let Some(path) = apply.as_ref().or(only_check.as_ref()) {
        let plan: Plan = read_json(path)?;
        if plan.language == "de" {
            orbit_i18n::set_language(Language::German);
        }
        let secrets: Secrets = secrets
            .map(|p| read_json(&p))
            .transpose()?
            .unwrap_or_default();
        return unattended(plan, secrets, apply.is_some(), yes);
    }
    server::serve(&socket, &user).map_err(|e| format!("{}: {e}", socket.display()))
}

/// `id kind recommends packages…` for the build of the medium.
fn print_catalog() {
    for e in catalog::ENTRIES {
        println!(
            "{}\t{}\t{}\t{}",
            e.id,
            format!("{:?}", e.kind).to_lowercase(),
            u8::from(e.recommends),
            e.packages
                .iter()
                .chain(e.german)
                .copied()
                .collect::<Vec<_>>()
                .join(" ")
        );
    }
}

/// `recommends packages…` of everything a desktop gets when every choice
/// is left as offered, in both languages: what the medium runs as the
/// system to try without installing.
fn print_live() {
    use catalog::{Kind, Offer};
    use kosmos_core::plan::Profile;
    for e in catalog::ENTRIES {
        let offered = matches!(e.offer(Profile::Desktop), Offer::On | Offer::Always);
        if e.kind == Kind::Internal || !offered {
            continue;
        }
        println!(
            "{}\t{}",
            u8::from(e.recommends),
            e.packages
                .iter()
                .chain(e.german)
                .copied()
                .collect::<Vec<_>>()
                .join(" ")
        );
    }
}

fn unattended(plan: Plan, secrets: Secrets, apply: bool, yes: bool) -> Result<(), String> {
    let shared = state::Shared::default();
    let m = machine::read(&shared).map_err(|f| f.detail)?;
    let problems = check::check(&plan, &m, apply.then_some(&secrets));
    for p in &problems {
        println!("{} {}", if p.is_warning() { "-" } else { "!" }, p.text());
    }
    for (deletes, line) in kosmos_core::summary::disk_actions(&plan, &m) {
        println!("{} {line}", if deletes { "✗" } else { " " });
    }
    if check::blocks(&problems) {
        return Err(tr("Der Plan passt nicht zu diesem Rechner.").to_owned());
    }
    if !apply {
        return Ok(());
    }
    if !yes {
        return Err(tr(
            "Zum Installieren fehlt --yes. Daten auf den genannten Laufwerken gehen verloren.",
        )
        .to_owned());
    }
    shared.begin();
    let worker = {
        let shared = shared.clone();
        std::thread::spawn(move || install::run(&shared, plan, secrets))
    };
    let mut from = 0;
    loop {
        let s = shared.status(from);
        from = s.next;
        for l in &s.log {
            println!("{l}");
        }
        match s.phase {
            Phase::Running => std::thread::sleep(Duration::from_millis(200)),
            Phase::Done if s.log.is_empty() => {
                let _ = worker.join();
                println!("KOSMOS: OK");
                return Ok(());
            }
            Phase::Failed | Phase::Cancelled | Phase::Idle if s.log.is_empty() => {
                let e = s
                    .error
                    .map(|e| format!("{} ({:?}): {}", e.code, e.step, e.detail))
                    .unwrap_or_default();
                return Err(e);
            }
            _ => {}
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
