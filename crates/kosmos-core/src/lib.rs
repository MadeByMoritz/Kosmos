// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! Everything both front ends and the root service of Kosmos share: the
//! installation [`plan`], the [`disks`] of the machine, the partition
//! [`layout`] that follows from both, the [`check`]s, the package
//! [`catalog`] and the [`proto`]col between front end and service.
//!
//! Nothing in here changes the system.

pub mod catalog;
pub mod check;
pub mod client;
pub mod demo;
pub mod disks;
pub mod layout;
pub mod music;
pub mod plan;
pub mod proto;
pub mod slides;
pub mod summary;
pub mod sysdata;

/// English texts of this crate.
pub const CATALOG_EN: &str = include_str!("../i18n/en.toml");

/// `512 MB`, `1,5 GB`, `4 TB`: decimal units, as printed on the disk.
pub fn size_text(bytes: u64) -> String {
    let units = ["B", "kB", "MB", "GB", "TB", "PB"];
    let mut v = bytes as f64;
    let mut u = 0;
    while v >= 999.5 && u + 1 < units.len() {
        v /= 1000.0;
        u += 1;
    }
    let s = if u < 3 || v >= 99.95 || (v - v.round()).abs() < 0.05 {
        format!("{v:.0}")
    } else {
        format!("{v:.1}")
    };
    let s = if orbit_i18n::language() == orbit_i18n::Language::German {
        s.replace('.', ",")
    } else {
        s
    };
    format!("{s} {}", units[u])
}

#[cfg(test)]
mod tests {
    #[test]
    fn sizes() {
        assert_eq!(super::size_text(512_110_190_592), "512 GB");
        assert_eq!(super::size_text(1_500_000_000), "1,5 GB");
        assert_eq!(super::size_text(4_000_787_030_016), "4 TB");
        assert_eq!(super::size_text(0), "0 B");
    }

    #[test]
    fn every_text_is_translated() {
        orbit_i18n::check::assert_complete(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
            super::CATALOG_EN,
        );
    }
}
