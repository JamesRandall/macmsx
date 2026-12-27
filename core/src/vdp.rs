//! The video chip: Texas Instruments' TMS9918A as the first MSX had it, and
//! Yamaha's V9938 and V9958, which grew out of it.
//!
//! Its time's counted in ticks of 21.5 MHz: six to one of the processor's
//! clocks, four to a dot (two, in the modes with 512 across), and 1368 to a
//! line. Nothing's worked out until something's about to change what would
//! be, or until there's an interrupt to give; and then everything up to that
//! moment is done in the order it happens: eight dots of the picture at a
//! time, each byte the command engine moves, and each the processor asks for.
//!
//! Memory's shared by taking turns. When the processor and the command
//! engine get theirs is from measurements of the real chips by Wouter
//! Vermaelen, Joost Damad and others, published with openMSX.

use crate::state::{State, Sync};
use crate::sync_fields;
use std::sync::OnceLock;

/// Ticks in one of the processor's clocks, and in a line.
pub const TICKS: u64 = 6;
pub const LINE: u64 = 1368;
/// How much of the picture's kept, borders and all: dots of the finest sort, and lines.
pub const WIDTH: usize = 568;
pub const ROWS: usize = 240;
/// Where the left border starts along a line, and the picture inside it.
const BORDER: u64 = 202;
const PICTURE: u64 = 258;
/// How long after its flags the chip gets round to interrupting (as measured: see core/tests/vdp.rs).
const F_LAG: u64 = 29;
const H_LAG: u64 = 22;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Tms9918a,
    V9938,
    V9958,
}
impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Tms9918a => "TMS9918A",
            Kind::V9938 => "V9938",
            Kind::V9958 => "V9958",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mode {
    Text1,
    Text2,
    Multicolour,
    Graphic1,
    Graphic2,
    Graphic3,
    Graphic4,
    Graphic5,
    Graphic6,
    Graphic7,
    /// Bits that nobody meant to be set together.
    Nonsense,
}
use Mode::*;
impl Mode {
    pub fn name(self) -> &'static str {
        match self {
            Text1 => "Text, 40 across",
            Text2 => "Text, 80 across",
            Multicolour => "Multicolour",
            Graphic1 => "Graphic 1",
            Graphic2 => "Graphic 2",
            Graphic3 => "Graphic 3",
            Graphic4 => "Graphic 4",
            Graphic5 => "Graphic 5",
            Graphic6 => "Graphic 6",
            Graphic7 => "Graphic 7",
            Nonsense => "None of them",
        }
    }
    /// What BASIC's SCREEN calls it.
    pub fn screen(self) -> Option<u8> {
        Some(match self { Text1 | Text2 => 0, Graphic1 => 1, Graphic2 => 2, Multicolour => 3, Graphic3 => 4, Graphic4 => 5, Graphic5 => 6, Graphic6 => 7, Graphic7 => 8, Nonsense => return None })
    }
    pub fn text(self) -> bool {
        matches!(self, Text1 | Text2)
    }
    pub fn bitmap(self) -> bool {
        matches!(self, Graphic4 | Graphic5 | Graphic6 | Graphic7)
    }
    /// Its bytes alternate between the two halves of memory.
    pub fn planar(self) -> bool {
        matches!(self, Graphic6 | Graphic7)
    }
    /// How many dots there are to a byte.
    pub fn dots(self) -> u16 {
        match self { Graphic5 => 4, Graphic7 => 1, _ => 2 }
    }
    pub fn across(self) -> u16 {
        if matches!(self, Graphic5 | Graphic6 | Text2) { 512 } else { 256 }
    }
    /// How many characters there are, in the modes that have them.
    pub fn columns(self) -> usize {
        match self { Text1 => 40, Text2 => 80, Graphic1 | Graphic2 | Graphic3 => 32, _ => 0 }
    }
}

// Status register 0.
pub const F: u8 = 0x80;
pub const TOO_MANY: u8 = 0x40;
pub const COLLISION: u8 = 0x20;

const fn rgba(rgb: u32) -> u32 {
    0xFF00_0000 | (rgb & 0xFF) << 16 | rgb & 0xFF00 | rgb >> 16 & 0xFF
}
/// The first chip's colours, as an actual one's come out.
const OLD: [u32; 16] = [
    0x000000, 0x000000, 0x21C842, 0x5EDC78, 0x5455ED, 0x7D76FC, 0xD4524D, 0x42EBF5, 0xFC5554, 0xFF7978, 0xD4C154, 0xE6CE80, 0x21B03B, 0xC95BBA, 0xCCCCCC, 0xFFFFFF,
];
/// What the others start with: green, red and blue, three bits of each, as $GRB.
pub const PALETTE: [u16; 16] = [0x000, 0x000, 0x611, 0x733, 0x117, 0x327, 0x151, 0x627, 0x171, 0x373, 0x661, 0x664, 0x411, 0x265, 0x555, 0x777];
/// And what sprites have in Graphic 7, whatever the palette's set to.
const FIXED: [u16; 16] = [0x000, 0x002, 0x030, 0x032, 0x300, 0x302, 0x330, 0x332, 0x472, 0x007, 0x070, 0x077, 0x700, 0x707, 0x770, 0x777];

fn grb(c: u16) -> u32 {
    let l = |v: u16| ((v & 7) as u32 * 255 + 3) / 7;
    rgba(l(c >> 4) << 16 | l(c >> 8) << 8 | l(c))
}
fn rgb5(r: i32, g: i32, b: i32) -> u32 {
    let l = |v: i32| (v.clamp(0, 31) as u32 * 255 + 15) / 31;
    rgba(l(r) << 16 | l(g) << 8 | l(b))
}
/// Graphic 7's bytes: three bits of green, three of red and two of blue.
pub fn grb332(v: u8) -> u32 {
    grb((v as u16 >> 5) << 8 | (v as u16 >> 2 & 7) << 4 | [0, 2, 4, 7][v as usize & 3])
}

// MARK: Whose turn it is

/// How the picture uses memory, and so when there's room for anybody else.
#[derive(Clone, Copy)]
enum Turns {
    Off,
    Bitmap,
    BitmapSprites,
    Characters,
    Text,
    OldOff,
    OldText,
    OldMulticolour,
    OldGraphic,
}
type Table = Box<[[u16; LINE as usize]; 9]>;

/// For each tick in a line, how long it is until the next turn.
fn turns() -> &'static Table {
    static T: OnceLock<Table> = OnceLock::new();
    T.get_or_init(|| {
        let mut off: Vec<u16> = (0..=120).step_by(8).chain((164..1300).step_by(8)).collect();
        // (Memory needs refreshing.)
        off.retain(|t| *t < 284 || (t - 284) % 128 != 0 || *t > 1180);
        off.retain(|t| ![1236, 1244, 1252, 1260].contains(t));
        off.extend([1300, 1308, 1316, 1324, 1334, 1344, 1352, 1360]);
        let bitmap = vec![
            6, 14, 22, 30, 38, 46, 54, 62, 70, 78, 86, 94, 102, 110, 118, 162, 170, 182, 188, 214, 220, 246, 252, 278, 310, 316, 342, 348, 374, 380, 406, 438, 444, 470, 476, 502, 508, 534, 566, 572, 598, 604, 630, 636, 662, 694, 700, 726,
            732, 758, 764, 790, 822, 828, 854, 860, 886, 892, 918, 950, 956, 982, 988, 1014, 1020, 1046, 1078, 1084, 1110, 1116, 1142, 1148, 1174, 1206, 1212, 1266, 1274, 1282, 1290, 1298, 1306, 1314, 1322, 1332, 1342, 1350, 1358, 1366,
        ];
        let middle = [188, 220, 252, 316, 348, 380, 444, 476, 508, 572, 604, 636, 700, 732, 764, 828, 860, 892, 956, 988, 1020, 1084, 1116, 1148, 1212];
        let sprites = [&[28, 92, 162, 170][..], &middle, &[1264, 1330]].concat();
        let characters = [&[32, 96, 166, 174][..], &middle, &[1268, 1334]].concat();
        let text: Vec<u16> = (2..=66).step_by(8).chain((166..=222).step_by(8)).chain((312..=1176).step_by(96)).chain((1206..=1310).step_by(8)).chain([1318, 1326, 1336, 1346, 1354, 1362]).collect();
        let old = |v: &mut Vec<u16>, step: usize| v.extend((164..1200).step_by(step).map(|t| t as u16));
        let edges = [4u16, 12, 20, 28, 116, 124, 132, 140, 1236, 1244, 1364];
        let (mut old_text, mut old_multi) = (edges.to_vec(), edges.to_vec());
        old(&mut old_text, 24);
        old(&mut old_multi, 32);
        let old_graphic = vec![4, 12, 20, 28, 116, 124, 132, 140, 220, 348, 476, 604, 732, 860, 988, 1116, 1236, 1244, 1364];
        let lists = [off, bitmap, sprites, characters, text, (4..1368).step_by(8).collect(), old_text, old_multi, old_graphic];
        let mut out: Table = Box::new([[0; LINE as usize]; 9]);
        for (l, o) in lists.into_iter().zip(out.iter_mut()) {
            let mut l = l;
            l.sort();
            for (t, o) in o.iter_mut().enumerate() {
                let at = l.iter().copied().find(|s| *s as usize >= t).unwrap_or(l[0] + LINE as u16);
                *o = at - t as u16;
            }
        }
        out
    })
}

/// Something the processor's asked for, that hasn't had its turn.
#[derive(Clone, Default)]
struct Request {
    on: bool,
    at: u64,
    write: bool,
    value: u8,
}
sync_fields!(Request { on, at, write, value });

// MARK: Commands

/// What the command engine's doing. Its registers are 32 to 46 of the chip's.
#[derive(Clone, Default)]
pub struct Engine {
    pub on: bool,
    /// When its next turn is: never, if it's waiting for the processor.
    at: u64,
    pub op: u8,
    phase: u8,
    /// Where it's got to.
    sx: u16,
    dx: u16,
    left: u16,
    /// What each line goes back to, in dots or bytes.
    width: u16,
    height: u16,
    slope: u16,
    source: u8,
    under: u8,
    /// There's a byte to be had, or room for one.
    ready: bool,
    pub found: bool,
    pub border: u16,
    pub colour: u8,
    pub count: u64,
}
sync_fields!(Engine { on, at, op, phase, sx, dx, left, width, height, slope, source, under, ready, found, border, colour, count });

pub const COMMANDS: [&str; 16] = ["STOP", "STOP", "STOP", "STOP", "POINT", "PSET", "SRCH", "LINE", "LMMV", "LMMM", "LMCM", "LMMC", "HMMV", "HMMM", "YMMM", "HMMC"];

const NEVER: u64 = u64::MAX;

fn logic(op: u8, s: u8, d: u8) -> u8 {
    if op & 8 != 0 && s == 0 {
        return d;
    }
    match op & 7 {
        0 => s,
        1 => s & d,
        2 => s | d,
        3 => s ^ d,
        4 => !s,
        _ => d,
    }
}

// MARK: The chip

#[derive(Clone, Default)]
pub struct Frame {
    pub width: usize,
    /// Twice as many, if it's interlaced.
    pub height: usize,
    /// RGBA, red first in memory.
    pub pixels: Vec<u32>,
}

/// A write to the chip, for the picture log: registers from `MEMORY` aren't registers.
#[derive(Clone, Copy)]
pub struct Change {
    pub line: u16,
    pub dot: u16,
    pub register: u16,
    pub address: u32,
    pub value: u16,
}
pub const MEMORY: u16 = 0x40;
pub const COLOUR: u16 = 0x41;
/// The most there's room for in a frame's log.
const MOST: usize = 40_000;

/// No sprite's dot.
const NONE: u8 = 0xFF;

#[derive(Clone)]
pub struct Vdp {
    pub kind: Kind,
    /// The first chip came in one sort or the other: the rest are told.
    old_pal: bool,
    pub vram: Vec<u8>,
    pub regs: [u8; 64],
    pub palette: [u16; 16],
    /// Status register 0, and the other flags.
    pub flags: u8,
    frame_irq: bool,
    line_irq: bool,
    pub collided: (u16, u16),
    odd: bool,

    // The processor's side.
    pub pointer: u16,
    /// The first of two bytes to the register port, or the palette's.
    first: u8,
    pub half: bool,
    colour_first: u8,
    colour_half: bool,
    pub buffer: u8,
    request: Request,
    pub engine: Engine,

    pub line: u16,
    pub line_start: u64,
    step: u8,
    now: u64,
    /// When something next happens that the processor could notice, in its own clocks.
    pub event: u64,
    /// The picture's lines are being drawn, and this one's which.
    inside: bool,
    lit: bool,
    pub row: u8,
    blink: bool,
    blinks: u16,
    /// The frame's interrupt won't be coming: its flag was read just as it was about to be set.
    missed: bool,
    /// Nor will the line's.
    skipped: bool,
    f_at: u64,
    h_at: u64,
    sprites: Vec<u8>,
    any: bool,

    colours: [u32; 16],
    rows: Vec<u32>,
    pub frame: Frame,
    pub frame_number: u64,
    pub frame_ready: bool,

    // Not the machine's.
    /// Bit 0 the background, bit 1 the sprites.
    pub hidden: u8,
    pub log_changes: bool,
    changes: Vec<Change>,
    pub last_changes: Vec<Change>,
}

impl Vdp {
    pub fn new(kind: Kind, pal: bool, size: usize) -> Vdp {
        let mut v = Vdp {
            kind, old_pal: pal, vram: vec![0; size], regs: [0; 64], palette: PALETTE, flags: 0, frame_irq: false, line_irq: false, collided: (0, 0), odd: false,
            pointer: 0, first: 0, half: false, colour_first: 0, colour_half: false, buffer: 0, request: Request::default(), engine: Engine::default(),
            line: 0, line_start: 0, step: 0, now: 0, event: 0, inside: false, lit: false, row: 0, blink: false, blinks: 0, missed: false, skipped: false, f_at: 0, h_at: 0, sprites: vec![NONE; 256], any: false,
            colours: [0; 16], rows: vec![0xFF00_0000; WIDTH * ROWS * 2], frame: Frame::default(), frame_number: 0, frame_ready: false, hidden: 0, log_changes: false, changes: vec![], last_changes: vec![],
        };
        if pal && kind != Kind::Tms9918a {
            v.regs[9] = 2;
        }
        v.colour_all();
        v.show();
        v
    }
    /// The reset line: registers go, and memory stays.
    pub fn reset(&mut self) {
        let pal = self.pal();
        self.regs = [0; 64];
        if pal && self.kind != Kind::Tms9918a {
            self.regs[9] = 2;
        }
        self.palette = PALETTE;
        (self.flags, self.frame_irq, self.line_irq, self.half, self.colour_half) = (0, false, false, false, false);
        self.engine = Engine { count: self.engine.count, ..Engine::default() };
        self.request = Request::default();
        self.colour_all();
    }

    // MARK: What it's set to

    pub fn is_old(&self) -> bool {
        self.kind == Kind::Tms9918a
    }
    pub fn mode(&self) -> Mode {
        let r = &self.regs;
        let bits = r[1] >> 4 & 1 | (r[1] >> 3 & 1) << 1 | (r[0] >> 1 & 7) << 2;
        if self.is_old() {
            // (Two at once does something on this one: see `cell`.)
            return match bits & 7 { 0 => Graphic1, 1 | 5 => Text1, 2 | 6 => Multicolour, 4 => Graphic2, _ => Nonsense };
        }
        match bits {
            0 => Graphic1,
            1 => Text1,
            9 => Text2,
            2 => Multicolour,
            4 => Graphic2,
            8 => Graphic3,
            12 => Graphic4,
            16 => Graphic5,
            20 => Graphic6,
            28 => Graphic7,
            _ => Nonsense,
        }
    }
    /// The V9958's photographs: and whether some of the dots have the palette's colours.
    pub fn yjk(&self) -> (bool, bool) {
        let on = self.kind == Kind::V9958 && self.regs[25] & 8 != 0 && self.mode().planar();
        (on, on && self.regs[25] & 0x10 != 0)
    }
    /// What to call it, for people.
    pub fn mode_name(&self) -> String {
        let name = match self.mode().screen() {
            Some(8) if self.yjk().0 => format!("Screen {}, YJK", if self.yjk().1 { "10 and 11" } else { "12" }),
            Some(0) if self.mode() == Text2 => "Screen 0, 80 across".into(),
            Some(n) => format!("Screen {n}"),
            None => "No mode there is".into(),
        };
        if self.interlaced() { format!("{name}, interlaced") } else { name }
    }
    pub fn pal(&self) -> bool {
        if self.is_old() { self.old_pal } else { self.regs[9] & 2 != 0 }
    }
    pub fn lines(&self) -> u16 {
        if self.pal() { 313 } else { 262 }
    }
    /// How many lines the picture is.
    pub fn height(&self) -> u16 {
        if !self.is_old() && self.regs[9] & 0x80 != 0 { 212 } else { 192 }
    }
    pub fn interlaced(&self) -> bool {
        !self.is_old() && self.regs[9] & 8 != 0
    }
    pub fn on(&self) -> bool {
        self.regs[1] & 0x40 != 0
    }
    /// How far the picture's been moved from the middle of its border.
    pub fn moved(&self) -> (i32, i32) {
        if self.is_old() {
            return (0, 0);
        }
        let of = |v: u8| (v as i32 & 15 ^ 7) - 7;
        (of(self.regs[18]), of(self.regs[18] >> 4))
    }
    /// The line the picture starts on.
    pub fn first(&self) -> u16 {
        let top = if self.pal() { 43 } else { 16 } + if self.height() == 192 { 10 } else { 0 };
        (16 + top + self.moved().1) as u16
    }
    /// The first line there's room for in what's kept.
    fn window(&self) -> u16 {
        (if self.pal() { 59 } else { 32 }) - (ROWS as u16 - 212) / 2
    }
    /// Where the picture is in what's kept: left (in the finest dots), top, width, height.
    pub fn part(&self) -> (i32, i32, i32, i32) {
        (((PICTURE - BORDER) / 2) as i32 + self.moved().0 * 2 + if self.yjk().0 { 8 } else { 0 }, self.first() as i32 - self.window() as i32, 512, self.height() as i32)
    }
    pub fn vblank(&self) -> bool {
        !self.inside
    }
    fn size(&self) -> usize {
        self.vram.len() - 1
    }

    // Where its tables are, with a 1 in each bit that's given by what's looked for.
    pub fn names(&self) -> usize {
        match self.mode() {
            m if m.planar() => (self.regs[2] as usize & 0x3F) << 11 | 0x7FF,
            _ => (self.regs[2] as usize & 0x7F) << 10 | 0x3FF,
        }
    }
    pub fn patterns(&self) -> usize {
        (self.regs[4] as usize & 0x3F) << 11 | 0x7FF
    }
    pub fn colour_table(&self) -> usize {
        (self.regs[10] as usize & 7) << 14 | (self.regs[3] as usize) << 6 | 0x3F
    }
    pub fn attributes(&self) -> usize {
        (self.regs[11] as usize & 3) << 15 | (self.regs[5] as usize) << 7 | 0x7F
    }
    pub fn sprite_patterns(&self) -> usize {
        (self.regs[6] as usize & 0x3F) << 11 | 0x7FF
    }
    /// Sprites have a colour for every line, and there can be eight on one.
    pub fn sprite_mode(&self) -> u8 {
        match self.mode() { Text1 | Text2 | Nonsense => 0, Graphic1 | Graphic2 | Multicolour => 1, _ => 2 }
    }
    /// Somewhere in memory as the processor counts it in the mode it's in.
    pub fn real(&self, a: usize) -> usize {
        if self.mode().planar() { (a >> 1 & 0xFFFF | (a & 1) << 16) & self.size() } else { a & self.size() }
    }
    fn at(&self, a: usize) -> u8 {
        self.vram[a & self.size()]
    }

    // MARK: Colours

    fn colour_all(&mut self) {
        (0..16).for_each(|i| self.colour(i));
    }
    fn colour(&mut self, i: usize) {
        self.colours[i] = if self.is_old() { rgba(OLD[i]) } else { grb(self.palette[i]) };
    }
    /// One of its sixteen, as it's seen.
    pub fn seen(&self, i: usize) -> u32 {
        self.colours[i & 15]
    }
    /// What's behind the picture, and around it: for even dots, and odd.
    fn back(&self) -> [u32; 2] {
        let c = self.regs[7];
        match self.mode() {
            Graphic5 => [self.colours[c as usize >> 2 & 3], self.colours[c as usize & 3]],
            Graphic7 if !self.yjk().0 => [grb332(c); 2],
            _ => [self.colours[c as usize & 15]; 2],
        }
    }
    pub fn backdrop(&self) -> u32 {
        self.back()[0]
    }

    // MARK: Time

    #[inline]
    pub fn irq(&self) -> bool {
        self.frame_irq && self.regs[1] & 0x20 != 0 && self.now >= self.f_at + F_LAG || self.line_irq && self.regs[0] & 0x10 != 0 && self.now >= self.h_at + H_LAG
    }
    /// The frame's interrupt, and the line's.
    pub fn waiting(&self) -> (bool, bool) {
        (self.frame_irq, self.line_irq)
    }

    fn picture_at(&self) -> u64 {
        (PICTURE as i64 + self.moved().0 as i64 * 4) as u64
    }
    /// (Everything moves along with the picture, when that's moved.)
    fn border_at(&self) -> u64 {
        self.picture_at() - (PICTURE - BORDER)
    }
    /// And where it stops, which is sooner in text.
    fn ends_at(&self) -> u64 {
        self.picture_at() + if self.mode().text() { 996 } else { 1024 }
    }
    fn step_at(&self) -> u64 {
        self.line_start
            + match self.step {
                0 => 0,
                1 => self.border_at(),
                34 => self.ends_at(),
                35.. => LINE,
                n => self.picture_at() + (n as u64 - 2) * 32,
            }
    }
    /// Whether the line that's being drawn is the one that interrupts when it's done.
    fn counts(&self) -> bool {
        !self.is_old() && self.line >= self.first() && (self.line - self.first()) as u8 == self.regs[19].wrapping_sub(self.regs[23]) && self.line - self.first() < 256
    }
    /// And the one that the frame's comes at the start of.
    fn ends(&self) -> bool {
        self.inside && self.line == self.first() + self.height()
    }
    fn plan(&mut self) {
        let t = match self.step {
            // (What the line is isn't known until it starts.)
            0 => 0,
            1 if self.line == self.first() + self.height() => self.border_at(),
            1..=34 if self.counts() => self.ends_at(),
            _ => LINE,
        };
        let mut at = self.line_start + t;
        for (waiting, due) in [(self.frame_irq, self.f_at + F_LAG), (self.line_irq, self.h_at + H_LAG)] {
            if waiting && due > self.now {
                at = at.min(due);
            }
        }
        self.event = at.div_ceil(TICKS);
    }

    /// Does everything there is to do up to a moment, by the processor's clock.
    pub fn run(&mut self, now: u64) {
        let to = now * TICKS;
        self.now = to;
        loop {
            let at = self.step_at();
            self.turns_until(at.min(to));
            if at > to {
                break;
            }
            self.do_step();
        }
        self.plan();
    }

    fn do_step(&mut self) {
        match self.step {
            0 => self.start_line(),
            1 => {
                if self.ends() {
                    self.inside = false;
                    if !std::mem::take(&mut self.missed) {
                        self.flags |= F;
                        self.frame_irq = true;
                        self.f_at = self.line_start + self.border_at();
                    }
                    if self.interlaced() || self.odd {
                        self.odd = !self.odd;
                    }
                }
                self.draw(0, self.part().0 as usize, None);
            }
            34 => {
                if self.counts() && !std::mem::take(&mut self.skipped) {
                    self.line_irq = true;
                    self.h_at = self.line_start + self.ends_at();
                }
                self.draw(self.part().0 as usize + 512, WIDTH, None);
            }
            35.. => {
                self.line_start += LINE;
                self.line += 1;
                if self.line == self.window() + ROWS as u16 {
                    self.end_frame();
                }
                if self.line >= self.lines() {
                    self.line = 0;
                    self.inside = false;
                }
                self.step = 0;
                return;
            }
            n => {
                let x = self.part().0 as usize + (n as usize - 2) * 16;
                self.draw(x, x + 16, (self.inside && self.lit).then_some(n as usize - 2));
            }
        }
        self.step += 1;
    }

    fn start_line(&mut self) {
        if self.line == self.first() {
            self.inside = true;
            self.row = 0;
        } else {
            self.row = self.row.wrapping_add(1);
        }
        self.lit = self.on();
        if std::mem::take(&mut self.any) {
            self.sprites.fill(NONE);
        }
        if self.inside && self.lit && (self.is_old() || self.regs[8] & 2 == 0) && self.line < self.first() + self.height() {
            match self.sprite_mode() {
                1 => self.find_sprites(),
                2 => self.find_new_sprites(),
                _ => {}
            }
        }
    }

    fn end_frame(&mut self) {
        self.show();
        self.frame_number += 1;
        self.frame_ready = true;
        self.last_changes = std::mem::take(&mut self.changes);
        if self.blinks > 0 {
            self.blinks -= 1;
            if self.blinks == 0 {
                self.blink = !self.blink;
                self.blinks = self.blink_time();
                if self.blinks == 0 {
                    self.blink = !self.blink;
                }
            }
        }
    }
    /// How long it stays as it is, if it ever changes.
    fn blink_time(&self) -> u16 {
        let (on, off) = (self.regs[13] >> 4, self.regs[13] & 15);
        if on == 0 || off == 0 { 0 } else { (if self.blink { on } else { off }) as u16 * 10 }
    }

    fn show(&mut self) {
        let h = if self.interlaced() { ROWS * 2 } else { ROWS };
        (self.frame.width, self.frame.height) = (WIDTH, h);
        self.frame.pixels.clear();
        self.frame.pixels.extend_from_slice(&self.rows[..WIDTH * h]);
    }
    /// The picture as it is this moment, with what's left of the last one under it.
    pub fn compose(&mut self) {
        self.show();
    }
    pub fn dot(&self, now: u64) -> u16 {
        ((now * TICKS).saturating_sub(self.line_start).min(LINE - 1) / 4) as u16
    }
    /// Where on the last picture a dot of a line was: outside it, for ones that aren't seen.
    pub fn on_picture(&self, line: u16, dot: u16) -> (i32, i32) {
        ((dot as i32 * 4 - BORDER as i32) / 2, line as i32 - self.window() as i32)
    }

    // MARK: Drawing

    /// Some of a line: a border, or eight dots of the picture.
    fn draw(&mut self, from: usize, to: usize, column: Option<usize>) {
        let to = to.min(WIDTH);
        let y = self.line.wrapping_sub(self.window()) as usize;
        if y >= ROWS || from >= to {
            return;
        }
        let row = if self.interlaced() { y * 2 + self.odd as usize } else { y } * WIDTH;
        let back = self.back();
        let Some(k) = column else {
            for x in from..to {
                self.rows[row + x] = back[x & 1];
            }
            return;
        };
        let mut c = if self.hidden & 1 != 0 { [0; 16] } else { self.scrolled(k) };
        if self.kind == Kind::V9958 && self.regs[25] & 2 != 0 && k == 0 {
            // (Its first eight dots can be covered, so what's scrolling in isn't seen until it's all there.)
            (0..16).for_each(|i| self.rows[row + from + i] = back[i & 1]);
            return;
        }
        let solid = !self.is_old() && self.regs[8] & 0x20 != 0;
        for (i, c) in c.iter_mut().enumerate() {
            *c = match *c {
                0 if !solid => back[i & 1],
                n if n < 16 => self.colours[n as usize],
                n => n,
            };
        }
        if self.any && self.hidden & 2 == 0 {
            let (mode, fixed) = (self.mode(), self.mode() == Graphic7 && !self.yjk().0);
            for i in 0..8 {
                let s = self.sprites[k * 8 + i];
                if s == NONE {
                    continue;
                }
                if mode == Graphic5 {
                    for (j, n) in [s >> 2, s & 3].into_iter().enumerate() {
                        if n != 0 || solid {
                            c[i * 2 + j] = self.colours[n as usize];
                        }
                    }
                } else {
                    let v = if fixed { grb(FIXED[s as usize]) } else { self.colours[s as usize] };
                    (c[i * 2], c[i * 2 + 1]) = (v, v);
                }
            }
        }
        for (i, c) in c.iter().enumerate().take(to - from) {
            self.rows[row + from + i] = *c;
        }
    }

    /// Eight dots of the background, from wherever the V9958's sideways scroll has them.
    fn scrolled(&self, k: usize) -> [u32; 16] {
        if self.kind != Kind::V9958 || self.regs[26] | self.regs[27] == 0 || self.mode().text() {
            return self.cell(k);
        }
        let (coarse, fine) = (self.regs[26] as usize & 63, self.regs[27] as usize & 7);
        if fine == 0 {
            return self.cell(k + coarse);
        }
        // (Nothing comes in at the left: there's a gap.)
        let old = if k == 0 { [0; 16] } else { self.cell(k + coarse - 1) };
        let new = self.cell(k + coarse);
        std::array::from_fn(|i| if i < fine * 2 { old[16 + i - fine * 2] } else { new[i - fine * 2] })
    }

    /// Eight dots of the background, in sixteen halves. Each is a colour of the palette, or an actual colour.
    pub fn cell(&self, column: usize) -> [u32; 16] {
        let r = &self.regs;
        let y = if self.is_old() { self.row } else { self.row.wrapping_add(r[23]) } as usize;
        let mode = self.mode();
        // (Two pages side by side, if it's scrolling across both.)
        let wide = self.kind == Kind::V9958 && r[25] & 1 != 0;
        let page = !wide || column & 32 != 0;
        let c = column & 31;
        let pair = |colour: u8, pattern: u8| std::array::from_fn(|i| (if pattern << (i / 2) & 0x80 != 0 { colour >> 4 } else { colour & 15 }) as u32);
        let name = || self.at(self.names() & (0x17C00 | (page as usize) << 15 | (y / 8) * 32 + c)) as usize;
        // Which of two bitmaps, if they're taking turns.
        let other = r[9] & 4 != 0 && !self.odd && !self.is_old() || self.blink;
        match mode {
            Graphic1 => {
                let n = name();
                pair(self.at((self.colour_table() & !0x3F) | n >> 3), self.at(self.patterns() & (0x1F800 | n << 3 | y & 7)))
            }
            Graphic2 | Graphic3 => {
                // (Each third of the screen has its own, or not: the registers' low bits are ANDed with where they'd be.)
                let i = 0x1E000 | (y / 64) << 11 | name() << 3 | y & 7;
                pair(self.at(self.colour_table() & i), self.at(self.patterns() & i))
            }
            Multicolour => {
                let third = if r[0] & 2 != 0 { (y / 64) << 11 | 0x1E000 } else { 0x1F800 };
                pair(self.at(self.patterns() & (third | name() << 3 | y >> 2 & 7)), 0xF0)
            }
            Text1 | Text2 => {
                let wide = mode == Text2;
                // (There's a border either side: forty sixes don't fill it.)
                let left = if self.is_old() { 16 } else { 18 };
                let size = if wide { 6 } else { 12 };
                let mut last = (usize::MAX, 0, 0);
                std::array::from_fn(|i| {
                    let x = (c * 16 + i).wrapping_sub(left);
                    if x >= 480 {
                        return 0;
                    }
                    let (across, dx) = (x / size, x % size);
                    if last.0 != across {
                        let n = y / 8 * if wide { 80 } else { 40 } + across;
                        let ch = self.at(self.names() & (if wide { 0x1F000 } else { 0x1FC00 } | n)) as usize;
                        let third = if self.is_old() && r[0] & 2 != 0 { (y / 64) << 11 | 0x1E000 } else { 0x1F800 };
                        let flash = wide && self.blink && self.at(self.colour_table() & (0x1FE00 | n >> 3)) << (n & 7) & 0x80 != 0;
                        last = (across, self.at(self.patterns() & (third | ch << 3 | y & 7)), if flash { r[12] } else { r[7] });
                    }
                    (if last.1 << (if wide { dx } else { dx / 2 }) & 0x80 != 0 { last.2 >> 4 } else { last.2 & 15 }) as u32
                })
            }
            Graphic4 | Graphic5 => {
                let page = page && !other;
                let base = self.names() & (0x17FFF | (page as usize) << 15);
                let b: [u8; 4] = std::array::from_fn(|i| self.at(base & (0x18000 | y << 7 | c * 4 + i)));
                if mode == Graphic4 {
                    std::array::from_fn(|i| (b[i / 4] >> (if i & 2 == 0 { 4 } else { 0 }) & 15) as u32)
                } else {
                    std::array::from_fn(|i| (b[i / 4] >> (6 - (i & 3) * 2) & 3) as u32)
                }
            }
            Graphic6 | Graphic7 => {
                let page = page && !other;
                let base = self.names() & (0xFFFF | (page as usize) << 16);
                let byte = |i: usize| self.vram[self.real(base & (0x10000 | y << 8 | i & 255))];
                let b: [u8; 8] = std::array::from_fn(|i| byte(c * 8 + i));
                match self.yjk() {
                    (true, attribute) => std::array::from_fn(|i| {
                        let n = i / 2;
                        let v = b[n];
                        if attribute && v & 8 != 0 {
                            return (v >> 4) as u32;
                        }
                        let four = &b[n & 4..];
                        let signed = |lo: u8, hi: u8| ((lo & 7 | (hi & 7) << 3) as i32) << 26 >> 26;
                        let (k, j) = (signed(four[0], four[1]), signed(four[2], four[3]));
                        let y = if attribute { v >> 3 & 0x1E } else { v >> 3 } as i32;
                        rgb5(y + j, y + k, (5 * y - 2 * j - k + 2) >> 2)
                    }),
                    _ if mode == Graphic6 => std::array::from_fn(|i| (b[i / 2] >> (if i & 1 == 0 { 4 } else { 0 }) & 15) as u32),
                    _ => std::array::from_fn(|i| grb332(b[i / 2])),
                }
            }
            // (Stripes, on the first; and the later ones show nothing.)
            Nonsense if self.is_old() => std::array::from_fn(|i| if i / 2 < 4 { r[7] >> 4 } else { r[7] & 15 } as u32),
            Nonsense => [0; 16],
        }
    }

    /// A whole page of memory as a picture, 512 across, whatever's scrolled or showing. (In the modes with characters there's only the one.)
    pub fn page(&self, n: Option<usize>) -> (usize, Vec<u32>) {
        let mode = self.mode();
        let mut v = Vdp::new(self.kind, false, 1);
        (v.vram, v.regs, v.palette, v.blink) = (self.vram.clone(), self.regs, self.palette, false);
        (v.regs[23], v.regs[25], v.regs[26], v.regs[27]) = (0, self.regs[25] & !1, 0, 0);
        v.regs[9] &= !4;
        if let (true, Some(n)) = (mode.bitmap(), n) {
            v.regs[2] = (n as u8 & 3) << 5 | 0x1F;
        }
        v.colour_all();
        let rows = if mode.bitmap() { 256 } else { self.height() as usize };
        let back = v.back();
        let solid = !v.is_old() && v.regs[8] & 0x20 != 0;
        let mut out = Vec::with_capacity(rows * 512);
        for y in 0..rows {
            v.row = y as u8;
            for c in 0..32 {
                out.extend(v.cell(c).iter().enumerate().map(|(i, c)| match *c { 0 if !solid => back[i & 1], n if n < 16 => v.colours[n as usize], n => n }));
            }
        }
        (512, out)
    }

    // MARK: Sprites

    /// How wide and tall they are, and whether they're doubled.
    pub fn sprite_size(&self) -> (u8, u8) {
        (8 << (self.regs[1] >> 1 & 1), self.regs[1] & 1)
    }
    fn sprite_dots(&self, name: u8, dy: usize) -> u16 {
        let large = self.regs[1] & 2 != 0;
        let from = (self.sprite_patterns() & !0x7FF) | (if large { name & 0xFC } else { name }) as usize * 8 + dy;
        (self.at(from) as u16) << 8 | if large { self.at(from + 16) as u16 } else { 0 }
    }
    fn over(&mut self, number: usize) {
        if self.flags & TOO_MANY == 0 {
            self.flags = self.flags & 0xA0 | TOO_MANY | number as u8;
        }
    }
    fn last(&mut self, number: usize) {
        if self.flags & TOO_MANY == 0 {
            self.flags = self.flags & 0xE0 | number as u8;
        }
    }

    /// The first chip's: four to a line, of one colour each.
    fn find_sprites(&mut self) {
        let (size, twice) = self.sprite_size();
        let line = if self.is_old() { self.row } else { self.row.wrapping_add(self.regs[23]) };
        let (mut n, mut bumps) = (0, [0u64; 4]);
        for i in 0..32 {
            let at = (self.attributes() & !0x7F) + i * 4;
            let y = self.at(at);
            // (This says there aren't any more.)
            if y == 0xD0 {
                return self.last(i);
            }
            let dy = (line.wrapping_sub(y).wrapping_sub(1) >> twice) as usize;
            if dy >= size as usize {
                continue;
            }
            if n == 4 {
                return self.over(i);
            }
            n += 1;
            let (x, name, c) = (self.at(at + 1), self.at(at + 2), self.at(at + 3));
            let dots = self.sprite_dots(name, dy);
            let left = x as i32 - ((c & 0x80) >> 2) as i32;
            for d in 0..(size as i32) << twice {
                let x = left + d;
                if !(0..256).contains(&x) || dots << (d >> twice) & 0x8000 == 0 {
                    continue;
                }
                let (word, bit) = (x as usize >> 6, 1u64 << (x & 63));
                // (One that's see-through can still bump into another, but it doesn't hide it.)
                if bumps[word] & bit != 0 && self.flags & COLLISION == 0 {
                    self.flags |= COLLISION;
                    self.collided = (x as u16 + 12, self.row as u16 + 8);
                }
                bumps[word] |= bit;
                let o = &mut self.sprites[x as usize];
                if *o == NONE && c & 15 != 0 {
                    *o = c & 15;
                    self.any = true;
                }
            }
        }
        self.last(31);
    }

    /// The V9938's: eight to a line, a colour for each of their lines, and some that mix with the one before.
    fn find_new_sprites(&mut self) {
        #[derive(Clone, Copy, Default)]
        struct Found {
            x: i32,
            dots: u16,
            c: u8,
        }
        let (size, twice) = self.sprite_size();
        let line = self.row.wrapping_add(self.regs[23]);
        let (mut n, mut found) = (0, [Found::default(); 8]);
        let (attributes, colours) = (self.attributes() & 0x1FE00, self.attributes() & 0x1FC00);
        let mut last = 31;
        for i in 0..32 {
            let at = attributes + i * 4;
            let y = self.table(at);
            if y == 0xD8 {
                last = i;
                break;
            }
            let dy = (line.wrapping_sub(y).wrapping_sub(1) >> twice) as usize;
            if dy >= size as usize {
                continue;
            }
            if n == 8 {
                self.over(i);
                break;
            }
            let (x, name, c) = (self.table(at + 1), self.table(at + 2), self.table(colours + i * 16 + dy));
            let large = size == 16;
            let from = (self.sprite_patterns() & !0x7FF) | (if large { name & 0xFC } else { name }) as usize * 8 + dy;
            let dots = (self.table(from) as u16) << 8 | if large { self.table(from + 16) as u16 } else { 0 };
            found[n] = Found { x: x as i32 - ((c & 0x80) >> 2) as i32, dots, c };
            n += 1;
        }
        self.last(last);
        let found = &found[..n];
        // (One that mixes needs one before it that doesn't.)
        let Some(from) = found.iter().position(|s| s.c & 0x40 == 0) else { return };
        let see = self.regs[8] & 0x20 == 0;
        let on = |s: &Found, x: i32| {
            let d = (x - s.x) >> twice;
            (0..16).contains(&d) && s.dots << d & 0x8000 != 0
        };
        for i in from..n {
            let s = found[i];
            for x in s.x.max(0)..(s.x + ((size as i32) << twice)).min(256) {
                if !on(&s, x) {
                    continue;
                }
                if s.c & 0x60 == 0 && self.flags & COLLISION == 0 && found[..i].iter().any(|o| o.c & 0x60 == 0 && on(o, x)) {
                    self.flags |= COLLISION;
                    self.collided = (x as u16 + 12, self.row as u16 + 8);
                }
                if self.sprites[x as usize] != NONE {
                    continue;
                }
                // Those just after it that mix add to its colour.
                let c = found[i + 1..].iter().take_while(|o| o.c & 0x40 != 0).filter(|o| on(o, x)).fold(s.c & 15, |c, o| c | o.c & 15);
                if c != 0 || !see {
                    self.sprites[x as usize] = c;
                    self.any = true;
                }
            }
        }
    }
    /// (In the modes whose bytes alternate, so do these.)
    fn table(&self, a: usize) -> u8 {
        self.vram[self.real(a & 0x1FFFF)]
    }

    // MARK: Turns at memory

    fn turns(&self) -> Turns {
        let mode = self.mode();
        let showing = self.inside && self.lit;
        if self.is_old() {
            return match mode { _ if !showing => Turns::OldOff, Text1 => Turns::OldText, Multicolour => Turns::OldMulticolour, _ => Turns::OldGraphic };
        }
        match mode {
            _ if !showing => Turns::Off,
            Text1 | Text2 => Turns::Text,
            _ if self.regs[8] & 2 != 0 => Turns::Bitmap,
            m if m.bitmap() => Turns::BitmapSprites,
            _ => Turns::Characters,
        }
    }
    /// The first turn there is, no sooner than this.
    fn turn(&self, t: u64) -> u64 {
        t + turns()[self.turns() as usize][((t - self.line_start) % LINE) as usize] as u64
    }

    #[inline]
    fn turns_until(&mut self, to: u64) {
        loop {
            let r = if self.request.on { self.request.at } else { NEVER };
            let e = if self.engine.on { self.engine.at } else { NEVER };
            if r.min(e) > to {
                return;
            }
            if r <= e { self.serve() } else { self.work() }
        }
    }

    /// The processor asks for a byte to be read, or written.
    fn ask(&mut self, write: bool, value: u8) {
        // (The later chips forget what's asked for while they're still seeing to the last; the first does the new one instead.)
        if self.request.on && !self.is_old() {
            return;
        }
        let at = self.turn(self.now + if self.is_old() { 28 } else { 16 });
        self.request = Request { on: true, at, write, value };
        if self.engine.on && self.engine.at == at {
            self.engine.at = self.turn(at + 1);
        }
    }
    fn serve(&mut self) {
        let r = std::mem::take(&mut self.request);
        let high = if self.is_old() { 0 } else { (self.regs[14] as usize & 7) << 14 };
        let a = self.real(high | self.pointer as usize);
        if r.write {
            self.vram[a] = r.value;
            self.log(MEMORY, a as u32, r.value as u16);
        } else {
            self.buffer = self.vram[a];
        }
        self.pointer = (self.pointer + 1) & 0x3FFF;
        if self.pointer == 0 && !self.is_old() && !matches!(self.mode(), Text1 | Graphic1 | Graphic2 | Multicolour) {
            self.regs[14] = (self.regs[14] + 1) & 7;
        }
    }

    // MARK: The command engine

    fn pair(&self, r: usize) -> u16 {
        u16::from_le_bytes([self.regs[r], self.regs[r + 1]])
    }
    fn set_pair(&mut self, r: usize, v: u16) {
        [self.regs[r], self.regs[r + 1]] = v.to_le_bytes();
    }
    /// The mode it works in: anything else is as if it were Graphic 7, on a V9958 that's been told to.
    fn engine_mode(&self) -> Option<Mode> {
        let m = self.mode();
        if m.bitmap() { Some(m) } else { (self.kind == Kind::V9958 && self.regs[25] & 0x40 != 0).then_some(Graphic7) }
    }
    fn place(&self, m: Mode, x: u16, y: u16) -> usize {
        let (x, y) = (x as usize, y as usize);
        match m {
            Graphic4 => (y & 1023) << 7 | x >> 1 & 127,
            Graphic5 => (y & 1023) << 7 | x >> 2 & 127,
            Graphic6 => self.real((y & 511) << 8 | x >> 1 & 255),
            _ => self.real((y & 511) << 8 | x & 255),
        }
    }
    fn shift(m: Mode, x: u16) -> (u8, u8) {
        match m {
            Graphic5 => ((3 - (x as u8 & 3)) * 2, 3),
            Graphic7 => (0, 0xFF),
            _ => ((1 - (x as u8 & 1)) * 4, 15),
        }
    }
    fn fetch(&self, a: usize) -> u8 {
        self.at(a)
    }
    fn put(&mut self, a: usize, v: u8) {
        let a = a & self.size();
        self.vram[a] = v;
    }

    fn command(&mut self, v: u8) {
        self.engine.count += 1;
        let op = v >> 4;
        self.engine.op = v;
        self.engine.found = false;
        let Some(m) = self.engine_mode().filter(|_| op >= 4) else {
            self.engine.on = false;
            self.engine.ready = false;
            return;
        };
        let arg = self.regs[45];
        let (left, up) = (arg & 4 != 0, arg & 8 != 0);
        let (sx, sy, dx, dy) = (self.pair(32) & 511, self.pair(34) & 1023, self.pair(36) & 511, self.pair(38) & 1023);
        let (nx, ny) = (self.pair(40) & 1023, self.pair(42) & 1023);
        let across = m.across();
        let unit = if op >= 0xC { m.dots() } else { 1 };
        // How far it can go before it meets the edge.
        let room = |x: u16| (if left { x.min(across - 1) / unit + 1 } else { (across - x.min(across - 1)) / unit }).max(1);
        let (reads, writes) = (matches!(op, 9 | 0xA | 0xD), op != 0xA);
        let mut width = if op == 0xE || nx == 0 { 1024 } else { (nx / unit).max(1) };
        if writes {
            width = width.min(room(dx & !(unit - 1)));
        }
        if reads {
            width = width.min(room(sx & !(unit - 1)));
        }
        let mut height = if ny == 0 { 1024 } else { ny };
        if up {
            if writes {
                height = height.min(dy + 1);
            }
            if reads || op == 0xE {
                height = height.min(sy + 1);
            }
        }
        let e = &mut self.engine;
        (e.on, e.phase, e.sx, e.dx, e.width, e.left, e.height, e.ready) = (true, 0, sx & !(unit - 1), dx & !(unit - 1), width, width, height, false);
        if op == 7 {
            (e.left, e.slope) = (0, nx.wrapping_sub(1) >> 1 & 1023);
        }
        if matches!(op, 0xB | 0xF) {
            // (What's in the colour register already is the first of what it's waiting for.)
            e.ready = true;
        }
        self.engine.at = self.turn(self.now + 24);
        if matches!(op, 0xB | 0xF) {
            self.engine.source = self.regs[44];
        }
    }
    fn done(&mut self) {
        self.engine.on = false;
        // (Whatever it was saving up for the processor's still there to be read.)
        if self.engine.op >> 4 != 0xA {
            self.engine.ready = false;
        }
    }
    /// Its next turn, some time after this one.
    fn after(&mut self, ticks: u64) {
        let extra = matches!(self.turns(), Turns::BitmapSprites) as u64;
        let mut at = self.turn(self.engine.at + ticks + extra);
        if self.request.on && self.request.at == at {
            at = self.turn(at + 1);
        }
        self.engine.at = at;
    }

    /// Goes on to the next dot or byte: how long that takes, or nothing if there aren't any more.
    fn onward(&mut self, m: Mode, step: u64, line: u64) -> Option<u64> {
        let op = self.engine.op >> 4;
        let unit = if op >= 0xC { m.dots() } else { 1 };
        let arg = self.regs[45];
        self.engine.left -= 1;
        if self.engine.left > 0 {
            let on = |x: u16| if arg & 4 != 0 { x.wrapping_sub(unit) } else { x.wrapping_add(unit) };
            (self.engine.sx, self.engine.dx) = (on(self.engine.sx), on(self.engine.dx));
            return Some(step);
        }
        let on = |y: u16| if arg & 8 != 0 { y.wrapping_sub(1) } else { y.wrapping_add(1) } & 1023;
        if matches!(op, 9 | 0xA | 0xD | 0xE) {
            self.set_pair(34, on(self.pair(34)));
        }
        if op != 0xA {
            self.set_pair(38, on(self.pair(38)));
        }
        self.set_pair(42, self.pair(42).wrapping_sub(1) & 1023);
        self.engine.height -= 1;
        self.engine.left = self.engine.width;
        self.engine.dx = self.pair(36) & 511 & !(unit - 1);
        self.engine.sx = if op == 0xE { self.engine.dx } else { self.pair(32) & 511 & !(unit - 1) };
        (self.engine.height > 0).then_some(line)
    }
    fn finish_or(&mut self, t: Option<u64>) {
        match t {
            Some(t) => {
                self.engine.phase = 0;
                self.after(t);
            }
            None => self.done(),
        }
    }

    /// One turn at memory.
    fn work(&mut self) {
        // (If the mode's changed under it to one it can't use, it carries on as it can.)
        let m = self.engine_mode().unwrap_or(Graphic4);
        let e = &self.engine;
        let (op, log, phase, sx, dx) = (e.op >> 4, e.op & 15, e.phase, e.sx, e.dx);
        let (sy, dy) = (self.pair(34) & 1023, self.pair(38) & 1023);
        let to = self.place(m, dx, dy);
        let colour = self.regs[44];
        let (down, mask) = Self::shift(m, dx);
        match (op, phase) {
            // Whole bytes.
            (0xC, _) => {
                self.put(to, colour);
                let t = self.onward(m, 46, 104);
                self.finish_or(t);
            }
            (0xD | 0xE, 0) => {
                self.engine.source = self.fetch(self.place(m, if op == 0xE { dx } else { sx }, sy));
                self.engine.phase = 1;
                self.after(24);
            }
            (0xD | 0xE, _) => {
                self.put(to, self.engine.source);
                let t = if op == 0xD { self.onward(m, 60, 128) } else { self.onward(m, 36, 104) };
                self.finish_or(t);
            }
            (0xF, _) => {
                self.put(to, self.engine.source);
                self.wait(m);
            }
            // One dot at a time: what's there has to be read first.
            (9, 0) => {
                let (down, mask) = Self::shift(m, sx);
                self.engine.source = self.fetch(self.place(m, sx, sy)) >> down & mask;
                self.engine.phase = 1;
                self.after(32);
            }
            (7, 0) | (8, 0) | (9, 1) | (0xB, 0) | (5, 0) => {
                self.engine.under = self.fetch(to);
                self.engine.phase += 1;
                self.after(24);
            }
            (7 | 8 | 9 | 0xB | 5, _) => {
                let s = if matches!(op, 9 | 0xB) { self.engine.source } else { colour } & mask;
                let d = self.engine.under >> down & mask;
                let v = logic(log, s, d) & mask;
                self.put(to, self.engine.under & !(mask << down) | v << down);
                match op {
                    8 => {
                        let t = self.onward(m, 72, 130);
                        self.finish_or(t);
                    }
                    9 => {
                        let t = self.onward(m, 60, 128);
                        self.finish_or(t);
                    }
                    0xB => self.wait(m),
                    7 => self.along_line(m),
                    _ => self.done(),
                }
            }
            (0xA, _) => {
                let (down, mask) = Self::shift(m, sx);
                self.engine.colour = self.fetch(self.place(m, sx, sy)) >> down & mask;
                self.engine.ready = true;
                self.engine.at = NEVER;
                if self.onward(m, 0, 0).is_none() {
                    self.done();
                }
            }
            (6, _) => {
                let (down, mask) = Self::shift(m, sx);
                let v = self.fetch(self.place(m, sx, sy)) >> down & mask;
                let arg = self.regs[45];
                if (v == colour & mask) != (arg & 2 != 0) {
                    (self.engine.found, self.engine.border) = (true, sx);
                    return self.done();
                }
                let next = if arg & 4 != 0 { sx.wrapping_sub(1) } else { sx + 1 };
                if next >= m.across() {
                    self.engine.border = next;
                    return self.done();
                }
                self.engine.sx = next;
                self.after(86);
            }
            _ => {
                let (down, mask) = Self::shift(m, sx);
                self.engine.colour = self.fetch(self.place(m, sx, sy)) >> down & mask;
                self.done();
            }
        }
    }
    /// It's put what the processor gave it, and wants another.
    fn wait(&mut self, m: Mode) {
        self.engine.phase = 0;
        self.engine.at = NEVER;
        self.engine.ready = true;
        if self.onward(m, 0, 0).is_none() {
            self.done();
        }
    }
    fn along_line(&mut self, m: Mode) {
        let arg = self.regs[45];
        let (nx, ny) = (self.pair(40) & 1023, self.pair(42) & 1023);
        let tall = arg & 1 != 0;
        let across = |e: &mut Engine| e.dx = if arg & 4 != 0 { e.dx.wrapping_sub(1) } else { e.dx.wrapping_add(1) };
        let down = |v: &mut Vdp| v.set_pair(38, if arg & 8 != 0 { v.pair(38).wrapping_sub(1) } else { v.pair(38) + 1 } & 1023);
        if tall { down(self) } else { across(&mut self.engine) }
        let end = self.engine.left == nx;
        self.engine.left += 1;
        if end || self.engine.dx & m.across() != 0 {
            return self.done();
        }
        let mut t = 84;
        if self.engine.slope < ny {
            self.engine.slope += nx;
            if tall { across(&mut self.engine) } else { down(self) }
            t = 120;
        }
        self.engine.slope = self.engine.slope.wrapping_sub(ny) & 1023;
        if self.engine.dx & m.across() != 0 {
            return self.done();
        }
        self.engine.phase = 0;
        self.after(t);
    }

    // MARK: The processor's side

    fn log(&mut self, register: u16, address: u32, value: u16) {
        if self.log_changes && self.changes.len() < MOST {
            let dot = (self.now.saturating_sub(self.line_start).min(LINE - 1) / 4) as u16;
            self.changes.push(Change { line: self.line, dot, register, address, value });
        }
    }

    /// Port $98.
    pub fn read_data(&mut self, now: u64) -> u8 {
        self.run(now);
        self.half = false;
        let v = self.buffer;
        self.ask(false, 0);
        v
    }
    pub fn write_data(&mut self, now: u64, v: u8) {
        self.run(now);
        self.half = false;
        // (There's one place for what's being read and what's being written.)
        self.buffer = v;
        self.ask(true, v);
    }
    /// Port $99.
    pub fn write_control(&mut self, now: u64, v: u8) {
        self.run(now);
        self.half = !self.half;
        if self.half {
            self.first = v;
            if self.is_old() {
                self.pointer = self.pointer & 0x3F00 | v as u16;
            }
            return;
        }
        if self.is_old() || v & 0x80 == 0 {
            if self.request.on {
                self.serve();
            }
            self.pointer = (v as u16 & 0x3F) << 8 | self.first as u16;
        }
        if v & 0x80 != 0 {
            if v & 0x40 == 0 || self.is_old() {
                self.set(v & 0x3F, self.first);
            }
        } else if v & 0x40 == 0 {
            self.ask(false, 0);
        }
        self.plan();
    }
    /// Port $9A.
    pub fn write_palette(&mut self, now: u64, v: u8) {
        self.run(now);
        self.colour_half = !self.colour_half;
        if self.colour_half {
            self.colour_first = v;
            return;
        }
        let i = self.regs[16] as usize & 15;
        self.palette[i] = (v as u16 & 7) << 8 | self.colour_first as u16 & 0x77;
        self.regs[16] = (i as u8 + 1) & 15;
        self.colour(i);
        self.log(COLOUR, i as u32, self.palette[i]);
    }
    /// Port $9B: whichever register 17 says.
    pub fn write_indirect(&mut self, now: u64, v: u8) {
        self.run(now);
        let r = self.regs[17] & 0x3F;
        if r != 17 {
            self.set(r, v);
        }
        if self.regs[17] & 0x80 == 0 {
            self.regs[17] = (r + 1) & 0x3F;
        }
        self.plan();
    }

    /// Sets a register.
    fn set(&mut self, r: u8, v: u8) {
        let r = if self.is_old() { r & 7 } else { r } as usize;
        if matches!(r, 24 | 28..=31 | 47..) || r == 25 && self.kind != Kind::V9958 || matches!(r, 26 | 27) && self.kind != Kind::V9958 {
            return;
        }
        self.log(r as u16, 0, v as u16);
        self.regs[r] = v;
        match r {
            // (Its flag goes with it.)
            0 if v & 0x10 == 0 => self.line_irq = false,
            13 => {
                self.blink = v & 0xF0 != 0;
                self.blinks = self.blink_time();
            }
            14 => self.regs[14] &= 7,
            16 => self.colour_half = false,
            44 => {
                self.engine.ready = false;
                if self.engine.on && matches!(self.engine.op >> 4, 0xB | 0xF) {
                    self.engine.source = v;
                    if self.engine.at == NEVER {
                        self.engine.at = self.turn(self.now + 24);
                    }
                }
            }
            46 => self.command(v),
            _ => {}
        }
    }

    /// A status register, without anything noticing.
    pub fn status(&self, r: u8) -> u8 {
        if self.is_old() {
            return self.flags;
        }
        match r & 15 {
            0 => self.flags,
            1 => {
                let line = if self.regs[0] & 0x10 != 0 { self.line_irq } else { self.line_irq && self.now < self.h_at + LINE - 1024 };
                line as u8 | if self.kind == Kind::V9958 { 4 } else { 0 }
            }
            2 => {
                let t = self.now.saturating_sub(self.line_start);
                // (As it's been measured. It's a little after the picture's really over.)
                let (from, to) = (self.ends_at() + if self.mode().text() { 6 } else { 30 }, self.picture_at() + if self.mode().text() { 36 } else { 0 });
                // (It says the picture's on a line before it is.)
                let (first, end) = (self.first(), self.first() + self.height());
                let below = !(self.line + 1 == first && t >= self.border_at() || self.line == first || self.inside && (self.line < end || self.line == end && t < self.border_at()));
                (self.engine.ready as u8) << 7 | (below as u8) << 6 | ((t >= from || t < to) as u8) << 5 | (self.engine.found as u8) << 4 | 0x0C | (self.odd as u8) << 1 | self.engine.on as u8
            }
            3 => self.collided.0 as u8,
            4 => (self.collided.0 >> 8) as u8 | 0xFE,
            5 => self.collided.1 as u8,
            6 => (self.collided.1 >> 8) as u8 | 0xFC,
            7 => if self.engine.on && self.engine.op >> 4 != 0xA { self.regs[44] } else { self.engine.colour },
            8 => self.engine.border as u8,
            9 => (self.engine.border >> 8) as u8 & 1 | 0xFE,
            _ => 0xFF,
        }
    }
    pub fn read_status(&mut self, now: u64) -> u8 {
        self.run(now);
        self.half = false;
        let which = if self.is_old() { 0 } else { self.regs[15] & 15 };
        let mut v = self.status(which);
        match which {
            0 => {
                // It's not seen by whoever looks just as it's being set: and then it's gone.
                if self.flags & F != 0 && self.now <= self.f_at + 15 {
                    v &= !F;
                }
                if self.step <= 1 && self.ends() && self.now + 7 >= self.line_start + self.border_at() {
                    self.missed = true;
                }
                self.flags &= 0x1F;
                self.frame_irq = false;
            }
            1 => {
                if self.line_irq && self.regs[0] & 0x10 != 0 && self.now <= self.h_at + 9 {
                    v &= !1;
                }
                if self.regs[0] & 0x10 != 0 {
                    self.line_irq = false;
                    let at = self.line_start + self.ends_at();
                    self.skipped = self.step <= 34 && self.counts() && self.now + 18 >= at && self.now < at;
                }
            }
            5 => self.collided = (0, 0),
            7 => {
                let waiting = self.engine.ready;
                self.engine.ready = false;
                if waiting && self.engine.on && self.engine.op >> 4 == 0xA && self.engine.at == NEVER {
                    self.engine.at = self.turn(self.now + 24);
                }
            }
            _ => {}
        }
        v
    }

    /// Something's been changed from outside.
    pub fn changed(&mut self) {
        self.colour_all();
        self.plan();
    }
    pub fn poke_register(&mut self, r: usize, v: u8) {
        self.set(r as u8, v);
        self.plan();
    }
}

impl Sync for Vdp {
    fn sync(&mut self, s: &mut State) {
        s.bytes(&mut self.vram);
        self.regs.sync(s);
        self.palette.sync(s);
        self.flags.sync(s);
        self.frame_irq.sync(s);
        self.line_irq.sync(s);
        self.collided.sync(s);
        self.odd.sync(s);
        self.pointer.sync(s);
        self.first.sync(s);
        self.half.sync(s);
        self.colour_first.sync(s);
        self.colour_half.sync(s);
        self.buffer.sync(s);
        self.request.sync(s);
        self.engine.sync(s);
        self.line.sync(s);
        self.line_start.sync(s);
        self.step.sync(s);
        self.now.sync(s);
        self.event.sync(s);
        self.inside.sync(s);
        self.lit.sync(s);
        self.row.sync(s);
        self.blink.sync(s);
        self.blinks.sync(s);
        self.missed.sync(s);
        self.skipped.sync(s);
        self.f_at.sync(s);
        self.h_at.sync(s);
        s.bytes(&mut self.sprites);
        self.any.sync(s);
        self.frame_number.sync(s);
        if s.loading() {
            if self.now < self.line_start && self.line_start - self.now > LINE * 2 || self.step > 35 || self.line > 320 {
                s.fail();
                (self.now, self.line_start, self.step, self.line) = (0, 0, 0, 0);
            }
            self.engine.width = self.engine.width.max(1);
            self.colour_all();
            self.frame_ready = false;
        }
    }
}
