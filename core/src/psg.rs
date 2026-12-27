//! The AY-3-8910 that every MSX has: three squares, noise, an envelope, and
//! two ports, which the joysticks and the tape are on.

use crate::sync_fields;

/// Its levels, as measured: not quite three decibels a step. Out of 1000.
const LOUD: [i32; 16] = [0, 10, 15, 21, 31, 46, 65, 107, 127, 205, 292, 373, 493, 635, 806, 1000];
/// The bits each register has.
const MASKS: [u8; 16] = [255, 15, 255, 15, 255, 15, 31, 255, 31, 31, 31, 255, 255, 15, 255, 255];
/// The processor's clocks in one of its steps.
pub const STEP: u64 = 16;

#[derive(Clone)]
pub struct Psg {
    pub regs: [u8; 16],
    pub selected: u8,
    counts: [u16; 3],
    high: [bool; 3],
    noise_count: u8,
    noise: u32,
    env_count: u32,
    /// Where the envelope is in the two halves of its shape: and it stops at 32, if it does.
    env: u8,
}
sync_fields!(Psg { regs, selected, counts, high, noise_count, noise, env_count, env });

impl Default for Psg {
    fn default() -> Self {
        Psg { regs: [0; 16], selected: 0, counts: [0; 3], high: [false; 3], noise_count: 0, noise: 1, env_count: 0, env: 0 }
    }
}

impl Psg {
    pub fn write(&mut self, v: u8) {
        let r = self.selected as usize & 15;
        self.regs[r] = v & MASKS[r];
        if r == 13 {
            (self.env_count, self.env) = (0, 0);
        }
    }
    pub fn period(&self, i: usize) -> u16 {
        u16::from_le_bytes([self.regs[i * 2], self.regs[i * 2 + 1]])
    }
    fn env_period(&self) -> u32 {
        u16::from_le_bytes([self.regs[11], self.regs[12]]) as u32
    }

    /// The envelope's level, 0 to 15.
    pub fn envelope(&self) -> u8 {
        let shape = self.regs[13];
        let (goes_on, up, turns, holds) = (shape & 8 != 0, shape & 4 != 0, shape & 2 != 0, shape & 1 != 0);
        let (half, n) = (self.env >> 4, self.env & 15);
        let ramp = |up: bool| if up { n } else { 15 - n };
        match half {
            0 => ramp(up),
            _ if !goes_on => 0,
            _ if holds => if up != turns { 15 } else { 0 },
            1 => ramp(up != turns),
            _ => ramp(up),
        }
    }

    pub fn step(&mut self) {
        for i in 0..3 {
            self.counts[i] += 1;
            if self.counts[i] >= self.period(i).max(1) {
                self.counts[i] = 0;
                self.high[i] = !self.high[i];
            }
        }
        self.noise_count += 1;
        if self.noise_count >= self.regs[6].max(1) * 2 {
            self.noise_count = 0;
            self.noise = self.noise >> 1 | ((self.noise ^ self.noise >> 3) & 1) << 16;
        }
        self.env_count += 1;
        if self.env_count >= self.env_period().max(1) * 2 {
            self.env_count = 0;
            self.env += 1;
            if self.env == 32 {
                let shape = self.regs[13];
                // (One that stops stays in its second half.)
                self.env = if shape & 8 == 0 || shape & 1 != 0 { 16 } else { 0 };
            }
        }
    }
    /// How loud a channel is just now, out of 1000.
    pub fn level(&self, i: usize) -> i32 {
        let mix = self.regs[7] >> i;
        if (self.high[i] || mix & 1 != 0) && (self.noise & 1 != 0 || mix & 8 != 0) { LOUD[self.volume(i) as usize] } else { 0 }
    }
    /// What its volume's set to, wherever that's from.
    pub fn volume(&self, i: usize) -> u8 {
        let v = self.regs[8 + i];
        if v & 16 != 0 { self.envelope() } else { v & 15 }
    }
    pub fn hz(&self, i: usize, clock: f64) -> f64 {
        clock / 32.0 / self.period(i).max(1) as f64
    }
    pub fn noise_hz(&self, clock: f64) -> f64 {
        clock / 32.0 / self.regs[6].max(1) as f64
    }
}

/// Konami's own: five voices, each a wave of 32 steps. The later sort, in the Sound Cartridge, lets the fifth have a wave to itself.
#[derive(Clone)]
pub struct Scc {
    pub waves: [[u8; 32]; 5],
    pub periods: [u16; 5],
    pub volumes: [u8; 5],
    pub on: u8,
    pub test: u8,
    /// The later sort, being used as one.
    pub plus: bool,
    counts: [u32; 5],
    at: [u8; 5],
}
sync_fields!(Scc { waves, periods, volumes, on, test, plus, counts, at });

impl Default for Scc {
    fn default() -> Self {
        Scc { waves: [[0; 32]; 5], periods: [0; 5], volumes: [0; 5], on: 0, test: 0, plus: false, counts: [0; 5], at: [0; 5] }
    }
}

impl Scc {
    pub fn read(&self, a: u8) -> u8 {
        match (self.plus, a) {
            (false, 0..=0x7F) | (true, 0..=0x9F) => self.waves[a as usize >> 5][a as usize & 31],
            (false, 0xA0..=0xBF) => self.waves[4][a as usize & 31],
            _ => 0xFF,
        }
    }
    pub fn write(&mut self, a: u8, v: u8) {
        let from = if self.plus { 0xA0 } else { 0x80 };
        match a {
            _ if a < from => {
                self.waves[a as usize >> 5][a as usize & 31] = v;
                if !self.plus && a >= 0x60 {
                    self.waves[4][a as usize & 31] = v;
                }
            }
            // (Each is there twice.)
            _ if a < from + 0x20 => match a & 15 {
                r @ 0..=9 => {
                    let i = r as usize / 2;
                    let p = self.periods[i];
                    self.periods[i] = if r & 1 == 0 { p & 0xF00 | v as u16 } else { p & 0xFF | (v as u16 & 15) << 8 };
                    if self.test & 0x20 != 0 {
                        self.at[i] = 0;
                    }
                    self.counts[i] = self.periods[i] as u32 + 1;
                }
                r @ 10..=14 => self.volumes[r as usize - 10] = v & 15,
                _ => self.on = v & 31,
            },
            0xE0.. if !self.plus => self.test = v,
            0xC0..=0xDF if self.plus => self.test = v,
            _ => {}
        }
    }

    /// Runs for some of the processor's clocks, and says what each voice came to on average, up to 1920 either way.
    pub fn run(&mut self, clocks: u32) -> [i32; 5] {
        std::array::from_fn(|i| {
            let period = self.periods[i] as u32 + 1;
            // (It can't go faster than this.)
            if period < 9 {
                return 0;
            }
            let wave = &self.waves[i];
            let (mut sum, mut left) = (0i32, clocks);
            self.counts[i] = self.counts[i].clamp(1, period.max(self.counts[i]));
            while left > 0 {
                let n = self.counts[i].min(left);
                sum += wave[self.at[i] as usize & 31] as i8 as i32 * n as i32;
                left -= n;
                self.counts[i] -= n;
                if self.counts[i] == 0 {
                    self.counts[i] = period;
                    self.at[i] = (self.at[i] + 1) & 31;
                }
            }
            if self.on >> i & 1 != 0 { sum * self.volumes[i] as i32 / clocks as i32 } else { 0 }
        })
    }
    pub fn hz(&self, i: usize, clock: f64) -> f64 {
        clock / 32.0 / (self.periods[i] as f64 + 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn envelopes() {
        let shape = |s: u8| {
            let mut p = Psg::default();
            (p.regs[11], p.selected) = (1, 13);
            p.write(s);
            let mut v = vec![];
            for _ in 0..64 {
                v.push(p.envelope());
                (0..2).for_each(|_| p.step());
            }
            v
        };
        let (up, down): (Vec<u8>, Vec<u8>) = ((0..16).collect(), (0..16).rev().collect());
        let four = |a: [&[u8]; 4]| a.concat();
        let (low, high) = ([0u8; 16], [15u8; 16]);
        assert_eq!(shape(0), four([&down, &low, &low, &low]));
        assert_eq!(shape(4), four([&up, &low, &low, &low]));
        assert_eq!(shape(8), four([&down, &down, &down, &down]));
        assert_eq!(shape(9), four([&down, &low, &low, &low]));
        assert_eq!(shape(10), four([&down, &up, &down, &up]));
        assert_eq!(shape(11), four([&down, &high, &high, &high]));
        assert_eq!(shape(12), four([&up, &up, &up, &up]));
        assert_eq!(shape(13), four([&up, &high, &high, &high]));
        assert_eq!(shape(14), four([&up, &down, &up, &down]));
        assert_eq!(shape(15), four([&up, &low, &low, &low]));
    }

    #[test]
    fn konamis() {
        let mut s = Scc::default();
        (0..32).for_each(|i| s.write(0x60 + i, i * 8));
        // (The fifth has the fourth's wave.)
        assert_eq!((s.read(0x61), s.read(0xA1), s.read(0x80)), (8, 8, 0xFF));
        for (a, v) in [(0x86, 0xFF), (0x87, 0), (0x8D, 15), (0x8F, 8)] {
            s.write(a, v);
        }
        assert_eq!((s.periods[3], s.volumes[3]), (255, 15));
        // A wave takes 32 lots of 256.
        assert_eq!(s.run(256)[3], 0);
        assert_eq!(s.run(256)[3], 8 * 15);
        s.run(256 * 14);
        assert_eq!(s.run(256)[3], -128 * 15);
    }
}
