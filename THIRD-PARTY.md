# Lizenzen anderer

Kosmos selbst steht unter der [Moritz Open License 1.0](LICENSE). Die Programme enthalten folgende Bibliotheken. Ihre Lizenztexte stehen in [third-party-licences.txt](packaging/third-party-licences.txt) und im Paket unter `/usr/share/doc/kosmos/`. Die Liste schreibt `packaging/licences.py`.

## Auf dem Medium

Die ISO enthält Pakete von Debian unter deren eigenen Lizenzen, jeweils in `/usr/share/doc/PAKET/copyright`. Vor einer Veröffentlichung der ISO zu bedenken: ZFS steht unter der CDDL, der Linux-Kernel unter der GPL-2.0. Debian liefert das Modul deshalb nur als Quelltext. Die ISO enthält es zusätzlich fertig gebaut. Ob das zulässig ist, ist umstritten.

Die Konsolenschrift `kosmos16.psf.gz` ist Terminus (SIL Open Font License 1.1) mit zwei ergänzten Blockzeichen. `iso/console-font.py` erzeugt sie beim Bau.

## Bibliotheken

| Name | Version | Lizenz |
|---|---|---|
| [adler2](https://crates.io/crates/adler2) | 2.0.1 | 0BSD OR MIT OR Apache-2.0 |
| [arrayref](https://crates.io/crates/arrayref) | 0.3.9 | BSD-2-Clause |
| [arrayvec](https://crates.io/crates/arrayvec) | 0.7.9 | MIT OR Apache-2.0 |
| [bitflags](https://crates.io/crates/bitflags) | 2.13.2 | MIT OR Apache-2.0 |
| [bytemuck](https://crates.io/crates/bytemuck) | 1.25.2 | Zlib OR Apache-2.0 OR MIT |
| [bytemuck_derive](https://crates.io/crates/bytemuck_derive) | 1.12.1 | Zlib OR Apache-2.0 OR MIT |
| [byteorder-lite](https://crates.io/crates/byteorder-lite) | 0.1.0 | Unlicense OR MIT |
| [calloop](https://crates.io/crates/calloop) | 0.14.5 | MIT |
| [calloop-wayland-source](https://crates.io/crates/calloop-wayland-source) | 0.4.2 | MIT |
| [cfg-if](https://crates.io/crates/cfg-if) | 1.0.5 | MIT OR Apache-2.0 |
| [core_maths](https://crates.io/crates/core_maths) | 0.1.1 | MIT |
| [cosmic-text](https://crates.io/crates/cosmic-text) | 0.19.0 | MIT OR Apache-2.0 |
| [crc32fast](https://crates.io/crates/crc32fast) | 1.5.6 | MIT OR Apache-2.0 |
| [cursor-icon](https://crates.io/crates/cursor-icon) | 1.2.0 | MIT OR Apache-2.0 OR Zlib |
| [data-url](https://crates.io/crates/data-url) | 0.3.2 | MIT OR Apache-2.0 |
| [downcast-rs](https://crates.io/crates/downcast-rs) | 1.2.1 | MIT/Apache-2.0 |
| [equivalent](https://crates.io/crates/equivalent) | 1.0.3 | Apache-2.0 OR MIT |
| [errno](https://crates.io/crates/errno) | 0.3.15 | MIT OR Apache-2.0 |
| [euclid](https://crates.io/crates/euclid) | 0.22.14 | MIT OR Apache-2.0 |
| [fastrand](https://crates.io/crates/fastrand) | 2.5.0 | Apache-2.0 OR MIT |
| [fdeflate](https://crates.io/crates/fdeflate) | 0.3.7 | MIT OR Apache-2.0 |
| [fearless_simd](https://crates.io/crates/fearless_simd) | 1.4.0 | Apache-2.0 OR MIT |
| [filtra](https://crates.io/crates/filtra) | 0.1.1 | Apache-2.0 OR MIT |
| [filtra_core](https://crates.io/crates/filtra_core) | 0.1.1 | Apache-2.0 OR MIT |
| [filtra_kernels](https://crates.io/crates/filtra_kernels) | 0.1.1 | Apache-2.0 OR MIT |
| [filtra_types](https://crates.io/crates/filtra_types) | 0.1.1 | Apache-2.0 OR MIT |
| [flate2](https://crates.io/crates/flate2) | 1.1.11 | MIT OR Apache-2.0 |
| [float-cmp](https://crates.io/crates/float-cmp) | 0.9.0 | MIT |
| [foldhash](https://crates.io/crates/foldhash) | 0.2.0 | Zlib |
| [font-types](https://crates.io/crates/font-types) | 0.11.3 | MIT OR Apache-2.0 |
| [font-types](https://crates.io/crates/font-types) | 0.12.7 | MIT OR Apache-2.0 |
| [fontdb](https://crates.io/crates/fontdb) | 0.23.0 | MIT |
| [getrandom](https://crates.io/crates/getrandom) | 0.4.4 | MIT OR Apache-2.0 |
| [harfrust](https://crates.io/crates/harfrust) | 0.5.2 | MIT |
| [hashbrown](https://crates.io/crates/hashbrown) | 0.17.2 | MIT OR Apache-2.0 |
| [image](https://crates.io/crates/image) | 0.25.10 | MIT OR Apache-2.0 |
| [imagesize](https://crates.io/crates/imagesize) | 0.15.0 | MIT |
| [indexmap](https://crates.io/crates/indexmap) | 2.15.0 | Apache-2.0 OR MIT |
| [itoa](https://crates.io/crates/itoa) | 1.0.19 | MIT OR Apache-2.0 |
| [kurbo](https://crates.io/crates/kurbo) | 0.13.2 | Apache-2.0 OR MIT |
| [libc](https://crates.io/crates/libc) | 0.2.192 | MIT OR Apache-2.0 |
| [libm](https://crates.io/crates/libm) | 0.2.16 | MIT |
| [linebender_resource_handle](https://crates.io/crates/linebender_resource_handle) | 0.1.1 | Apache-2.0 OR MIT |
| [linux-raw-sys](https://crates.io/crates/linux-raw-sys) | 0.12.1 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT |
| [log](https://crates.io/crates/log) | 0.4.35 | MIT OR Apache-2.0 |
| [memchr](https://crates.io/crates/memchr) | 2.8.4 | Unlicense OR MIT |
| [memmap2](https://crates.io/crates/memmap2) | 0.9.12 | MIT OR Apache-2.0 |
| [miniz_oxide](https://crates.io/crates/miniz_oxide) | 0.8.9 | MIT OR Zlib OR Apache-2.0 |
| [miniz_oxide](https://crates.io/crates/miniz_oxide) | 0.9.1 | MIT OR Zlib OR Apache-2.0 |
| [moxcms](https://crates.io/crates/moxcms) | 0.8.2 | BSD-3-Clause OR Apache-2.0 |
| [num-traits](https://crates.io/crates/num-traits) | 0.2.19 | MIT OR Apache-2.0 |
| [once_cell](https://crates.io/crates/once_cell) | 1.21.4 | MIT OR Apache-2.0 |
| [pico-args](https://crates.io/crates/pico-args) | 0.5.0 | MIT |
| [pin-project-lite](https://crates.io/crates/pin-project-lite) | 0.2.19 | Apache-2.0 OR MIT |
| [png](https://crates.io/crates/png) | 0.18.1 | MIT OR Apache-2.0 |
| [polling](https://crates.io/crates/polling) | 3.12.0 | Apache-2.0 OR MIT |
| [polycool](https://crates.io/crates/polycool) | 0.4.0 | MIT OR Apache-2.0 |
| [proc-macro2](https://crates.io/crates/proc-macro2) | 1.0.107 | MIT OR Apache-2.0 |
| [pxfm](https://crates.io/crates/pxfm) | 0.2.2 | BSD-3-Clause OR Apache-2.0 |
| [quick-xml](https://crates.io/crates/quick-xml) | 0.41.0 | MIT |
| [quote](https://crates.io/crates/quote) | 1.0.47 | MIT OR Apache-2.0 |
| [rangemap](https://crates.io/crates/rangemap) | 1.10.0 | MIT/Apache-2.0 |
| [read-fonts](https://crates.io/crates/read-fonts) | 0.37.0 | MIT OR Apache-2.0 |
| [read-fonts](https://crates.io/crates/read-fonts) | 0.47.0 | MIT OR Apache-2.0 |
| [resvg](https://crates.io/crates/resvg) | 0.51.0 | Apache-2.0 OR MIT |
| [rgb](https://crates.io/crates/rgb) | 0.8.53 | MIT |
| [roxmltree](https://crates.io/crates/roxmltree) | 0.21.3 | MIT OR Apache-2.0 |
| [rustc-hash](https://crates.io/crates/rustc-hash) | 2.1.5 | Apache-2.0 OR MIT |
| [rustix](https://crates.io/crates/rustix) | 1.1.6 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT |
| [self_cell](https://crates.io/crates/self_cell) | 1.3.0 | Apache-2.0 OR GPL-2.0-only |
| [serde](https://crates.io/crates/serde) | 1.0.230 | MIT OR Apache-2.0 |
| [serde_core](https://crates.io/crates/serde_core) | 1.0.230 | MIT OR Apache-2.0 |
| [serde_derive](https://crates.io/crates/serde_derive) | 1.0.230 | MIT OR Apache-2.0 |
| [serde_json](https://crates.io/crates/serde_json) | 1.0.157 | MIT OR Apache-2.0 |
| [serde_spanned](https://crates.io/crates/serde_spanned) | 1.1.3 | MIT OR Apache-2.0 |
| [simd-adler32](https://crates.io/crates/simd-adler32) | 0.3.10 | MIT |
| [simplecss](https://crates.io/crates/simplecss) | 0.2.2 | Apache-2.0 OR MIT |
| [siphasher](https://crates.io/crates/siphasher) | 1.0.5 | MIT OR Apache-2.0 |
| [skrifa](https://crates.io/crates/skrifa) | 0.40.0 | MIT OR Apache-2.0 |
| [skrifa](https://crates.io/crates/skrifa) | 0.50.0 | MIT OR Apache-2.0 |
| [slotmap](https://crates.io/crates/slotmap) | 1.1.1 | Zlib |
| [smallvec](https://crates.io/crates/smallvec) | 1.16.7 | MIT OR Apache-2.0 |
| [smithay-client-toolkit](https://crates.io/crates/smithay-client-toolkit) | 0.21.1 | MIT |
| [smol_str](https://crates.io/crates/smol_str) | 0.3.7 | MIT OR Apache-2.0 |
| [stable_deref_trait](https://crates.io/crates/stable_deref_trait) | 1.2.1 | MIT OR Apache-2.0 |
| [strict-num](https://crates.io/crates/strict-num) | 0.1.1 | MIT |
| [svgtypes](https://crates.io/crates/svgtypes) | 0.16.2 | Apache-2.0 OR MIT |
| [swash](https://crates.io/crates/swash) | 0.2.11 | Apache-2.0 OR MIT |
| [syn](https://crates.io/crates/syn) | 3.0.10 | MIT OR Apache-2.0 |
| [synstructure](https://crates.io/crates/synstructure) | 0.14.0 | MIT |
| [sys-locale](https://crates.io/crates/sys-locale) | 0.3.2 | MIT OR Apache-2.0 |
| [tempfile](https://crates.io/crates/tempfile) | 3.27.0 | MIT OR Apache-2.0 |
| [thiserror](https://crates.io/crates/thiserror) | 2.0.21 | MIT OR Apache-2.0 |
| [thiserror-impl](https://crates.io/crates/thiserror-impl) | 2.0.21 | MIT OR Apache-2.0 |
| [tiny-skia](https://crates.io/crates/tiny-skia) | 0.12.0 | BSD-3-Clause |
| [tiny-skia-path](https://crates.io/crates/tiny-skia-path) | 0.12.0 | BSD-3-Clause |
| [tinyvec](https://crates.io/crates/tinyvec) | 1.13.3 | Zlib OR Apache-2.0 OR MIT |
| [toml](https://crates.io/crates/toml) | 1.2.3+spec-1.1.0 | MIT OR Apache-2.0 |
| [toml_datetime](https://crates.io/crates/toml_datetime) | 1.1.3+spec-1.1.0 | MIT OR Apache-2.0 |
| [toml_parser](https://crates.io/crates/toml_parser) | 1.1.7+spec-1.1.0 | MIT OR Apache-2.0 |
| [toml_writer](https://crates.io/crates/toml_writer) | 1.2.0+spec-1.1.0 | MIT OR Apache-2.0 |
| [tracing](https://crates.io/crates/tracing) | 0.1.45 | MIT |
| [tracing-attributes](https://crates.io/crates/tracing-attributes) | 0.1.32 | MIT |
| [tracing-core](https://crates.io/crates/tracing-core) | 0.1.37 | MIT |
| [ttf-parser](https://crates.io/crates/ttf-parser) | 0.25.1 | MIT OR Apache-2.0 |
| [unicode-bidi](https://crates.io/crates/unicode-bidi) | 0.3.18 | MIT OR Apache-2.0 |
| [unicode-ident](https://crates.io/crates/unicode-ident) | 1.0.27 | (MIT OR Apache-2.0) AND Unicode-3.0 |
| [unicode-linebreak](https://crates.io/crates/unicode-linebreak) | 0.1.5 | Apache-2.0 |
| [unicode-script](https://crates.io/crates/unicode-script) | 0.5.9 | MIT OR Apache-2.0 |
| [unicode-segmentation](https://crates.io/crates/unicode-segmentation) | 1.14.0 | MIT OR Apache-2.0 |
| [usvg](https://crates.io/crates/usvg) | 0.51.0 | Apache-2.0 OR MIT |
| [wayland-backend](https://crates.io/crates/wayland-backend) | 0.3.17 | MIT |
| [wayland-client](https://crates.io/crates/wayland-client) | 0.31.15 | MIT |
| [wayland-csd-frame](https://crates.io/crates/wayland-csd-frame) | 0.3.0 | MIT |
| [wayland-cursor](https://crates.io/crates/wayland-cursor) | 0.31.14 | MIT |
| [wayland-protocols](https://crates.io/crates/wayland-protocols) | 0.32.13 | MIT |
| [wayland-protocols-experimental](https://crates.io/crates/wayland-protocols-experimental) | 20251230.0.3 | MIT |
| [wayland-protocols-misc](https://crates.io/crates/wayland-protocols-misc) | 0.3.12 | MIT |
| [wayland-protocols-wlr](https://crates.io/crates/wayland-protocols-wlr) | 0.3.12 | MIT |
| [wayland-scanner](https://crates.io/crates/wayland-scanner) | 0.31.11 | MIT |
| [wayland-sys](https://crates.io/crates/wayland-sys) | 0.31.11 | MIT |
| [winnow](https://crates.io/crates/winnow) | 1.0.5 | MIT |
| [xcursor](https://crates.io/crates/xcursor) | 0.3.12 | MIT |
| [xkbcommon](https://crates.io/crates/xkbcommon) | 0.8.0 | MIT |
| [xkbcommon](https://crates.io/crates/xkbcommon) | 0.9.0 | MIT |
| [xkeysym](https://crates.io/crates/xkeysym) | 0.2.1 | MIT OR Apache-2.0 OR Zlib |
| [yazi](https://crates.io/crates/yazi) | 0.2.2 | Apache-2.0 OR MIT |
| [yoke](https://crates.io/crates/yoke) | 0.8.4 | Unicode-3.0 |
| [yoke-derive](https://crates.io/crates/yoke-derive) | 0.8.4 | Unicode-3.0 |
| [zeno](https://crates.io/crates/zeno) | 0.3.3 | Apache-2.0 OR MIT |
| [zerofrom](https://crates.io/crates/zerofrom) | 0.1.8 | Unicode-3.0 |
| [zerofrom-derive](https://crates.io/crates/zerofrom-derive) | 0.1.8 | Unicode-3.0 |
| [zlib-rs](https://crates.io/crates/zlib-rs) | 0.6.10 | Zlib |
| [zmij](https://crates.io/crates/zmij) | 1.0.23 | MIT |
| [zune-core](https://crates.io/crates/zune-core) | 0.5.5 | MIT OR Apache-2.0 OR Zlib |
| [zune-jpeg](https://crates.io/crates/zune-jpeg) | 0.5.17 | MIT OR Apache-2.0 OR Zlib |
