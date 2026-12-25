//! What the navigation radios say (docs/design/m8-radio-navigation.md): a station's ident in Morse,
//! and the marker beacons' tones.

use std::f32::consts::TAU;

use crate::dsp::{Smooth, advance};

/// A station's letters, padded with zeros. All zeros is none.
pub type Ident = [u8; 6];

/// The ident's own tone, and that of the distance measuring equipment standing with it (AIM 1-1-7).
pub const IDENT_HZ: f32 = 1_020.0;
pub const DME_HZ: f32 = 1_350.0;
/// About seven words a minute (14 CFR 171.261), at 50 dots to a word.
pub const DOT_S: f64 = 1.2 / 7.0;
/// An ident is sent this often, at least six times a minute (the same), unless it's too long.
const EVERY_S: f64 = 10.0;
/// And this often where the station and a DME share the time, so the station still has its six, and
/// the DME one about every 30 s (AIM 1-1-7).
const SHARED_S: f64 = 7.5;
/// One ident in this many is the DME's.
const DME_IN: u64 = 4;
/// How loud each is, beside a full-power cabin at about 0.3. By ear in a real aircraft it's what
/// the pilot sets, which this panel has no knob for.
const IDENT_LEVEL: f32 = 0.05;
const BEACON_LEVEL: f32 = 0.07;
/// The tone's rise and fall, which keeps the keying from clicking.
const EDGE_S: f32 = 0.004;

/// A marker beacon, by where it stands before the runway.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Beacon {
    Outer,
    Middle,
    Inner,
}

impl Beacon {
    /// Its tone: the outer's and the middle's from the FAA's Pilot/Controller Glossary, the inner's
    /// from ICAO's Annex 10 as the Philippines adopted it (CAR-ANS part 6, 6.3.1.7.4.1).
    pub fn hz(self) -> f32 {
        match self {
            Self::Outer => 400.0,
            Self::Middle => 1_300.0,
            Self::Inner => 3_000.0,
        }
    }

    /// Its keying: the dots' length, seconds, and which of a cycle's are sounding, the first
    /// lowest, and how many it has. Two dashes a second, 95 dots and dashes a minute, and six dots
    /// a second (the FAA's Pilot/Controller Glossary).
    fn keying(self) -> (f64, Keyed) {
        let (seconds, bits, len) = match self {
            Self::Outer => (0.5, 0b0111, 4),
            Self::Middle => (60.0 / 95.0, 0b01_0111, 6),
            Self::Inner => (1.0 / 6.0, 0b01, 2),
        };
        (seconds / f64::from(len), Keyed { bits: [bits, 0, 0], len })
    }
}

/// What the radios give the ear.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Radio {
    /// The station the course is from, and the DME that's heard.
    pub station: Ident,
    pub dme: Ident,
    pub beacon: Option<Beacon>,
}

/// `text`'s letters and digits as an ident, cut to what one holds.
pub fn ident(text: &str) -> Ident {
    let mut letters = Ident::default();
    let sent = text.bytes().map(|b| b.to_ascii_uppercase()).filter(|b| !code(*b).is_empty());
    letters.iter_mut().zip(sent).for_each(|(slot, letter)| *slot = letter);
    letters
}

/// A letter's or a digit's Morse, `-` for a dash; empty for anything else.
pub fn code(letter: u8) -> &'static str {
    const LETTERS: [&str; 26] = [
        ".-", "-...", "-.-.", "-..", ".", "..-.", "--.", "....", "..", ".---", "-.-", ".-..", "--", "-.",
        "---", ".--.", "--.-", ".-.", "...", "-", "..-", "...-", ".--", "-..-", "-.--", "--..",
    ];
    const DIGITS: [&str; 10] =
        ["-----", ".----", "..---", "...--", "....-", ".....", "-....", "--...", "---..", "----."];
    match letter {
        b'A'..=b'Z' => LETTERS[usize::from(letter - b'A')],
        b'0'..=b'9' => DIGITS[usize::from(letter - b'0')],
        _ => "",
    }
}

/// When a tone sounds, dot by dot, the first lowest: six digits of 19 and the gaps between fit.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Keyed {
    bits: [u64; 3],
    len: u32,
}

impl Keyed {
    fn of(ident: &Ident) -> Self {
        let mut keyed = Self::default();
        for (i, letter) in ident.iter().filter(|letter| **letter != 0).enumerate() {
            // Three dots between letters, one of them after the last dot or dash.
            keyed.len += if i > 0 { 2 } else { 0 };
            for mark in code(*letter).bytes() {
                for _ in 0..if mark == b'-' { 3 } else { 1 } {
                    keyed.bits[keyed.len as usize / 64] |= 1 << (keyed.len % 64);
                    keyed.len += 1;
                }
                keyed.len += 1;
            }
        }
        keyed
    }

    fn sounding(&self, dot: u64) -> bool {
        dot < u64::from(self.len) && self.bits[dot as usize / 64] >> (dot % 64) & 1 == 1
    }
}

/// One keyed tone.
struct Tone {
    level: Smooth,
    phase: f32,
    /// Samples since its keying began.
    clock: u64,
}

impl Tone {
    fn new(rate: f32) -> Self {
        Self { level: Smooth::new(EDGE_S, rate, 0.0), phase: 0.0, clock: 0 }
    }

    /// One sample of it, sounding or not.
    fn step(&mut self, on: bool, hz: f32, rate: f32) -> f32 {
        self.clock += 1;
        let level = self.level.step(if on { 1.0 } else { 0.0 });
        advance(&mut self.phase, hz, rate);
        level * (TAU * self.phase).sin()
    }
}

/// The radios' voice in the synthesizer.
pub(crate) struct Voice {
    rate: f32,
    now: Radio,
    station: Keyed,
    dme: Keyed,
    ident: Tone,
    /// Whether the last ident sent was the DME's, whose tone dies away as it ends.
    dme_tone: bool,
    beacon: Tone,
    beacon_hz: f32,
}

impl Voice {
    pub(crate) fn new(rate: f32) -> Self {
        Self {
            rate,
            now: Radio::default(),
            station: Keyed::default(),
            dme: Keyed::default(),
            ident: Tone::new(rate),
            dme_tone: false,
            beacon: Tone::new(rate),
            beacon_hz: 0.0,
        }
    }

    /// Takes what the radios hear. A station's ident starts over when it's another's.
    pub(crate) fn hear(&mut self, radio: Radio) {
        if (radio.station, radio.dme) != (self.now.station, self.now.dme) {
            (self.station, self.dme) = (Keyed::of(&radio.station), Keyed::of(&radio.dme));
            self.ident.clock = 0;
        }
        if radio.beacon != self.now.beacon {
            self.beacon.clock = 0;
            self.beacon_hz = radio.beacon.map_or(self.beacon_hz, Beacon::hz);
        }
        self.now = radio;
    }

    /// One sample, or none while there's nothing to hear.
    pub(crate) fn sample(&mut self) -> Option<f32> {
        const QUIET: f32 = 1e-5;
        let idents = self.station.len > 0 || self.dme.len > 0 || self.ident.level.value > QUIET;
        let beacon = self.now.beacon.is_some() || self.beacon.level.value > QUIET;
        if !idents && !beacon {
            return None;
        }
        let rate = f64::from(self.rate);
        let mut out = 0.0;
        if idents {
            let longest = f64::from(self.station.len.max(self.dme.len)) * DOT_S;
            let every = if self.dme.len > 0 { SHARED_S } else { EVERY_S };
            let every = (every.max(longest + 1.0) * rate) as u64;
            let (turn, at) = (self.ident.clock / every, self.ident.clock % every);
            let dot = (at as f64 / (DOT_S * rate)) as u64;
            // The station's three times, then the DME's once, whichever of them there is.
            let dme = turn % DME_IN == DME_IN - 1;
            let on =
                if dme && self.dme.len > 0 { self.dme.sounding(dot) } else { self.station.sounding(dot) };
            if on {
                self.dme_tone = dme && self.dme.len > 0;
            }
            let hz = if self.dme_tone { DME_HZ } else { IDENT_HZ };
            out += IDENT_LEVEL * self.ident.step(on, hz, self.rate);
        }
        if beacon {
            let on = self.now.beacon.is_some_and(|beacon| {
                let (dot_s, keyed) = beacon.keying();
                let dot = (self.beacon.clock as f64 / (dot_s * rate)) as u64;
                keyed.sounding(dot % u64::from(keyed.len))
            });
            out += BEACON_LEVEL * self.beacon.step(on, self.beacon_hz, self.rate);
        }
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f32 = 8_000.0;

    fn heard(radio: Radio, seconds: f64) -> Vec<f32> {
        let mut voice = Voice::new(RATE);
        voice.hear(radio);
        (0..(seconds * f64::from(RATE)) as usize).map(|_| voice.sample().unwrap_or(0.0)).collect()
    }

    /// How many times the sound starts, from its loudness every 10 ms.
    fn starts(sound: &[f32]) -> usize {
        let loud: Vec<bool> =
            sound.chunks(80).map(|part| part.iter().fold(0.0_f32, |m, x| m.max(x.abs())) > 0.025).collect();
        loud.windows(2).filter(|pair| !pair[0] && pair[1]).count() + usize::from(loud[0])
    }

    #[test]
    fn beacons_are_keyed_as_published() {
        for (beacon, a_minute) in [(Beacon::Outer, 120), (Beacon::Middle, 190), (Beacon::Inner, 360)] {
            let sound = heard(Radio { beacon: Some(beacon), ..Radio::default() }, 60.0);
            assert!(starts(&sound).abs_diff(a_minute) <= 1, "{beacon:?}: {}", starts(&sound));
        }
    }

    #[test]
    fn an_ident_comes_six_times_a_minute_and_a_dme_s_every_thirty_seconds() {
        let e = |text| ident(text);
        assert_eq!(starts(&heard(Radio { station: e("E"), ..Radio::default() }, 59.0)), 6);
        assert_eq!(starts(&heard(Radio { dme: e("E"), ..Radio::default() }, 89.0)), 3);
        assert_eq!(starts(&heard(Radio { station: e("E"), dme: e("E"), ..Radio::default() }, 59.0)), 8);
        // The longest there could be still ends before it's sent again.
        let long = Keyed::of(&ident("000000"));
        assert!(long.len <= 192 && !long.sounding(u64::from(long.len)));
    }

    #[test]
    fn with_nothing_to_hear_there_is_no_sample() {
        let mut voice = Voice::new(RATE);
        assert_eq!(voice.sample(), None);
        voice.hear(Radio { beacon: Some(Beacon::Inner), ..Radio::default() });
        assert!((0..4_000).all(|_| voice.sample().is_some()));
        voice.hear(Radio::default());
        assert!((0..4_000).filter(|_| voice.sample().is_some()).count() < 800);
        assert_eq!(ident("I-jac"), *b"IJAC\0\0");
        assert_eq!(ident("é"), Ident::default());
    }
}
