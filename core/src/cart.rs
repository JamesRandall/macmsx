//! Cartridges: a ROM, what's on the board with it to choose which parts are
//! where, and what can be told about both from what's in it.

use crate::state::{State, Sync};
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mapper {
    /// Nothing: it's all there, from the address it says, and again wherever else there's room.
    Plain,
    /// The same, but starting at $0000, $4000 or $8000, and only there.
    Plain0000,
    Plain4000,
    Plain8000,
    Konami,
    /// And with their sound chip.
    KonamiScc,
    Ascii8,
    Ascii16,
    // With memory that's kept.
    Ascii8Save8,
    Ascii8Save2,
    Koei,
    Wizardry,
    Ascii16Save2,
    Ascii16Save8,
    GameMaster2,
    RType,
    CrossBlaim,
    HarryFox,
    // With a converter, to play samples.
    Majutsushi,
    Synthesizer,
    SuperLodeRunner,
    // Today's, for games bigger than anybody had then.
    Neo8,
    Neo16,
    Ascii16X,
    /// MSX-MUSIC in a cartridge, with somewhere to save games.
    FmPac,
    /// Konami's Sound Cartridge: 128K of memory, and the later sort of their chip.
    SoundCartridge,
}
use Mapper::*;
/// What they're called, to choose one; the byte each has in the list; and for people.
pub const MAPPERS: [(&str, Mapper, u8, &str); 26] = [
    ("plain", Plain, 4, "None"),
    ("plain0000", Plain0000, 3, "None, from $0000"),
    ("plain4000", Plain4000, 2, "None, from $4000"),
    ("plain8000", Plain8000, 1, "None, from $8000"),
    ("konami", Konami, 5, "Konami"),
    ("konamiscc", KonamiScc, 6, "Konami, with SCC"),
    ("ascii8", Ascii8, 7, "ASCII 8K"),
    ("ascii16", Ascii16, 8, "ASCII 16K"),
    ("ascii8sram8", Ascii8Save8, 9, "ASCII 8K, saving 8K"),
    ("ascii8sram2", Ascii8Save2, 10, "ASCII 8K, saving 2K"),
    ("koei", Koei, 11, "Koei, saving 32K"),
    ("wizardry", Wizardry, 12, "Wizardry, saving 8K"),
    ("ascii16sram2", Ascii16Save2, 13, "ASCII 16K, saving 2K"),
    ("ascii16sram8", Ascii16Save8, 14, "ASCII 16K, saving 8K"),
    ("gamemaster2", GameMaster2, 15, "Game Master 2, saving 8K"),
    ("rtype", RType, 16, "R-Type"),
    ("crossblaim", CrossBlaim, 17, "Cross Blaim"),
    ("harryfox", HarryFox, 18, "Harry Fox"),
    ("majutsushi", Majutsushi, 19, "Konami, with samples"),
    ("synthesizer", Synthesizer, 20, "Konami’s Synthesizer"),
    ("superloderunner", SuperLodeRunner, 21, "Super Lode Runner"),
    ("neo8", Neo8, 22, "NEO-8"),
    ("neo16", Neo16, 23, "NEO-16"),
    ("ascii16x", Ascii16X, 24, "ASCII 16-X"),
    ("fmpac", FmPac, 25, "FM-PAC, saving 8K"),
    ("soundcartridge", SoundCartridge, 26, "Sound Cartridge"),
];

impl Mapper {
    pub fn name(self) -> &'static str {
        MAPPERS.iter().find(|m| m.1 == self).unwrap().0
    }
    pub fn title(self) -> &'static str {
        MAPPERS.iter().find(|m| m.1 == self).unwrap().3
    }
    pub fn named(n: &str) -> Option<Mapper> {
        MAPPERS.iter().find(|m| m.0.eq_ignore_ascii_case(n)).map(|m| m.1)
    }
    /// How much memory's on the board.
    pub fn memory(self) -> usize {
        match self {
            Ascii8Save8 | Wizardry | Ascii16Save8 | GameMaster2 | FmPac => 0x2000,
            Ascii8Save2 | Ascii16Save2 => 0x800,
            Koei => 0x8000,
            SoundCartridge => 0x2_0000,
            _ => 0,
        }
    }
    /// And whether there's a battery to keep it.
    pub fn keeps(self) -> bool {
        self.memory() > 0 && self != SoundCartridge
    }
    fn plain(self) -> bool {
        matches!(self, Plain | Plain0000 | Plain4000 | Plain8000)
    }
}

#[derive(Clone)]
pub struct Cart {
    pub rom: Vec<u8>,
    pub title: String,
    pub mapper: Mapper,
    /// How it was decided: from the list, or by looking, or because somebody said.
    pub how: &'static str,
    /// The first address it's at, if it doesn't have a mapper.
    pub start: u16,
    pub id: u32,
    /// It has a header, so an MSX would start it; or has a BASIC program in it.
    pub starts: bool,
    pub basic: bool,
    /// How big its file was; and which mapper it'd have if nobody had said.
    pub size: usize,
    unasked: (Mapper, &'static str),
}

pub const BIGGEST: usize = 4 << 20;
/// What a list of ROMs says: six bytes of the SHA-1, and a mapper's number.
static KNOWN: &[u8] = include_bytes!("data/mappers.bin");

fn known(rom: &[u8]) -> Option<Mapper> {
    let h = sha1(rom);
    let n = KNOWN.len() / 7;
    let i = (0..n).collect::<Vec<_>>().partition_point(|i| KNOWN[i * 7..i * 7 + 6] < h[..6]);
    (i < n && KNOWN[i * 7..i * 7 + 6] == h[..6]).then(|| MAPPERS.iter().find(|m| m.2 == KNOWN[i * 7 + 6]).unwrap().1)
}

pub fn sha1(d: &[u8]) -> [u8; 20] {
    let mut h = [0x67452301u32, 0xEFCDAB89, 0x98BADCFE, 0x10325476, 0xC3D2E1F0];
    let mut m = d.to_vec();
    m.push(0x80);
    m.resize((m.len() + 8).next_multiple_of(64) - 8, 0);
    m.extend((d.len() as u64 * 8).to_be_bytes());
    for c in m.chunks_exact(64) {
        let mut w = [0u32; 80];
        for i in 0..80 {
            w[i] = if i < 16 { u32::from_be_bytes([c[i * 4], c[i * 4 + 1], c[i * 4 + 2], c[i * 4 + 3]]) } else { (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1) };
        }
        let [mut a, mut b, mut c, mut d, mut e] = h;
        for (i, w) in w.iter().enumerate() {
            let (f, k) = match i / 20 { 0 => (b & c | !b & d, 0x5A827999), 1 => (b ^ c ^ d, 0x6ED9EBA1), 2 => (b & c | b & d | c & d, 0x8F1BBCDC), _ => (b ^ c ^ d, 0xCA62C1D6u32) };
            let t = a.rotate_left(5).wrapping_add(f).wrapping_add(e).wrapping_add(k).wrapping_add(*w);
            (e, d, c, b, a) = (d, c, b.rotate_left(30), a, t);
        }
        for (h, v) in h.iter_mut().zip([a, b, c, d, e]) {
            *h = h.wrapping_add(v);
        }
    }
    let mut out = [0; 20];
    out.chunks_exact_mut(4).zip(h).for_each(|(o, h)| o.copy_from_slice(&h.to_be_bytes()));
    out
}

pub fn crc(d: &[u8]) -> u32 {
    let mut c = flate2::Crc::new();
    c.update(d);
    c.sum()
}

fn header(d: &[u8], at: usize) -> bool {
    d.get(at..at + 2) == Some(b"AB")
}
fn word(d: &[u8], at: usize) -> u16 {
    d.get(at..at + 2).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]))
}

/// The mapper a big one probably has, by the addresses it writes to: those are where each kind listens.
fn guess(rom: &[u8]) -> Mapper {
    if rom.windows(8).any(|w| w == b"PAC2OPLL" || w == b"APRLOPLL") && rom.len() <= 0x1_0000 {
        return FmPac;
    }
    let (mut scc, mut konami, mut eight, mut sixteen) = (0, 0, 0, 0);
    for w in rom.windows(3).filter(|w| w[0] == 0x32) {
        match u16::from_le_bytes([w[1], w[2]]) {
            0x5000 | 0x9000 | 0xB000 => scc += 1,
            0x4000 | 0x8000 | 0xA000 => konami += 1,
            0x6800 | 0x7800 => eight += 1,
            0x6000 => (konami, eight, sixteen) = (konami + 1, eight + 1, sixteen + 1),
            0x7000 => (scc, eight, sixteen) = (scc + 1, eight + 1, sixteen + 1),
            0x77FF => sixteen += 1,
            _ => {}
        }
    }
    // (The two of ASCII's share addresses, so one that never uses the other two is probably the simpler.)
    let best = [(eight - 1, Ascii8), (sixteen, Ascii16), (konami, Konami), (scc, KonamiScc)].into_iter().filter(|b| b.0 > 0).max_by_key(|b| b.0);
    best.map_or(if rom.len() & 0x3FFF == 0 { Ascii16 } else { Ascii8 }, |b| b.1)
}

/// Where one without a mapper goes: at the address its header's own addresses are in.
fn place(rom: &[u8]) -> u16 {
    let mut votes = [0; 3];
    for at in [0, 0x4000] {
        if header(rom, at) {
            for a in (1..5).map(|i| word(rom, at + i * 2)).filter(|a| *a != 0) {
                let page = (a as usize >> 14).wrapping_sub(at >> 14);
                if page < 3 {
                    votes[page] += 1;
                }
            }
        }
    }
    match votes {
        [a, b, c] if b > 0 && b >= a && b >= c => 0x4000,
        [a, _, c] if a > 0 && a >= c => 0,
        [_, _, c] if c > 0 => 0x8000,
        _ if rom.len() > 0x8000 => 0,
        _ => 0x4000,
    }
}

impl Cart {
    pub fn new(d: &[u8], title: &str, mapper: Option<Mapper>) -> Result<Cart, String> {
        if d.is_empty() {
            return Err("That cartridge’s file is empty.".into());
        }
        if d.len() > BIGGEST {
            return Err("That’s too big to be a cartridge.".into());
        }
        let unasked = match known(d) {
            Some(m) => (m, "known"),
            _ if d.len() > 0x1_0000 || d.len() > 0x8000 && !header(d, 0x4000) && !(d.len() == 0xC000 && header(d, 0)) || d.windows(8).any(|w| w == b"PAC2OPLL") => (guess(d), "guessed"),
            _ => (Plain, "guessed"),
        };
        let (m, how) = mapper.map_or(unasked, |m| (m, "chosen"));
        let start = match m { Plain0000 => 0, Plain4000 => 0x4000, Plain8000 => 0x8000, _ => place(d) };
        let at = if start == 0 && header(d, 0x4000) { 0x4000 } else { 0 };
        let mut rom = d.to_vec();
        rom.resize(d.len().next_multiple_of(0x2000), 0xFF);
        Ok(Cart { title: title.into(), mapper: m, how, start, id: crc(d), starts: header(d, at), basic: header(d, at) && word(d, at + 2) == 0 && word(d, at + 8) != 0, size: d.len(), unasked, rom })
    }
    /// The same, with another mapper: or whichever it'd have had.
    pub fn with(&self, mapper: Option<Mapper>) -> Cart {
        let mut c = self.clone();
        (c.mapper, c.how) = mapper.map_or(self.unasked, |m| (m, "chosen"));
        c.start = match c.mapper { Plain0000 => 0, Plain4000 => 0x4000, Plain8000 => 0x8000, _ => place(&c.rom) };
        c
    }
    /// What was in its file.
    pub fn file(&self) -> &[u8] {
        &self.rom[..self.size]
    }
    pub fn sound() -> Cart {
        Cart { size: 0, unasked: (SoundCartridge, "chosen"), rom: vec![], title: "Sound Cartridge".into(), mapper: SoundCartridge, how: "chosen", start: 0x4000, id: 0x5CC1, starts: false, basic: false }
    }
}

/// What's seen in eight kilobytes of a slot.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Seen {
    Nothing,
    /// From here in the ROM.
    Rom(usize),
    /// Or its memory, and whether it can be written to.
    Memory(usize, bool),
}

/// A cartridge slot, and how what's in it is set.
#[derive(Clone, Default)]
pub struct Slot {
    pub cart: Option<Arc<Cart>>,
    pub banks: [u16; 6],
    /// Whatever else it has to know: the Sound Cartridge's mode, and whether an FM-PAC's memory is out.
    pub mode: u8,
    pub keys: [u8; 2],
}

impl Slot {
    pub fn new(cart: Option<Arc<Cart>>) -> Slot {
        let mut s = Slot { cart, ..Slot::default() };
        s.reset();
        s
    }
    pub fn mapper(&self) -> Option<Mapper> {
        self.cart.as_ref().map(|c| c.mapper)
    }
    /// How they're set when it's switched on.
    pub fn reset(&mut self) {
        (self.mode, self.keys) = (0, [0; 2]);
        self.banks = match self.mapper() {
            Some(Konami | KonamiScc | Majutsushi | SoundCartridge | GameMaster2) => [0, 1, 2, 3, 0, 0],
            Some(Synthesizer | CrossBlaim | HarryFox) => [0, 1, 0, 0, 0, 0],
            Some(RType) => [0x17, 0, 0, 0, 0, 0],
            _ => [0; 6],
        };
    }
    /// The Konami chip's showing, and where: $9800 or $B800.
    pub fn chip(&self) -> Option<u16> {
        match self.mapper()? {
            KonamiScc => (self.banks[2] & 0x3F == 0x3F).then_some(0x9800),
            SoundCartridge if self.mode & 0x20 != 0 => (self.banks[3] & 0x80 != 0).then_some(0xB800),
            SoundCartridge => (self.banks[2] & 0x3F == 0x3F).then_some(0x9800),
            _ => None,
        }
    }
    /// Which parts of the Sound Cartridge can be written to, as memory.
    fn memory_at(&self, region: usize) -> bool {
        self.mode & 0x10 != 0 || match region { 0 => self.mode & 1 != 0, 1 => self.mode & 2 != 0, 2 => self.mode & 0x24 == 0x24, _ => false }
    }

    /// What's at the `i`th eight kilobytes.
    pub fn at(&self, i: usize) -> Seen {
        let Some(c) = &self.cart else { return Seen::Nothing };
        let n = c.rom.len() / 0x2000;
        let rom = |b: usize| {
            if n == 0 {
                return Seen::Nothing;
            }
            // (Sizes that aren't a power of two repeat as if they'd been padded to one.)
            let b = b & (n.next_power_of_two() - 1);
            if b < n { Seen::Rom(b * 0x2000) } else { Seen::Nothing }
        };
        let r = |i: usize| self.banks[i] as usize;
        let half = i & 1;
        let middle = (2..6).contains(&i);
        match c.mapper {
            Plain => {
                let from = c.start as usize / 0x2000;
                rom((i + 8 - from) & 7)
            }
            Plain0000 | Plain4000 | Plain8000 => {
                let from = c.start as usize / 0x2000;
                if i >= from && i - from < n { rom(i - from) } else { Seen::Nothing }
            }
            Konami | Majutsushi | KonamiScc => match i {
                2..=5 => rom(r(i - 2)),
                // (It doesn't look at the top address line but one, so it's all there twice.)
                0 | 1 => rom(r(i + 2)),
                _ => rom(r(i - 6)),
            },
            Ascii8 if middle => rom(r(i - 2)),
            Ascii16 if middle => rom(r(i / 2 - 1) * 2 + half),
            Ascii8Save8 | Ascii8Save2 | Koei | Wizardry if middle => {
                let b = r(i - 2);
                let bit = if c.mapper == Wizardry { 0x80 } else { n.next_power_of_two().max(1) };
                let there = i >= 4 || i == 2 && c.mapper == Koei;
                if b & bit != 0 && there { Seen::Memory((b & (c.mapper.memory().div_ceil(0x2000) - 1)) * 0x2000, true) } else { rom(b) }
            }
            Ascii16Save2 | Ascii16Save8 if middle => {
                let b = r(i / 2 - 1);
                if b == 0x10 { Seen::Memory(0, i >= 4) } else { rom(b * 2 + half) }
            }
            GameMaster2 if middle => {
                let b = r(i - 2);
                if b & 0x10 != 0 && i > 2 { Seen::Memory((b & 0x20) << 7, false) } else { rom(b & 15) }
            }
            RType if middle => rom(r(i / 2 - 1) * 2 + half),
            CrossBlaim | HarryFox | Synthesizer if middle => rom(r(i / 2 - 1) * 2 + half),
            SuperLodeRunner if matches!(i, 4 | 5) => rom(r(0) * 2 + half),
            Neo8 if i < 6 => rom(r(i)),
            Neo16 if i < 6 => rom(r(i / 2) * 2 + half),
            Ascii16X => rom(r(i / 2 & 1 ^ 1) * 2 + half),
            FmPac if matches!(i, 2 | 3) => match self.keys == [0x4D, 0x69] { true if i == 2 => Seen::Memory(0, true), true => Seen::Nothing, _ => rom((r(0) & 3) * 2 + half) },
            SoundCartridge if middle => Seen::Memory((r(i - 2) & 15) * 0x2000, self.memory_at(i - 2)),
            _ => Seen::Nothing,
        }
    }

    /// A write to it: which might be to whatever chooses the banks. Whether that's changed what's where.
    pub fn write(&mut self, a: u16, v: u8) -> bool {
        let Some(m) = self.mapper() else { return false };
        let before = (self.banks, self.mode, self.keys);
        let v16 = v as u16;
        match (m, a) {
            // (The first of Konami's never moves.)
            (Konami | Majutsushi, 0x6000..0xC000) => self.banks[(a as usize >> 13) - 2] = v16,
            (KonamiScc, 0x5000..0xC000) if a & 0x1800 == 0x1000 => self.banks[(a as usize >> 13) - 2] = v16,
            (SoundCartridge, 0xBFFE | 0xBFFF) => self.mode = v,
            (SoundCartridge, 0x5000..0xC000) if a & 0x1800 == 0x1000 && !self.memory_at((a as usize >> 13) - 2) => self.banks[(a as usize >> 13) - 2] = v16,
            (Ascii8 | Ascii8Save8 | Ascii8Save2 | Koei | Wizardry, 0x6000..0x8000) => self.banks[a as usize >> 11 & 3] = v16,
            (Ascii16 | Ascii16Save2 | Ascii16Save8, 0x6000..0x8000) if a & 0x800 == 0 => self.banks[a as usize >> 12 & 1] = v16,
            (GameMaster2, 0x6000..0xB000) if a & 0x1000 == 0 => self.banks[(a as usize >> 13) - 2] = v16,
            (RType, 0x7000..0x8000) => self.banks[1] = v16 & if v & 0x10 != 0 { 0x17 } else { 0x1F },
            (CrossBlaim, 0x4045) => self.banks[1] = v16 & 3,
            (HarryFox, 0x6000..0x7000) => self.banks[0] = (v16 & 1) * 2,
            (HarryFox, 0x7000..0x8000) => self.banks[1] = (v16 & 1) * 2 + 1,
            (Neo8, _) if a >> 11 & 7 >= 2 => self.wide((a as usize >> 11 & 7) - 2, a, v),
            (Neo16, _) if a >> 11 & 7 >= 2 && a & 0x800 == 0 => self.wide((a as usize >> 12 & 3) - 1, a, v),
            (Ascii16X, _) if a & 0x2000 != 0 => self.banks[a as usize >> 12 & 1] = a & 0xF00 | v16,
            (FmPac, 0x7FF7) => self.banks[0] = v16 & 3,
            (FmPac, 0x7FF6) => self.mode = v & 0x11,
            (FmPac, 0x5FFE | 0x5FFF) => self.keys[a as usize & 1] = v,
            _ => {}
        }
        (self.banks, self.mode, self.keys) != before
    }
    fn wide(&mut self, i: usize, a: u16, v: u8) {
        let b = self.banks[i];
        self.banks[i] = if a & 1 == 0 { b & 0xFF00 | v as u16 } else { b & 0xFF | (v as u16 & 63) << 8 };
    }
    /// How many bytes its memory repeats after.
    pub fn repeats(&self) -> usize {
        self.mapper().map_or(0, |m| match m { GameMaster2 => 0x1000, m => m.memory().min(0x2000) })
    }
    pub fn is_plain(&self) -> bool {
        self.mapper().is_none_or(|m| m.plain())
    }
}

impl Sync for Slot {
    fn sync(&mut self, s: &mut State) {
        self.banks.sync(s);
        self.mode.sync(s);
        self.keys.sync(s);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes() {
        assert_eq!(sha1(b"abc")[..6], [0xA9, 0x99, 0x3E, 0x36, 0x47, 0x06]);
        assert!(KNOWN.len() % 7 == 0 && KNOWN.chunks(7).zip(KNOWN.chunks(7).skip(1)).all(|(a, b)| a[..6] < b[..6]));
        assert!(KNOWN.chunks(7).all(|k| MAPPERS.iter().any(|m| m.2 == k[6])));
    }

    /// A ROM of so many 8K banks, each full of its own number.
    fn numbered(n: usize, m: Mapper) -> Slot {
        let rom: Vec<u8> = (0..n * 0x2000).map(|i| (i / 0x2000) as u8).collect();
        Slot::new(Some(Arc::new(Cart::new(&rom, "", Some(m)).unwrap())))
    }
    fn banks(s: &Slot) -> Vec<i32> {
        (2..6).map(|i| match s.at(i) { Seen::Rom(a) => a as i32 / 0x2000, Seen::Memory(..) => -2, Seen::Nothing => -1 }).collect()
    }

    #[test]
    fn mappers() {
        let mut s = numbered(16, Konami);
        assert_eq!(banks(&s), [0, 1, 2, 3]);
        assert!(!s.write(0x4000, 5) && s.write(0x6000, 5) && s.write(0xA000, 0x1F));
        assert_eq!(banks(&s), [0, 5, 2, 15]);
        let mut s = numbered(64, KonamiScc);
        s.write(0x5000, 9);
        s.write(0x9000, 0x3F);
        s.write(0xB7FF, 7);
        assert_eq!((banks(&s), s.chip()), (vec![9, 1, 63, 7], Some(0x9800)));
        assert!(!s.write(0x9800, 1));
        let mut s = numbered(16, Ascii8Save8);
        for (a, v) in [(0x6000, 1), (0x6800, 2), (0x7000, 0x10), (0x7800, 4)] {
            s.write(a, v);
        }
        assert_eq!((banks(&s), s.at(4)), (vec![1, 2, -2, 4], Seen::Memory(0, true)));
        let mut s = numbered(16, Ascii16);
        s.write(0x6000, 1);
        s.write(0x77FF, 3);
        assert_eq!(banks(&s), [2, 3, 6, 7]);
        let mut s = numbered(48, RType);
        s.write(0x7000, 0x1E);
        assert_eq!(banks(&s), [46, 47, 44, 45]);
        let mut s = numbered(16, GameMaster2);
        s.write(0xA000, 0x30);
        s.write(0x6000, 7);
        assert_eq!((banks(&s), s.at(5)), (vec![0, 7, 2, -2], Seen::Memory(0x1000, false)));
        let mut s = numbered(256, Ascii16X);
        s.write(0x6100, 0x02);
        assert_eq!(banks(&s), [4, 5, 0, 1]);
        s.write(0x7000, 0x05);
        assert_eq!(banks(&s), [4, 5, 10, 11]);
        let mut s = numbered(512, Neo8);
        s.write(0x6801, 1);
        s.write(0x6800, 2);
        assert_eq!(s.at(3), Seen::Rom(0x102 * 0x2000));
    }

    #[test]
    fn places() {
        let mut d = vec![0u8; 0x4000];
        d[..4].copy_from_slice(&[0x41, 0x42, 0x10, 0x40]);
        let c = Cart::new(&d, "", None).unwrap();
        assert_eq!((c.start, c.starts, c.mapper), (0x4000, true, Plain));
        (d[2], d[3], d[8], d[9]) = (0, 0, 0x10, 0x80);
        let c = Cart::new(&d, "", None).unwrap();
        assert_eq!((c.start, c.basic), (0x8000, true));
        let mut d = vec![0u8; 0x8000];
        d[0x4000..0x4004].copy_from_slice(&[0x41, 0x42, 0x10, 0x40]);
        assert_eq!(Cart::new(&d, "", None).unwrap().start, 0);
        // One that writes to where a mapper listens.
        let mut d = vec![0u8; 0x2_0000];
        d[..4].copy_from_slice(&[0x41, 0x42, 0x10, 0x40]);
        for (i, a) in [0x50u8, 0x70, 0x90, 0xB0].into_iter().enumerate() {
            d[0x10 + i * 3..0x13 + i * 3].copy_from_slice(&[0x32, 0, a]);
        }
        assert_eq!(Cart::new(&d, "", None).unwrap().mapper, KonamiScc);
    }
}
