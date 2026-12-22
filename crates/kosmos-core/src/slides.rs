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

pub const SLOGAN: &str = "Making the Future oder so..";
pub const SLOGAN_BY: &str = "Moritz Eckhard Nickel";
/// Seconds one slide stays.
pub const SECONDS: u64 = 9;

/// In the language of the moment.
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
            tr("Danke fürs Herunterladen"),
            tr("Schön, dass PinkStarOS auf diesen Rechner kommt. Der Rest läuft von allein."),
            "github.com/MadeByMoritz",
        ),
        s(
            Brand::MoritzLabs,
            tr("Das Hausbetriebssystem von MoritzLabs"),
            tr("MoritzLabs betreibt öffentliche Dienste, die jeder frei nutzen kann: Zeitserver, DNS und Netzwerk-Werkzeuge."),
            "moritzlabs.de",
        ),
        s(
            Brand::MadeByMoritz,
            SLOGAN,
            SLOGAN_BY,
            "madebymoritz.de",
        ),
        s(
            Brand::MoritzLabs,
            tr("DNS ohne Werbung und Tracker"),
            tr("Verschlüsselt über DoH und DoT, mit Standorten in Frankfurt und Amsterdam. Geht auch auf dem Handy als privates DNS."),
            "dns.moritzlabs.de",
        ),
        s(
            Brand::MoritzLabs,
            tr("Die Zeit direkt von den Atomuhren"),
            tr("Der Zeitserver von MoritzLabs holt die Zeit von der PTB in Braunschweig und gibt sie mit NTS gesichert weiter."),
            "ntp.moritzlabs.de",
        ),
        s(
            Brand::PinkStarOs,
            tr("Ein Desktop aus einem Guss"),
            tr("Orbit ist in Rust geschrieben, vom Anmeldebildschirm bis zum Terminal Komet."),
            "github.com/MadeByMoritz/orbit",
        ),
        s(
            Brand::PinkStarOs,
            tr("Programme mit einem Befehl"),
            tr("PinkPkg kennt alle Pakete von Debian und alle Projekte von PinkStarOS."),
            "sudo pinkpkg install",
        ),
        s(
            Brand::MadeByMoritz,
            tr("Selbst gebaut, selbst betrieben"),
            tr("Eigene Schriften, eigene Lizenz, eigene Server. Alle Projekte stehen auf der Startseite."),
            "madebymoritz.de",
        ),
    ]
}
