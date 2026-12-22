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
/// madebymoritz.de, each named and described plainly, without a narrator.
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
            tr("PinkStarOS wird jetzt auf diesem Rechner eingerichtet. Der Rest läuft von allein."),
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
            tr("Der Desktop von PinkStarOS, von der Anmeldung bis zum Terminal Komet in Rust geschrieben."),
            "github.com/MadeByMoritz/orbit",
        ),
        s(
            Brand::MoritzLabs,
            "MoritzLabs DNS",
            tr("DNS mit Werbe- und Trackerschutz, verschlüsselt über DoH und DoT. Eigener Resolver mit eigener Filter-Engine, Standorte in Frankfurt und Amsterdam. Auch auf dem Handy als privates DNS nutzbar."),
            "dns.moritzlabs.de",
        ),
        s(
            Brand::MoritzLabs,
            "MoritzLabs NTP",
            tr("Öffentlicher Zeitserver mit NTS. Die Zeit kommt von den Atomuhren der PTB in Braunschweig. PinkStarOS stellt seine Uhr danach."),
            "ntp.moritzlabs.de",
        ),
        s(
            Brand::MadeByMoritz,
            "Moritz Fonts",
            tr("Eigene Schriften, von Grund auf konstruiert: Moritz Pulse für Titel, Moritz Beat für Text, Moritz Code für Code und Moritz Rhythm für Lesetexte. Diese Oberfläche ist darin gesetzt."),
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
            tr("Eine Lizenz für alle Veröffentlichungen: nutzen, ändern und weitergeben, auch kommerziell. Namen und Logos sind davon ausgenommen."),
            "legal.madebymoritz.de/lizenzen",
        ),
        s(
            Brand::MadeByMoritz,
            tr("Selbst gebaut und selbst betrieben"),
            tr("Eigene Schriften, eigene Lizenz, eigene Server. Alle Projekte stehen auf einer Seite."),
            "madebymoritz.de",
        ),
    ]
}
