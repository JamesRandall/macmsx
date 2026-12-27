//! The clock that MSX2s have, Ricoh's RP5C01: the time, and 26 four-bit
//! numbers it keeps while the machine's off, which is where SET SCREEN and
//! the rest put things.

use crate::board::HZ;
use crate::sync_fields;

#[derive(Clone)]
pub struct Clock {
    pub address: u8,
    /// Which of the four sets of thirteen it's showing, and whether time's passing.
    pub mode: u8,
    /// Seconds, minutes, hours, day of the week, day, month, year since 1980.
    pub time: [u8; 7],
    alarm: [u8; 13],
    pub kept: [[u8; 13]; 2],
    twenty_four: bool,
    leap: u8,
    /// When the next second is.
    next: u64,
}
sync_fields!(Clock { address, mode, time, alarm, kept, twenty_four, leap, next });

/// What a machine that's been set up has: so it isn't all noughts.
const KEPT: [[u8; 13]; 2] = [[10, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0], [0; 13]];

impl Default for Clock {
    fn default() -> Self {
        Clock { address: 0, mode: 8, time: [0, 0, 0, 3, 1, 1, 0], alarm: [0; 13], kept: KEPT, twenty_four: true, leap: 0, next: HZ }
    }
}

fn days(month: u8, leap: bool) -> u8 {
    match month { 2 => 28 + leap as u8, 4 | 6 | 9 | 11 => 30, _ => 31 }
}

impl Clock {
    /// Sets it, by seconds since the start of 1980.
    pub fn set(&mut self, seconds: u64) {
        let (mut d, s) = (seconds / 86400, seconds % 86400);
        // (That was a Tuesday.)
        let week = ((d + 2) % 7) as u8;
        let mut year = 0u8;
        loop {
            let n = if year % 4 == 0 { 366 } else { 365 };
            if d < n || year == 99 {
                break;
            }
            d -= n;
            year += 1;
        }
        let mut month = 1;
        while d >= days(month, year % 4 == 0) as u64 && month < 12 {
            d -= days(month, year % 4 == 0) as u64;
            month += 1;
        }
        self.time = [(s % 60) as u8, (s / 60 % 60) as u8, (s / 3600) as u8, week, d as u8 + 1, month, year];
        self.leap = year & 3;
    }

    pub fn run(&mut self, now: u64) {
        while self.next <= now {
            self.next += HZ;
            if self.mode & 8 != 0 {
                self.tick();
            }
        }
    }
    fn tick(&mut self) {
        let t = &mut self.time;
        for (i, most) in [60, 60, 24].into_iter().enumerate() {
            t[i] += 1;
            if t[i] < most {
                return;
            }
            t[i] = 0;
        }
        t[3] = (t[3] + 1) % 7;
        t[4] += 1;
        if t[4] > days(t[5], self.leap == 0) {
            (t[4], t[5]) = (1, t[5] + 1);
            if t[5] > 12 {
                (t[5], t[6], self.leap) = (1, (t[6] + 1) % 100, (self.leap + 1) & 3);
            }
        }
    }

    pub fn read(&mut self, now: u64) -> u8 {
        self.run(now);
        self.peek()
    }
    pub fn peek(&self) -> u8 {
        let a = self.address as usize & 15;
        let v = match a {
            13 => self.mode,
            14 | 15 => 15,
            _ => match self.mode & 3 {
                0 => {
                    let t = |i: usize| match i {
                        2 if !self.twenty_four => match self.time[2] { h if h >= 12 => h - 12 + 20, h => h },
                        i => self.time[i],
                    };
                    match a { 0..=5 => digit(t(a / 2), a & 1), 6 => t(3), _ => digit(t(4 + (a - 7) / 2), (a - 7) & 1) }
                }
                1 => match a { 10 => self.twenty_four as u8, 11 => self.leap, _ => self.alarm[a] },
                n => self.kept[n as usize - 2][a],
            },
        };
        v & 15 | 0xF0
    }
    pub fn write(&mut self, now: u64, v: u8) {
        self.run(now);
        let v = v & 15;
        let a = self.address as usize & 15;
        match a {
            13 => self.mode = v,
            // (Two of its bits start the second again, and clear the alarm.)
            15 => {
                if v & 2 != 0 {
                    self.next = now + HZ;
                }
                if v & 1 != 0 {
                    self.alarm = [0; 13];
                }
            }
            14 => {}
            _ => match self.mode & 3 {
                0 => {
                    let (i, high) = match a { 0..=5 => (a / 2, a & 1), 6 => return self.time[3] = v % 7, _ => (4 + (a - 7) / 2, (a - 7) & 1) };
                    let t = &mut self.time[i];
                    *t = if high == 1 { v.min(9) * 10 + *t % 10 } else { *t / 10 * 10 + v.min(9) };
                }
                1 => match a { 10 => self.twenty_four = v & 1 != 0, 11 => self.leap = v & 3, _ => self.alarm[a] = v },
                n => self.kept[n as usize - 2][a] = v,
            },
        }
    }
    /// What it keeps while the machine's off, and puts back.
    pub fn saved(&self) -> Vec<u8> {
        self.kept.iter().flatten().copied().collect()
    }
    pub fn load(&mut self, d: &[u8]) {
        if d.len() == 26 {
            self.kept.iter_mut().flatten().zip(d).for_each(|(k, v)| *k = v & 15);
        }
    }
}
fn digit(v: u8, high: usize) -> u8 {
    if high == 1 { v / 10 } else { v % 10 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn time_passes() {
        let mut c = Clock::default();
        // The last second of February 1988.
        c.set((8 * 365 + 2 + 31 + 27) * 86400 + 86399);
        assert_eq!(c.time, [59, 59, 23, 0, 28, 2, 8]);
        c.run(HZ);
        assert_eq!(c.time, [0, 0, 0, 1, 29, 2, 8]);
        c.address = 7;
        assert_eq!(c.read(HZ) & 15, 9);
        c.mode = 10;
        c.write(HZ, 5);
        assert_eq!(c.kept[0][7], 5);
        c.run(HZ * 100_000);
        assert_eq!(c.time[..3], [39, 46, 3]);
    }
}
