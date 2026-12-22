// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! The logos, as PNG. Dark ones belong on dark ground.

use kosmos_core::slides::Brand;

pub fn logo(brand: Brand, dark: bool) -> &'static [u8] {
    match (brand, dark) {
        (Brand::PinkStarOs, true) => include_bytes!("../assets/pinkstaros-dark.png"),
        (Brand::PinkStarOs, false) => include_bytes!("../assets/pinkstaros-light.png"),
        (Brand::MoritzLabs, true) => include_bytes!("../assets/moritzlabs-dark.png"),
        (Brand::MoritzLabs, false) => include_bytes!("../assets/moritzlabs-light.png"),
        (Brand::MadeByMoritz, true) => include_bytes!("../assets/madebymoritz-dark.png"),
        (Brand::MadeByMoritz, false) => include_bytes!("../assets/madebymoritz-light.png"),
    }
}
