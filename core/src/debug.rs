//! The debugger: breakpoints of every sort, stepping, tracing and profiling.
//! None of it changes what the machine does, only when it stops.

use crate::board::{Board, Seen, Watch};
use crate::machine::{Machine, Stop};
use crate::{basic, place, z80};
use crate::expr::{self, Scope};
use crate::symbols::Symbols;
use std::collections::{HashMap, HashSet, VecDeque};
use std::hash::{BuildHasherDefault, Hasher};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Execute,
    Read,
    Write,
    Access,
    /// A port's read, or written.
    In,
    Out,
    /// The end of a picture's (1), a line's (2), or any (0).
    Interrupt,
    /// It's halted with interrupts off, or gone where there's no program: which means it's crashed.
    Crash,
    /// The picture gets to a line.
    Scanline,
    /// BASIC gets to a line; `address` is its number.
    Basic,
}
pub const KINDS: [(&str, Kind); 10] = [
    ("execute", Kind::Execute), ("read", Kind::Read), ("write", Kind::Write), ("access", Kind::Access), ("in", Kind::In), ("out", Kind::Out),
    ("interrupt", Kind::Interrupt), ("crash", Kind::Crash), ("scanline", Kind::Scanline), ("basic", Kind::Basic),
];
/// What an interrupt breakpoint's address means.
pub const SOURCES: [&str; 3] = ["any", "frame", "line"];

#[derive(Clone, Debug)]
pub struct Breakpoint {
    pub id: u32,
    pub kind: Kind,
    pub address: u32,
    pub length: u32,
    /// Only when this is true (if it isn't empty).
    pub condition: String,
    /// Write this to the log, and carry on.
    pub log: String,
    /// Let it pass this many times first.
    pub ignore: u32,
    pub hits: u32,
    pub enabled: bool,
}

/// What a step is waiting for.
#[derive(Clone, PartialEq, Debug)]
pub enum Goal {
    Instructions(u64),
    /// An address, with the stack at least this high (so not in a deeper call).
    At { pc: u32, sp: u16 },
    /// The stack above this: the call's returned.
    Out(u16),
    Frame(u64),
    /// A line of the picture, after a time.
    Scanline(u16, u64),
    Interrupt(u64),
    /// Another line of BASIC, or the same again, or that it's finished. The line, and the statement in it.
    Basic { line: u16, at: u16 },
    /// Another source line: `over` stays out of calls; `away` is where a call being stepped over returns to.
    Line { file: String, line: u32, over: bool, away: Option<(u32, u16)> },
}

#[derive(Clone, Debug, Default)]
pub struct Reason {
    /// "breakpoint" or "step".
    pub kind: String,
    pub text: String,
    pub breakpoint: Option<u32>,
}

#[derive(Clone, Copy)]
pub struct Traced {
    pub pc: u32,
    pub op: [u8; 4],
    pub at: u64,
    /// The registers after it.
    pub af: u16,
    pub bc: u16,
    pub de: u16,
    pub hl: u16,
    pub sp: u16,
}

pub struct LogLine {
    pub number: u64,
    pub at: u64,
    pub text: String,
}

#[derive(Default)]
pub struct Quick(u64);
impl Hasher for Quick {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, b: &[u8]) {
        for b in b {
            self.write_u32(*b as u32);
        }
    }
    fn write_u32(&mut self, v: u32) {
        self.0 = (self.0 ^ v as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(23);
    }
}
type Set = HashSet<u32, BuildHasherDefault<Quick>>;
/// Clocks spent on, and times through, each address.
pub type Profile = HashMap<u32, (u64, u32), BuildHasherDefault<Quick>>;

pub struct Debugger {
    pub breakpoints: Vec<Breakpoint>,
    next_id: u32,
    /// Addresses with an execution breakpoint; and ranges of them.
    marked: Set,
    ranges: Vec<(u32, u32)>,
    any_execute: bool,
    any_interrupt: bool,
    any_crash: bool,
    any_line: bool,
    any_watch: bool,
    any_basic: bool,
    pub goal: Option<Goal>,
    pub reason: Option<Reason>,
    /// Don't stop at the instruction execution's resuming from (the time it was at).
    pub pass: u64,
    pub trace_on: bool,
    pub trace: VecDeque<Traced>,
    pub trace_size: usize,
    pub profile_on: bool,
    pub profile: Profile,
    pub log: VecDeque<LogLine>,
    pub log_total: u64,
    line_was: u16,
}

impl Default for Debugger {
    fn default() -> Self {
        Debugger {
            breakpoints: vec![], next_id: 1, marked: Set::default(), ranges: vec![], any_execute: false, any_interrupt: false, any_crash: false, any_line: false, any_watch: false, any_basic: false, goal: None, reason: None, pass: u64::MAX,
            trace_on: false, trace: VecDeque::new(), trace_size: 1 << 16, profile_on: false, profile: Profile::default(), log: VecDeque::new(), log_total: 0, line_was: 0,
        }
    }
}

/// Registers, symbols and memory, for expressions.
pub struct View<'a> {
    pub c: &'a Machine,
    pub symbols: &'a Symbols,
}
impl Scope for View<'_> {
    fn name(&self, n: &str) -> Option<i64> {
        // (A program's own Frame or Zero comes before the machine's, but not one called B.)
        let l = n.to_lowercase();
        let first = slot(&l).is_some() || PAIRS.iter().any(|p| p.0 == l) || matches!(l.as_str(), "sp" | "pc" | "ix" | "iy") || l.ends_with('\'');
        let theirs = || self.symbols.address(n);
        if first { None } else { theirs() }.or_else(|| register(self.c, n)).or_else(theirs).map(i64::from)
    }
    fn read(&self, a: u32, bytes: u32) -> u32 {
        read(self.c, a, bytes)
    }
}
/// Memory, wherever `a` is: see `place`.
pub fn read(c: &Machine, a: u32, bytes: u32) -> u32 {
    (0..bytes).rev().fold(0, |v, i| v << 8 | c.board.peek8(along(a, i)) as u32)
}
/// Further on: which for the processor's own addresses is wherever it'd see next, and otherwise the same memory.
pub fn along(a: u32, by: u32) -> u32 {
    if a & place::PLACE != 0 {
        place::at(place::physical(a).wrapping_add(by), place::logical(a).wrapping_add(by as u16))
    } else if a < 0x1_0000 {
        a.wrapping_add(by) & 0xFFFF
    } else {
        a.wrapping_add(by)
    }
}

const PAIRS: [(&str, usize, usize); 4] = [("bc", z80::B, z80::C), ("de", z80::D, z80::E), ("hl", z80::H, z80::L), ("af", z80::A, z80::F)];

fn slot(n: &str) -> Option<usize> {
    ["b", "c", "d", "e", "h", "l", "f", "a"].iter().position(|r| *r == n)
}

/// A register's value, or something else about the machine.
pub fn register(c: &Machine, n: &str) -> Option<u32> {
    let l = n.to_lowercase();
    let (z, b) = (&c.cpu, &c.board);
    let (l, set) = match l.strip_suffix('\'') {
        Some(l) => (l, &z.alt),
        None => (l.as_str(), &z.r),
    };
    if let Some(i) = slot(l) {
        return Some(set[i] as u32);
    }
    if let Some(p) = PAIRS.iter().find(|p| p.0 == l) {
        return Some((set[p.1] as u32) << 8 | set[p.2] as u32);
    }
    if n.ends_with('\'') {
        return None;
    }
    let flag = |b: u8| (z.r[z80::F] & b != 0) as u32;
    Some(match l {
        "ix" => z.ix as u32,
        "iy" => z.iy as u32,
        "ixh" => z.ix as u32 >> 8,
        "ixl" => z.ix as u32 & 255,
        "iyh" => z.iy as u32 >> 8,
        "iyl" => z.iy as u32 & 255,
        "sp" => z.sp as u32,
        "pc" => c.pc(),
        "i" => z.i as u32,
        "r" => z.refresh as u32,
        "im" => z.im as u32,
        "iff" => z.iff1 as u32,
        "carry" => flag(z80::CF),
        "zero" => flag(z80::ZF),
        "sign" => flag(z80::SF),
        "parity" => flag(z80::PF),
        "frame" => b.vdp.frame_number as u32,
        "scanline" => b.vdp.line as u32,
        "dot" => b.vdp.dot(b.now) as u32,
        "cycles" => b.now as u32,
        "basicline" => basic_line(c) as u32,
        "vblank" => b.vdp.vblank() as u32,
        _ => return None,
    })
}

pub fn set_register(c: &mut Machine, n: &str, v: u32) -> bool {
    let l = n.to_lowercase();
    let z = &mut c.cpu;
    let (l, set) = match l.strip_suffix('\'') {
        Some(l) => (l, &mut z.alt),
        None => (l.as_str(), &mut z.r),
    };
    if let Some(i) = slot(l) {
        set[i] = v as u8;
    } else if let Some(p) = PAIRS.iter().find(|p| p.0 == l) {
        (set[p.1], set[p.2]) = ((v >> 8) as u8, v as u8);
    } else if n.ends_with('\'') {
        return false;
    } else {
        match l {
            "ix" => z.ix = v as u16,
            "iy" => z.iy = v as u16,
            "sp" => z.sp = v as u16,
            // (Where it is in the banks there are now: they're for the program to change.)
            "pc" => (z.pc, z.halted) = (place::logical(v), false),
            "i" => z.i = v as u8,
            "r" => z.refresh = v as u8,
            "im" => z.im = v.min(2) as u8,
            "iff" => (z.iff1, z.iff2) = (v != 0, v != 0),
            _ => return false,
        }
    }
    true
}

fn word(c: &Machine, a: u16) -> u16 {
    u16::from_le_bytes([c.board.peek16(a), c.board.peek16(a.wrapping_add(1))])
}
/// The line BASIC's running, or 0.
pub fn basic_line(c: &Machine) -> u16 {
    let there = c.board.roms.has_basic() && (0x8001..0xF380).contains(&word(c, basic::START));
    match word(c, basic::CURRENT) { n if there && n < 0xFFFE => n, _ => 0 }
}
/// If BASIC's about to run a statement: its line, and where it is.
#[inline(always)]
pub fn statement(c: &Machine) -> Option<(u16, u16)> {
    if c.cpu.pc != basic::STATEMENT {
        return None;
    }
    Some((basic_line(c), c.cpu.hl())).filter(|s| s.0 > 0)
}
/// If it's the first in its line, which.
fn starting(c: &Machine) -> Option<u16> {
    let (l, mut at) = statement(c)?;
    while c.board.peek16(at.wrapping_sub(1)) == b' ' {
        at = at.wrapping_sub(1);
    }
    // (It's there, or at the end of the line's number just before it.)
    [1, 2].iter().any(|n| word(c, at.wrapping_sub(*n)) == l && c.board.peek16(at.wrapping_sub(n + 3)) == 0).then_some(l)
}

pub struct CallFrame {
    pub pc: u32,
    /// Where it was called, on the stack.
    pub sp: u16,
    /// What was called: 0 if it can't be told.
    pub function: u32,
}

/// The calls that led here: addresses on the stack that come just after a CALL or RST. (Going by the banks there are now.)
pub fn call_stack(c: &Machine) -> Vec<CallFrame> {
    let b = &c.board;
    let byte = |a: u16| b.peek16(a);
    let word = |a: u16| u16::from_le_bytes([byte(a), byte(a.wrapping_add(1))]);
    let code = |a: u16| b.is_memory(b.physical(a));
    let mut out = vec![CallFrame { pc: c.pc(), sp: c.cpu.sp, function: 0 }];
    let mut sp = c.cpu.sp;
    for _ in 0..256 {
        if !(0x4000..0xFFFC).contains(&sp) || out.len() > 40 {
            break;
        }
        let ret = word(sp);
        let (op, rst) = (byte(ret.wrapping_sub(3)), byte(ret.wrapping_sub(1)));
        let called = if ret > 3 && code(ret.wrapping_sub(3)) && (op == 0xCD || op & 0xC7 == 0xC4) {
            Some((3, word(ret.wrapping_sub(2))))
        } else if ret > 1 && code(ret.wrapping_sub(1)) && rst & 0xC7 == 0xC7 && rst != 0xFF {
            Some((1, (rst & 0x38) as u16))
        } else {
            None
        };
        // (Things are pushed in pairs.)
        if let Some((n, function)) = called.filter(|x| code(x.1)) {
            out.last_mut().unwrap().function = c.place(function);
            out.push(CallFrame { pc: c.place(ret.wrapping_sub(n)), sp, function: 0 });
        }
        sp = sp.wrapping_add(2);
    }
    out
}

/// What a breakpoint's looked up by: one on a plain address is for whatever's there, and the others for one thing, wherever it is.
fn key(a: u32) -> u32 {
    if a < 0x1_0000 { a } else { place::PLACE | place::physical(a) }
}
pub fn covers(b: &Breakpoint, pc: u32) -> bool {
    let at = if b.address < 0x1_0000 { place::logical(pc) as u32 } else { key(pc) };
    at.wrapping_sub(key(b.address)) < b.length
}
fn same(pc: u32, to: u32) -> bool {
    if to < 0x1_0000 { place::logical(pc) as u32 == to } else { key(pc) == key(to) }
}

impl Debugger {
    pub fn add(&mut self, kind: Kind, address: u32, length: u32) -> &mut Breakpoint {
        let id = self.next_id;
        self.next_id += 1;
        self.breakpoints.push(Breakpoint { id, kind, address, length: length.max(1), condition: String::new(), log: String::new(), ignore: 0, hits: 0, enabled: true });
        self.breakpoints.last_mut().unwrap()
    }

    /// Call after changing the breakpoints.
    pub fn refresh(&mut self, b: &mut Board) {
        self.marked.clear();
        self.ranges.clear();
        (self.any_execute, self.any_interrupt, self.any_crash, self.any_line, self.any_watch, self.any_basic) = (false, false, false, false, false, false);
        b.watches.clear();
        b.seen.clear();
        for p in self.breakpoints.iter().filter(|b| b.enabled) {
            match p.kind {
                Kind::Execute => {
                    self.any_execute = true;
                    let from = key(p.address);
                    if p.length <= 1024 {
                        self.marked.extend(from..from + p.length);
                    } else {
                        self.ranges.push((from, p.length));
                    }
                }
                Kind::Interrupt => self.any_interrupt = true,
                Kind::Crash => self.any_crash = true,
                Kind::Scanline => self.any_line = true,
                Kind::Basic => self.any_basic = true,
                Kind::Read | Kind::Write | Kind::Access => {
                    self.any_watch = true;
                    let from = key(p.address);
                    b.watches.push(Watch { id: p.id, from, length: p.length, read: p.kind != Kind::Write, write: p.kind != Kind::Read });
                }
                Kind::In | Kind::Out => {
                    self.any_watch = true;
                    b.watches.push(Watch { id: p.id, from: place::PORT | p.address & 0xFF, length: p.length, read: p.kind == Kind::In, write: p.kind == Kind::Out });
                }
            }
        }
        self.line_was = b.vdp.line;
    }

    pub fn active(&self) -> bool {
        self.any_execute || self.any_interrupt || self.any_crash || self.any_line || self.any_watch || self.any_basic || self.goal.is_some() || self.trace_on || self.profile_on
    }

    pub fn write_log(&mut self, at: u64, text: String) {
        self.log_total += 1;
        self.log.push_back(LogLine { number: self.log_total, at, text });
        if self.log.len() > 10_000 {
            self.log.pop_front();
        }
    }

    /// `Machine::run`, watching.
    pub fn run(&mut self, c: &mut Machine, target: u64, symbols: &Symbols) -> Stop {
        self.reason = None;
        while c.board.now < target {
            if c.board.now != self.pass {
                if let Some(r) = self.before(c, symbols) {
                    self.reason = Some(r);
                    self.goal = None;
                    return Stop::Debugger;
                }
            }
            if self.step(c, symbols) {
                self.goal = None;
                return Stop::Debugger;
            }
            if matches!(self.goal, Some(Goal::Scanline(line, after)) if c.board.now > after && c.board.vdp.line_start > after && c.board.vdp.line == line) {
                return self.reached("a scanline");
            }
            if c.board.vdp.frame_ready {
                c.board.vdp.frame_ready = false;
                if matches!(self.goal, Some(Goal::Frame(n)) if c.board.vdp.frame_number >= n) {
                    return self.reached("a frame");
                }
                return Stop::Frame;
            }
        }
        Stop::Done
    }

    fn reached(&mut self, what: &str) -> Stop {
        self.goal = None;
        self.reason = Some(stepped(&format!("Stepped to {what}.")));
        Stop::Debugger
    }

    /// Sees whether any breakpoint of a kind that `suits` stops it.
    fn any(&mut self, c: &Machine, symbols: &Symbols, text: &str, suits: impl Fn(&Breakpoint) -> bool) -> bool {
        for n in 0..self.breakpoints.len() {
            if self.breakpoints[n].enabled && suits(&self.breakpoints[n]) {
                if let Some(r) = self.hit(n, c, symbols, text) {
                    self.reason = Some(r);
                    return true;
                }
            }
        }
        false
    }

    /// One instruction, recorded. True if something in it should stop the machine.
    fn step(&mut self, c: &mut Machine, symbols: &Symbols) -> bool {
        let (pc, at, sp) = (c.pc(), c.board.now, c.cpu.sp);
        let (frame, _) = c.board.vdp.waiting();
        let (instructions, interrupts) = (c.cpu.instructions, c.cpu.interrupts);
        let over = matches!(self.goal, Some(Goal::Line { over: true, away: None, .. }));
        let first = if over { c.board.peek8(pc) } else { 0 };
        let op = if self.trace_on { std::array::from_fn(|i| c.board.peek16(c.cpu.pc.wrapping_add(i as u16))) } else { [0; 4] };
        c.step();
        let ran = c.cpu.instructions != instructions;
        if self.profile_on && ran {
            let e = self.profile.entry(pc).or_insert((0, 0));
            *e = (e.0 + c.board.now - at, e.1.saturating_add(1));
        }
        if self.trace_on && ran {
            if self.trace.len() >= self.trace_size {
                self.trace.pop_front();
            }
            let z = &c.cpu;
            self.trace.push_back(Traced { pc, op, at, af: z.af(), bc: z.bc(), de: z.de(), hl: z.hl(), sp: z.sp });
        }
        if !c.board.seen.is_empty() {
            for s in std::mem::take(&mut c.board.seen) {
                if self.any(c, symbols, &tell(symbols, pc, &s), |b| b.id == s.id) {
                    return true;
                }
            }
        }
        if self.any_interrupt && c.cpu.interrupts != interrupts {
            let which = if frame { 1 } else { 2 };
            let text = format!("{} at {}", if frame { "The end of the picture interrupted it," } else { "The line’s interrupt," }, symbols.name(pc));
            if self.any(c, symbols, &text, |b| b.kind == Kind::Interrupt && (b.address == 0 || b.address == which)) {
                return true;
            }
        }
        if self.any_crash && c.crashed() {
            let text = if c.cpu.halted { format!("It halted with interrupts off, at {}", symbols.name(pc)) } else { format!("It’s gone from {} to {}, where there’s no program", symbols.name(pc), symbols.name(c.pc())) };
            if self.any(c, symbols, &text, |b| b.kind == Kind::Crash) {
                return true;
            }
        }
        if self.any_line {
            let line = c.board.vdp.line;
            if line != self.line_was {
                // (One instruction can go on for more than a line.)
                let from = if line > self.line_was { self.line_was + 1 } else { 0 };
                self.line_was = line;
                let text = format!("The picture got to line {line}, at {}", symbols.name(c.pc()));
                if self.any(c, symbols, &text, |b| b.kind == Kind::Scanline && b.address <= line as u32 && b.address.saturating_add(b.length) > from as u32) {
                    return true;
                }
            }
        }
        match &mut self.goal {
            Some(Goal::Instructions(n)) => {
                *n = n.saturating_sub(1);
                if *n == 0 {
                    self.reason = Some(stepped("Stepped."));
                    return true;
                }
            }
            Some(Goal::Out(slot)) if ran && c.cpu.sp > *slot => {
                self.reason = Some(stepped("Stepped out."));
                return true;
            }
            Some(Goal::Interrupt(n)) if c.cpu.interrupts > *n => {
                self.reason = Some(stepped("Stepped to an interrupt."));
                return true;
            }
            Some(Goal::Line { over: true, away: away @ None, .. }) => {
                let to = if ran { along(pc, if first & 0xC7 == 0xC7 || first == 0x76 { 1 } else { 3 }) } else { pc };
                if !ran || first == 0xCD || first & 0xC7 == 0xC4 || first & 0xC7 == 0xC7 || first == 0x76 {
                    *away = Some((to, sp));
                }
            }
            _ => {}
        }
        false
    }

    /// Whether to stop before the instruction at PC.
    #[inline(always)]
    fn before(&mut self, c: &Machine, symbols: &Symbols) -> Option<Reason> {
        let pc = c.pc();
        match &mut self.goal {
            Some(Goal::At { pc: to, sp }) if !c.cpu.halted && c.cpu.sp >= *sp && same(pc, *to) => return Some(stepped("Stepped.")),
            Some(Goal::Line { file, line, away, .. }) => {
                if away.is_some_and(|(to, sp)| pc == to && c.cpu.sp >= sp && !c.cpu.halted) {
                    *away = None;
                }
                if away.is_none() && symbols.line(pc).is_some_and(|(f, l)| l != *line || f != file) {
                    return Some(stepped("Stepped."));
                }
            }
            Some(Goal::Basic { line, at }) => {
                if let Some((l, hl)) = statement(c) {
                    if l != *line || hl <= *at {
                        return Some(stepped(&format!("Stepped to line {l}.")));
                    }
                    *at = hl;
                } else if basic_line(c) == 0 {
                    return Some(stepped("BASIC finished."));
                }
            }
            _ => {}
        }
        if self.any_basic {
            if let Some(l) = starting(c) {
                if self.any(c, symbols, &format!("Reached line {l}"), |b| b.kind == Kind::Basic && b.address == l as u32) {
                    return self.reason.take();
                }
            }
        }
        if self.any_execute {
            if self.is_marked(pc) && self.any(c, symbols, &format!("Reached {}", symbols.name(pc)), |b| b.kind == Kind::Execute && covers(b, pc)) {
                return self.reason.take();
            }
        }
        None
    }
    #[inline(always)]
    fn is_marked(&self, pc: u32) -> bool {
        [place::logical(pc) as u32, key(pc)].iter().any(|at| self.marked.contains(at) || self.ranges.iter().any(|r| at.wrapping_sub(r.0) < r.1))
    }

    /// A breakpoint's been met: whether it stops.
    fn hit(&mut self, n: usize, c: &Machine, symbols: &Symbols, text: &str) -> Option<Reason> {
        let view = View { c, symbols };
        let b = &mut self.breakpoints[n];
        if !b.condition.is_empty() {
            match expr::eval(&b.condition, &view) {
                Ok(0) => return None,
                Ok(_) => {}
                Err(e) => return Some(Reason { kind: "breakpoint".into(), text: format!("{text}, but its condition doesn’t work: {e}"), breakpoint: Some(b.id) }),
            }
        }
        b.hits += 1;
        if b.hits <= b.ignore {
            return None;
        }
        if !b.log.is_empty() {
            let line = expr::format(&b.log, &view);
            self.write_log(c.board.now, line);
            return None;
        }
        Some(Reason { kind: "breakpoint".into(), text: text.into(), breakpoint: Some(b.id) })
    }

    /// Whether a plain breakpoint would stop here: for running backwards, so nothing's counted or logged.
    /// `was` is the instruction just run.
    pub fn would_stop(&self, c: &mut Machine, symbols: &Symbols, was: u32) -> Option<(u32, String)> {
        let seen = std::mem::take(&mut c.board.seen);
        let c = &*c;
        let view = View { c, symbols };
        let ok = |b: &Breakpoint| b.enabled && b.log.is_empty() && (b.condition.is_empty() || expr::eval(&b.condition, &view).is_ok_and(|v| v != 0));
        for s in &seen {
            if self.breakpoints.iter().any(|b| b.id == s.id && ok(b)) {
                return Some((s.id, tell(symbols, was, s)));
            }
        }
        if self.any_basic {
            if let Some(l) = starting(c) {
                if let Some(b) = self.breakpoints.iter().find(|b| b.kind == Kind::Basic && b.address == l as u32 && ok(b)) {
                    return Some((b.id, format!("Went back to line {l}")));
                }
            }
        }
        if self.any_execute {
            let pc = c.pc();
            if self.is_marked(pc) {
                if let Some(b) = self.breakpoints.iter().find(|b| b.kind == Kind::Execute && covers(b, pc) && ok(b)) {
                    return Some((b.id, format!("Went back to {}", symbols.name(pc))));
                }
            }
        }
        None
    }
}

fn stepped(t: &str) -> Reason {
    Reason { kind: "step".into(), text: t.into(), breakpoint: None }
}
fn tell(symbols: &Symbols, pc: u32, s: &Seen) -> String {
    let from = symbols.name(pc);
    if s.address & place::PLACE == 0 {
        let to = crate::names::port(s.address as u8);
        return if s.write { format!("{from} sent ${:02X} to {to}", s.value) } else { format!("{from} read ${:02X} from {to}", s.value) };
    }
    let to = symbols.name(s.address);
    if s.write { format!("{from} wrote ${:02X} to {to} (it was ${:02X})", s.value, s.was) } else { format!("{from} read ${:02X} from {to}", s.value) }
}
