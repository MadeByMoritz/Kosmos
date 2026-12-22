// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! Lists the system already has: locales, keyboard layouts, time zones.
//! Without the files a short built-in list has to do.

use std::fs;

use orbit_i18n::{tr, tr_text};

/// Code and name in its own language.
const LOCALES: &[(&str, &str)] = &[
    ("de_DE.UTF-8", "Deutsch (Deutschland)"),
    ("de_AT.UTF-8", "Deutsch (Österreich)"),
    ("de_CH.UTF-8", "Deutsch (Schweiz)"),
    ("en_US.UTF-8", "English (United States)"),
    ("en_GB.UTF-8", "English (United Kingdom)"),
    ("en_IE.UTF-8", "English (Ireland)"),
    ("cs_CZ.UTF-8", "Čeština"),
    ("da_DK.UTF-8", "Dansk"),
    ("es_ES.UTF-8", "Español"),
    ("fr_FR.UTF-8", "Français"),
    ("it_IT.UTF-8", "Italiano"),
    ("ja_JP.UTF-8", "Nihongo (Japan)"),
    ("nl_NL.UTF-8", "Nederlands"),
    ("nb_NO.UTF-8", "Norsk bokmål"),
    ("pl_PL.UTF-8", "Polski"),
    ("pt_BR.UTF-8", "Português (Brasil)"),
    ("pt_PT.UTF-8", "Português (Portugal)"),
    ("fi_FI.UTF-8", "Suomi"),
    ("sv_SE.UTF-8", "Svenska"),
    ("tr_TR.UTF-8", "Türkçe"),
];

pub fn locales() -> &'static [(&'static str, &'static str)] {
    LOCALES
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layout {
    pub layout: String,
    pub variant: String,
    pub name: String,
}

/// The layouts people here pick most, then all of XKB.
pub fn keyboards() -> Vec<Layout> {
    let common = [
        ("de", "", orbit_i18n::mark("Deutsch")),
        (
            "de",
            "nodeadkeys",
            orbit_i18n::mark("Deutsch, ohne Tottasten"),
        ),
        ("at", "", orbit_i18n::mark("Deutsch (Österreich)")),
        ("ch", "", orbit_i18n::mark("Deutsch (Schweiz)")),
        ("us", "", orbit_i18n::mark("Englisch (USA)")),
        (
            "us",
            "intl",
            orbit_i18n::mark("Englisch (USA, international)"),
        ),
        ("gb", "", orbit_i18n::mark("Englisch (Großbritannien)")),
        ("jp", "", orbit_i18n::mark("Japanisch")),
        ("de", "neo", orbit_i18n::mark("Deutsch (Neo 2)")),
    ];
    let mut out: Vec<Layout> = common
        .iter()
        .map(|(l, v, n)| Layout {
            layout: (*l).into(),
            variant: (*v).into(),
            name: tr_text(n).to_owned(),
        })
        .collect();
    let list = fs::read_to_string("/usr/share/X11/xkb/rules/base.lst").unwrap_or_default();
    for k in parse_xkb(&list) {
        if !out
            .iter()
            .any(|o| o.layout == k.layout && o.variant == k.variant)
        {
            out.push(k);
        }
    }
    out
}

fn parse_xkb(list: &str) -> Vec<Layout> {
    let mut section = "";
    let mut out = Vec::new();
    for line in list.lines() {
        if let Some(s) = line.strip_prefix("! ") {
            section = s.trim();
            continue;
        }
        let Some((code, name)) = line.trim().split_once(char::is_whitespace) else {
            continue;
        };
        let name = name.trim();
        match section {
            "layout" if code != "custom" => out.push(Layout {
                layout: code.into(),
                variant: String::new(),
                name: name.into(),
            }),
            "variant" => {
                if let Some((layout, name)) = name.split_once(": ") {
                    // `cz,us: …` belongs to several layouts at once.
                    if !layout.contains(',') {
                        out.push(Layout {
                            layout: layout.into(),
                            variant: code.into(),
                            name: name.into(),
                        });
                    }
                }
            }
            _ => {}
        }
    }
    out
}

/// All zones as `Area/City`, sorted.
pub fn timezones() -> Vec<String> {
    let table = fs::read_to_string("/usr/share/zoneinfo/tzdata.zi").unwrap_or_default();
    let mut out = parse_zones(&table);
    if out.is_empty() {
        out = [
            "Europe/Berlin",
            "Europe/Vienna",
            "Europe/Zurich",
            "Europe/London",
            "America/New_York",
            "Asia/Tokyo",
        ]
        .map(str::to_owned)
        .to_vec();
    }
    out.push("Etc/UTC".into());
    out.sort_unstable();
    out.dedup();
    out
}

fn parse_zones(table: &str) -> Vec<String> {
    let areas = [
        "Africa/",
        "America/",
        "Antarctica/",
        "Asia/",
        "Atlantic/",
        "Australia/",
        "Europe/",
        "Indian/",
        "Pacific/",
    ];
    table
        .lines()
        .filter_map(|l| {
            let mut f = l.split(' ');
            match f.next()? {
                "Z" => f.next(),
                // Links keep names such as Europe/Vienna.
                "L" => f.nth(1),
                _ => None,
            }
        })
        .filter(|z| areas.iter().any(|a| z.starts_with(a)))
        .map(str::to_owned)
        .collect()
}

pub fn area_title(area: &str) -> &str {
    match area {
        "Africa" => tr("Afrika"),
        "America" => tr("Amerika"),
        "Antarctica" => tr("Antarktis"),
        "Asia" => tr("Asien"),
        "Atlantic" => tr("Atlantik"),
        "Australia" => tr("Australien"),
        "Europe" => tr("Europa"),
        "Indian" => tr("Indischer Ozean"),
        "Pacific" => tr("Pazifik"),
        "Etc" => tr("Ohne Ort"),
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_xkb_lists() {
        let l = "! model\n  pc105  Generic\n\n! layout\n  de              German\n  custom          A\n! variant\n  neo             de: German (Neo 2)\n  x cz,us: Two\n! option\n  grp Switching\n";
        assert_eq!(
            parse_xkb(l),
            [
                Layout {
                    layout: "de".into(),
                    variant: "".into(),
                    name: "German".into()
                },
                Layout {
                    layout: "de".into(),
                    variant: "neo".into(),
                    name: "German (Neo 2)".into()
                },
            ]
        );
    }

    #[test]
    fn reads_zones() {
        let t = "# version 2026a\nZ Europe/Berlin 0:53:28 - LMT 1893 Ap\n1 c CE%sT 1980\nL Europe/Berlin Europe/Stockholm\nL Europe/Berlin Poland\nZ EST -5 - EST\n";
        assert_eq!(parse_zones(t), ["Europe/Berlin", "Europe/Stockholm"]);
        assert!(timezones().contains(&"Europe/Berlin".to_owned()));
    }
}
