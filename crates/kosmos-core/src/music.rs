// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! The music of the installation: about ten minutes of chiptune that then
//! starts over, made here note by note instead of shipped as a file.
//!
//! It is written in D major, the key of the sounds of the Orbit desktop,
//! at 110 beats per minute, for four voices like an old game console: a
//! pulse wave for the tune, a thinner one for broken chords, a triangle
//! for the bass and noise for the drums. It is meant to stay in the
//! background, so the loudest sample is a quarter of full scale.

/// Samples per second, two channels of 16 bits.
pub const RATE: u32 = 32_000;
/// Samples of a sixteenth note: 110 beats per minute.
const STEP: usize = 4364;
const STEPS_PER_BAR: usize = 16;
/// How loud the loudest moment may get, of full scale.
pub const VOLUME: f32 = 0.25;

/// MIDI number of the scale degree `d` of D major; 1 is the D above
/// middle C, 8 the D above that, 0 the C sharp below.
fn degree(d: i32) -> i32 {
    const SEMITONES: [i32; 7] = [0, 2, 4, 5, 7, 9, 11];
    let i = d - 1;
    62 + 12 * i.div_euclid(7) + SEMITONES[i.rem_euclid(7) as usize]
}

fn hertz(midi: i32) -> f32 {
    440.0 * 2f32.powf((midi - 69) as f32 / 12.0)
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Note {
    /// In sixteenths from the beginning of the song.
    start: u32,
    length: u32,
    midi: i32,
    /// 0 to 1.
    loudness: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Arp {
    /// Up and down the chord in sixteenths.
    Run,
    /// Root against the upper notes.
    Bounce,
    /// Calm eighths.
    Eighths,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Bass {
    /// One long note a bar.
    Pedal,
    /// Eighths on the root with the octave thrown in.
    Steady,
    /// Root, fifth, octave, fifth in quarters.
    Walk,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Drums {
    None,
    /// Only the hi-hat on the beats.
    Hats,
    /// Bass drum on one and three, snare on two and four.
    Basic,
    /// The same with a pushing bass drum and hi-hats in sixteenths.
    Drive,
}

/// Eight bars of tune: scale degrees with their lengths in sixteenths,
/// `r` for a rest. Every bar adds up to sixteen.
type Tune = [&'static str; 8];

/// I V vi IV and its relatives, one chord a bar, by the degree of the root.
const P1: [i32; 4] = [1, 5, 6, 4];
const P2: [i32; 4] = [4, 1, 2, 5];
const P3: [i32; 4] = [6, 4, 1, 5];
const P4: [i32; 4] = [1, 6, 4, 5];
const P5: [i32; 4] = [2, 5, 1, 6];

const TUNE_A: Tune = [
    "3:2 5:2 8:4 6:2 5:2 3:4",
    "2:2 3:2 5:4 3:2 2:2 0:4",
    "3:2 6:2 8:4 9:2 8:2 6:4",
    "5:2 6:2 8:4 6:2 5:2 2:4",
    "3:2 5:2 8:4 10:2 9:2 8:4",
    "9:2 8:2 7:4 5:2 7:2 9:4",
    "10:2 9:2 8:4 6:2 8:2 6:4",
    "5:2 6:2 8:2 6:2 8:8",
];
const TUNE_B: Tune = [
    "8:6 6:2 5:4 6:4",
    "5:6 3:2 2:4 3:4",
    "4:6 5:2 6:4 8:4",
    "9:4 8:4 7:4 5:4",
    "8:6 9:2 11:4 9:4",
    "10:6 8:2 5:4 8:4",
    "9:6 8:2 6:4 4:4",
    "5:4 7:4 9:8",
];
const TUNE_C: Tune = [
    "6:3 6:3 8:2 6:2 5:2 3:4",
    "4:3 4:3 6:2 5:2 4:2 2:4",
    "3:3 3:3 5:2 8:2 5:2 3:4",
    "2:3 2:3 3:2 5:2 7:2 9:4",
    "6:3 6:3 8:2 10:2 8:2 6:4",
    "4:3 4:3 6:2 8:2 6:2 4:4",
    "5:3 5:3 8:2 10:2 8:2 5:4",
    "9:3 7:3 5:2 7:8",
];
const TUNE_E: Tune = [
    "9:4 8:2 6:2 5:4 6:4",
    "7:4 5:2 3:2 2:4 5:4",
    "8:4 5:2 3:2 5:4 8:4",
    "6:4 8:2 9:2 10:4 9:4",
    "9:4 11:2 9:2 8:4 6:4",
    "7:4 9:2 7:2 5:4 3:4",
    "5:4 8:2 10:2 12:4 10:4",
    "8:4 6:4 3:8",
];
const TUNE_F: Tune = [
    "8:2 5:2 3:2 5:2 8:2 5:2 10:2 8:2",
    "6:2 3:2 1:2 3:2 6:2 3:2 8:2 6:2",
    "4:2 6:2 8:2 6:2 11:2 8:2 6:2 4:2",
    "5:2 7:2 9:2 7:2 5:4 r:4",
    "10:2 8:2 5:2 8:2 10:2 8:2 12:2 10:2",
    "8:2 6:2 3:2 6:2 8:2 6:2 10:2 8:2",
    "6:2 8:2 11:2 8:2 6:2 4:2 6:2 8:2",
    "9:2 7:2 5:2 7:2 9:8",
];

struct Section {
    bars: usize,
    chords: [i32; 4],
    tune: Option<&'static Tune>,
    arp: Arp,
    bass: Bass,
    drums: Drums,
}

const fn section(
    bars: usize,
    chords: [i32; 4],
    tune: Option<&'static Tune>,
    arp: Arp,
    bass: Bass,
    drums: Drums,
) -> Section {
    Section {
        bars,
        chords,
        tune,
        arp,
        bass,
        drums,
    }
}

/// The whole song, 276 bars: a quiet beginning, five tunes that come back
/// in changing dress, two rests for the ears and an ending that leads
/// back to the beginning.
const FORM: [Section; 19] = [
    section(8, P1, None, Arp::Bounce, Bass::Pedal, Drums::Hats),
    section(
        16,
        P1,
        Some(&TUNE_A),
        Arp::Eighths,
        Bass::Steady,
        Drums::Basic,
    ),
    section(16, P2, Some(&TUNE_B), Arp::Bounce, Bass::Walk, Drums::Basic),
    section(16, P1, Some(&TUNE_A), Arp::Run, Bass::Steady, Drums::Drive),
    section(
        16,
        P3,
        Some(&TUNE_C),
        Arp::Eighths,
        Bass::Steady,
        Drums::Basic,
    ),
    section(8, P4, None, Arp::Run, Bass::Pedal, Drums::None),
    section(16, P4, None, Arp::Run, Bass::Walk, Drums::Basic),
    section(16, P5, Some(&TUNE_E), Arp::Bounce, Bass::Walk, Drums::Basic),
    section(
        16,
        P4,
        Some(&TUNE_F),
        Arp::Eighths,
        Bass::Steady,
        Drums::Drive,
    ),
    section(16, P1, Some(&TUNE_A), Arp::Bounce, Bass::Walk, Drums::Basic),
    section(16, P2, Some(&TUNE_B), Arp::Run, Bass::Steady, Drums::Drive),
    section(8, P2, None, Arp::Eighths, Bass::Pedal, Drums::Hats),
    section(16, P3, Some(&TUNE_C), Arp::Bounce, Bass::Walk, Drums::Basic),
    section(16, P5, Some(&TUNE_E), Arp::Run, Bass::Steady, Drums::Drive),
    section(16, P4, Some(&TUNE_F), Arp::Bounce, Bass::Walk, Drums::Basic),
    section(16, P1, Some(&TUNE_A), Arp::Run, Bass::Steady, Drums::Drive),
    section(
        16,
        P2,
        Some(&TUNE_B),
        Arp::Eighths,
        Bass::Walk,
        Drums::Basic,
    ),
    section(16, P3, Some(&TUNE_C), Arp::Run, Bass::Steady, Drums::Drive),
    section(12, P1, None, Arp::Bounce, Bass::Pedal, Drums::Hats),
];

/// The notes of one bar of a tune; what cannot be read is left out.
fn bar_of(text: &str) -> Vec<(Option<i32>, u32)> {
    text.split_whitespace()
        .filter_map(|token| {
            let (what, length) = token.split_once(':')?;
            let length = length.parse().ok()?;
            match what {
                "r" => Some((None, length)),
                d => Some((Some(d.parse().ok()?), length)),
            }
        })
        .collect()
}

#[derive(Default)]
struct Score {
    lead: Vec<Note>,
    arp: Vec<Note>,
    bass: Vec<Note>,
    kick: Vec<Note>,
    snare: Vec<Note>,
    hat: Vec<Note>,
    steps: u32,
}

fn compose() -> Score {
    let mut s = Score::default();
    let mut bar_at = 0usize;
    for part in &FORM {
        for bar in 0..part.bars {
            let start = ((bar_at + bar) * STEPS_PER_BAR) as u32;
            let root = part.chords[bar % 4];
            let last = bar + 1 == part.bars;
            // The second half of a long part is a little fuller.
            let second = bar >= part.bars / 2 && part.bars >= 16;
            let note = |list: &mut Vec<Note>, at: u32, length: u32, midi: i32, loudness: f32| {
                list.push(Note {
                    start: start + at,
                    length,
                    midi,
                    loudness,
                });
            };
            if let Some(tune) = part.tune {
                let mut at = 0;
                for (d, length) in bar_of(tune[bar % 8]) {
                    if let Some(d) = d {
                        note(&mut s.lead, at, length, degree(d), 1.0);
                    }
                    at += length;
                }
            }
            // Root, third, fifth and the root above.
            let chord = [root, root + 2, root + 4, root + 7];
            let tone = |i: usize| degree(chord[i]);
            match part.arp {
                Arp::Run => {
                    const UP: [usize; 16] = [0, 1, 2, 3, 2, 1, 0, 1, 2, 3, 2, 1, 0, 1, 2, 3];
                    // Without a tune on top the broken chords are the tune.
                    let (lift, loud) = if part.tune.is_none() && part.drums != Drums::None {
                        (12, 1.0)
                    } else {
                        (0, 0.75)
                    };
                    for (i, t) in UP.iter().enumerate() {
                        note(&mut s.arp, i as u32, 1, tone(*t) + lift, loud);
                    }
                }
                Arp::Bounce => {
                    const BOUNCE: [usize; 16] = [0, 2, 1, 2, 0, 2, 1, 2, 0, 3, 1, 3, 0, 2, 1, 2];
                    for (i, t) in BOUNCE.iter().enumerate() {
                        note(&mut s.arp, i as u32, 1, tone(*t), 0.7);
                    }
                }
                Arp::Eighths => {
                    const CALM: [usize; 8] = [0, 2, 1, 2, 3, 2, 1, 2];
                    for (i, t) in CALM.iter().enumerate() {
                        note(&mut s.arp, i as u32 * 2, 2, tone(*t), 0.7);
                    }
                }
            }
            let low = degree(root) - 24;
            match part.bass {
                Bass::Pedal => note(&mut s.bass, 0, 16, low, 0.9),
                Bass::Steady => {
                    for i in 0..8u32 {
                        let up = if i % 4 == 2 { 12 } else { 0 };
                        note(&mut s.bass, i * 2, 2, low + up, 1.0);
                    }
                }
                Bass::Walk => {
                    let fifth = degree(root + 4) - 24;
                    for (i, midi) in [low, fifth, low + 12, fifth].into_iter().enumerate() {
                        note(&mut s.bass, i as u32 * 4, 4, midi, 1.0);
                    }
                }
            }
            match part.drums {
                Drums::None => {}
                Drums::Hats => {
                    // The beginning comes in softly: nothing in its first bars.
                    if bar_at > 0 || bar >= 4 {
                        for i in [0u32, 4, 8, 12] {
                            note(&mut s.hat, i, 1, 0, 0.6);
                        }
                    }
                }
                Drums::Basic | Drums::Drive => {
                    let drive = part.drums == Drums::Drive || second;
                    for i in [0u32, 8] {
                        note(&mut s.kick, i, 2, 0, 1.0);
                    }
                    if drive {
                        note(&mut s.kick, 6, 2, 0, 0.8);
                    }
                    if last {
                        // A roll into the next part.
                        for (i, loud) in [
                            (4u32, 1.0),
                            (8, 0.7),
                            (10, 0.8),
                            (12, 0.9),
                            (13, 0.7),
                            (14, 1.0),
                            (15, 0.8),
                        ] {
                            note(&mut s.snare, i, 1, 0, loud);
                        }
                    } else {
                        for i in [4u32, 12] {
                            note(&mut s.snare, i, 2, 0, 1.0);
                        }
                    }
                    for i in 0..16u32 {
                        if i % 2 == 0 {
                            note(&mut s.hat, i, 1, 0, if i % 4 == 0 { 0.8 } else { 0.6 });
                        } else if drive {
                            note(&mut s.hat, i, 1, 0, 0.3);
                        }
                    }
                }
            }
        }
        bar_at += part.bars;
    }
    s.steps = (bar_at * STEPS_PER_BAR) as u32;
    // The voices walk through their notes in order.
    for list in [
        &mut s.lead,
        &mut s.arp,
        &mut s.bass,
        &mut s.kick,
        &mut s.snare,
        &mut s.hat,
    ] {
        list.sort_by_key(|n| n.start);
    }
    s
}

/// A pulse wave without the harshness of a naive one: the jumps are
/// smoothed over one sample each.
fn pulse(phase: f32, step: f32, duty: f32) -> f32 {
    fn blep(mut t: f32, dt: f32) -> f32 {
        if t < dt {
            t /= dt;
            t + t - t * t - 1.0
        } else if t > 1.0 - dt {
            t = (t - 1.0) / dt;
            t * t + t + t + 1.0
        } else {
            0.0
        }
    }
    let naive = if phase < duty { 1.0 } else { -1.0 };
    naive + blep(phase, step) - blep((phase - duty).rem_euclid(1.0), step)
}

/// One voice: where it is in its list of notes and in its wave.
#[derive(Default)]
struct Voice {
    next: usize,
    current: Option<Note>,
    phase: f32,
}

impl Voice {
    /// The note sounding at `step`, and how far into it we are in samples.
    fn at(&mut self, notes: &[Note], step: u32, within: usize) -> Option<(Note, usize)> {
        while let Some(n) = notes.get(self.next).filter(|n| n.start <= step) {
            self.current = Some(*n);
            self.next += 1;
        }
        let n = self.current?;
        let since = (step.checked_sub(n.start)?) as usize * STEP + within;
        (since < n.length as usize * STEP).then_some((n, since))
    }

    fn rewind(&mut self) {
        self.next = 0;
        self.current = None;
    }
}

/// How loud a note is `since` samples after it began, of `length` samples:
/// a quick start, a fall to a held level and a short end, so that
/// repeated notes stay apart.
fn envelope(since: usize, length: usize, hold: f32) -> f32 {
    let t = since as f32 / RATE as f32;
    let attack = (t / 0.004).min(1.0);
    let body = hold + (1.0 - hold) * (-t / 0.09).exp();
    let left = length.saturating_sub(since) as f32 / RATE as f32;
    let release = (left / 0.012).min(1.0);
    attack * body * release
}

/// Plays the song, over and over.
pub struct Player {
    score: Score,
    /// Sixteenth of the song and sample within it.
    step: u32,
    within: usize,
    lead: Voice,
    arp: Voice,
    bass: Voice,
    kick: Voice,
    snare: Voice,
    hat: Voice,
    /// For the noise of the drums.
    noise: u32,
    held: f32,
    /// The tune a moment ago, for its echo.
    echo: Vec<f32>,
    echo_at: usize,
    /// Samples played since the start, for the soft beginning.
    played: u64,
}

impl Default for Player {
    fn default() -> Self {
        Self::new()
    }
}

impl Player {
    pub fn new() -> Self {
        Self {
            score: compose(),
            step: 0,
            within: 0,
            lead: Voice::default(),
            arp: Voice::default(),
            bass: Voice::default(),
            kick: Voice::default(),
            snare: Voice::default(),
            hat: Voice::default(),
            noise: 0x1ace_5eed,
            held: 0.0,
            // A dotted eighth later.
            echo: vec![0.0; STEP * 3],
            echo_at: 0,
            played: 0,
        }
    }

    /// Length of the song in seconds.
    pub fn seconds(&self) -> u32 {
        (u64::from(self.score.steps) * STEP as u64 / u64::from(RATE)) as u32
    }

    fn noise(&mut self) -> f32 {
        // xorshift: the same hiss every time.
        self.noise ^= self.noise << 13;
        self.noise ^= self.noise >> 17;
        self.noise ^= self.noise << 5;
        (self.noise >> 8) as f32 / 8_388_608.0 - 1.0
    }

    /// The next samples, left and right in turn.
    pub fn fill(&mut self, out: &mut [i16]) {
        for frame in out.as_chunks_mut::<2>().0 {
            let (left, right) = self.frame();
            *frame = [
                (left * f32::from(i16::MAX)) as i16,
                (right * f32::from(i16::MAX)) as i16,
            ];
        }
    }

    fn frame(&mut self) -> (f32, f32) {
        let (step, within) = (self.step, self.within);
        let rate = RATE as f32;

        let mut lead = 0.0;
        if let Some((n, since)) = self.lead.at(&self.score.lead, step, within) {
            let t = since as f32 / rate;
            // A little vibrato once the note is held.
            let wobble = if t > 0.16 {
                1.0 + 0.004 * (t * 5.5 * std::f32::consts::TAU).sin()
            } else {
                1.0
            };
            let dt = hertz(n.midi) * wobble / rate;
            self.lead.phase = (self.lead.phase + dt).fract();
            let length = n.length as usize * STEP;
            lead = pulse(self.lead.phase, dt, 0.25) * envelope(since, length, 0.55) * n.loudness;
        }

        let mut arp = 0.0;
        if let Some((n, since)) = self.arp.at(&self.score.arp, step, within) {
            let dt = hertz(n.midi) / rate;
            self.arp.phase = (self.arp.phase + dt).fract();
            let length = n.length as usize * STEP;
            arp = pulse(self.arp.phase, dt, 0.125) * envelope(since, length, 0.25) * n.loudness;
        }

        let mut bass = 0.0;
        if let Some((n, since)) = self.bass.at(&self.score.bass, step, within) {
            let dt = hertz(n.midi) / rate;
            self.bass.phase = (self.bass.phase + dt).fract();
            let triangle = 4.0 * (self.bass.phase - 0.5).abs() - 1.0;
            let length = n.length as usize * STEP;
            bass = triangle * envelope(since, length, 0.8) * n.loudness;
        }

        let mut kick = 0.0;
        if let Some((n, since)) = self.kick.at(&self.score.kick, step, within) {
            let t = since as f32 / rate;
            // A sine that drops from 130 to 45 Hz.
            let pitch = 45.0 + 85.0 * (-t / 0.035).exp();
            self.kick.phase = (self.kick.phase + pitch / rate).fract();
            kick = (self.kick.phase * std::f32::consts::TAU).sin() * (-t / 0.09).exp() * n.loudness;
        }

        let hiss = self.noise();
        let mut snare = 0.0;
        if let Some((n, since)) = self.snare.at(&self.score.snare, step, within) {
            let t = since as f32 / rate;
            self.snare.phase = (self.snare.phase + 185.0 / rate).fract();
            let body = (self.snare.phase * std::f32::consts::TAU).sin() * (-t / 0.03).exp();
            snare = (hiss * 0.8 * (-t / 0.055).exp() + body * 0.5) * n.loudness;
        }

        let mut hat = 0.0;
        // Only what changes from sample to sample: the bright part of the hiss.
        let bright = hiss - self.held;
        self.held = hiss;
        if let Some((n, since)) = self.hat.at(&self.score.hat, step, within) {
            let t = since as f32 / rate;
            hat = bright * 0.5 * (-t / 0.018).exp() * n.loudness;
        }

        let echo = self.echo[self.echo_at];
        self.echo[self.echo_at] = lead + echo * 0.35;
        self.echo_at = (self.echo_at + 1) % self.echo.len();

        let middle = lead * 0.26 + bass * 0.30 + kick * 0.42 + snare * 0.20;
        let mut left = middle + arp * 0.13 + echo * 0.05 + hat * 0.06;
        let mut right = middle + arp * 0.07 + echo * 0.10 + hat * 0.12;

        // Never louder than meant, however the voices add up.
        let gain = VOLUME * (self.played as f32 / rate).min(1.0);
        left = (left * 0.8).clamp(-1.0, 1.0) * gain;
        right = (right * 0.8).clamp(-1.0, 1.0) * gain;

        self.played += 1;
        self.within += 1;
        if self.within == STEP {
            self.within = 0;
            self.step += 1;
            if self.step == self.score.steps {
                self.step = 0;
                for v in [
                    &mut self.lead,
                    &mut self.arp,
                    &mut self.bass,
                    &mut self.kick,
                    &mut self.snare,
                    &mut self.hat,
                ] {
                    v.rewind();
                }
            }
        }
        (left, right)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_song_lasts_about_ten_minutes() {
        let p = Player::new();
        assert_eq!(FORM.iter().map(|s| s.bars).sum::<usize>(), 276);
        assert!((590..=615).contains(&p.seconds()), "{} s", p.seconds());
    }

    #[test]
    fn every_bar_of_every_tune_is_full_and_readable() {
        for tune in [&TUNE_A, &TUNE_B, &TUNE_C, &TUNE_E, &TUNE_F] {
            for bar in tune {
                let notes = bar_of(bar);
                assert_eq!(notes.len(), bar.split_whitespace().count(), "{bar}");
                assert_eq!(notes.iter().map(|n| n.1).sum::<u32>(), 16, "{bar}");
            }
        }
    }

    #[test]
    fn every_note_is_in_d_major() {
        // D E F# G A B C#, as semitones above C.
        let key = [2, 4, 6, 7, 9, 11, 1];
        let s = compose();
        for n in s.lead.iter().chain(&s.arp).chain(&s.bass) {
            assert!(key.contains(&n.midi.rem_euclid(12)), "{}", n.midi);
            assert!((26..=96).contains(&n.midi), "{}", n.midi);
        }
        assert_eq!(degree(1), 62);
        assert_eq!(degree(8), 74);
        assert_eq!(degree(0), 61);
    }

    #[test]
    fn voices_never_overlap_themselves() {
        let s = compose();
        for list in [&s.lead, &s.arp, &s.bass, &s.kick, &s.snare, &s.hat] {
            for pair in list.windows(2) {
                assert!(pair[0].start + pair[0].length <= pair[1].start, "{pair:?}");
            }
            assert!(list.last().is_some_and(|n| n.start + n.length <= s.steps));
        }
    }

    #[test]
    fn it_stays_quiet_and_is_not_silent() {
        let mut p = Player::new();
        let limit = (VOLUME * f32::from(i16::MAX)) as i32 + 1;
        // Two and a half minutes: the beginning and three full parts.
        let mut block = vec![0i16; RATE as usize * 2];
        let (mut peak, mut energy, mut count) = (0i32, 0f64, 0u64);
        for second in 0..150 {
            p.fill(&mut block);
            for v in &block {
                peak = peak.max(i32::from(*v).abs());
                if second >= 20 {
                    energy += f64::from(*v) * f64::from(*v);
                    count += 1;
                }
            }
        }
        assert!(peak <= limit, "peak {peak}");
        let rms = (energy / count as f64).sqrt() / f64::from(i16::MAX);
        assert!(rms > 0.02 && rms < 0.2, "rms {rms}");
    }

    #[test]
    fn it_is_the_same_every_time_and_starts_over() {
        let (mut a, mut b) = (Player::new(), Player::new());
        let (mut x, mut y) = (vec![0i16; 4096], vec![0i16; 4096]);
        a.fill(&mut x);
        b.fill(&mut y);
        assert_eq!(x, y);
        // Jump to just before the end and play across it.
        let mut p = Player::new();
        p.step = p.score.steps - 1;
        p.within = STEP - 10;
        let mut tail = vec![0i16; 2 * STEP];
        p.fill(&mut tail);
        assert!(p.step < 4, "{}", p.step);
    }
}
