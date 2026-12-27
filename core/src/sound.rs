//! Everything that makes a sound, and all of it mixed.

use crate::psg::{self, Psg, Scc};
use crate::state::{State, Sync};
use crate::ym2413::{self, Ym2413};
use std::sync::OnceLock;

/// Samples a second, as heard.
pub const RATE: u64 = 48_000;
/// The processor's clocks in one of the FM chip's samples.
const FM: u64 = 72;

/// Every voice there can be. A bit each says which are silenced.
pub const VOICES: [&str; 25] = [
    "PSG A", "PSG B", "PSG C", "SCC 1", "SCC 2", "SCC 3", "SCC 4", "SCC 5", "FM 1", "FM 2", "FM 3", "FM 4", "FM 5", "FM 6", "FM 7", "FM 8", "FM 9",
    ym2413::DRUMS[0], ym2413::DRUMS[1], ym2413::DRUMS[2], ym2413::DRUMS[3], ym2413::DRUMS[4], "Click", "Samples", "Tape",
];
pub const SCC: usize = 3;
pub const FM_VOICES: usize = 8;
pub const CLICK: usize = 22;
pub const SAMPLES: usize = 23;
pub const TAPE: usize = 24;

const TAPS: usize = 24;
const PHASES: usize = 128;
type Filter = [[i32; TAPS]; PHASES];

/// A short filter for each place between two samples, to go from the FM chip's rate to ours without what's too high for it folding back.
fn filter() -> &'static Filter {
    static F: OnceLock<Box<Filter>> = OnceLock::new();
    F.get_or_init(|| {
        let mut f = Box::new([[0; TAPS]; PHASES]);
        for (p, row) in f.iter_mut().enumerate() {
            let at = |i: usize| i as f64 - (TAPS / 2 - 1) as f64 - p as f64 / PHASES as f64;
            let one = |i: usize| {
                let x = at(i);
                let cut = 0.82;
                let s = if x.abs() < 1e-9 { cut } else { (std::f64::consts::PI * x * cut).sin() / (std::f64::consts::PI * x) };
                let w = std::f64::consts::PI * x / (TAPS as f64 / 2.0);
                s * (0.42 + 0.5 * w.cos() + 0.08 * (2.0 * w).cos())
            };
            let total: f64 = (0..TAPS).map(one).sum();
            for (i, v) in row.iter_mut().enumerate() {
                *v = (one(i) / total * 32768.0).round() as i32;
            }
        }
        f
    })
}

#[derive(Clone)]
pub struct Sound {
    pub psg: Psg,
    /// There's MSX-MUSIC.
    pub fitted: bool,
    pub fm: Ym2413,
    /// Whether there's a Konami chip in each cartridge slot.
    pub scc: [Option<Scc>; 2],
    /// The one bit the processor can click, and what a cartridge with a converter was last sent.
    pub click: bool,
    pub sample: u8,
    /// What the tape's saying, if it's to be heard.
    pub tape: i8,
    /// What each Konami voice last came to.
    scc_out: [i32; 5],

    /// When the next sample is, and the next of the PSG's steps.
    next: u64,
    step: u64,
    recent: [i32; TAPS],
    at: u8,
    between: u64,
    /// What's left after taking out how far from the middle it all sits.
    held: i64,

    // Not the machine's.
    pub muted: u32,
    /// Both sides (which are the same: an MSX only had one), at `RATE`.
    pub output: Vec<i16>,
}

impl Sound {
    pub fn new(fitted: bool) -> Sound {
        Sound { psg: Psg::default(), fitted, fm: Ym2413::default(), scc: [None, None], click: false, sample: 0x80, tape: 0, scc_out: [0; 5], next: FM, step: psg::STEP, recent: [0; TAPS], at: 0, between: 0, held: 0, muted: 0, output: vec![] }
    }

    /// Plays everything up to a moment.
    pub fn run(&mut self, now: u64) {
        while self.next <= now {
            let to = self.next;
            let heard = |i: usize| self.muted >> i & 1 == 0;
            let on: [bool; 3] = [heard(0), heard(1), heard(2)];
            // The PSG's averaged over the sample.
            let (mut sum, mut t) = (0, to - FM);
            while t < to {
                let end = self.step.min(to);
                sum += (0..3).filter(|i| on[*i]).map(|i| self.psg.level(i)).sum::<i32>() * (end - t) as i32;
                t = end;
                if self.step == end {
                    self.psg.step();
                    self.step += psg::STEP;
                }
            }
            // (About as loud as each is on the machine itself.)
            let mut v = sum / FM as i32 * 5;
            if self.scc[0].is_some() || self.scc[1].is_some() {
                let mut out = [0; 5];
                for s in self.scc.iter_mut().flatten() {
                    out.iter_mut().zip(s.run(FM as u32)).for_each(|(o, v)| *o += v);
                }
                v += out.iter().enumerate().filter(|(i, _)| self.muted >> (SCC + i) & 1 == 0).map(|(_, v)| *v).sum::<i32>() * 3 / 2;
                self.scc_out = out;
            }
            if self.fitted {
                self.fm.sample();
                v += self.fm.mix(self.muted >> FM_VOICES) * 13;
            }
            if self.click && self.muted >> CLICK & 1 == 0 {
                v += 2400;
            }
            if self.muted >> SAMPLES & 1 == 0 {
                v += (self.sample as i32 - 0x80) * 40;
            }
            if self.muted >> TAPE & 1 == 0 {
                v += self.tape as i32 * 12;
            }
            let i = self.at as usize;
            self.recent[i] = v;
            self.at = ((i + 1) % TAPS) as u8;
            self.next += FM;
            self.between += RATE * FM;
            if self.between >= crate::board::HZ {
                self.between -= crate::board::HZ;
                self.put();
            }
        }
    }

    fn put(&mut self) {
        // (How long ago it was, as part of a sample: so how far on from the one before last.)
        let late = (self.between * PHASES as u64 / (RATE * FM)) as usize;
        let row = &filter()[PHASES - 1 - late.min(PHASES - 1)];
        let v: i64 = row.iter().enumerate().map(|(i, k)| self.recent[(self.at as usize + i) % TAPS] as i64 * *k as i64).sum();
        // The output has a capacitor in the way, which lets only changes through.
        self.held += (v - self.held) >> 11;
        let v = ((v - self.held) >> 15).clamp(-32768, 32767) as i16;
        if self.output.len() < RATE as usize * 8 {
            self.output.extend([v, v]);
        }
    }

    pub fn write_psg(&mut self, now: u64, v: u8) {
        self.run(now);
        self.psg.write(v);
    }
    /// The FM chip's two ports.
    pub fn write_fm(&mut self, now: u64, port: u8, v: u8) {
        self.run(now);
        if port & 1 == 0 { self.fm.address = v } else { self.fm.write(v) }
    }
    pub fn write_scc(&mut self, now: u64, slot: usize, a: u8, v: u8) {
        self.run(now);
        if let Some(s) = &mut self.scc[slot] {
            s.write(a, v);
        }
    }
    /// How loud a voice is this moment, out of 1023, and what it's playing in hertz.
    pub fn voice(&self, i: usize) -> (u32, f64) {
        let hz = crate::board::HZ as f64;
        match i {
            0..=2 => {
                let r = self.psg.regs[7] >> i;
                let v = self.psg.volume(i) as u32;
                (if r & 9 == 9 { 0 } else { v * 1023 / 15 }, if r & 1 == 0 { self.psg.hz(i, hz) } else if r & 8 == 0 { self.psg.noise_hz(hz) } else { 0.0 })
            }
            SCC..=7 => {
                let n = i - SCC;
                let s = self.scc.iter().flatten().max_by_key(|s| if s.on >> n & 1 != 0 { s.volumes[n] + 1 } else { 0 });
                s.map_or((0, 0.0), |s| (if s.on >> n & 1 != 0 { s.volumes[n] as u32 * 1023 / 15 } else { 0 }, s.hz(n, hz)))
            }
            FM_VOICES..=16 if self.fitted && !(self.fm.drums() && i > FM_VOICES + 5) => {
                let (_, loud, level, on, pitch) = self.fm.voice(i - FM_VOICES, hz / FM as f64);
                (if on || level > 0 { level as u32 * loud as u32 * 1023 / 1905 } else { 0 }, pitch)
            }
            17..=21 if self.fitted && self.fm.drums() => {
                let (level, loud) = self.fm.drum(i - 17);
                (level as u32 * loud as u32 * 1023 / 1905, 0.0)
            }
            CLICK => (self.click as u32 * 400, 0.0),
            SAMPLES => ((self.sample as i32 - 0x80).unsigned_abs() * 8, 0.0),
            TAPE => (self.tape.unsigned_abs() as u32 * 8, 0.0),
            _ => (0, 0.0),
        }
    }
}

impl Sync for Sound {
    fn sync(&mut self, s: &mut State) {
        self.psg.sync(s);
        if self.fitted {
            self.fm.sync(s);
        }
        self.scc.sync(s);
        self.click.sync(s);
        self.sample.sync(s);
        self.tape.sync(s);
        self.next.sync(s);
        self.step.sync(s);
        self.recent.sync(s);
        self.at.sync(s);
        self.between.sync(s);
        self.held.sync(s);
        if s.loading() && self.at as usize >= TAPS {
            s.fail();
            self.at = 0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::HZ;

    #[test]
    fn a_square() {
        let mut s = Sound::new(false);
        // An A, as near as it gets.
        for (r, v) in [(0, 254), (1, 0), (7, 0x3E), (8, 15)] {
            s.psg.selected = r;
            s.write_psg(0, v);
        }
        assert!((s.psg.hz(0, HZ as f64) - 440.4).abs() < 0.1);
        s.run(HZ);
        let l: Vec<i16> = s.output.iter().step_by(2).copied().collect();
        assert!((47_990..48_010).contains(&l.len()), "{}", l.len());
        // (Once it's settled around the middle.)
        let ups = l[24_000..].windows(2).filter(|w| w[0] < 0 && w[1] >= 0).count();
        assert!((219..222).contains(&ups), "{ups}");
        assert!(l.iter().max().unwrap() > &2000);
    }
}
