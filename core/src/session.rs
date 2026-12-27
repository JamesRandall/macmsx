//! An MSX with its debugger, its last minute, and its symbols: what an app,
//! an agent or the command line drives. Anything that isn't needed every
//! frame is a named command, in and out as JSON.

use crate::board::HZ;
use crate::cart::{Cart, Mapper, MAPPERS};
use crate::debug::{self, Breakpoint, Debugger, Goal, Kind, Reason, View, KINDS, SOURCES};
use crate::disc::{self, Disc};
use crate::keys::{self, Keys, NO_KEYS};
use crate::machine::{Machine, Setup, Stop, READY, SIZES};
use crate::pads::{self, PORTS};
use crate::place::{self, CARTS, DISK, KANJI, MAIN, MUSIC, RAM, SAVES, SUB, VRAM};
use crate::rewind::Rewinder;
use crate::roms::{self, Library, Rom, REGIONS, SYSTEMS};
use crate::symbols::Symbols;
use crate::tape::{self, Tape};
use crate::{basic, expr, inspect, names, png, z80asm as asm, z80dis as disasm, zip};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

struct Kept {
    state: Vec<u8>,
    setup: Setup,
    library: Library,
    carts: [Option<Arc<Cart>>; 2],
    discs: [Option<Arc<Disc>>; 2],
    tape: Option<Arc<Tape>>,
    at: u64,
}

pub struct Session {
    pub machine: Machine,
    pub debug: Debugger,
    pub rewind: Rewinder,
    pub symbols: Symbols,
    snapshots: BTreeMap<String, Kept>,
    /// The names of what's in a program that was assembled, which come back if symbols are cleared.
    source: Option<asm::Program>,
}

type Answer = Result<Value, String>;

/// Something to put in the machine, from a file.
enum Media {
    Tape(Tape),
    Disc(Disc),
    Cart(Cart),
    /// One of MacMSX's own states.
    State(Vec<u8>),
    /// BASIC, ready to go in memory.
    Basic(Vec<u8>),
    /// Machine code as BSAVE has it: where it goes, where it starts, and what it is.
    Binary(u16, u16, Vec<u8>),
    Source,
}

/// What to say when it has to have BASIC, and hasn't.
const NO_BASIC: &str = "That needs BASIC, and C-BIOS hasn’t any: it only starts cartridges, and discs that don’t need BASIC. Choose the included BASIC, or add a real MSX’s ROMs, in Settings ▸ ROMs.";

impl Session {
    /// `roms` is the ZIP of the ones that come with it.
    pub fn new(roms: &[u8]) -> Result<Session, String> {
        let mut machine = Machine::new(Library::new(roms)?, Setup::default());
        machine.board.clock.set(0);
        Ok(Session { machine, debug: Debugger::default(), rewind: Rewinder::default(), symbols: Symbols::default(), snapshots: BTreeMap::new(), source: None })
    }

    /// Runs for up to so many clocks, or until a frame ends or the debugger stops it.
    pub fn run(&mut self, clocks: u64) -> Stop {
        let c = &mut self.machine;
        self.rewind.truncate(c.board.now);
        self.rewind.capture_if_due(c);
        let target = c.board.now + clocks;
        let stop = if self.debug.active() {
            let stop = self.debug.run(c, target, &self.symbols);
            if stop == Stop::Debugger {
                // Going on from here doesn't stop here again.
                self.debug.pass = c.board.now;
            }
            stop
        } else {
            c.run(target)
        };
        c.settle();
        if stop == Stop::Debugger {
            c.compose();
        }
        stop
    }

    pub fn input(&mut self, keys: Keys) {
        self.rewind.input(&mut self.machine, keys);
    }

    /// Something from outside changed the machine: the past before it still leads up to it, but doesn't lead past it.
    fn changed(&mut self) {
        self.rewind.truncate(self.machine.board.now);
        self.rewind.capture(&mut self.machine, true);
        self.debug.refresh(&mut self.machine.board);
    }
    /// It's a different machine now: there's no past.
    fn restarted(&mut self) {
        self.rewind.reset();
        self.debug.goal = None;
        self.debug.pass = u64::MAX;
        self.debug.trace.clear();
        self.debug.refresh(&mut self.machine.board);
    }

    pub fn load_state(&mut self, data: &[u8]) -> Result<(), String> {
        // (What's held down, and who's plugged in, is as it is now.)
        let keys = self.machine.keys();
        self.machine.load_state(data)?;
        self.machine.input(keys);
        self.restarted();
        Ok(())
    }

    /// Puts back what a cartridge saved. Best before it's run.
    pub fn load_ram(&mut self, slot: usize, d: &[u8]) -> bool {
        let ok = slot < 2 && self.machine.board.load_saved(slot, d);
        if ok {
            self.changed();
        }
        ok
    }

    pub fn peek(&self, a: u32, out: &mut [u8]) {
        for (i, b) in out.iter_mut().enumerate() {
            *b = self.machine.board.peek8(debug::along(a, i as u32));
        }
    }

    // MARK: Going back

    /// Steps back one instruction.
    fn back(&mut self) -> bool {
        let now = self.machine.board.now;
        let Some(from) = self.rewind.before(now) else { return false };
        let mut last = None;
        let mut ran = u64::MAX;
        self.rewind.replay(&mut self.machine, from, |c| {
            let there = c.board.now >= now;
            // (Not every moment of a wait.)
            if !there && c.cpu.instructions + c.cpu.interrupts != ran {
                ran = c.cpu.instructions + c.cpu.interrupts;
                last = Some(c.board.now);
            }
            there
        });
        match last {
            Some(at) => self.go_to(at),
            None => self.go_to(now) && false,
        }
    }

    fn go_to(&mut self, at: u64) -> bool {
        let ok = self.rewind.go_to(&mut self.machine, at);
        if ok {
            self.debug.pass = self.machine.board.now;
            self.debug.goal = None;
            self.debug.refresh(&mut self.machine.board);
        }
        ok
    }

    /// Runs backwards to the last time a breakpoint would have stopped it.
    fn reverse_continue(&mut self) -> Option<Reason> {
        let now = self.machine.board.now;
        let mut end = now;
        while let Some(from) = self.rewind.before(end) {
            let mut found = None;
            let (debug, symbols) = (&self.debug, &self.symbols);
            let mut was = 0;
            self.rewind.replay(&mut self.machine, from, |c| {
                if c.board.now >= end {
                    return true;
                }
                if let Some(hit) = debug.would_stop(c, symbols, was) {
                    found = Some((c.board.now, hit));
                }
                was = c.pc();
                false
            });
            if let Some((at, (id, text))) = found {
                self.go_to(at);
                return Some(Reason { kind: "breakpoint".into(), text, breakpoint: Some(id) });
            }
            end = self.rewind.snapshots[from].at;
        }
        self.go_to(now);
        None
    }

    // MARK: Starting things

    /// Off and on. (The time's told to it then, if it's been said.)
    fn power(&mut self) {
        self.machine.power_cycle();
        self.restarted();
    }

    /// Takes out whatever would start instead of BASIC, or of a disc: but not what's only there to be used.
    fn clear_slots(&mut self) {
        for n in 0..2 {
            let keep = self.machine.board.slots[n].cart.as_ref().is_none_or(|c| !c.starts && !c.basic || matches!(c.mapper, Mapper::FmPac | Mapper::SoundCartridge));
            if !keep {
                self.machine.insert_cart(n, None);
            }
        }
    }

    /// Off and on, and through to BASIC's Ok, with nothing else getting in the way.
    fn boot(&mut self) -> Result<(), String> {
        if !self.machine.board.roms.has_basic() {
            return Err(NO_BASIC.into());
        }
        self.clear_slots();
        let discs = [0, 1].map(|n| self.machine.board.fdc.drives[n].disc.clone());
        for n in 0..2 {
            self.machine.board.fdc.drives[n].disc = None;
        }
        let c = &mut self.machine;
        c.input(NO_KEYS);
        c.power_cycle();
        c.type_text(&READY.to_string());
        let end = c.board.now + 30 * HZ;
        while c.board.now < end && c.is_typing() {
            c.run(end);
            c.board.sound.output.clear();
        }
        let ready = c.ready();
        c.stop_typing();
        for (n, d) in discs.into_iter().enumerate() {
            c.insert_disc(n, d);
        }
        self.restarted();
        if ready { Ok(()) } else { Err("BASIC never got as far as saying Ok.".into()) }
    }

    /// Makes a program the one BASIC has.
    fn set_program(&mut self, p: &[u8]) -> Result<(), String> {
        let b = &mut self.machine.board;
        let word = |b: &crate::board::Board, a: u16| u16::from_le_bytes([b.peek16(a), b.peek16(a + 1)]);
        let at = word(b, basic::START);
        if !(0x8001..0xE000).contains(&at) {
            return Err("BASIC isn’t there to be given it.".into());
        }
        let end = at as usize + p.len();
        // (Its variables go after it, and there has to be some room for them, and for the stack.)
        if end + 1024 > word(b, 0xF672) as usize {
            return Err("That program’s too big for the memory BASIC has.".into());
        }
        let mut p = p.to_vec();
        // Each line says where the next is.
        for l in basic::list(&p, false).iter().map(|l| l.at).chain([p.len() - 2]).collect::<Vec<_>>().windows(2) {
            p[l[0]..l[0] + 2].copy_from_slice(&(at + l[1] as u16).to_le_bytes());
        }
        b.poke8(at as u32 - 1, 0);
        p.iter().enumerate().for_each(|(i, v)| _ = b.poke8(at as u32 + i as u32, *v));
        for w in [basic::VARIABLES, basic::ARRAYS, basic::FREE] {
            (0..2).for_each(|i| _ = b.poke8((w + i) as u32, (end as u16).to_le_bytes()[i as usize]));
        }
        Ok(())
    }

    /// Puts code in memory and starts it, as USR would.
    fn start_code(&mut self, parts: &[(u16, Vec<u8>)], entry: u16) -> Result<(), String> {
        for (at, p) in parts {
            if (*at as usize) < 0x8000 || *at as usize + p.len() > 0xF380 {
                return Err(format!("With BASIC there, a program can go from $8000 to $F37F, and this has something at {}. (A cartridge starts with “AB”, at $4000.)", place::text(if *at < 0x8000 { *at as u32 } else { 0xF380 })));
            }
        }
        self.boot()?;
        // (BASIC keeps below it, if there's room to.)
        let low = parts.iter().map(|p| p.0).min().unwrap_or(0);
        let clear = if low >= 0x9000 { format!("CLEAR 200,&H{low:04X}:") } else { String::new() };
        for (at, p) in parts {
            p.iter().enumerate().for_each(|(i, v)| _ = self.machine.board.poke8(*at as u32 + i as u32, *v));
        }
        self.machine.type_text(&format!("{clear}DEFUSR=&H{entry:04X}:A=USR(0)\n"));
        Ok(())
    }

    /// Works out what a file is, and puts it in: starting it if asked.
    fn open(&mut self, a: &Value) -> Answer {
        let path = text(a, "path")?;
        let start = a["start"].as_bool().unwrap_or(true);
        let drive = drive(a);
        let slot = slot(a);
        let (name, media) = if Path::new(path).is_dir() {
            (file_name(path), Media::Disc(Disc::of_folder(Path::new(path))?))
        } else {
            let (name, data) = read_media(path, a["member"].as_str())?;
            let m = recognise(&name, &data, mapper(a)?, self.machine.board.roms.japanese())?;
            (name, m)
        };
        let mut answer = json!({"name": name, "started": start});
        match media {
            Media::Tape(t) => {
                answer = merge(inspect::tape(&t), answer);
                let kind = t.files().first().map(|f| f.kind);
                let t = Some(Arc::new(t));
                if start {
                    let command = a["command"].as_str().map(|c| format!("{c}\n")).or(kind.map(|k| tape::command(k).into()));
                    self.boot()?;
                    self.machine.insert_tape(t);
                    if let Some(c) = command {
                        // (Each line once the last's done.)
                        c.lines().for_each(|l| self.machine.type_text(&format!("{READY}{l}\n")));
                    } else {
                        answer["started"] = json!(false);
                    }
                    self.restarted();
                } else {
                    self.machine.insert_tape(t);
                    self.changed();
                }
            }
            Media::Disc(mut d) => {
                d.protected = flag(a, "protected");
                answer = merge(inspect::disc(&d), answer);
                let command = a["command"].as_str().map(String::from).or(inspect::start_command(&d));
                if start && !self.machine.board.roms.has_basic() && inspect::needs_basic(&d) {
                    return Err(NO_BASIC.into());
                }
                let d = Some(Arc::new(d));
                if self.machine.board.make.drives as usize <= drive {
                    if !start {
                        return Err(if drive == 0 { "There’s no disc drive: see the Machine menu." } else { "There’s only the one disc drive: see the Machine menu." }.into());
                    }
                    self.machine.setup.drives = drive as u8 + 1;
                }
                if start {
                    self.clear_slots();
                    self.machine.insert_disc(drive, d);
                    self.power();
                    if let Some(c) = command.filter(|_| self.machine.board.roms.has_basic()) {
                        let c = if drive == 1 { c.replacen('"', "\"B:", 1) } else { c };
                        self.machine.type_text(&format!("{READY}{c}\n"));
                    }
                } else {
                    self.machine.insert_disc(drive, d);
                    self.changed();
                }
            }
            Media::Cart(c) => {
                answer = merge(inspect::cart(&c), answer);
                answer["slot"] = json!(slot + 1);
                self.insert(slot, c, start);
            }
            Media::State(d) => {
                self.load_state(&d)?;
                answer["kind"] = json!("state");
            }
            Media::Basic(p) => {
                self.boot()?;
                self.set_program(&p)?;
                if start {
                    self.machine.type_text("RUN\n");
                }
                answer = merge(json!({"kind": "basic", "lines": basic::list(&p, false).len(), "length": p.len()}), answer);
                self.restarted();
            }
            Media::Binary(at, entry, p) => {
                answer = merge(json!({"kind": "binary", "load": at, "entry": entry, "length": p.len()}), answer);
                self.start_code(&[(at, p)], entry)?;
                self.restarted();
            }
            Media::Source => {
                let p = asm::assemble_file(Path::new(path))?;
                let entry = if p.is_cartridge() {
                    let c = cartridge(&p, path)?;
                    answer = merge(inspect::cart(&c), answer);
                    answer["slot"] = json!(slot + 1);
                    // (Where it starts is in its header.)
                    let at = c.rom.get(if c.start == 0 { 0x4002..0x4004 } else { 2..4 }).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]));
                    self.insert(slot, c, true);
                    place::at(CARTS[slot] + at.wrapping_sub(self.machine.board.slots[slot].cart.as_ref().unwrap().start.min(at)) as u32, at)
                } else {
                    self.start_code(&p.parts(), p.first())?;
                    self.restarted();
                    p.first() as u32
                };
                self.symbols.clear();
                self.symbols.take(&p);
                answer = merge(answer, json!({"kind": "source", "entry": entry, "symbols": p.labels.len(), "bytes": p.lines.iter().map(|l| l.bytes.len()).sum::<usize>()}));
                self.source = Some(p);
                if flag(a, "stopAtStart") {
                    self.debug.goal = Some(Goal::At { pc: entry, sp: 0 });
                }
            }
        }
        if !matches!(answer["kind"].as_str(), Some("source" | "state")) && start {
            // Another program's names are no use to this one; and it might have some of its own beside it.
            self.symbols.clear();
            self.source = None;
            let p = PathBuf::from(path);
            for e in ["sym", "noi", "map"] {
                let f = p.with_extension(e);
                if f != p && f.is_file() && self.symbols.load(&f).is_ok() {
                    answer["symbols"] = json!(self.symbols.len());
                    break;
                }
            }
        }
        Ok(answer)
    }
    fn insert(&mut self, slot: usize, c: Cart, start: bool) {
        // (Whatever else would start first goes.)
        if start && slot == 0 && self.machine.board.slots[1].cart.as_ref().is_some_and(|c| c.starts && c.mapper != Mapper::FmPac) {
            self.machine.insert_cart(1, None);
        }
        self.machine.insert_cart(slot, Some(Arc::new(c)));
        if start {
            self.power();
        } else {
            self.changed();
        }
    }

    // MARK: Commands

    pub fn command(&mut self, name: &str, a: &Value) -> Answer {
        let c = &mut self.machine;
        match name {
            "status" => Ok(self.status()),
            "registers" => Ok(inspect::registers(c)),
            "hardware" => Ok(inspect::hardware(c)),
            "sprites" => Ok(inspect::sprites(c)),
            "machine" => Ok(inspect::machine(c)),
            "set_machine" => self.set_machine(a),
            "open" => self.open(a),
            "tape" => self.tape(a),
            "disc" => self.disc(a),
            "cartridge" => self.cartridge(a),
            "set_register" => {
                let v = self.number(a, "value")?;
                let n = text(a, "name")?;
                if !debug::set_register(&mut self.machine, n, v) {
                    return Err(format!("There’s no register called “{n}”."));
                }
                self.changed();
                Ok(json!({"name": n, "value": v}))
            }
            "peek" => {
                let at = self.number(a, "address")?;
                let n = (self.number_or(a, "length", 256)? as usize).min(1 << 20);
                let mut b = vec![0; n];
                self.peek_in(a["space"].as_str().unwrap_or("cpu"), at, &mut b)?;
                Ok(json!({"address": at, "hex": hex(&b), "place": place::text(at)}))
            }
            "poke" => {
                let at = self.number(a, "address")?;
                let b = self.bytes(a)?;
                self.poke_in(a["space"].as_str().unwrap_or("cpu"), at, &b)?;
                Ok(json!({"address": at, "written": b.len()}))
            }
            "memories" => Ok(self.sizes()),
            "search" => self.search(a),
            "disassemble" => self.disassemble(a),
            "assemble" => {
                let at = self.where_is(a, "address")?;
                let view = View { c: &self.machine, symbols: &self.symbols };
                let p = asm::assemble(text(a, "source")?, at, &view)?;
                let labels: BTreeMap<&str, u32> = p.labels.iter().map(|l| (l.0.as_str(), l.1)).collect();
                let out: Vec<Value> = p.lines.iter().map(|l| json!({"address": l.address, "hex": hex(&l.bytes), "source": l.source})).collect();
                let write = flag(a, "write");
                if write {
                    let b = &mut self.machine.board;
                    if let Some(l) = p.lines.iter().find(|l| !b.is_memory(l.address)) {
                        return Err(format!("There’s no memory at {}.", place::text(l.address)));
                    }
                    for l in &p.lines {
                        for (i, v) in l.bytes.iter().enumerate() {
                            b.poke8(debug::along(l.address, i as u32), *v);
                        }
                    }
                }
                let bytes: usize = p.lines.iter().map(|l| l.bytes.len()).sum();
                let answer = json!({"lines": out, "labels": labels, "bytes": bytes, "written": write});
                if write {
                    self.changed();
                }
                Ok(answer)
            }
            "evaluate" => {
                let v = expr::eval(text(a, "expression")?, &View { c, symbols: &self.symbols })? as u32;
                Ok(json!({"value": v, "signed": v as i32, "symbol": self.symbols.describe(v)}))
            }
            "call_stack" => {
                let frames = debug::call_stack(c);
                Ok(frames.iter().map(|f| {
                    let l = self.symbols.line(f.pc);
                    json!({"pc": f.pc, "function": f.function, "sp": f.sp, "name": self.symbols.describe(f.pc), "file": l.map(|l| l.0), "line": l.map(|l| l.1)})
                }).collect())
            }
            "breakpoints" => Ok(self.debug.breakpoints.iter().map(|b| self.describe(b)).collect()),
            "add_breakpoint" => self.add_breakpoint(a),
            "update_breakpoint" => {
                let id = a["id"].as_u64().ok_or("Which one? It needs an “id”.")? as u32;
                self.check(a)?;
                let b = self.debug.breakpoints.iter_mut().find(|b| b.id == id).ok_or(format!("There’s no breakpoint {id}."))?;
                set(b, a);
                self.debug.refresh(&mut self.machine.board);
                let b = self.debug.breakpoints.iter().find(|b| b.id == id).unwrap();
                Ok(self.describe(b))
            }
            "delete_breakpoint" => {
                let before = self.debug.breakpoints.len();
                match a["id"].as_u64() {
                    Some(id) => self.debug.breakpoints.retain(|b| b.id != id as u32),
                    None if flag(a, "all") => self.debug.breakpoints.clear(),
                    None => return Err("Which one? It needs an “id”, or “all”.".into()),
                }
                self.debug.refresh(&mut self.machine.board);
                Ok(json!({"deleted": before - self.debug.breakpoints.len()}))
            }
            "step" => self.step(a),
            "cancel_step" => {
                self.debug.goal = None;
                Ok(Value::Null)
            }
            "stop_reason" => Ok(self.debug.reason.as_ref().map_or(Value::Null, reason)),
            "back" => {
                let n = self.number_or(a, "count", 1)?.clamp(1, 1000);
                let mut done = 0;
                while done < n && self.back() {
                    done += 1;
                }
                if done == 0 {
                    return Err("There’s nothing further back.".into());
                }
                Ok(self.place())
            }
            "reverse_continue" => match self.reverse_continue() {
                Some(r) => {
                    let mut p = self.place();
                    p["reason"] = reason(&r);
                    Ok(p)
                }
                None => Err("None of the breakpoints was met in the time there is to go back over.".into()),
            },
            "rewind" => {
                let s = a["seconds"].as_f64().unwrap_or(1.0).max(0.0);
                let at = c.board.now.saturating_sub((s * HZ as f64) as u64);
                let at = at.max(self.rewind.oldest().ok_or("There’s nothing to go back to.")?);
                self.go_to(at);
                Ok(self.place())
            }
            "go_to" => {
                let at = a["at"].as_u64().ok_or("It needs a time, “at”.")?;
                if !self.go_to(at) {
                    return Err("That’s too long ago.".into());
                }
                Ok(self.place())
            }
            "timeline" => {
                let s: Vec<u64> = self.rewind.snapshots.iter().map(|s| s.at).collect();
                Ok(json!({"now": c.board.now, "snapshots": s, "bytes": self.rewind.bytes(), "hz": HZ}))
            }
            "trace" => self.trace(a),
            "profile" => self.profile(a),
            "log" => {
                let since = a["since"].as_u64().unwrap_or(0);
                let hz = HZ as f64;
                let lines: Vec<Value> = self.debug.log.iter().filter(|l| l.number > since).map(|l| json!({"number": l.number, "seconds": l.at as f64 / hz, "text": l.text})).collect();
                Ok(json!({"lines": lines, "last": self.debug.log_total}))
            }
            "clear_log" => {
                self.debug.log.clear();
                Ok(Value::Null)
            }
            "load_symbols" => {
                if flag(a, "replace") {
                    self.symbols.clear();
                }
                let symbols = self.symbols.load(Path::new(text(a, "path")?))?;
                Ok(json!({"symbols": symbols, "total": self.symbols.len(), "files": self.symbols.files.len()}))
            }
            "clear_symbols" => {
                self.symbols.clear();
                if let Some(p) = &self.source {
                    self.symbols.take(p);
                }
                Ok(Value::Null)
            }
            "add_symbol" => {
                let at = self.where_is(a, "address")?;
                self.symbols.add(text(a, "name")?, at);
                Ok(json!({"address": at}))
            }
            "find_symbols" => {
                let max = self.number_or(a, "max", 100)? as usize;
                let found = self.symbols.search(a["text"].as_str().unwrap_or(""), max);
                Ok(found.iter().map(|s| json!({"name": s.0, "address": s.1})).collect())
            }
            "source_line" => {
                let at = self.where_is(a, "address")?;
                Ok(self.symbols.line(at).map_or(Value::Null, |(f, l)| json!({"file": f, "line": l})))
            }
            "line_address" => {
                let l = self.symbols.line_address(text(a, "file")?, self.number(a, "line")?);
                Ok(l.map_or(Value::Null, |(at, line)| json!({"address": at, "line": line})))
            }
            "source_files" => Ok(json!(self.symbols.files)),
            "power_cycle" => {
                self.power();
                Ok(self.place())
            }
            "reset" => {
                c.reset();
                self.restarted();
                Ok(self.place())
            }
            "printer" => {
                let from = a["since"].as_u64().unwrap_or(0);
                let b = &c.board;
                let kept = b.printed_total - b.printed.len() as u64;
                let p = &b.printed[(from.clamp(kept, b.printed_total) - kept) as usize..];
                Ok(json!({"hex": hex(p), "text": p.iter().filter(|c| **c >= 32 || **c == 10).map(|c| if *c == 10 { '\n' } else { keys::shown(*c, b.roms.japanese()) }).collect::<String>(), "total": b.printed_total}))
            }

            // MARK: BASIC
            "screen_text" => {
                let l = c.screen_text();
                Ok(json!({"text": l.join("\n").trim_end(), "mode": c.board.vdp.mode_name(), "columns": c.board.vdp.mode().columns()}))
            }
            "listing" => Ok(inspect::listing(c)),
            "set_listing" => {
                let p = basic::tokenise(text(a, "text")?, c.board.roms.japanese())?;
                if !c.ready() || flag(a, "restart") || flag(a, "run") {
                    self.boot()?;
                }
                self.set_program(&p)?;
                if flag(a, "run") {
                    self.machine.type_text("RUN\n");
                }
                self.changed();
                Ok(json!({"lines": basic::list(&p, false).len(), "bytes": p.len()}))
            }
            "variables" => {
                if !c.board.roms.has_basic() {
                    return Err(NO_BASIC.into());
                }
                let b = &c.board;
                Ok(basic::variables(&|a| b.peek16(a), b.roms.japanese()).iter().map(|v| json!({"name": v.name, "value": v.value, "address": v.address, "kind": v.kind})).collect())
            }
            "type" => {
                c.type_text(text(a, "text")?);
                self.changed();
                Ok(Value::Null)
            }
            "stop_typing" => {
                c.stop_typing();
                self.changed();
                Ok(Value::Null)
            }
            "keys" => {
                // Held until this is next called.
                let mut k = NO_KEYS;
                k[12..].copy_from_slice(&c.keys()[12..]);
                (k[13], k[17]) = (0, 0);
                for n in a["keys"].as_array().unwrap_or(&vec![]) {
                    let n = n.as_str().unwrap_or("");
                    keys::press(&mut k, keys::named(n).ok_or(format!("There’s no “{n}” key. They’re: {}.", keys::KEYS.map(|k| k.0).join(", ")))?, true);
                }
                self.input(k);
                Ok(Value::Null)
            }
            // What's in a joystick port, and what's pressed on it.
            "input" => {
                let port = a["port"].as_u64().unwrap_or(1).clamp(1, 2) as usize - 1;
                let mut k = c.keys();
                let p = 12 + port * 4;
                if let Some(n) = a["kind"].as_str() {
                    let kind = PORTS.iter().position(|x| *x == n).ok_or(format!("“{n}” can’t be plugged in: it’s {}.", PORTS.join(", ")))? as u8;
                    if kind != k[p] {
                        (k[p], k[p + 1]) = (kind, 0);
                    }
                }
                if let Some(l) = a["buttons"].as_array() {
                    let l: Vec<&str> = l.iter().filter_map(|b| b.as_str()).collect();
                    k[p + 1] = pads::buttons(&l)?;
                }
                let by = |n: &str| a[n].as_i64().unwrap_or(0).clamp(-127, 127) as i8 as u8;
                (k[p + 2], k[p + 3]) = (by("x"), by("y"));
                self.input(k);
                Ok(Value::Null)
            }

            "options" => {
                if let Some(v) = a["rewind"].as_bool() {
                    self.rewind.enabled = v;
                    if !v {
                        self.rewind.reset();
                    }
                }
                if let Some(v) = a["tapeSound"].as_bool() {
                    c.board.tape_sound = v;
                }
                if let Some(v) = a["mutedVoices"].as_u64() {
                    c.settle();
                    c.board.sound.muted = v as u32 & ((1 << crate::sound::VOICES.len()) - 1);
                }
                if let Some(v) = a["hiddenLayers"].as_u64() {
                    c.board.vdp.hidden = v as u8 & 3;
                }
                if let Some(v) = a["logPicture"].as_bool() {
                    c.board.vdp.log_changes = v;
                }
                // Seconds since the start of 1980, where whoever's using it is.
                if let Some(v) = a["today"].as_u64() {
                    c.today = v;
                    if flag(a, "setClock") {
                        c.board.clock.set(v);
                    }
                }
                Ok(json!({"rewind": self.rewind.enabled, "tapeSound": c.board.tape_sound, "mutedVoices": c.board.sound.muted, "hiddenLayers": c.board.vdp.hidden, "logPicture": c.board.vdp.log_changes}))
            }
            // What was written to the video chip in the last frame, and where the beam was.
            "picture_log" => {
                if !c.board.vdp.log_changes {
                    c.board.vdp.log_changes = true;
                    return Ok(json!({"on": true, "changes": []}));
                }
                let max = a["max"].as_u64().unwrap_or(2000) as usize;
                let v: Vec<Value> = c.board.vdp.last_changes.iter().take(max).map(|x| {
                    let (px, py) = c.board.vdp.on_picture(x.line, x.dot);
                    json!({"line": x.line, "dot": x.dot, "x": px, "y": py, "register": x.register, "name": inspect::logged(x.register), "address": x.address, "value": x.value})
                }).collect();
                Ok(json!({"on": true, "changes": v, "total": c.board.vdp.last_changes.len()}))
            }
            "save_picture" => {
                let (w, _, px) = inspect::picture(c, a["what"].as_str().unwrap_or("screen"), a)?;
                std::fs::write(text(a, "path")?, png::encode(&px, w, 1, 1)).map_err(|e| e.to_string())?;
                Ok(json!({"width": w, "height": px.len() / w.max(1)}))
            }
            "keep" => {
                let n = a["name"].as_str().unwrap_or("snapshot").to_string();
                let b = &c.board;
                let (carts, discs) = ([0, 1].map(|n| b.slots[n].cart.clone()), [0, 1].map(|n| b.fdc.drives[n].disc.clone()));
                let (tape, at) = (b.tape.tape.clone(), b.now);
                self.snapshots.insert(n.clone(), Kept { state: c.save_state(), setup: c.setup, library: c.library.clone(), carts, discs, tape, at });
                Ok(json!({"name": n, "seconds": self.machine.seconds()}))
            }
            "restore" => {
                let n = a["name"].as_str().unwrap_or("snapshot");
                let k = self.snapshots.get(n).ok_or(format!("There’s no snapshot called “{n}”."))?;
                let state = k.state.clone();
                (c.setup, c.library) = (k.setup, k.library.clone());
                for i in 0..2 {
                    if c.board.slots[i].cart.as_ref().map(|c| (c.id, c.mapper)) != k.carts[i].as_ref().map(|c| (c.id, c.mapper)) {
                        c.insert_cart(i, k.carts[i].clone());
                    }
                }
                c.power_cycle();
                for i in 0..2 {
                    c.board.fdc.drives[i].disc = k.discs[i].clone();
                }
                c.board.tape.tape = k.tape.clone();
                self.load_state(&state)?;
                Ok(self.place())
            }
            "snapshots" => Ok(self.snapshots.iter().map(|(n, k)| json!({"name": n, "seconds": k.at as f64 / HZ as f64})).collect()),
            "save_state" => {
                let b = c.save_state();
                std::fs::write(text(a, "path")?, &b).map_err(|e| e.to_string())?;
                Ok(json!({"size": b.len()}))
            }
            "save_ram" => {
                let b = c.board.saved(slot(a));
                if b.is_empty() {
                    return Err("It hasn’t saved anything.".into());
                }
                std::fs::write(text(a, "path")?, &b).map_err(|e| e.to_string())?;
                Ok(json!({"size": b.len()}))
            }
            "load_ram" => {
                let b = std::fs::read(text(a, "path")?).map_err(|e| e.to_string())?;
                if !self.load_ram(slot(a), &b) {
                    return Err("This cartridge has nothing to keep it in.".into());
                }
                Ok(json!({"size": b.len()}))
            }
            "clear_ram" => {
                let n = slot(a);
                let x = c.board.slots[n].cart.clone();
                c.insert_cart(n, x);
                self.power();
                Ok(self.place())
            }
            // What the clock's battery keeps besides the time: how an MSX2 was set up.
            "clock_memory" => {
                if let Some(h) = a["hex"].as_str() {
                    c.board.clock.load(&unhex(h).ok_or("That isn’t hex bytes.")?);
                    self.changed();
                }
                Ok(json!({"hex": hex(&self.machine.board.clock.saved())}))
            }
            _ => Err(format!("There’s no “{name}” command.")),
        }
    }

    fn set_machine(&mut self, a: &Value) -> Answer {
        let c = &mut self.machine;
        let (was, mut own) = (c.setup, c.library.own.clone());
        let mut s = c.setup;
        if let Some(n) = a["machine"].as_str() {
            s.generation = ["msx1", "msx2", "msx2+"].iter().position(|m| m.eq_ignore_ascii_case(n)).ok_or(format!("“{n}” isn’t one it can be: it’s msx1, msx2 or msx2+."))? as u8;
        }
        if let Some(n) = a["region"].as_str() {
            s.region = if n.is_empty() || n == "auto" { None } else { Some(REGIONS.iter().find(|r| r.0.eq_ignore_ascii_case(n)).ok_or(format!("“{n}” isn’t one it can be: it’s auto, {}.", REGIONS.map(|r| r.0).join(", ")))?.1) };
        }
        if let Some(n) = a["system"].as_str() {
            s.system = SYSTEMS.iter().find(|r| r.0.eq_ignore_ascii_case(n)).ok_or(format!("“{n}” isn’t one it can be: it’s {}.", SYSTEMS.map(|r| r.0).join(", ")))?.1;
        }
        if let Some(n) = a["ram"].as_u64() {
            s.ram = SIZES.into_iter().find(|x| *x as u64 == n).ok_or(format!("It can have {} K.", SIZES.map(|s| s.to_string()).join(", ")))?;
        }
        if let Some(n) = a["drives"].as_u64() {
            s.drives = n.min(2) as u8;
        }
        if let Some(v) = a["music"].as_bool() {
            s.fm = v;
        }
        if let Some(v) = a["fastDiscs"].as_bool() {
            s.fast_discs = v;
            c.board.fdc.fast = v;
        }
        // Someone's own ROMs, by their paths: the included ones stand in for any that aren't there.
        if let Some(l) = a["roms"].as_array() {
            own.clear();
            for p in l {
                let p = p.as_str().or(p["path"].as_str()).ok_or("It needs the paths of the ROMs.")?;
                let found = roms::identify(&std::fs::read(p).map_err(|e| format!("{p}: {e}"))?);
                if found.is_empty() {
                    return Err(format!("{p}: that isn’t a ROM MacMSX knows."));
                }
                own.extend(found.into_iter().map(Arc::new));
            }
        }
        let marks = |l: &[Arc<Rom>]| l.iter().map(|r| r.crc).collect::<Vec<_>>();
        // (Nothing's forgotten if nothing's different.)
        let fresh = Setup { fast_discs: was.fast_discs, ..s } != was || marks(&own) != marks(&c.library.own);
        c.setup = s;
        c.library.own = own;
        if fresh {
            self.power();
        }
        Ok(inspect::machine(&self.machine))
    }

    fn cartridge(&mut self, a: &Value) -> Answer {
        let n = slot(a);
        let x = self.machine.board.slots[n].cart.clone();
        let there = || x.clone().ok_or(format!("There’s nothing in slot {}.", n + 1));
        match a["do"].as_str() {
            Some("eject") => {
                self.machine.insert_cart(n, None);
                self.power();
            }
            // Konami's, that games on disc use for its sound and its memory.
            Some("sound") => self.insert(n, Cart::sound(), true),
            Some("mapper") => {
                let c = there()?.with(mapper(a)?);
                self.insert(n, c, true);
            }
            Some("save") => {
                let c = there()?;
                std::fs::write(text(a, "path")?, c.file()).map_err(|e| e.to_string())?;
                return Ok(json!({"size": c.size}));
            }
            Some(x) => return Err(format!("A cartridge can’t “{x}”: eject, sound, mapper or save.")),
            None => {}
        }
        Ok(inspect::cartridge(&self.machine, n))
    }

    fn tape(&mut self, a: &Value) -> Answer {
        let c = &mut self.machine;
        c.settle();
        let d = &mut c.board.tape;
        match a["do"].as_str() {
            Some("play") => {
                if d.tape.is_none() {
                    return Err("There’s no tape in.".into());
                }
                (d.playing, d.recording) = (true, false);
            }
            Some("stop") => d.playing = false,
            Some("rewind") => d.seek(0),
            Some("seek") => d.seek((a["seconds"].as_f64().unwrap_or(0.0).max(0.0) * HZ as f64) as u64),
            Some("eject") => c.insert_tape(None),
            Some("record") => {
                d.insert(None);
                d.record(true);
            }
            Some("finish") => {
                let t = d.finish_recording().ok_or("Nothing’s been saved to it.")?;
                if let Some(p) = a["path"].as_str() {
                    std::fs::write(p, &t).map_err(|e| e.to_string())?;
                }
                c.insert_tape(Some(Arc::new(Tape::open(&t)?)));
            }
            Some(x) => return Err(format!("A tape can’t “{x}”: play, stop, rewind, seek, eject, record or finish.")),
            None => {}
        }
        if a["do"].is_string() {
            self.changed();
        }
        let mut v = inspect::tape_deck(&self.machine);
        if let Some(t) = &self.machine.board.tape.tape {
            v["contents"] = inspect::tape(t);
        }
        Ok(v)
    }

    fn disc(&mut self, a: &Value) -> Answer {
        let n = drive(a);
        let c = &mut self.machine;
        let none = || String::from("There’s no disc in the drive.");
        let mut d = c.board.fdc.drives[n].disc.clone();
        match a["do"].as_str() {
            Some("eject") => d = None,
            Some("blank") => d = Some(Arc::new(blank(a)?)),
            Some("protect") => Arc::make_mut(d.as_mut().ok_or_else(none)?).protected = a["on"].as_bool().unwrap_or(true),
            Some("save") => {
                let d = d.ok_or_else(none)?;
                std::fs::write(text(a, "path")?, &d.data).map_err(|e| e.to_string())?;
                return Ok(json!({"writes": d.writes}));
            }
            Some("add") => add_file(Arc::make_mut(d.as_mut().ok_or_else(none)?), a, c.board.roms.japanese())?,
            Some("extract") => return extract(d.as_ref().ok_or_else(none)?, a, c.board.roms.japanese()),
            Some("delete") => {
                let d = Arc::make_mut(d.as_mut().ok_or_else(none)?);
                let f = d.find(text(a, "file")?).ok_or("That file isn’t on the disc.")?;
                d.delete(&f);
            }
            Some(x) => return Err(format!("A disc can’t “{x}”: eject, blank, protect, save, add, extract or delete.")),
            None => {}
        }
        if a["do"].is_string() {
            c.insert_disc(n, d);
            self.changed();
        }
        Ok(self.machine.board.fdc.drives[n].disc.as_ref().map_or(Value::Null, |d| {
            let mut v = inspect::disc(d);
            v["writes"] = json!(d.writes);
            v
        }))
    }

    fn status(&self) -> Value {
        let c = &self.machine;
        let b = &c.board;
        let pc = c.pc();
        json!({
            "seconds": c.seconds(), "cycles": b.now, "frame": b.vdp.frame_number, "pc": pc, "place": self.symbols.describe(pc), "crashed": c.crashed(), "mode": b.vdp.mode_name(), "width": b.vdp.frame.width, "height": b.vdp.frame.height, "refresh": b.refresh_rate(),
            "machine": inspect::machine(c), "tape": inspect::tape_deck(c), "typing": c.is_typing(), "printed": b.printed_total, "basicLine": debug::basic_line(c), "ready": c.ready(),
            "cartridges": ([0, 1].map(|n| inspect::cartridge(c, n))), "discs": (0..2).map(|i| b.fdc.drives[i].disc.is_some()).collect::<Vec<_>>(),
            "breakpoints": self.debug.breakpoints.len(), "symbols": self.symbols.len(),
            "canRewindSeconds": self.rewind.oldest().map_or(0.0, |o| (b.now.saturating_sub(o)) as f64 / HZ as f64),
        })
    }

    fn instruction(&self, at: u32) -> disasm::Instruction {
        let b = &self.machine.board;
        let from = place::logical(at);
        let mut i = disasm::disassemble(from, &|a| b.peek8(debug::along(at, a.wrapping_sub(from) as u32)), &|a| self.symbols.label(self.beside(at, a as u16)));
        i.target = i.target.map(|t| self.beside(at, t as u16));
        i
    }
    /// Where an address is to code that's at a place: in the same bank, or the same ROM if it hasn't any, or else whatever's there now.
    fn beside(&self, at: u32, a: u16) -> u32 {
        let (p, from) = (place::physical(at), place::logical(at));
        let whole = match p {
            0..RAM => self.machine.board.slots[(p >> 22) as usize].is_plain() && (0x4000..0xC000).contains(&a),
            RAM..MAIN => a >> 14 == from >> 14,
            MAIN..SUB => a < 0x8000,
            SUB..DISK => a < 0x4000,
            _ => false,
        };
        let to = p.wrapping_add((a as u32).wrapping_sub(from as u32));
        if a >> 13 == from >> 13 || whole && self.machine.board.is_memory(to) { place::at(to, a) } else { self.machine.place(a) }
    }

    /// Where it's stopped, for the ends of steps.
    fn place(&self) -> Value {
        let c = &self.machine;
        let pc = c.pc();
        let l = self.symbols.line(pc);
        json!({"pc": pc, "place": self.symbols.describe(pc), "instruction": self.instruction(pc).text, "seconds": c.seconds(), "cycles": c.board.now, "frame": c.board.vdp.frame_number, "basicLine": debug::basic_line(c), "file": l.map(|l| l.0), "line": l.map(|l| l.1)})
    }

    /// A number, or an expression that makes one.
    fn number(&self, a: &Value, key: &str) -> Result<u32, String> {
        match &a[key] {
            Value::Number(n) => n.as_i64().map(|v| v as u32).ok_or(format!("“{key}” should be a whole number.")),
            Value::String(s) => Ok(expr::eval(s, &View { c: &self.machine, symbols: &self.symbols })? as u32),
            _ => Err(format!("It needs “{key}”.")),
        }
    }
    fn number_or(&self, a: &Value, key: &str, or: u32) -> Result<u32, String> {
        if a[key].is_null() { Ok(or) } else { self.number(a, key) }
    }

    /// An address, with the bank it's in: what the processor sees there now, if it doesn't say.
    fn where_is(&self, a: &Value, key: &str) -> Result<u32, String> {
        let v = self.number(a, key)?;
        Ok(self.full(v))
    }
    fn full(&self, v: u32) -> u32 {
        let c = &self.machine;
        if v & place::PLACE != 0 { v } else if v < 0x1_0000 { c.place(v as u16) } else { c.locate(v) }
    }

    /// Bytes as `hex`, `text`, or a `value` of a `size`.
    fn bytes(&self, a: &Value) -> Result<Vec<u8>, String> {
        if let Some(h) = a["hex"].as_str() {
            return unhex(h).ok_or("That isn’t hex bytes.".into());
        }
        if let Some(t) = a["text"].as_str() {
            return Ok(keys::bytes(t, self.machine.board.roms.japanese()));
        }
        let v = self.number(a, "value").map_err(|_| "It needs “hex”, “text” or a “value”.")?;
        let n = self.number_or(a, "size", if v > 0xFFFF { 4 } else if v > 0xFF { 2 } else { 1 })?;
        if !(1..=4).contains(&n) {
            return Err("The size can be 1 to 4 bytes.".into());
        }
        Ok(v.to_le_bytes()[..n as usize].to_vec())
    }

    /// Where one of the machine's memories is, and how big it is: none at all for ones it hasn't got.
    fn space(&self, n: &str) -> Option<(u32, usize)> {
        let b = &self.machine.board;
        let r = &b.roms;
        let cart = |n: usize| b.slots[n].cart.as_ref().map_or(0, |c| c.rom.len());
        let rom = |r: &Option<Arc<Rom>>, most: usize| r.as_ref().map_or(0, |r| r.data.len().min(most));
        Some(match n {
            "ram" => (RAM, b.ram.len()),
            "vram" => (VRAM, b.vdp.vram.len()),
            "cart1" => (CARTS[0], cart(0)),
            "cart2" => (CARTS[1], cart(1)),
            "save1" => (SAVES[0], b.saves[0].len()),
            "save2" => (SAVES[1], b.saves[1].len()),
            "bios" => (MAIN, if r.logo.is_some() { 0xC000 } else { 0x8000 }),
            "sub" => (SUB, rom(&r.sub, 0xC000).max(if r.driver.is_some() { 0xC000 } else { 0 })),
            "disk" => (DISK, rom(&r.disk, 0x4000)),
            "music" => (MUSIC, rom(&r.music, 0x4000)),
            "kanji" => (KANJI, rom(&r.kanji, 0x4_0000)),
            _ => return None,
        })
    }
    fn unknown(n: &str) -> String {
        format!("“{n}” isn’t one of its memories: they’re {}.", SPACES.join(", "))
    }
    /// Reads one of the machine's memories: they're not all where the processor can see them.
    fn peek_in(&self, space: &str, at: u32, out: &mut [u8]) -> Result<(), String> {
        let b = &self.machine.board;
        match space {
            "cpu" => self.peek(at, out),
            "palette" => out.iter_mut().enumerate().for_each(|(i, o)| *o = b.vdp.palette.get((at as usize + i) / 2).map_or(0, |c| c.to_le_bytes()[(at as usize + i) & 1])),
            "registers" => out.iter_mut().enumerate().for_each(|(i, o)| *o = b.vdp.regs.get(at as usize + i).copied().unwrap_or(0)),
            _ => {
                let (base, size) = self.space(space).ok_or_else(|| Self::unknown(space))?;
                out.iter_mut().enumerate().for_each(|(i, o)| *o = if at as usize + i < size { b.peek8(place::at(base + at + i as u32, 0)) } else { 0 });
            }
        }
        Ok(())
    }
    fn sizes(&self) -> Value {
        let mut v = json!({"cpu": 0x1_0000, "palette": if self.machine.board.vdp.is_old() { 0 } else { 32 }, "registers": if self.machine.board.vdp.is_old() { 8 } else { 47 }});
        for n in SPACES.iter().filter(|n| !matches!(**n, "cpu" | "palette" | "registers")) {
            v[n] = json!(self.space(n).unwrap().1);
        }
        v
    }
    fn poke_in(&mut self, space: &str, at: u32, d: &[u8]) -> Result<(), String> {
        if space == "cpu" {
            return if self.write(at, d) { Ok(()) } else { Err("There’s no memory there that can be changed.".into()) };
        }
        let size = self.sizes()[space].as_u64().ok_or_else(|| Self::unknown(space))? as usize;
        if at as usize + d.len() > size {
            return Err(if size == 0 { "This machine hasn’t any of that.".into() } else { format!("That’s past the end: there are {size} bytes.") });
        }
        // (What's been drawn already was drawn from what was there.)
        self.machine.settle();
        let base = self.space(space).map(|s| s.0);
        let b = &mut self.machine.board;
        for (i, v) in d.iter().enumerate().map(|(i, v)| (at as usize + i, *v)) {
            match space {
                "palette" => {
                    let mut c = b.vdp.palette[i / 2].to_le_bytes();
                    c[i & 1] = v & 0x77;
                    b.vdp.palette[i / 2] = u16::from_le_bytes(c);
                    b.vdp.changed();
                }
                "registers" => b.vdp.poke_register(i, v),
                _ => _ = b.poke8(place::at(base.unwrap() + i as u32, 0), v),
            }
        }
        self.changed();
        Ok(())
    }

    pub fn write(&mut self, at: u32, b: &[u8]) -> bool {
        let ok = b.iter().enumerate().all(|(i, v)| {
            let to = self.full(debug::along(at, i as u32));
            self.machine.board.poke8(to, *v)
        });
        self.changed();
        ok
    }

    /// Looks through all the memory that a program can change.
    fn search(&self, a: &Value) -> Answer {
        let want = self.bytes(a)?;
        if want.is_empty() {
            return Err("What for?".into());
        }
        let max = self.number_or(a, "max", 100)? as usize;
        let b = &self.machine.board;
        let mut found: Vec<u32> = Vec::new();
        if let Some(l) = a["within"].as_array() {
            // Narrowing down an earlier search.
            found.extend(l.iter().filter_map(|x| x.as_u64()).map(|x| x as u32).filter(|x| want.iter().enumerate().all(|(i, w)| b.peek8(debug::along(*x, i as u32)) == *w)));
        } else {
            for (base, d) in [(RAM, &b.ram[..]), (SAVES[0], &b.saves[0][..]), (SAVES[1], &b.saves[1][..]), (VRAM, &b.vdp.vram[..])] {
                for i in 0..(d.len() + 1).saturating_sub(want.len()) {
                    if d[i] == want[0] && d[i..i + want.len()] == want[..] {
                        found.push(self.machine.locate(base + i as u32));
                    }
                }
            }
        }
        let total = found.len();
        found.truncate(max);
        Ok(json!({"addresses": found, "total": total}))
    }

    fn disassemble(&self, a: &Value) -> Answer {
        let c = &self.machine;
        let pc = c.pc();
        let target = if a["address"].is_null() { pc } else { self.where_is(a, "address")? };
        let mut at = target;
        let before = self.number_or(a, "before", 0)?.min(4096) as usize;
        let count = self.number_or(a, "count", 32)?.min(4096) as usize;
        if before > 0 {
            // Instructions are of any length: start well before, and it falls into step. From wherever comes out right, that is, if any does.
            let far = (before as u32 * 3 + 10).min(target & 0x1FFF);
            let mut best: Vec<u32> = vec![];
            for off in 0..7.min(far + 1) {
                let (mut starts, mut q) = (vec![], target - far + off);
                while q < target {
                    starts.push(q);
                    q += self.instruction(q).bytes.len() as u32;
                }
                if q == target || best.is_empty() {
                    best = starts;
                }
                if q == target {
                    break;
                }
            }
            at = best[best.len().saturating_sub(before)..].first().copied().unwrap_or(at);
        }
        let mut last = None;
        let mut out: Vec<Value> = vec![];
        for _ in 0..count {
            let i = self.instruction(at);
            let (mut n, mut text) = (i.bytes.len(), i.text.clone());
            // (If it never fell into step, make it. And what isn't memory isn't instructions.)
            let short = target.wrapping_sub(at) as usize;
            if at < target && short < n {
                n = short;
                text = format!("db    {}", i.bytes[..n].iter().map(|b| format!("${b:02X}")).collect::<Vec<_>>().join(","));
            }
            if !c.board.is_memory(at) {
                (n, text) = (1, "—".into());
            }
            let current = place::physical(at) == place::physical(pc);
            let mut v = json!({"address": at, "hex": spaced(&i.bytes[..n]), "current": current, "text": text});
            if let Some(s) = self.symbols.exact(at) {
                v["symbol"] = json!(s);
            }
            if let Some(l) = self.symbols.line(at) {
                if last != Some(l) {
                    v["file"] = json!(l.0);
                    v["line"] = json!(l.1);
                }
                last = Some(l);
            }
            if let Some(t) = i.target {
                v["target"] = json!(t);
            }
            if let Some(b) = self.debug.breakpoints.iter().find(|b| b.kind == Kind::Execute && debug::covers(b, at)) {
                v["breakpoint"] = json!(b.id);
                v["breakpointEnabled"] = json!(b.enabled);
            }
            if let Some(p) = self.debug.profile.get(&at) {
                v["count"] = json!(p.1);
                v["cycles"] = json!(p.0);
            }
            if current {
                if let Some(a) = pointed(&i.text, &c.cpu) {
                    let to = c.place(a);
                    v["note"] = json!(format!("{} = ${:02X}", self.symbols.name(to), c.board.peek8(to)));
                }
            }
            out.push(v);
            // (On into the next bank only if that's what would be there.)
            let next = place::logical(at).wrapping_add(n as u16);
            at = if next & 0x1FFF < n as u16 && c.place(place::logical(at)) == at { c.place(next) } else { debug::along(at, n as u32) };
        }
        Ok(json!(out))
    }

    /// Conditions are tried once, so mistakes show now and not later.
    fn check(&self, a: &Value) -> Result<(), String> {
        match a["condition"].as_str() {
            Some(s) if !s.is_empty() => {
                let r = expr::eval(s, &View { c: &self.machine, symbols: &self.symbols });
                r.map(|_| ()).or_else(|e| if e.contains("zero") { Ok(()) } else { Err(e) })
            }
            _ => Ok(()),
        }
    }

    fn add_breakpoint(&mut self, a: &Value) -> Answer {
        let k = a["kind"].as_str().unwrap_or("execute");
        let kind = KINDS.iter().find(|x| x.0 == k).map(|x| x.1).ok_or(format!("“{k}” isn’t a kind of breakpoint: {}.", KINDS.map(|k| k.0).join(", ")))?;
        self.check(a)?;
        let address = match kind {
            Kind::Crash => 0,
            Kind::Interrupt => match a["source"].as_str() {
                Some(s) if !s.is_empty() => SOURCES.iter().position(|x| x.eq_ignore_ascii_case(s)).map(|i| i as u32).ok_or(format!("“{s}” isn’t an interrupt: it’s frame, line or any."))?,
                _ => self.number_or(a, "address", 0)?.min(2),
            },
            Kind::Scanline => self.number(a, if a["address"].is_null() { "line" } else { "address" })?,
            Kind::Basic => {
                let n = self.number(a, if a["address"].is_null() { "line" } else { "address" })?;
                if n > 65529 {
                    return Err("Which line?".into());
                }
                n
            }
            Kind::In | Kind::Out => self.number(a, "address")? & 0xFF,
            _ => match (a["file"].as_str(), a["line"].as_u64()) {
                (Some(f), Some(l)) => self.symbols.line_address(f, l as u32).ok_or(format!("No code came from line {l} of {f}."))?.0,
                _ => self.where_is(a, "address")?,
            },
        };
        if kind == Kind::Execute && !self.machine.board.is_memory(address) {
            return Err(format!("No code can run at {}.", place::text(address)));
        }
        let length = self.number_or(a, "length", 1)?;
        let id = {
            let b = self.debug.add(kind, address, length);
            set(b, a);
            b.id
        };
        self.debug.refresh(&mut self.machine.board);
        let b = self.debug.breakpoints.iter().find(|b| b.id == id).unwrap();
        Ok(self.describe(b))
    }

    fn describe(&self, b: &Breakpoint) -> Value {
        let kind = KINDS.iter().find(|k| k.1 == b.kind).unwrap().0;
        let place = match b.kind {
            Kind::Interrupt if b.address == 0 => "any interrupt".into(),
            Kind::Interrupt => ["", "the end of the picture", "the line’s interrupt"][b.address.min(2) as usize].into(),
            Kind::Crash => "halted for good, or where there’s no program".into(),
            Kind::Scanline => format!("the beam’s line {}", b.address),
            Kind::Basic => format!("line {}", b.address),
            Kind::In | Kind::Out => {
                let n = names::port(b.address as u8);
                format!("port ${:02X}{}", b.address, if n.is_empty() { n.into() } else { format!(" ({n})") })
            }
            _ => self.symbols.name(b.address),
        };
        let l = if b.kind == Kind::Execute { self.symbols.line(b.address) } else { None };
        json!({
            "id": b.id, "kind": kind, "address": b.address, "length": b.length, "place": place, "condition": b.condition, "log": b.log, "ignore": b.ignore,
            "hits": b.hits, "enabled": b.enabled, "file": l.map(|l| l.0), "line": l.map(|l| l.1),
        })
    }

    /// Sets what to run to. The machine then has to be run: it stops when it's there.
    fn step(&mut self, a: &Value) -> Answer {
        let c = &self.machine;
        let (pc, sp) = (c.pc(), c.cpu.sp);
        let n = self.number_or(a, "count", 1)?.max(1) as u64;
        let line = self.symbols.line(pc).map(|(f, l)| (f.to_string(), l));
        let i = self.instruction(pc);
        let goal = match a["kind"].as_str().unwrap_or("into") {
            "into" => Goal::Instructions(n),
            // (And a loop to itself is gone past.)
            "over" if i.is_call || i.target == Some(pc) => Goal::At { pc: debug::along(pc, i.bytes.len() as u32), sp },
            "over" => Goal::Instructions(1),
            "out" => {
                let stack = debug::call_stack(c);
                Goal::Out(stack.get(1).ok_or("It’s not clear where this returns to.")?.sp)
            }
            "frame" => Goal::Frame(c.board.vdp.frame_number + n),
            "scanline" => {
                let line = match a["line"].as_u64() {
                    Some(l) => l as u16,
                    None => c.board.vdp.line + n as u16,
                };
                Goal::Scanline(line % c.board.vdp.lines(), c.board.now)
            }
            "interrupt" => Goal::Interrupt(c.cpu.interrupts),
            "basic" => match debug::basic_line(c) {
                0 => return Err("BASIC isn’t running a program.".into()),
                l => Goal::Basic { line: l, at: debug::statement(c).map_or(0xFFFF, |s| s.1) },
            },
            "to" => Goal::At { pc: self.where_is(a, "address")?, sp: 0 },
            k @ ("line" | "line_over") => match line {
                Some((file, line)) => Goal::Line { file, line, over: k == "line_over", away: None },
                None => return self.step(&json!({"kind": if k == "line" { "into" } else { "over" }})),
            },
            k => return Err(format!("“{k}” isn’t a kind of step.")),
        };
        self.debug.goal = Some(goal);
        self.debug.pass = self.machine.board.now;
        Ok(Value::Null)
    }

    fn trace(&mut self, a: &Value) -> Answer {
        if let Some(on) = a["on"].as_bool() {
            if on && !self.debug.trace_on {
                self.debug.trace.clear();
            }
            self.debug.trace_on = on;
        }
        let n = self.number_or(a, "count", 100)? as usize;
        let d = &self.debug;
        let lines: Vec<Value> = d.trace.iter().skip(d.trace.len().saturating_sub(n)).map(|t| {
            let from = place::logical(t.pc);
            let i = disasm::disassemble(from, &|a| t.op[a.wrapping_sub(from) as usize & 3], &|a| self.symbols.label(self.beside(t.pc, a as u16)));
            let r = format!("AF {:04X}  BC {:04X}  DE {:04X}  HL {:04X}  SP {:04X}  {}", t.af, t.bc, t.de, t.hl, t.sp, inspect::flags(t.af as u8));
            json!({"address": t.pc, "hex": spaced(&i.bytes), "cycle": t.at, "text": i.text, "place": self.symbols.describe(t.pc), "registers": r})
        }).collect();
        Ok(json!({"on": d.trace_on, "lines": lines, "kept": d.trace.len()}))
    }

    fn profile(&mut self, a: &Value) -> Answer {
        if flag(a, "clear") {
            self.debug.profile.clear();
        }
        if let Some(on) = a["on"].as_bool() {
            self.debug.profile_on = on;
        }
        let d = &self.debug;
        let total: u64 = d.profile.values().map(|p| p.0).sum();
        let max = self.number_or(a, "max", 40)? as usize;
        // By routine: each symbol's, or without symbols, each 256 bytes.
        let mut by: BTreeMap<u32, (u64, u64, String)> = BTreeMap::new();
        for (&at, &(n, count)) in &d.profile {
            let (key, name) = match self.symbols.at(at) {
                Some((s, from, _)) => (from, s.to_string()),
                None => (at & !0xFF, place::text(at & !0xFF)),
            };
            let e = by.entry(key).or_insert((0, 0, name));
            e.0 += n;
            e.1 += count as u64;
        }
        let mut v: Vec<_> = by.into_iter().collect();
        v.sort_by_key(|x| std::cmp::Reverse(x.1 .0));
        let functions: Vec<Value> = v.iter().take(max).map(|(at, (n, count, name))| json!({
            "address": at, "name": name, "cycles": n, "instructions": count, "percent": *n as f64 * 100.0 / total.max(1) as f64,
        })).collect();
        Ok(json!({"on": d.profile_on, "cycles": total, "functions": functions}))
    }
}

pub const SPACES: [&str; 14] = ["cpu", "ram", "vram", "palette", "registers", "cart1", "cart2", "save1", "save2", "bios", "sub", "disk", "music", "kanji"];

/// What an instruction's about to look at or change, if it's by way of a pair of registers.
fn pointed(text: &str, z: &crate::z80::Z80) -> Option<u16> {
    let (i, r) = (text.find('(')?, &text[text.find('(')? + 1..text.find(')')?]);
    let near = |v: u16| Some(v.wrapping_add(r[2..].parse::<i16>().ok()? as u16));
    if text[..i].starts_with("jp") {
        return None;
    }
    match r {
        "hl" => Some(z.hl()),
        "de" => Some(z.de()),
        "bc" => Some(z.bc()),
        "sp" => Some(z.sp),
        _ if r.starts_with("ix") => near(z.ix),
        _ if r.starts_with("iy") => near(z.iy),
        _ => None,
    }
}

fn file_name(path: &str) -> String {
    Path::new(path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}
fn extension(n: &str) -> String {
    n.rsplit_once('.').map_or(String::new(), |e| e.1.to_lowercase())
}
/// Reads a file; from a ZIP, the thing in it that's for an MSX.
fn read_media(path: &str, member: Option<&str>) -> Result<(String, Vec<u8>), String> {
    let d = std::fs::read(path).map_err(|e| e.to_string())?;
    if !zip::is(&d) {
        return Ok((file_name(path), d));
    }
    let files = zip::files(&d)?;
    let sort = |n: &str, d: &[u8]| {
        if n.starts_with("__MACOSX") {
            return 9;
        }
        match extension(n).as_str() {
            "rom" | "mx1" | "mx2" => 0,
            _ if Disc::is(d) || Tape::is(d) || is_cartridge(d) => 1,
            "dsk" | "di1" | "di2" => 1,
            "bas" | "bin" => 2,
            _ => 9,
        }
    };
    let f = match member {
        Some(m) => files.into_iter().find(|f| f.0 == m),
        // (By name, as disc 1 comes before disc 2.)
        None => files.into_iter().filter(|f| sort(&f.0, &f.1) < 9).min_by_key(|f| (sort(&f.0, &f.1), f.0.to_lowercase())),
    };
    f.ok_or("There’s nothing for an MSX in that ZIP file.".into())
}
fn is_cartridge(d: &[u8]) -> bool {
    d.len() >= 0x1000 && (d.starts_with(b"AB") || d.get(0x4000..0x4002) == Some(b"AB"))
}

fn recognise(name: &str, d: &[u8], mapper: Option<Mapper>, japanese: bool) -> Result<Media, String> {
    let ext = extension(name);
    let title = name.rsplit_once('.').map_or(name, |n| n.0);
    if d.starts_with(b"MACMSX") {
        return Ok(Media::State(d.to_vec()));
    }
    if Tape::is(d) || ext == "cas" {
        return Tape::open(d).map(Media::Tape);
    }
    if matches!(ext.as_str(), "asm" | "z80" | "s" | "gen") {
        return Ok(Media::Source);
    }
    if matches!(ext.as_str(), "rom" | "mx1" | "mx2") || is_cartridge(d) {
        // Somebody's BIOS isn't for a slot.
        if let Some(r) = roms::identify(d).into_iter().find(|r| mapper.is_none() && (r.kind != roms::Kind::Music || r.known && r.data.len() <= 0x4000)) {
            return Err(format!("That’s part of an MSX ({}), and not a cartridge. Add it in Settings ▸ ROMs, and MacMSX will use it.", if r.known { r.name } else { r.kind.title().into() }));
        }
        return Cart::new(d, title, mapper).map(Media::Cart);
    }
    if Disc::is(d) || matches!(ext.as_str(), "dsk" | "di1" | "di2" | "img") {
        return Disc::open(d).map(Media::Disc);
    }
    let word = |i: usize| u16::from_le_bytes([d[i], d[i + 1]]);
    if d.len() > 7 && d[0] == 0xFE && word(3) >= word(1) {
        let (from, to) = (word(1), word(3));
        let n = (to as usize - from as usize + 1).min(d.len() - 7);
        return Ok(Media::Binary(from, word(5), d[7..7 + n].to_vec()));
    }
    if d.first() == Some(&0xFF) && d.len() > 3 {
        return Ok(Media::Basic(d[1..1 + basic::length(&d[1..]).min(d.len() - 1)].to_vec()));
    }
    match ext.as_str() {
        "bas" | "txt" | "asc" | "lst" => from_text(d, japanese).map(Media::Basic),
        "com" => Err("That’s a program for MSX-DOS: put it on a disc that has MSX-DOS on (Disc ▸ Add a File), and start that.".into()),
        _ => Err("MacMSX doesn’t know that sort of file. It can open cartridges (ROM, MX1, MX2), discs (DSK) and folders as discs, tapes (CAS, TSX, WAV), BASIC (BAS), machine code (BIN) and Z80 source (ASM), and ZIPs of them.".into()),
    }
}
/// BASIC from its text, whichever way that's written.
fn from_text(d: &[u8], japanese: bool) -> Result<Vec<u8>, String> {
    basic::tokenise(&match std::str::from_utf8(d) {
        Ok(s) => s.to_string(),
        // (An MSX's own: SAVE "X.BAS",A)
        Err(_) => d.split(|c| *c == b'\n').map(|l| basic::characters(l.strip_suffix(b"\r").unwrap_or(l).split(|c| *c == 0x1A).next().unwrap(), japanese)).collect::<Vec<_>>().join("\n"),
    }, japanese)
}
fn mapper(a: &Value) -> Result<Option<Mapper>, String> {
    match a["mapper"].as_str().filter(|m| !m.is_empty() && *m != "auto") {
        Some(m) => Mapper::named(m).map(Some).ok_or(format!("There’s no mapper called “{m}”. They’re: {}.", MAPPERS.map(|m| m.0).join(", "))),
        None => Ok(None),
    }
}
/// A program that's a cartridge, as one.
fn cartridge(p: &asm::Program, path: &str) -> Result<Cart, String> {
    Cart::new(&p.rom()?, Path::new(path).file_stem().unwrap_or_default().to_string_lossy().as_ref(), p.mapper)
}

/// A new disc.
fn blank(a: &Value) -> Result<Disc, String> {
    if let Some(p) = a["folder"].as_str() {
        return Disc::of_folder(Path::new(p));
    }
    Ok(Disc::blank(match a["format"].as_str().unwrap_or("720").trim_end_matches(['k', 'K']) {
        "720" => 2,
        "360" => 1,
        _ => return Err("A new disc can be 720K or 360K.".into()),
    }))
}

fn describe_roms(found: &[Rom]) -> Value {
    let one = |r: &Rom| json!({"kind": r.kind.name(), "title": r.kind.title(), "name": r.name, "crc": format!("{:08x}", r.crc), "known": r.known, "unlocks": r.unlocks(), "machine": if matches!(r.kind, roms::Kind::Main | roms::Kind::Sub) { json!(roms::MACHINES.get(r.generation as usize).unwrap_or(&"turbo R")) } else { Value::Null }});
    json!({"valid": !found.is_empty(), "name": found.first().map(|r| r.name.clone()), "roms": found.iter().map(one).collect::<Vec<_>>()})
}

/// Commands that don't need a machine.
pub fn lone_command(name: &str, a: &Value) -> Answer {
    let japanese = flag(a, "japanese");
    match name {
        // What a file is, and what's in it.
        "look" => {
            let path = text(a, "path")?;
            if Path::new(path).is_dir() {
                return Ok(merge(inspect::disc(&Disc::of_folder(Path::new(path))?), json!({"name": file_name(path)})));
            }
            let (n, d) = read_media(path, a["member"].as_str())?;
            let v = match recognise(&n, &d, mapper(a)?, japanese)? {
                Media::Tape(t) => inspect::tape(&t),
                Media::Disc(d) => inspect::disc(&d),
                Media::Cart(c) => inspect::cart(&c),
                Media::State(_) => json!({"kind": "state"}),
                Media::Basic(p) => json!({"kind": "basic", "lines": basic::list(&p, japanese).len(), "text": basic::text(&p, japanese)}),
                Media::Binary(at, entry, p) => json!({"kind": "binary", "load": at, "entry": entry, "length": p.len()}),
                Media::Source => json!({"kind": "source"}),
            };
            Ok(merge(v, json!({"name": n})))
        }
        // A cartridge, or something for BLOAD, from its source.
        "build" => {
            let path = text(a, "path")?;
            let p = asm::assemble_file(Path::new(path))?;
            let out = if p.is_cartridge() {
                cartridge(&p, path)?.file().to_vec()
            } else {
                let parts = p.parts();
                let (from, to) = (parts.iter().map(|x| x.0).min().ok_or("There’s no program in it.")?, parts.iter().map(|x| x.0 as usize + x.1.len()).max().unwrap());
                let mut d = vec![0; to - from as usize];
                parts.iter().for_each(|x| d[(x.0 - from) as usize..][..x.1.len()].copy_from_slice(&x.1));
                if from == 0x100 { d } else { [&[0xFE][..], &from.to_le_bytes(), &((to - 1) as u16).to_le_bytes(), &p.first().to_le_bytes(), &d].concat() }
            };
            std::fs::write(text(a, "to")?, &out).map_err(|e| e.to_string())?;
            Ok(json!({"size": out.len(), "labels": p.labels.len(), "kind": if p.is_cartridge() { "cartridge" } else { "binary" }}))
        }
        "new_disc" => {
            std::fs::write(text(a, "path")?, blank(a)?.data).map_err(|e| e.to_string())?;
            Ok(Value::Null)
        }
        "extract" => extract(&Disc::open(&read_media(text(a, "path")?, None)?.1)?, a, japanese),
        "add" => {
            let p = text(a, "path")?;
            let mut d = Disc::open(&std::fs::read(p).map_err(|e| e.to_string())?)?;
            add_file(&mut d, a, japanese)?;
            std::fs::write(p, &d.data).map_err(|e| e.to_string())?;
            Ok(inspect::disc(&d))
        }
        "rom" => Ok(describe_roms(&roms::identify(&std::fs::read(text(a, "path")?).map_err(|e| e.to_string())?))),
        // Finds ROMs in files, folders and ZIPs, and copies them into a folder.
        "add_roms" => {
            let paths: Vec<String> = a["paths"].as_array().map(|l| l.iter().filter_map(|p| p.as_str().map(String::from)).collect()).unwrap_or_default();
            let r = roms::add(&paths, Path::new(text(a, "folder")?))?;
            Ok(json!({"found": r.found.iter().map(|f| merge(describe_roms(&f.roms), json!({"origin": f.origin, "file": f.file, "had": f.had}))).collect::<Vec<_>>(),
                "rejected": r.rejected.iter().map(|(n, w)| json!({"name": n, "why": w})).collect::<Vec<_>>()}))
        }
        "keys" => Ok(keys::KEYS.iter().map(|k| json!({"name": k.0, "code": k.1})).collect::<Value>()),
        "character" => Ok(json!(text(a, "text")?.chars().map(|c| keys::for_character(c, japanese).map(|k| json!({"code": k.0, "with": k.1}))).collect::<Vec<_>>())),
        // What each code looks like, in and out of Japan.
        "characters" => Ok(json!([false, true].map(|j| (0..=255).map(|c| keys::shown(c, j)).collect::<String>()))),
        "mappers" => Ok(MAPPERS.iter().map(|m| json!({"name": m.0, "title": m.3})).collect()),
        "buttons" => Ok(json!(pads::BUTTONS)),
        "tokenise" => {
            let p = basic::tokenise(text(a, "text")?, japanese)?;
            Ok(json!({"hex": hex(&p), "lines": basic::list(&p, japanese).len()}))
        }
        _ => Err(format!("There’s no “{name}” command, without anything to run.")),
    }
}

/// Puts a Mac's file on a disc: BASIC's text as a program.
fn add_file(d: &mut Disc, a: &Value, japanese: bool) -> Result<(), String> {
    let from = text(a, "from")?;
    let mut b = std::fs::read(from).map_err(|e| e.to_string())?;
    let name = a["file"].as_str().map_or_else(|| file_name(from), String::from);
    if extension(from) == "bas" && b.first() != Some(&0xFF) && !flag(a, "asText") {
        b = [&[0xFF][..], &from_text(&b, japanese)?].concat();
    }
    d.write(&name, &b, disc::stamp(std::fs::metadata(from).ok().and_then(|m| m.modified().ok())))
}
/// A file from a disc to the Mac: BASIC as text, if asked.
fn extract(d: &Disc, a: &Value, japanese: bool) -> Answer {
    let f = d.find(text(a, "file")?).ok_or("That file isn’t on the disc.")?;
    let b = d.read(&f);
    let out = match b.first() {
        Some(0xFF) if flag(a, "text") => basic::text(&b[1..], japanese).into_bytes(),
        _ if flag(a, "text") => b.split(|c| *c == 0x1A).next().unwrap_or(&[]).split(|c| *c == b'\n').map(|l| basic::characters(l.strip_suffix(b"\r").unwrap_or(l), japanese)).collect::<Vec<_>>().join("\n").into_bytes(),
        _ => b,
    };
    match a["to"].as_str() {
        Some(to) => {
            std::fs::write(to, &out).map_err(|e| e.to_string())?;
            Ok(json!({"size": out.len()}))
        }
        None => Ok(json!({"size": out.len(), "text": String::from_utf8_lossy(&out)})),
    }
}

/// By its letter, or from 1.
fn drive(a: &Value) -> usize {
    match &a["drive"] {
        Value::String(s) => matches!(s.to_ascii_uppercase().as_str(), "B" | "B:" | "2") as usize,
        v => matches!(v.as_u64(), Some(2)) as usize,
    }
}
fn slot(a: &Value) -> usize {
    a["slot"].as_u64().or(a["slot"].as_str().and_then(|s| s.parse().ok())).unwrap_or(1).clamp(1, 2) as usize - 1
}
fn merge(mut a: Value, b: Value) -> Value {
    if let (Some(a), Value::Object(b)) = (a.as_object_mut(), b) {
        a.extend(b);
    }
    a
}
fn set(b: &mut Breakpoint, a: &Value) {
    if let Some(s) = a["condition"].as_str() {
        b.condition = s.trim().into();
    }
    if let Some(s) = a["log"].as_str() {
        b.log = s.into();
    }
    if let Some(n) = a["ignore"].as_u64() {
        b.ignore = n as u32;
    }
    if let Some(v) = a["enabled"].as_bool() {
        b.enabled = v;
    }
    if let Some(v) = a["hits"].as_u64() {
        b.hits = v as u32;
    }
}

fn reason(r: &Reason) -> Value {
    json!({"kind": r.kind, "text": r.text, "breakpoint": r.breakpoint})
}
fn text<'a>(a: &'a Value, key: &str) -> Result<&'a str, String> {
    a[key].as_str().ok_or(format!("It needs “{key}”."))
}
fn flag(a: &Value, key: &str) -> bool {
    a[key].as_bool().unwrap_or(false)
}
fn spaced(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(" ")
}
pub fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02X}")).collect()
}
pub fn unhex(s: &str) -> Option<Vec<u8>> {
    let d: Vec<u8> = s.chars().filter(|c| !c.is_whitespace()).map(|c| c.to_digit(16).map(|d| d as u8)).collect::<Option<_>>()?;
    (d.len() % 2 == 0).then(|| d.chunks(2).map(|p| p[0] << 4 | p[1]).collect())
}
