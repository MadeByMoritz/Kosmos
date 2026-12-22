// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! What there is to read while the installation runs.

use orbit_i18n::tr;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Brand {
    PinkStarOs,
    MoritzLabs,
    MadeByMoritz,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Slide {
    pub brand: Brand,
    pub title: &'static str,
    pub text: &'static str,
    /// An address or command, set in Moritz Code.
    pub link: &'static str,
}

/// Who the motto of madebymoritz.de is by.
pub const SLOGAN_BY: &str = "Moritz Eckhard Nickel";
/// Seconds one slide stays.
pub const SECONDS: u64 = 9;

/// In the language of the moment. The projects are the ones on
/// madebymoritz.de, told the way Moritz would tell them.
pub fn slides() -> Vec<Slide> {
    let s = |brand, title, text, link| Slide {
        brand,
        title,
        text,
        link,
    };
    vec![
        s(
            Brand::PinkStarOs,
            tr("Danke fürs Installieren"),
            tr("PinkStarOS ist mein eigenes System, und es freut mich, dass es jetzt auf diesem Rechner landet. Der Rest läuft von allein."),
            "github.com/MadeByMoritz",
        ),
        s(
            Brand::MadeByMoritz,
            // The motto of madebymoritz.de, word for word, as a quotation.
            tr("„Making the Future oder so..“"),
            SLOGAN_BY,
            "madebymoritz.de",
        ),
        s(
            Brand::PinkStarOs,
            "Orbit",
            tr("Der Desktop ist von der Anmeldung bis zum Terminal Komet in Rust geschrieben. Ich arbeite selbst jeden Tag damit."),
            "github.com/MadeByMoritz/orbit",
        ),
        s(
            Brand::MoritzLabs,
            "MoritzLabs DNS",
            tr("Mein eigener Resolver mit eigener Filter-Engine: ohne Werbung und Tracker, verschlüsselt über DoH und DoT, mit Standorten in Frankfurt und Amsterdam. Geht auch auf dem Handy als privates DNS."),
            "dns.moritzlabs.de",
        ),
        s(
            Brand::MoritzLabs,
            "MoritzLabs NTP",
            tr("Ein öffentlicher Zeitserver. Die Zeit kommt von den Atomuhren der PTB in Braunschweig und geht mit NTS gesichert weiter. Dieser Rechner stellt seine Uhr gleich danach."),
            "ntp.moritzlabs.de",
        ),
        s(
            Brand::MadeByMoritz,
            "Moritz Fonts",
            tr("Die Schrift auf diesem Bildschirm habe ich von Grund auf selbst gebaut: Moritz Pulse für Titel, Moritz Beat für Text, Moritz Code für Code und Moritz Rhythm zum Lesen."),
            "github.com/MadeByMoritz/fonts",
        ),
        s(
            Brand::MadeByMoritz,
            "MoritzEdit",
            tr("Dateimanager und Editor fürs Terminal: zwei Ordner nebeneinander und ein Editor wie nano, aber mit Strg+C und Strg+V."),
            "mzed",
        ),
        s(
            Brand::PinkStarOs,
            "PinkPkg",
            tr("Programme mit einem Befehl. PinkPkg kennt alle Pakete von Debian und alle Projekte von PinkStarOS."),
            "sudo pinkpkg install",
        ),
        s(
            Brand::MadeByMoritz,
            "Moritz Open License",
            tr("Eine Lizenz für alles, was ich veröffentliche: nutzen, ändern und weitergeben, auch kommerziell. Nur die Namen und Logos bleiben bei mir."),
            "legal.madebymoritz.de/lizenzen",
        ),
        s(
            Brand::MadeByMoritz,
            tr("Selbst gebaut und selbst betrieben"),
            tr("Eigene Schriften, eigene Lizenz, eigene Server. Alle Projekte laufen auf einer Seite zusammen."),
            "madebymoritz.de",
        ),
    ]
}
