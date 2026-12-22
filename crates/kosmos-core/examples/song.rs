// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! Writes the music of the installation into a WAV file, to listen to it
//! without installing anything:
//!
//!     cargo run --release -p kosmos-core --example song -- song.wav [seconds]

use std::io::Write;

use kosmos_core::music::{Player, RATE};

fn main() -> std::io::Result<()> {
    let mut args = std::env::args().skip(1);
    let Some(path) = args.next() else {
        eprintln!("song <file.wav> [seconds]");
        std::process::exit(2);
    };
    let mut player = Player::new();
    let seconds = args
        .next()
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or_else(|| player.seconds());
    let frames = seconds * RATE;
    let size = frames * 4;
    let mut out = std::io::BufWriter::new(std::fs::File::create(path)?);
    out.write_all(b"RIFF")?;
    out.write_all(&(36 + size).to_le_bytes())?;
    out.write_all(b"WAVEfmt ")?;
    out.write_all(&16u32.to_le_bytes())?;
    out.write_all(&1u16.to_le_bytes())?;
    out.write_all(&2u16.to_le_bytes())?;
    out.write_all(&RATE.to_le_bytes())?;
    out.write_all(&(RATE * 4).to_le_bytes())?;
    out.write_all(&4u16.to_le_bytes())?;
    out.write_all(&16u16.to_le_bytes())?;
    out.write_all(b"data")?;
    out.write_all(&size.to_le_bytes())?;
    let mut block = vec![0i16; RATE as usize * 2];
    for _ in 0..seconds {
        player.fill(&mut block);
        for sample in &block {
            out.write_all(&sample.to_le_bytes())?;
        }
    }
    out.flush()
}
