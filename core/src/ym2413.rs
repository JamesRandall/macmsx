//! MSX-MUSIC's sound chip, Yamaha's YM2413: nine voices of two
//! operators each, or six of them and five drums, with fifteen instruments of
//! its own and one for the program to make.
//!
//! This is from Yamaha's manual, and from what's been worked out since by
//! measuring one: Wouter Vermaelen and Joost Damad's notes on the chip are
//! where most of what follows comes from.

use crate::state::{State, Sync};
use crate::sync_fields;
use std::sync::OnceLock;

/// Voices that aren't drums, and drums.
pub const VOICES: usize = 9;
pub const DRUMS: [&str; 5] = ["Bass drum", "Snare", "Tom", "Cymbal", "Hi-hat"];

/// The instruments, as they were read out of the chip; then the three voices the drums are made from.
const INSTRUMENTS: [[u8; 8]; 19] = [
    [0; 8],
    [0x71, 0x61, 0x1E, 0x17, 0xD0, 0x78, 0x00, 0x17],
    [0x13, 0x41, 0x1A, 0x0D, 0xD8, 0xF7, 0x23, 0x13],
    [0x13, 0x01, 0x99, 0x00, 0xF2, 0xC4, 0x21, 0x23],
    [0x11, 0x61, 0x0E, 0x07, 0x8D, 0x64, 0x70, 0x27],
    [0x32, 0x21, 0x1E, 0x06, 0xE1, 0x76, 0x01, 0x28],
    [0x31, 0x22, 0x16, 0x05, 0xE0, 0x71, 0x00, 0x18],
    [0x21, 0x61, 0x1D, 0x07, 0x82, 0x81, 0x11, 0x07],
    [0x33, 0x21, 0x2D, 0x13, 0xB0, 0x70, 0x00, 0x07],
    [0x61, 0x61, 0x1B, 0x06, 0x64, 0x65, 0x10, 0x17],
    [0x41, 0x61, 0x0B, 0x18, 0x85, 0xF0, 0x81, 0x07],
    [0x33, 0x01, 0x83, 0x11, 0xEA, 0xEF, 0x10, 0x04],
    [0x17, 0xC1, 0x24, 0x07, 0xF8, 0xF8, 0x22, 0x12],
    [0x61, 0x50, 0x0C, 0x05, 0xD2, 0xF5, 0x40, 0x42],
    [0x01, 0x01, 0x55, 0x03, 0xE4, 0x90, 0x03, 0x02],
    [0x41, 0x41, 0x89, 0x03, 0xF1, 0xE4, 0xC0, 0x13],
    [0x01, 0x01, 0x18, 0x0F, 0xDF, 0xF8, 0x6A, 0x6D],
    [0x01, 0x01, 0x00, 0x00, 0xC8, 0xD8, 0xA7, 0x68],
    [0x05, 0x01, 0x00, 0x00, 0xF8, 0xAA, 0x59, 0x55],
];
pub const NAMES: [&str; 16] = [
    "Its own", "Violin", "Guitar", "Piano", "Flute", "Clarinet", "Oboe", "Trumpet", "Organ", "Horn", "Synthesizer", "Harpsichord", "Vibraphone", "Synth bass", "Acoustic bass", "Electric guitar",
];

/// How many times the note an operator plays, doubled.
const TIMES: [u32; 16] = [1, 2, 4, 6, 8, 10, 12, 14, 16, 18, 20, 20, 24, 24, 30, 30];
/// How much quieter each part of an octave is than the top of it.
const QUIETER: [i32; 16] = [112, 64, 48, 38, 32, 26, 22, 18, 16, 12, 10, 8, 6, 4, 2, 0];
/// When an envelope moves, out of each eight times it might.
const STEPS: [[u8; 8]; 4] = [[0, 1, 0, 1, 0, 1, 0, 1], [0, 1, 0, 1, 1, 1, 0, 1], [0, 1, 1, 1, 0, 1, 1, 1], [0, 1, 1, 1, 1, 1, 1, 1]];

struct Tables {
    /// A quarter of a sine, as how quiet it is; and that made back into a level.
    sine: [u16; 256],
    level: [u16; 256],
}
fn tables() -> &'static Tables {
    static T: OnceLock<Tables> = OnceLock::new();
    T.get_or_init(|| Tables {
        sine: std::array::from_fn(|i| (-((i as f64 + 0.5) * std::f64::consts::PI / 512.0).sin().log2() * 256.0).round() as u16),
        level: std::array::from_fn(|i| (((255 - i) as f64 / 256.0).exp2() * 1024.0).round() as u16),
    })
}

const DAMP: u8 = 0;
const ATTACK: u8 = 1;
const DECAY: u8 = 2;
const SUSTAIN: u8 = 3;

/// What an operator's set to, from an instrument.
#[derive(Clone, Copy)]
struct Patch {
    tremolo: bool,
    vibrato: bool,
    /// It holds at its sustain level for as long as the note does.
    holds: bool,
    faster: bool,
    times: u32,
    key_level: u8,
    half: bool,
    attack: u8,
    decay: u8,
    sustain: u8,
    release: u8,
}
impl Patch {
    fn of(i: &[u8; 8], carrier: bool) -> Patch {
        let c = carrier as usize;
        Patch {
            tremolo: i[c] & 0x80 != 0, vibrato: i[c] & 0x40 != 0, holds: i[c] & 0x20 != 0, faster: i[c] & 0x10 != 0, times: TIMES[i[c] as usize & 15],
            key_level: i[2 + c] >> 6, half: i[3] >> (3 + c) & 1 != 0, attack: i[4 + c] >> 4, decay: i[4 + c] & 15, sustain: i[6 + c] >> 4, release: i[6 + c] & 15,
        }
    }
}

#[derive(Clone, Default)]
struct Operator {
    /// Nineteen bits, of which the top ten say where in the wave it is.
    phase: u32,
    /// How quiet: 0 to 127, each three eighths of a decibel.
    quiet: u8,
    stage: u8,
}
sync_fields!(Operator { phase, quiet, stage });

/// What a voice is playing.
#[derive(Clone, Copy)]
struct Note {
    pitch: u32,
    octave: u32,
    /// It fades slowly when it's let go.
    slow: bool,
    on: bool,
}

#[derive(Clone)]
pub struct Ym2413 {
    pub regs: [u8; 0x40],
    pub address: u8,
    ops: [Operator; VOICES * 2],
    /// The last two samples of each modulator, which it can be fed.
    back: [(i32, i32); VOICES],
    counter: u32,
    tremolo: u8,
    louder: bool,
    noise: u32,
    /// What each voice last came to, and then each drum.
    pub out: [i32; VOICES + 5],
}

impl Default for Ym2413 {
    fn default() -> Self {
        let op = Operator { quiet: 127, ..Default::default() };
        Ym2413 { regs: [0; 0x40], address: 0, ops: std::array::from_fn(|_| op.clone()), back: [(0, 0); VOICES], counter: 0, tremolo: 0, louder: true, noise: 1, out: [0; VOICES + 5] }
    }
}

impl Ym2413 {
    pub fn write(&mut self, v: u8) {
        let r = self.address as usize & 0x3F;
        // (A key going down starts its note again, even if it had only just come up.)
        let was = self.keys();
        self.regs[r] = v;
        let down = self.keys() & !was;
        for i in 0..VOICES * 2 {
            if down >> i & 1 != 0 {
                self.ops[i].stage = DAMP;
            }
        }
    }
    pub fn drums(&self) -> bool {
        self.regs[0x0E] & 0x20 != 0
    }
    /// Which operators' keys are down: each voice's modulator, then its carrier.
    fn keys(&self) -> u32 {
        let mut k = (0..VOICES).fold(0, |k, i| k | if self.regs[0x20 + i] & 0x10 != 0 { 3 << (i * 2) } else { 0 });
        if self.drums() {
            let d = self.regs[0x0E] as u32;
            k |= (d >> 4 & 1) * (3 << 12) | (d & 1) << 14 | (d >> 3 & 1) << 15 | (d >> 2 & 1) << 16 | (d >> 1 & 1) << 17;
        }
        k
    }
    fn note(&self, i: usize) -> Note {
        let (a, b) = (self.regs[0x10 + i], self.regs[0x20 + i]);
        Note { pitch: a as u32 | (b as u32 & 1) << 8, octave: b as u32 >> 1 & 7, slow: b & 0x20 != 0, on: b & 0x10 != 0 }
    }
    fn instrument(&self, i: usize) -> [u8; 8] {
        match self.regs[0x30 + i] >> 4 {
            _ if i >= 6 && self.drums() => INSTRUMENTS[16 + i - 6],
            0 => self.regs[..8].try_into().unwrap(),
            n => INSTRUMENTS[n as usize],
        }
    }
    /// A voice for a debugger: its instrument, how loud it's set, how loud it is, and its pitch in hertz if the chip runs at `rate` samples a second.
    pub fn voice(&self, i: usize, rate: f64) -> (u8, u8, u8, bool, f64) {
        let n = self.note(i);
        (self.regs[0x30 + i] >> 4, 15 - (self.regs[0x30 + i] & 15), 127 - self.ops[i * 2 + 1].quiet.min(127), n.on, (n.pitch << n.octave) as f64 * rate / 524_288.0)
    }
    /// How loud a drum is, and how loud it's set.
    pub fn drum(&self, d: usize) -> (u8, u8) {
        let (op, r, s) = [(13, 0x36, 0), (15, 0x37, 0), (16, 0x38, 4), (17, 0x38, 0), (14, 0x37, 4)][d];
        (127 - self.ops[op].quiet.min(127), 15 - (self.regs[r] >> s & 15))
    }

    /// Moves on where an operator is in its wave, and says where that is.
    fn turn(&mut self, op: usize, p: &Patch, n: Note) -> i32 {
        let mut pitch = n.pitch as i32 * 2;
        if p.vibrato {
            // (Up, further up, back, and the same the other way; by as much as the pitch's top bits say.)
            let by = n.pitch as i32 >> 6;
            pitch += match self.counter >> 10 & 7 { 1 | 3 => by >> 1, 2 => by, 5 | 7 => -(by >> 1), 6 => -by, _ => 0 };
        }
        let o = &mut self.ops[op];
        o.phase = o.phase.wrapping_add((pitch as u32).wrapping_mul(p.times) << n.octave >> 2) & 0x7_FFFF;
        (o.phase >> 9) as i32
    }

    /// Moves an operator's envelope on. `leads` is for those with nobody else to say when they start.
    fn shape(&mut self, op: usize, p: &Patch, n: Note, leads: bool) {
        let o = &mut self.ops[op];
        let silent = o.quiet >= 124;
        if o.stage == DAMP && silent && leads && n.on {
            // (A voice's last note dies away before the next begins, and both its operators begin together.)
            (o.stage, o.phase) = (ATTACK, 0);
            if op & 1 != 0 && !(op > 13 && self.drums()) {
                (self.ops[op - 1].stage, self.ops[op - 1].phase) = (ATTACK, 0);
            }
        }
        let o = &mut self.ops[op];
        if o.stage == ATTACK && o.quiet == 0 {
            o.stage = DECAY;
        } else if o.stage == DECAY && o.quiet >> 3 == p.sustain {
            o.stage = SUSTAIN;
        }
        let rate = if !n.on && leads && op & 1 == 0 {
            // (A modulator that's a drum by itself only has the one.)
            p.release
        } else if !n.on && leads {
            if n.slow { 5 } else if p.holds { p.release } else { 7 }
        } else {
            match o.stage { DAMP => 12, ATTACK => p.attack, DECAY => p.decay, _ => if p.holds { 0 } else { p.release } }
        };
        if rate == 0 {
            return;
        }
        let attacking = o.stage == ATTACK && (n.on || !leads);
        let key = n.octave << 1 | n.pitch >> 8;
        let rate = (rate as u32 * 4 + if p.faster { key } else { key >> 2 }).min(63);
        let (fast, row) = (rate >> 2, &STEPS[rate as usize & 3]);
        let c = self.counter;
        let shift = 13u32.saturating_sub(fast);
        if attacking {
            o.quiet = match fast {
                15 => 0,
                12.. => {
                    let k = 16 - fast - row[(c >> 1 & 6) as usize] as u32;
                    o.quiet.saturating_sub((o.quiet >> k) + 1)
                }
                _ => {
                    // (It's four samples at a time.)
                    let due = c & ((1 << shift) - 1) & !3 == 0 && row[(c >> shift & 7) as usize] != 0;
                    if due { o.quiet.saturating_sub((o.quiet >> 4) + 1) } else { o.quiet }
                }
            };
        } else if !silent && c & ((1 << shift) - 1) == 0 {
            o.quiet += match fast {
                15 => 2,
                14 => 1 + row[(c >> 1 & 6) as usize],
                13 => row[(c >> 1 & 6 | c & 1) as usize],
                _ => row[(c >> shift & 7) as usize],
            };
        }
    }

    /// An operator's output, twelve bits and a sign: from where in its wave it is, and how quiet everything makes it.
    fn play(&self, op: usize, p: &Patch, n: Note, phase: i32, quiet: i32) -> i32 {
        let o = &self.ops[op];
        if o.quiet >= 124 {
            return 0;
        }
        let key = if p.key_level == 0 { 0 } else { (16 * n.octave as i32 - QUIETER[n.pitch as usize >> 5]).max(0) >> (3 - p.key_level) };
        let quiet = (quiet + key + o.quiet as i32 + if p.tremolo { self.tremolo as i32 >> 3 } else { 0 }).min(127) as u32;
        let t = tables();
        let i = phase as usize & 0xFF;
        let mut down = t.sine[if phase & 0x100 != 0 { i ^ 0xFF } else { i }] as u32;
        let negative = phase & 0x200 != 0;
        if negative && p.half {
            down = 0xFFF;
        }
        let down = down + quiet * 16;
        let v = ((t.level[down as usize & 0xFF] as i32) << 1) >> (down >> 8).min(31);
        if negative { !v } else { v }
    }

    /// One that's for hearing, as it leaves the chip: which has no nothing, only the smallest step up and the smallest down.
    fn heard(&self, op: usize, p: &Patch, n: Note, phase: i32, quiet: i32) -> i32 {
        let v = self.play(op, p, n, phase, quiet) >> 4;
        if v < 0 || self.ops[op].quiet >= 124 { v } else { v + 1 }
    }

    /// The next sample: one every 72 of its clocks. What it comes to is left in `out`.
    pub fn sample(&mut self) {
        self.counter = self.counter.wrapping_add(1);
        if self.counter & 63 == 0 {
            if self.louder { self.tremolo += 1 } else { self.tremolo -= 1 }
            if self.tremolo == 0 || self.tremolo == 105 {
                self.louder = !self.louder;
            }
        }
        let drums = self.drums();
        self.noise = self.noise >> 1 ^ if self.noise & 1 != 0 { 0x40_0181 } else { 0 };
        for i in 0..if drums { 7 } else { VOICES } {
            let (instrument, mut n) = (self.instrument(i), self.note(i));
            if i == 6 && drums {
                n.on |= self.regs[0x0E] & 0x10 != 0;
            }
            let (m, c) = (Patch::of(&instrument, false), Patch::of(&instrument, true));
            let feedback = instrument[3] & 7;
            let (a, b) = self.back[i];
            let phase = self.turn(i * 2, &m, n) + if feedback != 0 { (a + b) >> (8 - feedback) } else { 0 };
            self.shape(i * 2, &m, n, false);
            let v = self.play(i * 2, &m, n, phase, (instrument[2] as i32 & 63) * 2) >> 1;
            self.back[i] = (v, a);
            let phase = self.turn(i * 2 + 1, &c, n) + v * 2;
            self.shape(i * 2 + 1, &c, n, true);
            self.out[i] = self.heard(i * 2 + 1, &c, n, phase, (self.regs[0x30 + i] as i32 & 15) * 8);
        }
        if !drums {
            self.out[VOICES..].fill(0);
            return;
        }
        self.out[VOICES] = std::mem::take(&mut self.out[6]);
        (self.out[7], self.out[8]) = (0, 0);
        // The other four have an operator each, and share where two of them are in their waves, and the noise.
        let patches: [Patch; 4] = std::array::from_fn(|i| Patch::of(&INSTRUMENTS[17 + i / 2], i & 1 != 0));
        let notes: [Note; 4] = std::array::from_fn(|i| {
            let n = self.note(7 + i / 2);
            Note { on: n.on || self.regs[0x0E] >> [0, 3, 2, 1][i] & 1 != 0, ..n }
        });
        let at: [i32; 4] = std::array::from_fn(|i| self.turn(14 + i, &patches[i], notes[i]));
        let bit = |i: usize, b: u32| at[i] >> b & 1;
        let noise = (self.noise & 1) as i32;
        let ring = (bit(0, 2) ^ bit(0, 7)) | (bit(0, 3) ^ bit(3, 5)) | (bit(3, 3) ^ bit(3, 5));
        let phases = [
            ring << 9 | if ring ^ noise != 0 { 0xD0 } else { 0x34 },
            bit(0, 8) << 9 | (bit(0, 8) ^ noise) << 8,
            at[2],
            ring << 9 | 0x100,
        ];
        let loud = [self.regs[0x37] >> 4, self.regs[0x37] & 15, self.regs[0x38] >> 4, self.regs[0x38] & 15];
        for i in 0..4 {
            self.shape(14 + i, &patches[i], notes[i], true);
            self.out[VOICES + [4, 1, 2, 3][i]] = self.heard(14 + i, &patches[i], notes[i], phases[i], loud[i] as i32 * 8);
        }
    }

    /// All of it that isn't silenced: a bit for each voice, then each drum. Drums are twice as loud.
    pub fn mix(&self, muted: u32) -> i32 {
        self.out.iter().enumerate().filter(|(i, _)| muted >> i & 1 == 0).map(|(i, v)| if i < VOICES { *v } else { v * 2 }).sum()
    }
}

impl Sync for Ym2413 {
    fn sync(&mut self, s: &mut State) {
        self.regs.sync(s);
        self.address.sync(s);
        self.ops.sync(s);
        self.back.sync(s);
        self.counter.sync(s);
        self.tremolo.sync(s);
        self.louder.sync(s);
        self.noise.sync(s);
        self.out.sync(s);
        if s.loading() && (self.noise == 0 || self.tremolo > 105 || self.ops.iter().any(|o| o.quiet > 127 || o.stage > 3)) {
            s.fail();
            *self = Ym2413::default();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(c: &mut Ym2413, r: u8, v: u8) {
        c.address = r;
        c.write(v);
    }

    #[test]
    fn a_note() {
        let mut c = Ym2413::default();
        // An organ's A: up to its loudest within a tenth of a second, and gone soon after it's let go.
        set(&mut c, 0x30, 0x80);
        set(&mut c, 0x10, 0x22);
        set(&mut c, 0x20, 0x19);
        let run = |c: &mut Ym2413, n: usize| (0..n).map(|_| { c.sample(); c.mix(0) }).collect::<Vec<i32>>();
        let v = run(&mut c, 10_000);
        assert!(*v.iter().max().unwrap() > 150, "{:?}", v.iter().max());
        let ups = v[4000..].windows(2).filter(|w| w[0] <= 0 && w[1] > 0).count();
        assert!(ups > 20, "{ups}");
        set(&mut c, 0x20, 0x09);
        run(&mut c, 40_000);
        assert_eq!(run(&mut c, 100).iter().map(|v| v.abs()).max(), Some(0));
    }

    #[test]
    fn drums() {
        let mut c = Ym2413::default();
        for (r, v) in [(0x16, 0x20), (0x17, 0x50), (0x18, 0xC0), (0x26, 5), (0x27, 5), (0x28, 1), (0x36, 0), (0x37, 0), (0x38, 0), (0x0E, 0x20)] {
            set(&mut c, r, v);
        }
        for d in 0..5 {
            set(&mut c, 0x0E, 0x30 & 0x20 | [0x10, 8, 4, 2, 1][d]);
            let mut most = [0; 5];
            for _ in 0..3000 {
                c.sample();
                (0..5).for_each(|i| most[i] = most[i].max(c.out[VOICES + i].abs()));
            }
            assert!(most[d] > 40, "{} {most:?}", DRUMS[d]);
            set(&mut c, 0x0E, 0x20);
            (0..60_000).for_each(|_| c.sample());
        }
    }
}
