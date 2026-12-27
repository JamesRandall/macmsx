//! Everything the processor's plugged into: what's in each slot, what's at
//! each port, and how long it all takes. Time's counted in the processor's
//! clocks, of 3.58 MHz.

use crate::cart::{Cart, Mapper, Seen as Bank, Slot};
use crate::clock::Clock;
use crate::fdc::{Fdc, Wiring};
use crate::keys::{Keys, NO_KEYS};
use crate::pads::Port;
use crate::place::{self, CARTS, DISK, KANJI, MAIN, MUSIC, NOTHING, RAM, SAVES, SUB, VRAM};
use crate::psg::Scc;
use crate::roms::Set;
use crate::sound::Sound;
use crate::state::{State, Sync};
use crate::tape::Deck;
use crate::vdp::{Kind, Vdp};
use crate::z80;
use std::sync::Arc;

pub const HZ: u64 = 3_579_545;

/// A stretch of memory the debugger's interested in (by the processor's addresses, or by where it is with `PLACE` on it), or ports from `place::PORT`.
pub struct Watch {
    pub id: u32,
    pub from: u32,
    pub length: u32,
    pub read: bool,
    pub write: bool,
}
/// Something that touched it.
pub struct Seen {
    pub id: u32,
    pub address: u32,
    pub was: u8,
    pub value: u8,
    pub write: bool,
}

/// How a machine's made up.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Make {
    /// 0 an MSX1, 1 an MSX2, 2 an MSX2+.
    pub generation: u8,
    /// Only an MSX1 is one or the other: the rest are told which to be.
    pub pal: bool,
    /// K of memory.
    pub ram: usize,
    pub drives: u8,
    /// There's MSX-MUSIC inside.
    pub fm: bool,
    pub japanese_keys: bool,
}

// What's said about each eighth of the addresses, over where it is.
const WRITE: u32 = 1 << 31;
/// Something other than memory might answer when it's read, or listen when it's written to.
const HOOK_R: u32 = 1 << 30;
const HOOK_W: u32 = 1 << 29;

pub struct Board {
    pub make: Make,
    pub roms: Set,
    /// The ones that are part of the machine, where `place` has them from `MAIN`.
    system: Vec<u8>,
    pub ram: Vec<u8>,
    pub slots: [Slot; 2],
    /// The cartridges' own memory, and whether anything's been written to it.
    pub saves: [Vec<u8>; 2],
    pub save_writes: [u32; 2],

    /// Which slot each quarter of the addresses is from; and which part of the last, if it has parts.
    pub primary: u8,
    pub secondary: u8,
    /// Which 16K of memory's in each quarter.
    pub mapper: [u8; 4],
    map: [u32; 8],
    mask: [u16; 8],

    pub vdp: Vdp,
    pub sound: Sound,
    pub clock: Clock,
    pub fdc: Fdc,
    pub tape: Deck,
    pub ports: [Port; 2],
    pub keys: Keys,
    pub now: u64,
    /// The PPI's port C: the row of keys, the tape's motor, what's going to it, the caps light and the click.
    pub ppi: u8,
    ppi_mode: u8,
    kanji: [u32; 2],
    reset_status: u8,
    strobe: bool,
    print: u8,

    // Not the machine's.
    pub printed: Vec<u8>,
    pub printed_total: u64,
    /// Tapes can be heard.
    pub tape_sound: bool,
    pub watches: Vec<Watch>,
    pub seen: Vec<Seen>,
}

impl Board {
    pub fn new(roms: Set, make: Make, carts: [Option<Arc<Cart>>; 2]) -> Board {
        let kind = [Kind::Tms9918a, Kind::V9938, Kind::V9958][make.generation as usize];
        let mut system = vec![0xFF; 0x8_0000];
        let mut put = |at: u32, d: &[u8]| system[(at - MAIN) as usize..][..d.len()].copy_from_slice(d);
        if let Some(r) = &roms.main {
            put(MAIN, &r.data[..0x8000]);
        }
        if let Some(d) = &roms.logo {
            put(MAIN + 0x8000, d);
        }
        if let Some(r) = &roms.sub {
            put(SUB, &r.data[..r.data.len().min(0xC000)]);
        }
        if let Some(r) = &roms.driver {
            put(SUB + 0x4000, &r.data[..r.data.len().min(0x8000)]);
        }
        if let Some(r) = &roms.disk {
            put(DISK, &r.data[..0x4000]);
        }
        if let Some(r) = &roms.music {
            // (From a cartridge, its first bank's the one that's wanted.)
            put(MUSIC, &r.data[..0x4000]);
        }
        if let Some(r) = &roms.kanji {
            put(KANJI, &r.data);
        }
        let wiring = roms.disk.as_ref().and_then(|d| d.wiring).unwrap_or(Wiring::National);
        let mut b = Board {
            system, ram: vec![0; make.ram * 1024], slots: [Slot::default(), Slot::default()], saves: [vec![], vec![]], save_writes: [0; 2],
            primary: 0, secondary: 0, mapper: [3, 2, 1, 0], map: [NOTHING; 8], mask: [0x1FFF; 8],
            vdp: Vdp::new(kind, make.pal, if make.generation == 0 { 0x4000 } else { 0x2_0000 }), sound: Sound::new(make.fm), clock: Clock::default(), fdc: Fdc::new(make.drives, wiring), tape: Deck::default(),
            ports: [Port::new(crate::pads::JOYSTICK), Port::new(crate::pads::JOYSTICK)], keys: NO_KEYS, now: 0, ppi: 0x50, ppi_mode: 0x9B, kanji: [0, 0x2_0000], reset_status: 0xFF, strobe: true, print: 0,
            printed: vec![], printed_total: 0, tape_sound: true, watches: vec![], seen: vec![], make, roms,
        };
        // (Memory comes on with a pattern in it, which some programs' random numbers rely on.)
        b.ram.iter_mut().enumerate().for_each(|(i, v)| *v = if (i >> 7 ^ i) & 1 == 0 { 0 } else { 0xFF });
        let [x, y] = carts;
        b.insert(0, x);
        b.insert(1, y);
        b
    }

    /// Puts a cartridge in, or takes one out. (With the machine off, if it's to start.)
    pub fn insert(&mut self, n: usize, cart: Option<Arc<Cart>>) {
        let m = cart.as_ref().map(|c| c.mapper);
        self.saves[n] = vec![if m == Some(Mapper::SoundCartridge) { 0 } else { 0xFF }; m.map_or(0, |m| m.memory())];
        self.save_writes[n] = 0;
        self.slots[n] = Slot::new(cart);
        self.sound.scc[n] = matches!(m, Some(Mapper::KonamiScc | Mapper::SoundCartridge)).then(Scc::default);
        self.sound.sample = 0x80;
        self.sound.fitted = self.make.fm || self.slots.iter().any(|s| s.mapper() == Some(Mapper::FmPac));
        self.remap();
    }

    /// The reset button. Memory's as it was.
    pub fn reset(&mut self) {
        self.vdp.reset();
        self.slots.iter_mut().for_each(|s| s.reset());
        (self.primary, self.secondary, self.mapper) = (0, 0, [3, 2, 1, 0]);
        (self.ppi, self.ppi_mode) = (0x50, 0x9B);
        for (r, v) in [(7, 0xB8), (8, 0), (9, 0), (10, 0)] {
            self.sound.psg.selected = r;
            self.sound.write_psg(self.now, v);
        }
        for r in 0..0x39 {
            self.sound.write_fm(self.now, 0, r);
            self.sound.write_fm(self.now, 1, 0);
        }
        self.sound.scc.iter_mut().flatten().for_each(|s| *s = Scc::default());
        self.sound.click = false;
        self.sound.sample = 0x80;
        self.fdc.reset();
        self.tape.set_motor(self.now, false);
        self.remap();
    }

    pub fn generation(&self) -> u8 {
        self.make.generation
    }
    pub fn refresh_rate(&self) -> f64 {
        HZ as f64 / 228.0 / self.vdp.lines() as f64
    }
    /// The fourth slot's in four parts, which it is if there's more in it than memory.
    pub fn expanded(&self) -> bool {
        self.make.generation > 0 || self.make.drives > 0 || self.make.fm
    }
    /// Which part of the last slot the memory's in.
    pub fn memory_part(&self) -> u8 {
        if self.make.generation > 0 { 2 } else { 0 }
    }
    pub fn has_mapper(&self) -> bool {
        self.make.ram >= 128 || self.make.generation > 0 && self.make.ram >= 64
    }

    // MARK: Time

    #[inline(always)]
    fn pass(&mut self, t: u64) {
        self.now += t;
        if self.now >= self.vdp.event {
            self.vdp.run(self.now);
        }
    }
    /// Brings everything up to now.
    pub fn settle(&mut self) {
        self.vdp.run(self.now);
        self.sound.run(self.now);
        if self.tape.motor {
            self.tape.run(self.now);
        }
        if self.fdc.moving() {
            self.fdc.run(self.now);
        }
    }

    // MARK: Memory

    /// Which slot, and which part of it, an address is in.
    pub fn slot(&self, a: u16) -> (u8, Option<u8>) {
        let q = a >> 14 << 1;
        let s = self.primary >> q & 3;
        (s, (s == 3 && self.expanded()).then(|| self.secondary >> q & 3))
    }

    /// Works out what's at every address.
    pub fn remap(&mut self) {
        let parts = self.expanded();
        for i in 0..8 {
            let q = i >> 1;
            let s = self.primary >> (q * 2) & 3;
            let nothing = NOTHING + i as u32 * 0x2000;
            let (mut e, mut mask) = (nothing, 0x1FFF);
            match s {
                0 => {
                    if i < 4 || i < 6 && self.roms.logo.is_some() {
                        e = MAIN + i as u32 * 0x2000;
                    }
                }
                1 | 2 => {
                    let n = s as usize - 1;
                    (e, mask) = self.cart_page(n, i);
                }
                _ => match if parts { Some(self.secondary >> (q * 2) & 3) } else { None } {
                    None => e = self.memory_page(i),
                    Some(p) if p == self.memory_part() => e = self.memory_page(i),
                    Some(0) if i < 2 && self.roms.sub.is_some() || i < 6 && (self.roms.driver.is_some() || self.roms.sub.as_ref().is_some_and(|s| s.data.len() > 0x4000)) => e = SUB + i as u32 * 0x2000,
                    // (An MSX1's music's where an MSX2's memory is.)
                    Some(p) if p == if self.make.generation > 0 { 1 } else { 2 } && self.make.fm && matches!(i, 2 | 3) => e = MUSIC + (i as u32 & 1) * 0x2000,
                    Some(p) if p == if self.make.generation > 0 { 3 } else { 1 } && self.make.drives > 0 => {
                        if matches!(i, 2 | 3) {
                            e = DISK + (i as u32 & 1) * 0x2000;
                        }
                        if i == 3 || i == 5 && self.fdc.wiring == Wiring::Philips {
                            e |= HOOK_R | HOOK_W;
                        }
                    }
                    _ => {}
                },
            }
            (self.map[i], self.mask[i]) = (e, mask);
        }
    }
    fn memory_page(&self, i: usize) -> u32 {
        let half = (i as u32 & 1) * 0x2000;
        let q = i >> 1;
        if self.has_mapper() {
            let n = self.ram.len() >> 14;
            return RAM + ((self.mapper[q] as usize & (n - 1)) << 14) as u32 + half | WRITE;
        }
        // (16K's at the top, and 32K's the top half. They're numbered as if it was all there.)
        if (3 - q) * 0x4000 >= self.ram.len() { NOTHING + i as u32 * 0x2000 } else { RAM + ((3 - q) << 14) as u32 + half | WRITE }
    }
    fn cart_page(&self, n: usize, i: usize) -> (u32, u16) {
        let s = &self.slots[n];
        let mut mask = 0x1FFF;
        let mut e = match s.at(i) {
            Bank::Nothing => NOTHING + i as u32 * 0x2000,
            Bank::Rom(at) => CARTS[n] + at as u32,
            Bank::Memory(at, w) => {
                mask = (s.repeats().clamp(1, 0x2000) - 1) as u16;
                SAVES[n] + at as u32 | if w { WRITE } else { 0 }
            }
        };
        if !s.is_plain() {
            e |= HOOK_W;
        }
        if s.chip().is_some_and(|a| a as usize >> 13 == i) || s.mapper() == Some(Mapper::FmPac) && i == 3 {
            e |= HOOK_R;
        }
        (e, mask)
    }

    /// Where an address is among everything there could be: see `place`.
    #[inline(always)]
    pub fn physical(&self, a: u16) -> u32 {
        let i = a as usize >> 13;
        self.map[i] & 0xFF_FFFF | (a & self.mask[i]) as u32
    }

    #[inline(always)]
    fn load(&self, p: u32) -> u8 {
        let p = p as usize;
        match p >> 22 {
            2 => self.ram.get(p & 0x3F_FFFF).copied().unwrap_or(0xFF),
            0 => self.slots[0].cart.as_ref().and_then(|c| c.rom.get(p)).copied().unwrap_or(0xFF),
            1 => self.slots[1].cart.as_ref().and_then(|c| c.rom.get(p & 0x3F_FFFF)).copied().unwrap_or(0xFF),
            _ => match p >> 20 & 3 {
                0 => self.system.get(p & 0xF_FFFF).copied().unwrap_or(0xFF),
                1 => self.saves[p >> 19 & 1].get(p & 0x7_FFFF).copied().unwrap_or(0xFF),
                2 => self.vdp.vram.get(p & 0xF_FFFF).copied().unwrap_or(0xFF),
                _ => 0xFF,
            },
        }
    }
    #[inline(always)]
    fn parted(&self) -> bool {
        self.primary >= 0xC0 && self.expanded()
    }
    #[inline(always)]
    fn load_at(&mut self, a: u16) -> u8 {
        let i = a as usize >> 13;
        let e = self.map[i];
        if e & HOOK_R != 0 {
            if let Some(v) = self.hooked(a, true) {
                return v;
            }
        }
        if a == 0xFFFF && self.parted() {
            return !self.secondary;
        }
        self.load(e & 0xFF_FFFF | (a & self.mask[i]) as u32)
    }
    /// Something that isn't memory, if it answers here. (`really` is whether it's the processor asking: some of them notice.)
    fn hooked(&mut self, a: u16, really: bool) -> Option<u8> {
        let s = self.primary >> (a >> 14 << 1) & 3;
        if s == 3 {
            if self.fdc.wiring.covers(a) {
                return Some(if really { self.fdc.read(self.now, a) } else { self.fdc.peek(self.now, a) });
            }
            return None;
        }
        let n = s as usize - 1;
        let s = &self.slots[n];
        if s.mapper() == Some(Mapper::FmPac) {
            return match a { 0x7FF6 => Some(s.mode), 0x7FF7 => Some(s.banks[0] as u8), _ => None };
        }
        let at = s.chip()?;
        if a < at || a >= at + 0x800 || a >= 0xBFFE {
            return None;
        }
        if really {
            self.sound.run(self.now);
        }
        self.sound.scc[n].as_ref().map(|c| c.read(a as u8))
    }

    #[inline(always)]
    fn store(&mut self, a: u16, v: u8) {
        let i = a as usize >> 13;
        let e = self.map[i];
        if a == 0xFFFF && self.parted() {
            if self.secondary != v {
                self.secondary = v;
                self.remap();
            }
            return;
        }
        if e & WRITE != 0 {
            let p = (e & 0xFF_FFFF | (a & self.mask[i]) as u32) as usize;
            if p >> 22 == 2 {
                self.ram[p & 0x3F_FFFF] = v;
            } else {
                self.save(p >> 19 & 1, p & 0x7_FFFF, v);
            }
        }
        if e & HOOK_W != 0 {
            self.listen(a, v);
        }
        if a == 0 {
            // (Super Lode Runner's board only looks at the address, and not at whether it's the one being talked to.)
            for n in 0..2 {
                if self.slots[n].mapper() == Some(Mapper::SuperLodeRunner) {
                    self.slots[n].banks[0] = v as u16;
                    self.remap();
                }
            }
        }
    }
    fn save(&mut self, n: usize, at: usize, v: u8) {
        if let Some(b) = self.saves[n].get_mut(at) {
            *b = v;
            self.save_writes[n] = self.save_writes[n].wrapping_add(1).max(1);
        }
    }
    /// A write to a slot with more in it than memory.
    fn listen(&mut self, a: u16, v: u8) {
        let s = self.primary >> (a >> 14 << 1) & 3;
        if s == 3 {
            if self.fdc.wiring.covers(a) {
                self.fdc.write(self.now, a, v);
            }
            return;
        }
        let n = s as usize - 1;
        let Some(m) = self.slots[n].mapper() else { return };
        match m {
            Mapper::Majutsushi if (0x5000..0x6000).contains(&a) => self.sample(v),
            Mapper::Synthesizer if a & 0xC010 == 0x4000 => self.sample(v),
            Mapper::FmPac if a == 0x7FF4 || a == 0x7FF5 => {
                self.sound.write_fm(self.now, a as u8 & 1, v);
            }
            Mapper::GameMaster2 if a >= 0xB000 && a < 0xC000 && self.slots[n].banks[3] & 0x10 != 0 => {
                let at = (self.slots[n].banks[3] as usize & 0x20) << 7 | a as usize & 0xFFF;
                self.save(n, at, v);
            }
            _ => {}
        }
        if let Some(at) = self.slots[n].chip() {
            if a >= at && a < at + 0x800 && a < 0xBFFE {
                self.sound.write_scc(self.now, n, a as u8, v);
            }
        }
        if self.slots[n].write(a, v) {
            if m == Mapper::SoundCartridge {
                let plus = self.slots[n].mode & 0x20 != 0;
                if self.sound.scc[n].as_ref().is_some_and(|c| c.plus != plus) {
                    self.sound.run(self.now);
                    self.sound.scc[n].as_mut().unwrap().plus = plus;
                }
            }
            self.remap();
        }
    }
    fn sample(&mut self, v: u8) {
        self.sound.run(self.now);
        self.sound.sample = v;
    }

    // MARK: Ports

    fn read_port(&mut self, port: u8) -> u8 {
        match port {
            0x98 => self.vdp.read_data(self.now),
            0x99 => self.vdp.read_status(self.now),
            0xA2 if self.sound.psg.selected == 14 => {
                if self.tape.motor {
                    self.tape.run(self.now);
                    self.tape.heard += 1;
                    if self.tape_sound {
                        self.hear(if !self.tape.running() { 0 } else if self.tape.level { 64 } else { -64 });
                    }
                }
                self.peek_port(port)
            }
            0xB5 if self.make.generation > 0 => self.clock.read(self.now),
            0xD9 | 0xDB => {
                let v = self.peek_port(port);
                let k = &mut self.kanji[(port == 0xDB) as usize];
                *k = *k & !31 | *k + 1 & 31;
                v
            }
            _ => self.peek_port(port),
        }
    }
    fn hear(&mut self, v: i8) {
        if self.sound.tape != v {
            self.sound.run(self.now);
            self.sound.tape = v;
        }
    }
    /// The ports as they are, without anything noticing.
    pub fn peek_port(&self, port: u8) -> u8 {
        match port {
            // (A printer's always ready.)
            0x90 => 0xFC,
            0x98 => self.vdp.buffer,
            0x99 => self.vdp.status(if self.vdp.is_old() { 0 } else { self.vdp.regs[15] }),
            0xA2 => match self.sound.psg.selected {
                14 => {
                    let b = self.sound.psg.regs[15];
                    let n = (b >> 6 & 1) as usize;
                    self.ports[n].lines(b >> (n * 2) & 3) | (self.make.japanese_keys as u8) << 6 | (self.tape.level as u8) << 7
                }
                r => self.sound.psg.regs[r as usize & 15],
            },
            0xA8 => self.primary,
            0xA9 => match self.ppi as usize & 15 { r @ 0..=10 => !self.keys[r], _ => 0xFF },
            0xAA => self.ppi,
            0xAB => self.ppi_mode,
            0xB5 if self.make.generation > 0 => self.clock.peek(),
            0xD9 | 0xDB => {
                let (i, k) = ((port == 0xDB) as usize, &self.roms.kanji);
                if self.make.generation == 0 || k.as_ref().is_none_or(|k| k.data.len() <= i * 0x2_0000) { 0xFF } else { self.system[(KANJI - MAIN + self.kanji[i]) as usize] }
            }
            0xF4 if self.make.generation == 2 => self.reset_status,
            0xFC..=0xFF if self.has_mapper() => self.mapper[port as usize & 3] | !((self.ram.len() >> 14) - 1) as u8,
            _ => 0xFF,
        }
    }
    fn write_port(&mut self, port: u8, v: u8) {
        match port {
            0x7C | 0x7D => {
                if self.make.fm || self.slots.iter().any(|s| s.mapper() == Some(Mapper::FmPac) && s.mode & 1 != 0) {
                    self.sound.write_fm(self.now, port & 1, v);
                }
            }
            0x90 => {
                let high = v & 1 != 0;
                if self.strobe && !high {
                    self.printed.push(self.print);
                    self.printed_total += 1;
                    if self.printed.len() > 1 << 20 {
                        self.printed.drain(..1 << 19);
                    }
                }
                self.strobe = high;
            }
            0x91 => self.print = v,
            0x98 => self.vdp.write_data(self.now, v),
            0x99 => self.vdp.write_control(self.now, v),
            0x9A if self.make.generation > 0 => self.vdp.write_palette(self.now, v),
            0x9B if self.make.generation > 0 => self.vdp.write_indirect(self.now, v),
            0xA0 => self.sound.psg.selected = v & 15,
            0xA1 => {
                self.sound.write_psg(self.now, v);
                if self.sound.psg.selected == 15 {
                    self.ports[0].drive(self.now, v & 0x10 != 0);
                    self.ports[1].drive(self.now, v & 0x20 != 0);
                }
            }
            0xA8 => {
                if self.primary != v {
                    self.primary = v;
                    self.remap();
                }
            }
            0xAA => self.set_ppi(v),
            0xAB => {
                if v & 0x80 == 0 {
                    let bit = 1 << (v >> 1 & 7);
                    self.set_ppi(if v & 1 != 0 { self.ppi | bit } else { self.ppi & !bit });
                } else {
                    self.ppi_mode = v;
                    self.set_ppi(0);
                    self.primary = 0;
                    self.remap();
                }
            }
            0xB4 => self.clock.address = v & 15,
            0xB5 => self.clock.write(self.now, v),
            0xD8 => self.kanji[0] = self.kanji[0] & 0x1_F800 | (v as u32 & 63) << 5,
            0xD9 => self.kanji[0] = self.kanji[0] & 0x7E0 | (v as u32 & 63) << 11,
            0xDA => self.kanji[1] = self.kanji[1] & 0x3_F800 | (v as u32 & 63) << 5,
            0xDB => self.kanji[1] = self.kanji[1] & 0x2_07E0 | (v as u32 & 63) << 11,
            0xF4 => self.reset_status = v | 0x7F,
            0xFC..=0xFF => {
                self.mapper[port as usize & 3] = v;
                if self.has_mapper() {
                    self.remap();
                }
            }
            _ => {}
        }
    }
    fn set_ppi(&mut self, v: u8) {
        let was = std::mem::replace(&mut self.ppi, v);
        let changed = was ^ v;
        if changed & 0x10 != 0 {
            self.tape.set_motor(self.now, v & 0x10 == 0);
            if v & 0x10 != 0 {
                self.hear(0);
            }
        }
        if changed & 0x20 != 0 {
            self.tape.write(self.now, v & 0x20 != 0);
            if self.tape_sound && self.tape.motor {
                self.hear(if v & 0x20 != 0 { 64 } else { -64 });
            }
        }
        if changed & 0x80 != 0 {
            self.sound.run(self.now);
            self.sound.click = v & 0x80 != 0;
        }
    }

    pub fn caps_light(&self) -> bool {
        self.ppi & 0x40 == 0
    }
    pub fn kana_light(&self) -> bool {
        self.make.japanese_keys && self.sound.psg.regs[15] & 0x80 == 0
    }

    /// What's pressed, and what's plugged in.
    pub fn set_keys(&mut self, k: Keys) {
        self.keys = k;
        for i in 0..2 {
            let [kind, buttons, dx, dy] = k[12 + i * 4..16 + i * 4].try_into().unwrap();
            let p = &mut self.ports[i];
            if p.kind != kind {
                *p = Port::new(kind.min(crate::pads::MOUSE));
            }
            p.buttons = buttons;
            p.moved = (p.moved.0.saturating_add(dx as i8 as i16), p.moved.1.saturating_add(dy as i8 as i16));
        }
    }

    // MARK: For debuggers

    /// (There can be code anywhere there's memory.)
    pub fn is_memory(&self, a: u32) -> bool {
        let p = place::physical(a) as usize;
        match p >> 22 {
            2 => (p & 0x3F_FFFF) < 0x1_0000.max(self.ram.len()) && self.ram.len() > p & 0x3F_FFFF,
            n @ (0 | 1) => self.slots[n].cart.as_ref().is_some_and(|c| (p & 0x3F_FFFF) < c.rom.len()),
            _ => match p >> 20 & 3 {
                0 => (p as u32) < MAIN + self.system.len() as u32,
                1 => (p & 0x7_FFFF) < self.saves[p >> 19 & 1].len(),
                2 => (p & 0xF_FFFF) < self.vdp.vram.len(),
                _ => false,
            },
        }
    }
    pub fn is_rom(&self, a: u32) -> bool {
        self.is_memory(a) && !matches!(place::physical(a) >> 20, 8..=11 | 13 | 14)
    }
    /// What's somewhere, in a word or two.
    pub fn what(&self, a: u32) -> &'static str {
        match place::physical(a) {
            0..0x40_0000 => "Cartridge 1",
            0x40_0000..RAM => "Cartridge 2",
            RAM..MAIN => "Memory",
            MAIN..0xC0_8000 => "BIOS",
            0xC0_8000..SUB => "Logo ROM",
            SUB..DISK => "Sub-ROM",
            DISK..MUSIC => "Disc ROM",
            MUSIC..KANJI => "MSX-MUSIC ROM",
            KANJI..0xD0_0000 => "Kanji",
            0xD0_0000..VRAM => "Cartridge’s memory",
            VRAM..NOTHING => "Video memory",
            _ => "Nothing",
        }
    }

    /// What the processor would read, without anything noticing.
    pub fn peek16(&self, a: u16) -> u8 {
        if a == 0xFFFF && self.parted() {
            return !self.secondary;
        }
        if self.map[a as usize >> 13] & HOOK_R != 0 {
            let s = self.primary >> (a >> 14 << 1) & 3;
            if s == 3 && self.fdc.wiring.covers(a) {
                return self.fdc.peek(self.now, a);
            }
            if let Some(n) = (s as usize).checked_sub(1).filter(|n| *n < 2) {
                if let (Some(at), Some(c)) = (self.slots[n].chip(), &self.sound.scc[n]) {
                    if a >= at && a < at + 0x800 && a < 0xBFFE {
                        return c.read(a as u8);
                    }
                }
            }
        }
        self.load(self.physical(a))
    }
    /// What's at a place, or at one of the processor's addresses.
    pub fn peek8(&self, a: u32) -> u8 {
        if a < 0x1_0000 {
            return self.peek16(a as u16);
        }
        let p = place::physical(a);
        if p >= place::PORT { self.peek_port(p as u8) } else { self.load(p) }
    }
    /// Puts a byte in memory, or in a ROM for as long as it's in.
    pub fn poke8(&mut self, a: u32, v: u8) -> bool {
        let p = if a < 0x1_0000 { self.physical(a as u16) } else { place::physical(a) };
        if !self.is_memory(p) {
            return false;
        }
        let i = p as usize;
        match p >> 22 {
            2 => self.ram[i & 0x3F_FFFF] = v,
            n @ (0 | 1) => {
                let c = Arc::make_mut(self.slots[n as usize].cart.as_mut().unwrap());
                c.rom[i & 0x3F_FFFF] = v;
            }
            _ => match p >> 20 & 3 {
                0 => self.system[i & 0xF_FFFF] = v,
                1 => self.save(i >> 19 & 1, i & 0x7_FFFF, v),
                _ => {
                    self.vdp.run(self.now);
                    self.vdp.vram[i & 0xF_FFFF] = v;
                    self.vdp.changed();
                }
            },
        }
        true
    }

    /// Tells the debugger about an access to something it's watching. Writes come here before they happen.
    #[cold]
    fn watch(&mut self, a: u32, l: u32, v: u8, write: bool) {
        for n in 0..self.watches.len() {
            let w = &self.watches[n];
            // (One on a plain address is for whatever's there; the others are for one thing, wherever it is.)
            let port = a >= place::PORT;
            let at = if port { a } else if w.from < 0x1_0000 { l } else { place::PLACE | a };
            if (if write { w.write } else { w.read }) && at.wrapping_sub(w.from) < w.length {
                let was = if port { v } else { self.load(a) };
                self.seen.push(Seen { id: w.id, address: if port { a } else { place::at(a, l as u16) }, was, value: v, write });
            }
        }
    }

    // MARK: Saved games

    /// What there is to keep of a cartridge's memory: nothing if it's never been written to, or hasn't a battery.
    pub fn saved(&self, n: usize) -> Vec<u8> {
        if self.save_writes[n] == 0 || !self.slots[n].mapper().is_some_and(|m| m.keeps()) { vec![] } else { self.saves[n].clone() }
    }
    pub fn load_saved(&mut self, n: usize, d: &[u8]) -> bool {
        if d.is_empty() || self.saves[n].is_empty() || !self.slots[n].mapper().is_some_and(|m| m.keeps()) {
            return false;
        }
        // (openMSX and others put a name on the front of an FM-PAC's.)
        let d = d.strip_prefix(b"PAC2 BACKUP DATA").unwrap_or(d);
        let k = d.len().min(self.saves[n].len());
        self.saves[n][..k].copy_from_slice(&d[..k]);
        self.save_writes[n] = self.save_writes[n].max(1);
        true
    }
}

impl z80::Bus for Board {
    #[inline(always)]
    fn fetch(&mut self, a: u16) -> u8 {
        // (An MSX makes it wait for one more than it needs to.)
        self.pass(5);
        self.load_at(a)
    }
    #[inline(always)]
    fn read(&mut self, a: u16) -> u8 {
        self.pass(3);
        let v = self.load_at(a);
        if !self.watches.is_empty() {
            self.watch(self.physical(a), a as u32, v, false);
        }
        v
    }
    #[inline(always)]
    fn write(&mut self, a: u16, v: u8) {
        self.pass(3);
        if !self.watches.is_empty() {
            self.watch(self.physical(a), a as u32, v, true);
        }
        self.store(a, v);
    }
    fn input(&mut self, port: u16) -> u8 {
        // (Whatever's asked looks as soon as it is, not when it's all over.)
        self.pass(1);
        let v = self.read_port(port as u8);
        self.pass(3);
        if !self.watches.is_empty() {
            let p = place::PORT | port as u32 & 0xFF;
            self.watch(p, p, v, false);
        }
        v
    }
    fn output(&mut self, port: u16, v: u8) {
        self.pass(1);
        if !self.watches.is_empty() {
            let p = place::PORT | port as u32 & 0xFF;
            self.watch(p, p, v, true);
        }
        self.write_port(port as u8, v);
        self.pass(3);
    }
    fn acknowledge(&mut self) -> u8 {
        self.pass(8);
        0xFF
    }
    #[inline(always)]
    fn idle(&mut self, t: u32) {
        self.pass(t as u64);
    }
    #[inline(always)]
    fn interrupting(&self) -> bool {
        self.vdp.irq()
    }
}

impl Sync for Board {
    fn sync(&mut self, s: &mut State) {
        s.bytes(&mut self.ram);
        for b in &mut self.saves {
            s.bytes(b);
        }
        self.save_writes.sync(s);
        self.slots.sync(s);
        self.primary.sync(s);
        self.secondary.sync(s);
        self.mapper.sync(s);
        self.vdp.sync(s);
        self.sound.sync(s);
        self.clock.sync(s);
        self.fdc.sync(s);
        self.tape.sync(s);
        self.ports.sync(s);
        self.keys.sync(s);
        self.now.sync(s);
        self.ppi.sync(s);
        self.ppi_mode.sync(s);
        self.kanji.sync(s);
        self.reset_status.sync(s);
        self.strobe.sync(s);
        self.print.sync(s);
        if s.loading() {
            self.kanji = [self.kanji[0] & 0x1_FFFF, self.kanji[1] & 0x1_FFFF | 0x2_0000];
            self.remap();
        }
    }
}
