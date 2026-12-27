//! The whole machine.

use crate::board::{Board, Make, HZ};
use crate::cart::{self, Cart};
use crate::disc::Disc;
use crate::keys::{self, Keys, NO_KEYS};
use crate::place;
use crate::roms::{Library, Region, Set, System};
use crate::state::{State, Sync};
use crate::tape::Tape;
use crate::z80::Z80;
use std::collections::VecDeque;
use std::sync::Arc;

/// Why the machine stopped running.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Stop {
    /// It ran as long as it was asked to.
    Done,
    /// A frame finished.
    Frame,
    /// The debugger stopped it.
    Debugger,
}

/// How the machine's set up.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Setup {
    /// 0 an MSX1, 1 an MSX2, 2 an MSX2+.
    pub generation: u8,
    /// Where it was sold, or wherever the BIOS says.
    pub region: Option<Region>,
    pub system: System,
    /// K of memory: 16 to 4096.
    pub ram: usize,
    pub drives: u8,
    /// MSX-MUSIC.
    pub fm: bool,
    /// Don't wait for discs to turn.
    pub fast_discs: bool,
}
impl Default for Setup {
    fn default() -> Setup {
        Setup { generation: 2, region: None, system: System::Auto, ram: 512, drives: 2, fm: true, fast_discs: false }
    }
}
pub const SIZES: [usize; 9] = [16, 32, 64, 128, 256, 512, 1024, 2048, 4096];

// What's kept in what's waiting to be typed, that isn't a character.
/// Wait half a second.
pub const PAUSE: char = '\u{1}';
/// Wait for BASIC to be ready.
pub const READY: char = '\u{4}';

#[derive(Default)]
struct Typist {
    waiting: VecDeque<u32>,
    /// Frames until the next thing.
    wait: u16,
    /// What's been waited for, for how many frames.
    patience: u16,
    /// By the keys themselves, because nothing's reading the BIOS's buffer.
    by_hand: bool,
    held: [u8; 3],
    /// It's typed something.
    begun: bool,
}
impl Sync for Typist {
    fn sync(&mut self, s: &mut State) {
        s.deque(&mut self.waiting, 1 << 20);
        self.wait.sync(s);
        self.patience.sync(s);
        self.by_hand.sync(s);
        self.held.sync(s);
        self.begun.sync(s);
    }
}

pub struct Machine {
    pub cpu: Z80,
    pub board: Board,
    pub setup: Setup,
    pub library: Library,
    typist: Typist,
    /// What the host's keyboard has down: the typist's keys go with it.
    keys: Keys,
    /// The time to set its clock to when it's switched on, in seconds from the start of 1980.
    pub today: u64,
}

const MAGIC: &[u8; 8] = b"MACMSX\0\x01";
/// The magic, what was in it, and what sort of machine it was.
const HEAD: usize = 8 + 3 * 4 + 5 * 4;

impl Machine {
    pub fn new(library: Library, setup: Setup) -> Machine {
        let board = Self::board(&library, setup, [None, None]);
        let mut m = Machine { cpu: Z80::default(), board, setup, library, typist: Typist::default(), keys: NO_KEYS, today: 0 };
        m.cpu.reset();
        m
    }
    fn board(l: &Library, s: Setup, carts: [Option<Arc<Cart>>; 2]) -> Board {
        let set = l.fit(s.generation, s.region, s.system);
        let make = Self::make(&set, s);
        let mut b = Board::new(set, make, carts);
        b.fdc.fast = s.fast_discs;
        b
    }
    fn make(set: &Set, s: Setup) -> Make {
        let main = set.main.as_ref().unwrap();
        // (An MSX2's got to have 64K to be one.)
        Make { generation: s.generation, pal: s.region.map_or(main.pal(), |r| r == Region::Europe), ram: s.ram.max(if s.generation > 0 { 64 } else { 16 }), drives: s.drives, fm: s.fm, japanese_keys: main.japanese_keys() }
    }

    /// Off and on again. What's in the slots and drives stays, and so do saved games.
    pub fn power_cycle(&mut self) {
        let old = &mut self.board;
        let carts = [old.slots[0].cart.clone(), old.slots[1].cart.clone()];
        let mut b = Self::board(&self.library, self.setup, carts);
        for n in 0..2 {
            if old.slots[n].mapper().is_some_and(|m| m.keeps()) {
                (b.saves[n], b.save_writes[n]) = (std::mem::take(&mut old.saves[n]), old.save_writes[n]);
            }
            b.fdc.drives[n].disc = old.fdc.drives[n].disc.clone();
        }
        b.clock.kept = old.clock.kept;
        b.clock.set(self.today);
        b.set_keys(self.keys);
        b.tape.insert(old.tape.tape.clone());
        b.tape_sound = old.tape_sound;
        b.sound.muted = old.sound.muted;
        b.vdp.hidden = old.vdp.hidden;
        b.vdp.log_changes = old.vdp.log_changes;
        (b.printed, b.printed_total) = (std::mem::take(&mut old.printed), old.printed_total);
        self.board = b;
        self.typist = Typist::default();
        self.cpu = Z80::default();
        self.cpu.reset();
    }
    /// The reset button.
    pub fn reset(&mut self) {
        self.board.reset();
        self.typist = Typist::default();
        self.cpu.reset();
    }

    pub fn insert_cart(&mut self, n: usize, c: Option<Arc<Cart>>) {
        self.board.insert(n, c);
    }
    pub fn insert_disc(&mut self, n: usize, d: Option<Arc<Disc>>) {
        self.board.fdc.insert(n, d);
    }
    pub fn insert_tape(&mut self, t: Option<Arc<Tape>>) {
        self.board.tape.insert(t);
    }

    pub fn seconds(&self) -> f64 {
        self.board.now as f64 / HZ as f64
    }
    /// It's stopped for good, or gone where there's no program to run.
    pub fn crashed(&self) -> bool {
        self.cpu.halted && !self.cpu.iff1 || !self.board.is_memory(self.pc())
    }
    /// Waiting on something slow that nobody would mind hurrying: a tape, a disc, or typing.
    pub fn is_loading(&self) -> bool {
        let b = &self.board;
        b.tape.running() || b.fdc.active(b.now) || self.is_typing()
    }

    // MARK: Running

    /// One instruction, or an interrupt.
    #[inline(always)]
    pub fn step(&mut self) {
        self.cpu.step(&mut self.board);
        if self.board.vdp.frame_ready {
            self.end_frame();
        }
    }
    /// Whatever's done once a frame. (`frame_ready` stays for whoever wants to stop there.)
    fn end_frame(&mut self) {
        if self.board.vdp.frame_number & 3 == 0 {
            // (So that nothing lazy gets too far behind.)
            self.board.settle();
        }
        // (A first MSX has no clock, and its included disc ROM would sooner be told the date than get on. It can do without.)
        let f = self.board.vdp.frame_number;
        if f < 1200 && f & 15 == 0 && self.typist.waiting.is_empty() && !self.board.roms.own && self.setup.generation == 0 && self.asked_date() {
            self.fill_buffer(&[13]);
        }
        self.type_on();
    }

    /// Runs until `target`, in clocks since it was switched on, or until a frame finishes.
    pub fn run(&mut self, target: u64) -> Stop {
        while self.board.now < target {
            self.cpu.step(&mut self.board);
            if self.board.vdp.frame_ready {
                self.end_frame();
                self.board.vdp.frame_ready = false;
                return Stop::Frame;
            }
        }
        Stop::Done
    }

    /// Brings everything up to now, so the sound's all there to be taken.
    pub fn settle(&mut self) {
        self.board.settle();
    }
    /// Makes the picture be as it is this moment, for when it's stopped partway down one.
    pub fn compose(&mut self) {
        self.board.settle();
        self.board.vdp.compose();
    }
    pub fn take_audio(&mut self, into: &mut Vec<i16>) {
        into.append(&mut self.board.sound.output);
    }

    // MARK: Keys and typing

    /// What's pressed, and plugged in.
    pub fn input(&mut self, k: Keys) {
        self.keys = k;
        self.press();
        // (A mouse's movement is only told once.)
        for i in [14, 15, 18, 19] {
            self.keys[i] = 0;
        }
    }
    pub fn keys(&self) -> Keys {
        self.keys
    }
    fn press(&mut self) {
        let mut k = self.keys;
        self.typist.held.iter().filter(|h| **h != 0xFF && self.typist.by_hand).for_each(|h| keys::press(&mut k, *h, true));
        self.board.set_keys(k);
    }

    /// Types some text, when it's got through what it already has.
    pub fn type_text(&mut self, t: &str) {
        self.typist.waiting.extend(t.chars().filter(|c| *c != '\r').map(|c| c as u32));
    }
    pub fn is_typing(&self) -> bool {
        !self.typist.waiting.is_empty() || self.typist.wait > 0
    }
    pub fn stop_typing(&mut self) {
        self.typist = Typist::default();
        self.press();
    }

    fn word(&self, a: u16) -> u16 {
        self.board.peek16(a) as u16 | (self.board.peek16(a + 1) as u16) << 8
    }
    /// The BIOS's own buffer of keys: whether it's there, and whether there's anything in it.
    fn buffer(&self) -> Option<bool> {
        let (put, get) = (self.word(0xF3F8), self.word(0xF3FA));
        let there = |a: u16| (0xFBF0..0xFC18).contains(&a);
        (there(put) && there(get)).then_some(put == get)
    }
    /// BASIC's waiting to be told what to do.
    pub fn ready(&self) -> bool {
        let t = &self.board;
        let y = t.peek16(0xF3DC) as usize;
        if self.buffer() != Some(true) || self.word(0xF41C) != 0xFFFF || y < 2 || t.peek16(0xF3DD) != 1 {
            return false;
        }
        self.screen_text().get(y - 2).is_some_and(|l| l.trim() == "Ok")
    }
    /// A Disk BASIC on a machine without a clock asks what the date is, before anything else.
    fn asked_date(&self) -> bool {
        let y = self.board.peek16(0xF3DC) as usize;
        self.buffer() == Some(true) && y > 0 && self.screen_text().get(y - 1).is_some_and(|l| l.to_lowercase().contains("date"))
    }

    fn type_on(&mut self) {
        if self.typist.wait > 0 {
            self.typist.wait -= 1;
            return;
        }
        let Some(next) = self.typist.waiting.front().and_then(|c| char::from_u32(*c)) else {
            if self.typist.by_hand {
                self.stop_typing();
            }
            return;
        };
        match next {
            PAUSE => {
                self.typist.waiting.pop_front();
                self.typist.wait = 30;
                return;
            }
            READY => {
                self.typist.patience += 1;
                if self.typist.patience % 8 != 0 {
                    return;
                }
                if self.ready() {
                    self.typist.waiting.pop_front();
                    self.typist.patience = 0;
                } else if self.typist.patience > 60 * 60 {
                    // (Something else has the machine, so it isn't for that.)
                    self.stop_typing();
                } else if self.asked_date() {
                    self.fill_buffer(&[13]);
                    self.typist.wait = 30;
                }
                return;
            }
            _ => {}
        }
        if !self.typist.by_hand {
            // (BASIC throws away what it's sent before it's first ready.)
            if self.board.now < 12 * HZ && self.board.roms.has_basic() && self.board.slots.iter().all(|s| s.cart.is_none()) && !self.typist.begun {
                // (Nor is the first time it says so always the last.)
                self.typist.patience = if self.ready() { self.typist.patience + 1 } else { 0 };
                if self.typist.patience < 20 {
                    return;
                }
            }
            self.typist.begun = true;
            match self.buffer() {
                Some(true) => {
                    self.typist.patience = 0;
                    let japanese = self.board.roms.japanese();
                    let mut out: Vec<u8> = vec![];
                    // (Not all at once: it has room for forty, and it's as well to stop at the end of a line.)
                    while let Some(c) = self.typist.waiting.front().and_then(|c| char::from_u32(*c)).filter(|c| !matches!(*c, PAUSE | READY) && out.len() < 30) {
                        self.typist.waiting.pop_front();
                        out.extend(keys::bytes(&c.to_string(), japanese));
                        if c == '\n' {
                            break;
                        }
                    }
                    self.fill_buffer(&out);
                    return;
                }
                // Something isn't taking them.
                _ if self.typist.patience < 90 => {
                    self.typist.patience += 1;
                    return;
                }
                _ => (self.typist.by_hand, self.typist.held) = (true, [0xFF; 3]),
            }
        }
        // A key down for three frames, then up for three.
        if self.typist.held[0] != 0xFF {
            self.typist.held = [0xFF; 3];
        } else {
            self.typist.waiting.pop_front();
            if let Some((k, with)) = keys::for_character(next, self.board.make.japanese_keys) {
                self.typist.held = [k, with.unwrap_or(0xFF), 0xFF];
            }
        }
        self.typist.wait = 2;
        self.press();
    }
    fn fill_buffer(&mut self, d: &[u8]) {
        let mut put = self.word(0xF3F8);
        for v in d {
            self.board.poke8(put as u32, *v);
            put = if put >= 0xFC17 { 0xFBF0 } else { put + 1 };
        }
        for (i, v) in put.to_le_bytes().into_iter().enumerate() {
            self.board.poke8(0xF3F8 + i as u32, v);
        }
    }

    /// What's on the screen, in the modes that have characters: one for each row.
    pub fn screen_text(&self) -> Vec<String> {
        let v = &self.board.vdp;
        let m = v.mode();
        let japanese = self.board.roms.japanese();
        let across = m.columns();
        if across == 0 {
            return vec![];
        }
        let rows = if v.height() == 212 && m.text() && across == 80 { 26 } else { 24 };
        let names = v.names() & if across == 80 { !0xFFF } else { !0x3FF };
        (0..rows).map(|y| (0..across).map(|x| keys::shown(v.vram[(names + y * across + x) % v.vram.len()], japanese)).collect::<String>().trim_end().to_string()).collect()
    }

    // MARK: Addresses

    /// Where an address is, whichever way it's been written: see `place`.
    pub fn physical(&self, a: u32) -> u32 {
        if a & place::PLACE == 0 && a < 0x1_0000 { self.board.physical(a as u16) } else { place::physical(a) }
    }
    /// Something the processor sees at an address now, by where it really is.
    pub fn place(&self, a: u16) -> u32 {
        place::at(self.board.physical(a), a)
    }
    /// Somewhere in memory, as the processor would find it: where it is now, or else where it'd be likely to go.
    pub fn locate(&self, p: u32) -> u32 {
        let p = place::physical(p);
        let a = (0..8u32).map(|i| (i << 13 | p & 0x1FFF) as u16).find(|a| self.board.physical(*a) == p);
        let low = p as u16;
        place::at(p, a.unwrap_or(match p {
            0..place::RAM => {
                let c = &self.board.slots[(p >> 22) as usize];
                if c.is_plain() { c.cart.as_ref().map_or(0x4000, |c| c.start).wrapping_add(low) } else { 0x4000 + (low & 0x7FFF) }
            }
            place::RAM..place::MAIN if p - place::RAM < 0x1_0000 => low & 0x3FFF | (3 - (low >> 14)) << 14,
            place::RAM..place::MAIN => 0x8000 | low & 0x3FFF,
            place::MAIN..place::DISK => low,
            place::DISK..place::KANJI => 0x4000 | low & 0x3FFF,
            0xD0_0000..place::VRAM => 0x8000 | low & 0x1FFF,
            _ => low,
        }))
    }
    pub fn pc(&self) -> u32 {
        self.place(self.cpu.pc)
    }

    // MARK: Save states

    fn sync(&mut self, s: &mut State) {
        self.cpu.sync(s);
        self.board.sync(s);
        self.typist.sync(s);
        self.keys.sync(s);
    }
    fn ids(&self) -> [u32; 3] {
        let marks: Vec<u8> = self.board.roms.marks().iter().flat_map(|m| m.to_le_bytes()).collect();
        let c = |n: usize| self.board.slots[n].cart.as_ref().map_or(0, |c| c.id ^ (c.mapper as u32) << 8);
        [cart::crc(&marks), c(0), c(1)]
    }
    /// What sort of machine it is, which a state only fits if it was the same.
    fn shape(&self) -> [u32; 5] {
        let m = &self.board.make;
        [m.generation as u32, m.pal as u32, m.ram as u32, m.drives as u32, m.fm as u32]
    }

    /// Everything but the ROMs, and what's on discs and tapes.
    pub fn save_state(&mut self) -> Vec<u8> {
        let mut s = State::saver();
        s.bytes(&mut MAGIC.clone());
        self.ids().sync(&mut s);
        self.shape().sync(&mut s);
        self.sync(&mut s);
        s.finish()
    }

    /// Goes back to a saved state. If it can't, the machine's as it was.
    pub fn load_state(&mut self, data: &[u8]) -> Result<(), String> {
        let mut magic = [0u8; 8];
        let mut ids = [0u32; 3];
        let mut shape = [0u32; 5];
        let mut s = State::loader(data);
        s.bytes(&mut magic);
        ids.sync(&mut s);
        shape.sync(&mut s);
        if &magic != MAGIC {
            return Err(if magic[..7] == MAGIC[..7] { "This state is from a different version of MacMSX.".into() } else { "This isn’t a MacMSX state.".into() });
        }
        let mine = self.ids();
        if ids[1..] != mine[1..] {
            return Err("This state was saved with different cartridges in.".into());
        }
        if shape != self.shape() {
            return Err("This state was saved with a different machine: check which MSX it is, its memory, its drives, and whether it has MSX-MUSIC.".into());
        }
        if ids[0] != mine[0] {
            return Err("This state was saved with different ROMs.".into());
        }
        let before = self.save_state();
        self.sync(&mut s);
        if !s.complete() {
            let mut b = State::loader(&before[HEAD..]);
            self.sync(&mut b);
            return Err("This state is damaged.".into());
        }
        Ok(())
    }
}
