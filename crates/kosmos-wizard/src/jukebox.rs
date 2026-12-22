// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! Plays the music of the installation through ALSA while it is wanted.
//!
//! The samples come from `kosmos_core::music` and go to `aplay`, which the
//! medium carries. Where there is no `aplay` or no sound card, nothing
//! plays and nothing is said about it: the music is an extra.

use std::io::Write;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use kosmos_core::music::{Player, RATE};

/// The music, on or off.
#[derive(Default)]
pub struct Jukebox {
    stop: Option<Arc<AtomicBool>>,
}

impl Jukebox {
    /// Starts the music when it is wanted and not playing, and ends it
    /// when it is playing and no longer wanted. Cheap to call often.
    pub fn follow(&mut self, wanted: bool) {
        match (&self.stop, wanted) {
            (None, true) => {
                let stop = Arc::new(AtomicBool::new(false));
                let flag = Arc::clone(&stop);
                let started = std::thread::Builder::new()
                    .name("music".into())
                    .spawn(move || play(&flag));
                if started.is_ok() {
                    self.stop = Some(stop);
                }
            }
            (Some(stop), false) => {
                stop.store(true, Ordering::SeqCst);
                self.stop = None;
            }
            _ => {}
        }
    }

    pub fn playing(&self) -> bool {
        self.stop.is_some()
    }
}

impl Drop for Jukebox {
    fn drop(&mut self) {
        self.follow(false);
    }
}

fn play(stop: &AtomicBool) {
    // A sound card that was never set up is often muted. The level stays
    // as it is; how loud the music is, is decided in the samples.
    for control in ["Master", "Speaker", "Headphone", "PCM"] {
        let _ = Command::new("amixer")
            .args(["-q", "sset", control, "unmute"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    let rate = RATE.to_string();
    let Ok(mut out) = Command::new("aplay")
        .args([
            "-q", "-t", "raw", "-f", "S16_LE", "-c", "2", "-r", &rate, "-",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return;
    };
    if let Some(mut pipe) = out.stdin.take() {
        let mut player = Player::new();
        // A tenth of a second at a time: the pipe keeps the pace, and a
        // stop is heard at once because the player is ended, not drained.
        let mut samples = vec![0i16; RATE as usize / 10 * 2];
        let mut bytes = Vec::with_capacity(samples.len() * 2);
        while !stop.load(Ordering::SeqCst) {
            player.fill(&mut samples);
            bytes.clear();
            bytes.extend(samples.iter().flat_map(|s| s.to_le_bytes()));
            if pipe.write_all(&bytes).is_err() {
                break;
            }
        }
    }
    let _ = out.kill();
    let _ = out.wait();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn following_twice_changes_nothing() {
        let mut j = Jukebox::default();
        j.follow(false);
        assert!(!j.playing());
        // Without a sound card the thread ends by itself; the switch stays.
        j.follow(true);
        j.follow(true);
        assert!(j.playing());
        j.follow(false);
        j.follow(false);
        assert!(!j.playing());
    }
}
