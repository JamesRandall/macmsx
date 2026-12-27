//! The disc drives, and what drives them: a WD2793, or in some later
//! machines Toshiba's TC8566AF, which is an NEC µPD765 with the drives'
//! motors added. The disc ROM moves every byte itself, and has to be quick.

use crate::board::HZ;
use crate::disc::{Disc, SECTOR};
use crate::state::{State, Sync};
use crate::sync_fields;
use std::sync::Arc;

/// The processor's clocks for a turn of the disc, and how many bytes go by in one.
const TURN: u64 = HZ / 5;
const TRACK: u64 = 6250;
const MS: u64 = HZ / 1000;
fn bytes(n: u64) -> u64 {
    n * TURN / TRACK
}

/// How a machine's controller is wired up: where its registers are, in the disc ROM's 16K.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Wiring {
    /// $7F80 to $7FBF, as National and others had it, and as the disc ROM that's included wants.
    #[default]
    National,
    /// $7FF8 to $7FFF, as Philips and Sony did.
    Philips,
    /// The other chip, at $7FF8 to $7FFB.
    Toshiba,
}
impl Wiring {
    pub fn name(self) -> &'static str {
        match self {
            Wiring::National => "WD2793, as National wired it",
            Wiring::Philips => "WD2793, as Philips wired it",
            Wiring::Toshiba => "TC8566AF",
        }
    }
    /// Whether an address in a slot is one of its registers.
    pub fn covers(self, a: u16) -> bool {
        match self {
            Wiring::National => a & 0x3FC0 == 0x3F80,
            _ => a & 0x3FF8 == 0x3FF8,
        }
    }
}

#[derive(Clone, Default)]
pub struct Drive {
    pub disc: Option<Arc<Disc>>,
    pub track: u8,
    pub motor: bool,
    /// When it'll be up to speed.
    ready: u64,
    /// A disc's been changed since anybody asked.
    pub changed: bool,
    /// For drive noises: every step.
    pub steps: u32,
}
sync_fields!(Drive { track, motor, ready, changed, steps });

impl Drive {
    fn set_motor(&mut self, now: u64, on: bool, fast: bool) {
        if on && !self.motor {
            self.ready = if fast { now } else { now + 250 * MS };
        }
        self.motor = on;
    }
    fn spinning(&self, now: u64) -> bool {
        self.motor && self.disc.is_some() && now >= self.ready
    }
    /// When a sector's data next goes under the head: see how a track's laid out by those who format it.
    fn when(&self, now: u64, sector: u8, sectors: u8) -> u64 {
        let each = (TRACK - 146 - 100) / sectors.max(1) as u64;
        let at = bytes(146 + 60 + (sector.max(1) as u64 - 1) * each);
        now + (at + TURN - now % TURN) % TURN
    }
}

const BUSY: u8 = 1;
const DRQ: u8 = 2;
const LOST: u8 = 4;
const MISSING: u8 = 16;
const PROTECTED: u8 = 64;
const NOT_READY: u8 = 128;

#[derive(Clone, Copy, PartialEq, Debug, Default)]
#[repr(u8)]
enum Phase {
    #[default]
    Idle,
    /// The head's moving, or it's looking for something: it's over at `due`.
    Seek,
    Read,
    Write,
    /// A whole track, that's being formatted.
    Track,
    /// It didn't find it.
    Fail,
    /// (The other chip has something to say.)
    Result,
}
impl Sync for Phase {
    fn sync(&mut self, s: &mut State) {
        let mut n = *self as u8;
        n.sync(s);
        use Phase::*;
        *self = [Idle, Seek, Read, Write, Track, Fail, Result][(n as usize).min(6)];
    }
}

#[derive(Clone, Default)]
pub struct Fdc {
    pub drives: [Drive; 2],
    /// How many there are.
    pub count: u8,
    pub wiring: Wiring,
    /// Don't wait for the disc (an option, not the machine).
    pub fast: bool,
    pub selected: Option<u8>,
    pub side: u8,

    // The WD2793.
    pub status: u8,
    pub track: u8,
    pub sector: u8,
    pub data: u8,
    pub command: u8,
    inward: bool,
    irq: bool,
    latch: [u8; 2],

    phase: Phase,
    /// When the next byte's there or wanted, or the whole thing's over.
    due: u64,
    buffer: Vec<u8>,
    at: usize,
    pub active_until: u64,

    // The TC8566AF.
    words: Vec<u8>,
    says: Vec<u8>,
    flags: [u8; 3],
    done: [u8; 2],
    number: u8,
}

impl Sync for Fdc {
    fn sync(&mut self, s: &mut State) {
        self.drives.sync(s);
        self.selected.sync(s);
        self.side.sync(s);
        self.status.sync(s);
        self.track.sync(s);
        self.sector.sync(s);
        self.data.sync(s);
        self.command.sync(s);
        self.inward.sync(s);
        self.irq.sync(s);
        self.latch.sync(s);
        self.phase.sync(s);
        self.due.sync(s);
        s.vec(&mut self.buffer, 1 << 15);
        self.at.sync(s);
        self.active_until.sync(s);
        s.vec(&mut self.words, 16);
        s.vec(&mut self.says, 16);
        self.flags.sync(s);
        self.done.sync(s);
        self.number.sync(s);
        if s.loading() && (self.at > self.buffer.len() || self.selected.is_some_and(|d| d > 1) || self.phase == Phase::Result && self.says.is_empty()) {
            s.fail();
            (self.at, self.selected, self.phase) = (0, None, Phase::Idle);
        }
    }
}

impl Fdc {
    pub fn new(count: u8, wiring: Wiring) -> Fdc {
        Fdc { count, wiring, sector: 1, done: [0xFF; 2], ..Fdc::default() }
    }
    pub fn reset(&mut self) {
        let discs = self.drives.clone().map(|d| d.disc);
        *self = Fdc { fast: self.fast, ..Fdc::new(self.count, self.wiring) };
        self.drives.iter_mut().zip(discs).for_each(|(d, x)| d.disc = x);
    }
    pub fn insert(&mut self, n: usize, d: Option<Arc<Disc>>) {
        (self.drives[n].disc, self.drives[n].changed) = (d, true);
    }
    fn drive(&self) -> Option<&Drive> {
        self.selected.filter(|n| *n < self.count).map(|n| &self.drives[n as usize])
    }
    fn drive_mut(&mut self) -> Option<&mut Drive> {
        self.selected.filter(|n| *n < self.count).map(|n| &mut self.drives[n as usize])
    }
    fn motor(&mut self, now: u64, which: Option<u8>, on: bool) {
        self.selected = which;
        for (i, d) in self.drives.iter_mut().enumerate() {
            // (There's one motor line, and each drive only takes notice of it while it's selected.)
            if which == Some(i as u8) || which.is_none() || !on {
                d.set_motor(now, on, self.fast);
            }
        }
    }
    /// It's in the middle of something, for a light.
    pub fn active(&self, now: u64) -> bool {
        now < self.active_until
    }
    pub fn writing(&self) -> bool {
        matches!(self.phase, Phase::Write | Phase::Track)
    }
    pub fn moving(&self) -> bool {
        self.phase != Phase::Idle && self.phase != Phase::Result
    }
    pub fn describe(&self) -> &'static str {
        match self.phase {
            Phase::Idle | Phase::Result => "Idle",
            Phase::Seek => "Moving the head",
            Phase::Read => "Reading",
            Phase::Write => "Writing",
            Phase::Track => "Formatting",
            Phase::Fail => "Looking",
        }
    }

    // MARK: Where its registers are

    pub fn read(&mut self, now: u64, a: u16) -> u8 {
        let v = match (self.wiring, a & 7) {
            (Wiring::Toshiba, 2) => self.main_status(now),
            (Wiring::Toshiba, 3) => self.read_word(now),
            (Wiring::Toshiba, _) => 0xFF,
            (_, 0) => {
                self.run(now);
                self.irq = false;
                self.status_now(now)
            }
            (_, 3) => {
                self.run(now);
                if self.phase == Phase::Read && self.status & DRQ != 0 {
                    self.status &= !DRQ;
                    self.active_until = now + 100 * MS;
                }
                self.data
            }
            _ => {
                self.run(now);
                self.peek(now, a)
            }
        };
        if self.wiring == Wiring::Philips && a & 7 == 5 {
            if let Some(d) = self.drive_mut() {
                d.changed = false;
            }
        }
        v
    }
    pub fn peek(&self, now: u64, a: u16) -> u8 {
        let (irq, drq) = (self.irq, self.status & DRQ != 0 && self.moving());
        match (self.wiring, a & 7) {
            (Wiring::Toshiba, _) => 0xFF,
            (_, 0) => self.status_now(now),
            (_, 1) => self.track,
            (_, 2) => self.sector,
            (_, 3) => self.data,
            (Wiring::National, _) => 0x3F | (irq as u8) << 7 | (!drq as u8) << 6,
            (_, 4) => self.latch[0],
            (_, 5) => self.latch[1] & !4 | (!self.drive().is_some_and(|d| d.changed) as u8) << 2,
            (_, 7) => 0x3F | (!irq as u8) << 6 | (!drq as u8) << 7,
            _ => 0xFF,
        }
    }
    pub fn write(&mut self, now: u64, a: u16, v: u8) {
        match (self.wiring, a & 7) {
            (Wiring::Toshiba, 0) => {
                for i in 0..2 {
                    self.drives[i].set_motor(now, v >> (4 + i) & 1 != 0, self.fast);
                }
                self.selected = Some(v & 1).filter(|_| v & 2 == 0);
                return;
            }
            (Wiring::Toshiba, 1) => {
                // (It's told when that's enough.)
                self.poll(now);
                if v & 1 != 0 && self.moving() && self.phase != Phase::Seek {
                    self.finish_words();
                }
                return;
            }
            (Wiring::Toshiba, 3) => return self.write_word(now, v),
            (Wiring::Toshiba, _) => return,
            _ => self.run(now),
        }
        match (self.wiring, a & 7) {
            (_, 0) => self.start(now, v),
            (_, 1) => self.track = v,
            (_, 2) => self.sector = v,
            (_, 3) => {
                self.data = v;
                if matches!(self.phase, Phase::Write | Phase::Track) && self.status & DRQ != 0 {
                    self.status &= !DRQ;
                    self.active_until = now + 100 * MS;
                }
            }
            (Wiring::National, _) => {
                self.side = v >> 2 & 1;
                self.motor(now, match v & 3 { 1 => Some(0), 2 => Some(1), _ => None }, v & 8 != 0);
            }
            (_, 4) => (self.side, self.latch[0]) = (v & 1, v),
            (_, 5) => {
                self.latch[1] = v;
                self.motor(now, match v & 3 { 1 => Some(1), 3 => None, _ => Some(0) }, v & 0x80 != 0);
            }
            _ => {}
        }
    }

    // MARK: The WD2793

    fn status_now(&self, now: u64) -> u8 {
        let d = self.drive();
        let mut s = self.status;
        // (It isn't ready without a disc going round.)
        if !d.is_some_and(|d| d.spinning(now)) {
            s |= NOT_READY;
        }
        if self.command & 0x80 == 0 || self.command & 0xF0 == 0xD0 {
            // After a seek: where the head is, and the index hole going by.
            s &= !(LOST | DRQ);
            if d.is_some_and(|d| d.track == 0) {
                s |= LOST;
            }
            if d.is_some_and(|d| d.disc.as_ref().is_some_and(|d| d.protected)) {
                s |= PROTECTED;
            }
            // (Its head's always down.)
            s |= 32;
            if d.is_some_and(|d| d.spinning(now)) && now % TURN < 3 * MS {
                s |= DRQ;
            }
        }
        s
    }

    fn start(&mut self, now: u64, c: u8) {
        if c & 0xF0 == 0xD0 {
            if self.status & BUSY == 0 {
                self.command = c;
                self.status = 0;
            }
            self.status &= !(BUSY | DRQ);
            (self.phase, self.irq) = (Phase::Idle, c & 8 != 0);
            return;
        }
        if self.status & BUSY != 0 {
            return;
        }
        (self.command, self.status, self.irq) = (c, BUSY, false);
        let quick = self.fast;
        self.active_until = now + 100 * MS;
        if c & 0x80 == 0 {
            return self.seek(now);
        }
        let there = self.drive().is_some_and(|d| d.disc.is_some());
        if !there {
            // (It never gets the index holes it's counting.)
            return self.finish(NOT_READY);
        }
        // It waits for the motor, and for the head to settle if it's told to.
        let ready = self.drive().unwrap().ready.max(now + if c & 4 != 0 { 15 * MS } else { 0 });
        let ready = if quick { now } else { ready };
        self.at = 0;
        match c >> 4 {
            8..=11 => self.find(ready),
            12 => {
                // The next sector's address.
                let d = self.drive().unwrap();
                let (disc, track) = (d.disc.as_ref().unwrap(), d.track);
                let n = disc.sectors;
                let next = (1..=n).min_by_key(|s| d.when(ready, *s, n)).unwrap_or(1);
                if disc.sector(track, self.side, next).is_none() {
                    return self.fail(ready);
                }
                let mut b = vec![track, self.side, next, 2];
                b.extend(crc(&[&[0xA1, 0xA1, 0xA1, 0xFE][..], &b].concat()));
                self.due = d.when(ready, next, n) + bytes(1);
                self.sector = track;
                (self.buffer, self.phase) = (b, Phase::Read);
            }
            14 => {
                // The whole track, as it would have been formatted.
                let d = self.drive().unwrap();
                self.buffer = whole(d.disc.as_ref().unwrap(), d.track, self.side);
                self.due = ready + TURN - ready % TURN;
                self.phase = Phase::Read;
            }
            _ => {
                if self.protected() {
                    return self.finish(PROTECTED);
                }
                self.buffer.clear();
                self.due = ready + if quick { 0 } else { TURN - ready % TURN };
                self.phase = Phase::Track;
                self.status |= DRQ;
            }
        }
    }
    fn protected(&self) -> bool {
        self.drive().is_some_and(|d| d.disc.as_ref().is_none_or(|x| x.protected))
    }
    fn finish(&mut self, flags: u8) {
        self.status = self.status & !(BUSY | DRQ) | flags;
        (self.phase, self.irq) = (Phase::Idle, true);
    }
    fn fail(&mut self, now: u64) {
        // (It looks for five turns.)
        (self.phase, self.due) = (Phase::Fail, now + if self.fast { 100 } else { TURN * 5 });
    }

    fn seek(&mut self, now: u64) {
        let c = self.command;
        let Some(at) = self.drive().map(|d| d.track) else {
            // (With nothing there to say it's at the edge, it gives up in the end.)
            (self.phase, self.due) = (Phase::Seek, now + 100 * MS);
            return;
        };
        let (to, n);
        match c >> 5 {
            0 if c & 0x10 == 0 => {
                (to, n) = (0, at as u64);
                (self.track, self.data) = (0, 0);
            }
            0 => {
                n = self.track.abs_diff(self.data) as u64;
                to = if self.data >= self.track { at.saturating_add(n as u8).min(83) } else { at.saturating_sub(n as u8) };
                self.inward = self.data > self.track;
                self.track = self.data;
            }
            k => {
                self.inward = match k { 1 => self.inward, 2 => true, _ => false };
                n = 1;
                to = if self.inward { (at + 1).min(83) } else { at.saturating_sub(1) };
                if c & 0x10 != 0 {
                    self.track = if self.inward { self.track.wrapping_add(1) } else { self.track.wrapping_sub(1) };
                }
            }
        }
        let d = self.drive_mut().unwrap();
        d.track = to;
        d.steps = d.steps.wrapping_add(n as u32);
        if n > 0 {
            d.changed = false;
        }
        let each = [6, 12, 20, 30][c as usize & 3] * MS;
        let settle = if c & 4 != 0 { 15 * MS } else { 0 };
        (self.phase, self.due) = (Phase::Seek, now + if self.fast { 200 } else { 100 + n * each + settle });
    }

    /// Looks for the sector it's been asked for.
    fn find(&mut self, now: u64) {
        let write = self.command & 0x20 != 0;
        if write && self.protected() {
            return self.finish(PROTECTED);
        }
        let d = self.drive().unwrap();
        let disc = d.disc.as_ref().unwrap();
        // (One that's told which side it should be on only finds it there.)
        let side = self.command & 2 == 0 || self.command >> 3 & 1 == self.side;
        let found = disc.sector(d.track, self.side, self.sector).filter(|_| d.track == self.track && side);
        let Some(b) = found.map(|b| b.to_vec()) else { return self.fail(now) };
        self.due = if self.fast { now + 200 } else { d.when(now, self.sector, disc.sectors) };
        self.at = 0;
        if write {
            self.buffer.clear();
            self.phase = Phase::Write;
            // (It wants the first byte well before the place comes round.)
            self.status |= DRQ;
        } else {
            (self.buffer, self.phase) = (b, Phase::Read);
        }
    }

    /// Goes past whatever's happened by now.
    pub fn run(&mut self, now: u64) {
        if self.wiring == Wiring::Toshiba {
            return self.poll(now);
        }
        while self.phase != Phase::Idle && now >= self.due {
            match self.phase {
                Phase::Seek => {
                    let missing = self.command & 4 != 0 && !self.drive().is_some_and(|d| d.disc.as_ref().is_some_and(|x| d.track == self.track && d.track < x.tracks));
                    self.finish(if missing { MISSING } else { 0 });
                }
                Phase::Read => {
                    // (Each byte takes the place of the last, whether anybody had it or not.)
                    if self.at < self.buffer.len() {
                        if self.status & DRQ != 0 {
                            if self.fast && now < self.due + 40 * MS {
                                self.due = now + 1;
                                break;
                            }
                            self.status |= LOST;
                        }
                        self.data = self.buffer[self.at];
                        self.at += 1;
                        self.status |= DRQ;
                        self.due += self.each();
                    } else {
                        if self.status & DRQ != 0 && !self.fast {
                            self.status |= LOST;
                        } else if self.status & DRQ != 0 && now < self.due + 40 * MS {
                            break;
                        }
                        if !self.more(self.due) {
                            self.finish(0);
                        }
                    }
                }
                Phase::Write => {
                    if self.status & DRQ != 0 {
                        if self.fast && now < self.due + 40 * MS {
                            break;
                        }
                        // (Nobody gave it the first one, so it doesn't start; and after that it writes a nought.)
                        if self.buffer.is_empty() {
                            self.finish(LOST);
                            break;
                        }
                        self.status |= LOST;
                        self.data = 0;
                    }
                    self.buffer.push(self.data);
                    self.due += self.each();
                    if self.buffer.len() < SECTOR {
                        self.status |= DRQ;
                    } else {
                        let (sector, side, b) = (self.sector, self.side, std::mem::take(&mut self.buffer));
                        if let Some(d) = self.drive_mut() {
                            let track = d.track;
                            if let Some(x) = &mut d.disc {
                                Arc::make_mut(x).put(track, side, sector, &b);
                            }
                        }
                        let at = self.due + self.each() * 3;
                        if !self.more(at) {
                            self.finish(0);
                        }
                    }
                }
                Phase::Track => {
                    if self.status & DRQ != 0 {
                        if self.fast && now < self.due + 40 * MS {
                            break;
                        }
                        if self.buffer.is_empty() {
                            self.finish(LOST);
                            break;
                        }
                        self.status |= LOST;
                        self.data = 0;
                    }
                    self.buffer.push(self.data);
                    self.due += self.each();
                    self.status |= DRQ;
                    if self.buffer.len() >= TRACK as usize - 20 {
                        self.format();
                        self.finish(0);
                    }
                }
                Phase::Fail | Phase::Result => self.finish(MISSING),
                Phase::Idle => {}
            }
        }
    }
    fn each(&self) -> u64 {
        // (Bytes don't come at a whole number of clocks: 114.5.)
        if self.fast { 24 } else { 114 + (self.at as u64 + self.buffer.len() as u64 & 1) }
    }
    /// Goes on to the next sector, if it was asked for all of them.
    fn more(&mut self, now: u64) -> bool {
        if self.command & 0x90 != 0x90 || self.command & 0xC0 == 0xC0 {
            return false;
        }
        self.sector = self.sector.wrapping_add(1);
        self.find(now);
        true
    }

    /// Takes the sectors out of a track that's been written whole.
    fn format(&mut self) {
        let (side, b) = (self.side, std::mem::take(&mut self.buffer));
        let mut sectors = vec![];
        let mut id = None;
        let mut i = 0;
        while i < b.len() {
            match b[i] {
                0xFE if i + 4 < b.len() && i > 0 && b[i - 1] == 0xF5 => {
                    id = Some(b[i + 3]);
                    i += 4;
                }
                0xFB if i > 0 && b[i - 1] == 0xF5 && i + SECTOR < b.len() => {
                    if let Some(n) = id.take() {
                        sectors.push((n, b[i + 1..i + 1 + SECTOR].to_vec()));
                    }
                    i += SECTOR;
                }
                _ => {}
            }
            i += 1;
        }
        self.put_track(side, &sectors);
    }
    fn put_track(&mut self, side: u8, sectors: &[(u8, Vec<u8>)]) {
        let Some(d) = self.drive_mut() else { return };
        let track = d.track;
        let Some(x) = &mut d.disc else { return };
        let x = Arc::make_mut(x);
        // (One that had one side can be given another; and one of nine sectors made into one of eight.)
        let most = sectors.iter().map(|s| s.0).max().unwrap_or(0);
        if track == 0 && side == 0 && matches!(most, 8 | 9) && most != x.sectors {
            (x.sectors, x.tracks) = (most, 80);
            x.data = vec![0; 80 * x.sides as usize * most as usize * SECTOR];
        }
        if track == 0 && side == 1 && x.sides == 1 {
            let old = std::mem::replace(&mut x.data, vec![0; 80 * 2 * x.sectors as usize * SECTOR]);
            let n = x.sectors as usize * SECTOR;
            old.chunks(n).enumerate().take(80).for_each(|(t, d)| x.data[t * 2 * n..][..d.len()].copy_from_slice(d));
            (x.sides, x.tracks) = (2, 80);
        }
        for (n, d) in sectors {
            x.put(track, side, *n, d);
        }
    }

    // MARK: The TC8566AF

    fn poll(&mut self, now: u64) {
        if self.phase == Phase::Fail && now >= self.due {
            self.finish_words();
        }
        // (Too slow for it.)
        if matches!(self.phase, Phase::Read | Phase::Write | Phase::Track) && now > self.due + bytes(4) {
            self.flags[0] |= 0x40;
            self.flags[1] |= 0x10;
            self.finish_words();
        }
    }
    fn main_status(&mut self, now: u64) -> u8 {
        self.poll(now);
        let ready = if now >= self.due { 0x80 } else { 0 };
        match self.phase {
            Phase::Read => 0x70 | ready,
            Phase::Write | Phase::Track => 0x30 | ready,
            Phase::Fail => 0x10,
            Phase::Result => 0xD0,
            _ => 0x80 | if self.words.is_empty() { 0 } else { 0x10 },
        }
    }
    fn read_word(&mut self, now: u64) -> u8 {
        self.poll(now);
        match self.phase {
            Phase::Read if now >= self.due && self.at < self.buffer.len() => {
                let v = self.buffer[self.at];
                self.at += 1;
                self.due = if self.fast { now + 16 } else { self.due + self.each() };
                self.active_until = now + 100 * MS;
                if self.at == self.buffer.len() {
                    self.next_words(now);
                }
                v
            }
            Phase::Result => {
                let v = self.says.remove(0);
                if self.says.is_empty() {
                    self.phase = Phase::Idle;
                }
                v
            }
            _ => 0xFF,
        }
    }
    fn write_word(&mut self, now: u64, v: u8) {
        self.poll(now);
        match self.phase {
            Phase::Write | Phase::Track if now >= self.due => {
                self.buffer.push(v);
                self.due = if self.fast { now + 16 } else { self.due + self.each() };
                self.active_until = now + 100 * MS;
                if self.phase == Phase::Track {
                    if self.buffer.len() == self.words[3] as usize * 4 {
                        let (fill, side) = (self.words[5], self.words[1] >> 2 & 1);
                        let l: Vec<(u8, Vec<u8>)> = self.buffer.chunks(4).map(|c| (c[2], vec![fill; SECTOR])).collect();
                        self.put_track(side, &l);
                        self.finish_words();
                    }
                } else if self.buffer.len() == SECTOR {
                    let (b, side, sector) = (std::mem::take(&mut self.buffer), self.words[1] >> 2 & 1, self.words[4]);
                    if let Some(d) = self.unit() {
                        let track = d.track;
                        if let Some(x) = &mut d.disc {
                            Arc::make_mut(x).put(track, side, sector, &b);
                        }
                    }
                    self.next_words(now);
                }
            }
            Phase::Idle => {
                self.words.push(v);
                let needs = match self.words[0] & 31 { 3 | 15 => 3, 4 | 7 | 10 => 2, 2 | 5 | 6 | 9 | 12 | 17 | 25 | 29 => 9, 13 => 6, _ => 1 };
                if self.words.len() >= needs {
                    self.obey(now);
                }
            }
            _ => {}
        }
    }
    fn unit(&mut self) -> Option<&mut Drive> {
        let n = self.words.get(1).copied().unwrap_or(0) & 3;
        (n < self.count).then(|| &mut self.drives[n as usize])
    }
    fn say(&mut self, r: &[u8]) {
        self.says = r.to_vec();
        self.words.clear();
        self.phase = Phase::Result;
    }
    fn finish_words(&mut self) {
        let id: Vec<u8> = (2..6).map(|i| self.words.get(i).copied().unwrap_or(0)).collect();
        let f = self.flags;
        self.buffer.clear();
        self.at = 0;
        self.say(&[f[0], f[1], f[2], id[0], id[1], id[2], id[3]]);
    }
    fn obey(&mut self, now: u64) {
        let (op, which) = (self.words[0] & 31, self.words.get(1).copied().unwrap_or(0));
        self.flags = [which & 7, 0, 0];
        self.at = 0;
        self.buffer.clear();
        self.active_until = now + 100 * MS;
        let ready = self.unit().is_some_and(|d| d.motor && d.disc.is_some());
        let protected = self.unit().is_some_and(|d| d.disc.as_ref().is_some_and(|x| x.protected));
        match op {
            3 => self.words.clear(),
            4 => {
                let mut s = which & 7 | 8;
                if let Some(d) = self.unit() {
                    s |= (d.track == 0) as u8 * 0x10 | ready as u8 * 0x20 | protected as u8 * 0x40;
                }
                self.say(&[s]);
            }
            7 | 15 => {
                let to = if op == 7 { 0 } else { self.words[2].min(83) };
                let n = which as usize & 1;
                self.done[n] = 0x20 | which & 7;
                if let Some(d) = self.unit() {
                    d.steps += d.track.abs_diff(to) as u32;
                    (d.track, d.changed) = (to, false);
                }
                self.words.clear();
            }
            8 => match self.done.iter().position(|d| *d != 0xFF) {
                Some(i) => {
                    let s = std::mem::replace(&mut self.done[i], 0xFF);
                    let t = self.drives[i].track;
                    self.say(&[s, t]);
                }
                None => self.say(&[0x80]),
            },
            5 | 6 | 9 | 10 | 12 | 13 if !ready => {
                self.flags[0] |= 0x48;
                self.finish_words();
            }
            5 | 9 | 13 if protected => {
                self.flags[0] |= 0x40;
                self.flags[1] |= 2;
                self.finish_words();
            }
            10 => {
                let d = self.unit().unwrap();
                let id = [d.track, which >> 2 & 1, (now % 9) as u8 + 1, 2];
                self.words.resize(6, 0);
                self.words[2..6].copy_from_slice(&id);
                self.finish_words();
            }
            13 => (self.phase, self.due) = (Phase::Track, now + bytes(1)),
            5 | 6 | 9 | 12 => self.find_words(now),
            _ => self.say(&[0x80]),
        }
    }
    fn find_words(&mut self, now: u64) {
        let (side, track, sector, fast) = (self.words[1] >> 2 & 1, self.words[2], self.words[4], self.fast);
        let write = matches!(self.words[0] & 31, 5 | 9);
        let Some(d) = self.unit() else { return self.finish_words() };
        let at = d.when(now.max(d.ready), sector, 9);
        let b = d.disc.as_ref().and_then(|x| x.sector(d.track, side, sector)).filter(|_| d.track == track).map(|b| b.to_vec());
        self.due = if fast { now + 100 } else { at };
        match b {
            None => {
                self.flags[0] |= 0x40;
                self.flags[1] |= 4;
                (self.phase, self.due) = (Phase::Fail, now + if fast { 100 } else { TURN * 2 });
            }
            Some(_) if write => {
                self.buffer.clear();
                self.phase = Phase::Write;
            }
            Some(b) => (self.buffer, self.phase, self.at) = (b, Phase::Read, 0),
        }
    }
    fn next_words(&mut self, now: u64) {
        let last = self.words[4] >= self.words[6];
        self.words[4] = self.words[4].wrapping_add(1);
        if last { self.finish_words() } else { self.find_words(now) }
    }
}

fn crc(d: &[u8]) -> [u8; 2] {
    d.iter().fold(0xFFFFu16, |c, b| (0..8).fold(c ^ (*b as u16) << 8, |c, _| if c & 0x8000 != 0 { c << 1 ^ 0x1021 } else { c << 1 })).to_be_bytes()
}
/// A track as it goes by under the head.
fn whole(d: &Disc, track: u8, side: u8) -> Vec<u8> {
    let mut b = vec![0x4E; 80];
    b.extend([0; 12]);
    b.extend([0xC2, 0xC2, 0xC2, 0xFC]);
    b.extend([0x4E; 50]);
    for n in 1..=d.sectors {
        b.extend([0; 12]);
        let id = [0xA1, 0xA1, 0xA1, 0xFE, track, side, n, 2];
        b.extend(id);
        b.extend(crc(&id));
        b.extend([0x4E; 22]);
        b.extend([0; 12]);
        let mut data = vec![0xA1, 0xA1, 0xA1, 0xFB];
        data.extend(d.sector(track, side, n).unwrap_or(&[0; SECTOR]));
        let c = crc(&data);
        b.extend(data);
        b.extend(c);
        b.extend([0x4E; 80]);
    }
    b.resize(TRACK as usize, 0x4E);
    b
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wait(f: &mut Fdc, now: &mut u64) -> u8 {
        for _ in 0..100_000 {
            *now += 60;
            let s = f.read(*now, 0);
            if s & (DRQ | BUSY) != BUSY {
                return s;
            }
        }
        panic!("it never finished");
    }

    #[test]
    fn a_sector_there_and_back() {
        for (wiring, on) in [(Wiring::National, [(4, 9u8)].to_vec()), (Wiring::Philips, vec![(4, 0), (5, 0x80)])] {
            let mut f = Fdc::new(2, wiring);
            f.insert(0, Some(Arc::new(Disc::blank(2))));
            let mut now = 0;
            on.iter().for_each(|(a, v)| f.write(now, *a, *v));
            f.write(now, 3, 5);
            f.write(now, 0, 0x10);
            wait(&mut f, &mut now);
            assert_eq!((f.track, f.drives[0].track), (5, 5));
            let want: Vec<u8> = (0..SECTOR).map(|i| (i * 3) as u8).collect();
            f.write(now, 2, 7);
            f.write(now, 0, 0xA0);
            for b in &want {
                assert_eq!(wait(&mut f, &mut now) & (BUSY | DRQ), BUSY | DRQ);
                f.write(now, 3, *b);
            }
            assert_eq!(wait(&mut f, &mut now), 0);
            assert_eq!(f.drives[0].disc.as_ref().unwrap().sector(5, 0, 7).unwrap(), &want[..]);
            f.write(now, 0, 0x80);
            let mut got = vec![];
            while wait(&mut f, &mut now) & BUSY != 0 {
                got.push(f.read(now, 3));
            }
            assert_eq!(got, want);
            // One that isn't there, and one that's too slow for it.
            f.write(now, 2, 10);
            f.write(now, 0, 0x80);
            assert_eq!(wait(&mut f, &mut now), MISSING);
            f.write(now, 2, 1);
            f.write(now, 0, 0x80);
            now += TURN * 3;
            assert_eq!(f.read(now, 0), LOST);
        }
    }

    #[test]
    fn the_other_chip() {
        let mut f = Fdc::new(1, Wiring::Toshiba);
        let mut d = Disc::blank(2);
        d.put(3, 1, 2, &[0x5A; SECTOR]);
        d.put(3, 1, 3, &[0xA5; SECTOR]);
        f.insert(0, Some(Arc::new(d)));
        let mut now = 0;
        f.write(now, 0, 0x14);
        [0x0F, 4, 3].iter().for_each(|v| f.write(now, 3, *v));
        f.write(now, 3, 8);
        assert_eq!((f.read(now, 3), f.read(now, 3)), (0x24, 3));
        [0x46, 4, 3, 1, 2, 2, 3, 80, 255].iter().for_each(|v| f.write(now, 3, *v));
        let mut got = vec![];
        loop {
            now += 50;
            match f.read(now, 2) {
                0xF0 => got.push(f.read(now, 3)),
                0xD0 => break,
                _ => {}
            }
        }
        assert_eq!(got, [[0x5A; SECTOR], [0xA5; SECTOR]].concat());
        assert_eq!((0..7).map(|_| f.read(now, 3)).collect::<Vec<_>>(), [4, 0, 0, 3, 1, 4, 2]);
        assert_eq!(f.read(now, 2), 0x80);
    }
}
