//! A Z80 assembler: enough for patching a program as it runs, and for
//! writing whole ones. It takes the usual directives with or without a dot
//! before them, and what others add that's useful: macros, structs, `-` and
//! `+` for labels, PHASE, and the BIOS's names without having to list them.
//!
//! What it makes of a source file is a cartridge, if there's an "AB" at $4000
//! (or it says which mapper it has), and otherwise a program for memory.

use crate::cart::Mapper;
use crate::expr::{self, Nothing, Scope};
use crate::place;
use crate::z80dis as disasm;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

#[derive(Clone, Debug)]
pub struct Line {
    pub address: u32,
    /// Where it goes in the ROM, if it's to be in one.
    offset: u32,
    pub bytes: Vec<u8>,
    pub source: String,
    /// Which of the files, and its line in it.
    pub file: usize,
    pub line: u32,
}

#[derive(Default, Debug)]
pub struct Program {
    pub lines: Vec<Line>,
    /// Name, value, and whether it's somewhere rather than a number.
    pub labels: Vec<(String, u32, bool)>,
    pub files: Vec<String>,
    /// What's to be on the cartridge with it, if it says.
    pub mapper: Option<Mapper>,
    /// Where it starts, if it says.
    pub entry: Option<u16>,
    fill: u8,
}

struct Form {
    operands: Vec<String>,
    prefix: Vec<u8>,
    op: u8,
}

/// Every instruction, by its name.
fn forms() -> &'static HashMap<String, Vec<Form>> {
    static F: OnceLock<HashMap<String, Vec<Form>>> = OnceLock::new();
    F.get_or_init(|| {
        let mut m: HashMap<String, Vec<Form>> = HashMap::new();
        let mut add = |t: String, prefix: &[u8], op: u8| {
            if t.is_empty() {
                return;
            }
            let (n, o) = t.split_once(' ').unwrap_or((&t, ""));
            let operands: Vec<String> = o.split(',').filter(|s| !s.is_empty()).map(String::from).collect();
            let v = m.entry(n.into()).or_default();
            // (The first way to write each is the usual one.)
            if !v.iter().any(|f| f.operands == operands) {
                v.push(Form { operands, prefix: prefix.to_vec(), op });
            }
        };
        for op in 0..=255u8 {
            if !matches!(op, 0xCB | 0xDD | 0xED | 0xFD) {
                add(disasm::main(op), &[], op);
            }
        }
        for op in 0..=255u8 {
            add(disasm::cb(op), &[0xCB], op);
            add(disasm::ed(op), &[0xED], op);
        }
        for (p, r) in [(0xDD, "ix"), (0xFD, "iy")] {
            for op in 0..=255u8 {
                if !matches!(op, 0xCB | 0xDD | 0xED | 0xFD) {
                    if let Some(t) = disasm::indexed(op, r) {
                        add(t, &[p], op);
                    }
                }
                add(disasm::indexed_cb(op, r), &[p, 0xCB], op);
            }
        }
        m
    })
}

struct Labels<'a> {
    pass: &'a Pass<'a>,
    guess: bool,
}
impl Scope for Labels<'_> {
    fn name(&self, n: &str) -> Option<i64> {
        let p = self.pass;
        if n == "$" {
            return Some(p.here as i64);
        }
        if let Some(l) = p.find(n) {
            return Some(p.labels[&l].0);
        }
        // How far it is from a label to the next one that isn't inside it, or the end of its section.
        if let Some(k) = n.strip_prefix("_sizeof_").and_then(|n| p.find(n)) {
            let (at, bank, _) = p.labels[&k];
            return p.labels.iter().filter(|(n, l)| l.2 && l.1 == bank && l.0 > at && !n.contains('.')).map(|x| x.1.0).min().map(|e| e - at);
        }
        // (Not registers: `a` and `hl` are never what's meant.)
        if REGISTERS.contains(&n.to_lowercase().as_str()) {
            return None;
        }
        if let Some(v) = crate::names::address(n) {
            return Some(v as i64);
        }
        self.pass.outer.name(n).map(|v| if v as u32 & place::PLACE != 0 { place::logical(v as u32) as i64 } else { v }).or(if self.guess { Some(p.here as i64) } else { None })
    }
    fn read(&self, a: u32, bytes: u32) -> u32 {
        self.pass.outer.read(a, bytes)
    }
    fn part(&self, f: &str, v: i64) -> Option<i64> {
        Some(match f { "low" => v & 0xFF, "high" => v >> 8 & 0xFF, "page" => v >> 13 & 7, _ => return None })
    }
}

/// A line without its comment.
fn strip(l: &str) -> &str {
    let mut quote = None;
    for (i, c) in l.char_indices() {
        match (quote, c) {
            (None, ';') => return &l[..i],
            (None, '"') => quote = Some('"'),
            // (Not the one in AF'.)
            (None, '\'') if !l[..i].to_lowercase().ends_with("af") => quote = Some('\''),
            (Some(q), c) if q == c => quote = None,
            _ => {}
        }
    }
    l
}

/// Splits at commas that aren't in quotes or brackets.
fn split(s: &str) -> Vec<String> {
    let (mut out, mut depth, mut quote) = (vec![String::new()], 0, None);
    for c in s.chars() {
        match (quote, c) {
            (Some(q), _) => {
                if q == c {
                    quote = None;
                }
            }
            (None, '"') => quote = Some('"'),
            (None, '\'') if !out.last().unwrap().to_lowercase().ends_with("af") => quote = Some('\''),
            (None, '(' | '[') => depth += 1,
            (None, ')' | ']') => depth -= 1,
            (None, ',') if depth == 0 => {
                out.push(String::new());
                continue;
            }
            _ => {}
        }
        out.last_mut().unwrap().push(c);
    }
    let out: Vec<String> = out.into_iter().map(|s| s.trim().to_string()).collect();
    if out == [""] { vec![] } else { out }
}

/// Whether brackets go all round it.
fn bracketed(s: &str) -> Option<&str> {
    let inner = s.strip_prefix('(')?.strip_suffix(')')?;
    let mut d = 0;
    for c in inner.chars() {
        d += (c == '(') as i32 - (c == ')') as i32;
        if d < 0 {
            return None;
        }
    }
    Some(inner)
}

const REGISTERS: [&str; 24] = ["a", "b", "c", "d", "e", "h", "l", "f", "i", "r", "af", "bc", "de", "hl", "sp", "ix", "iy", "ixh", "ixl", "iyh", "iyl", "nz", "nc", "af'"];

fn instruction(name: &str, operands: &[String], here: u16, labels: &Labels) -> Result<Vec<u8>, String> {
    // (Some leave out the brackets round a port.)
    if let ("in", [a, port]) | ("out", [port, a]) = (name, operands) {
        let l = port.trim().to_lowercase();
        if a.trim().eq_ignore_ascii_case("a") && !l.starts_with('(') && !REGISTERS.contains(&l.as_str()) {
            let port = format!("({port})");
            return instruction(name, &if name == "in" { [a.clone(), port] } else { [port, a.clone()] }, here, labels);
        }
    }
    let list = forms().get(name).ok_or(format!("There’s no instruction “{name}”."))?;
    let plain = |s: &String| {
        let s: String = s.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_lowercase();
        let s = s.replace("hx", "ixh").replace("lx", "ixl").replace("hy", "iyh").replace("ly", "iyl");
        if s == "(ix)" || s == "(iy)" { s.replace(')', "+0)") } else { s }
    };
    let mut o: Vec<String> = operands.to_vec();
    match (name, o.len()) {
        ("add" | "adc" | "sbc", 1) => o.insert(0, "a".into()),
        ("sub" | "and" | "or" | "xor" | "cp", 2) if plain(&o[0]) == "a" => {
            o.remove(0);
        }
        ("jp", 1) if matches!(plain(&o[0]).as_str(), "hl" | "ix" | "iy") => o[0] = format!("({})", o[0]),
        ("jp", 1) if matches!(plain(&o[0]).as_str(), "(ix+0)" | "(iy+0)") => {}
        ("ex", 2) if plain(&o[0]) == "hl" => o.swap(0, 1),
        _ => {}
    }
    let lower: Vec<String> = o.iter().map(plain).collect();
    let mut problem = None;
    'forms: for f in list {
        if f.operands.len() != o.len() {
            continue;
        }
        let (mut d, mut tail) = (None, vec![]);
        for (p, (text, l)) in f.operands.iter().zip(o.iter().zip(&lower)) {
            if p == l || (name == "jp" && l.trim_end_matches("+0)") == p.trim_end_matches(')') && p.starts_with("(i")) {
                continue;
            }
            let fixed = expr::eval(&p.replace('&', "$"), &Nothing).ok().filter(|_| !p.contains('*'));
            let (want, inner) = if let Some(v) = fixed {
                // BIT, IM and RST have their numbers in the opcode.
                if REGISTERS.contains(&l.as_str()) || expr::eval(text, labels) != Ok(v) {
                    continue 'forms;
                }
                continue;
            } else if p.ends_with("+$)") {
                let r = &p[1..3];
                let inner = match bracketed(l) {
                    Some(i) if i.starts_with(r) && i[2..].starts_with(['+', '-']) => i,
                    _ => continue 'forms,
                };
                ('$', format!("0{}", &inner[2..]))
            } else if let Some(k) = bracketed(p) {
                match (k, bracketed(text)) {
                    ("*" | "@", Some(i)) if !REGISTERS.contains(&i.trim().to_lowercase().as_str()) && !(i.trim().len() > 2 && matches!(&l[1..3], "ix" | "iy") && l[3..].starts_with(['+', '-'])) => (k.chars().next().unwrap(), i.into()),
                    _ => continue 'forms,
                }
            } else if matches!(p.as_str(), "*" | "@" | "~") {
                if REGISTERS.contains(&l.as_str()) || bracketed(text).is_some() {
                    continue 'forms;
                }
                (p.chars().next().unwrap(), text.clone())
            } else {
                continue 'forms;
            };
            let v = match expr::eval(&inner, labels) {
                Ok(v) => v as i32,
                Err(e) => {
                    problem = Some(e);
                    continue 'forms;
                }
            };
            let byte = |v: i32| if labels.guess || (-128..256).contains(&v) { Ok(v as u8) } else { Err(format!("{v} is too big for a byte.")) };
            match want {
                '@' if labels.guess || (-32768..65536).contains(&v) => tail.extend((v as u16).to_le_bytes()),
                '@' => return Err(format!("{v} is too big.")),
                '~' => {
                    let r = v - here as i32 - 2;
                    if !labels.guess && !(-128..128).contains(&r) {
                        return Err(format!("That’s too far for {}: use {}.", name.to_uppercase(), if name == "jr" { "JP" } else { "DEC B and JP NZ" }));
                    }
                    tail.push(r as u8);
                }
                '$' if labels.guess || (-128..128).contains(&v) => d = Some(v as u8),
                '$' => return Err(format!("{v} is too far from the index register.")),
                _ => tail.push(byte(v)?),
            }
        }
        let mut b = f.prefix.clone();
        let late = b.len() == 2;
        if !late {
            b.push(f.op);
        }
        b.extend(d.or(late.then_some(0)));
        if late {
            b.push(f.op);
        }
        b.extend(tail);
        return Ok(b);
    }
    Err(problem.unwrap_or(format!("{} can’t be used that way.", name.to_uppercase())))
}

#[derive(Clone)]
struct Source {
    text: String,
    file: usize,
    line: u32,
}

/// A file's lines, without what's between /* and */, and with those that go on after a \ in one.
fn plain_lines(t: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    let mut on: Option<usize> = None;
    for (i, mut l) in without_comments(t).into_iter().enumerate() {
        let more = strip(&l).trim_end().ends_with('\\');
        if more {
            l = strip(&l).trim_end().trim_end_matches('\\').into();
        }
        match on {
            Some(k) => {
                out[k] += &l;
                out.push(String::new());
            }
            None => out.push(l),
        }
        on = more.then_some(on.unwrap_or(i));
    }
    out
}
fn without_comments(t: &str) -> Vec<String> {
    let mut inside = false;
    t.lines().map(|l| {
        let mut out = String::new();
        let mut rest = l;
        loop {
            if inside {
                let Some(i) = rest.find("*/") else { return out };
                (rest, inside) = (&rest[i + 2..], false);
            }
            match rest.find("/*").filter(|i| *i < strip(rest).len() && !rest[..*i].contains('"')) {
                Some(i) => {
                    out += &rest[..i];
                    (rest, inside) = (&rest[i + 2..], true);
                }
                None => return out + rest,
            }
        }
    }).collect()
}

/// Splits what's in a list with only spaces between, as some do: `$00 $3F` or `30 $00`.
fn split_loose(s: &str) -> Vec<String> {
    split(s).into_iter().flat_map(|a| {
        let c: Vec<char> = a.chars().collect();
        let (mut out, mut from, mut quote) = (vec![], 0, None);
        let whole = |c: char| c.is_ascii_alphanumeric() || "_.\"')$@".contains(c);
        for i in 0..c.len() {
            match (quote, c[i]) {
                (Some(q), x) if q == x => quote = None,
                (None, '"' | '\'') => quote = Some(c[i]),
                (None, x) if x.is_whitespace() && i > from => {
                    let before = c[from..i].iter().rev().find(|c| !c.is_whitespace());
                    let after = c[i..].iter().find(|c| !c.is_whitespace());
                    let start = |c: char| c.is_ascii_alphanumeric() || "_.\"'$@%(".contains(c);
                    if before.is_some_and(|c| whole(*c) && *c != '$') && after.is_some_and(|c| start(*c)) && !(after == Some(&'%') && c[i..].iter().filter(|c| !c.is_whitespace()).nth(1).is_none_or(|c| !matches!(c, '0' | '1'))) {
                        out.push(c[from..i].iter().collect::<String>().trim().to_string());
                        from = i;
                    }
                }
                _ => {}
            }
        }
        out.push(c[from..].iter().collect::<String>().trim().to_string());
        out
    }).collect()
}

fn beside(path: &str, name: &str) -> PathBuf {
    Path::new(path).parent().unwrap_or(Path::new("")).join(name.replace('\\', "/"))
}

const DIRECTIVES: &[&str] = &[
    "org", "equ", "db", "defb", "dm", "defm", "byte", "text", "dw", "defw", "word", "ds", "defs", "dsb", "dsw", "rb", "rw", "align", "incbin", "include", "if", "ifdef", "ifndef", "ifeq", "ifneq", "elif", "else", "endif", "repeat", "rept", "rend", "endr", "macro", "endm", "end", "nolist", "list", "bank",
    "define", "def", "redefine", "undef", "undefine", "enum", "ende", "section", "ends", "asciitable", "enda", "asc", "title", "mapper", "start", "phase", "dephase", "fill", "export", "globl", "outname", "name", "print", "fail", "output", "struct", "endst", "dl", "dd", "dots", "colours", "instanceof", "block", "endb", "dstruct", "ifgr", "ifge", "ifle", "ifgreq", "ifleeq", "ifdefm", "ifndefm",
];
/// The ones that mean something with nothing after them: any other with a colon's a label.
const ALONE: [&str; 12] = ["else", "endif", "rend", "endr", "endm", "end", "ende", "ends", "endb", "list", "nolist", "dephase"];

fn directive(w: &str) -> bool {
    DIRECTIVES.contains(&w)
}
/// Whether a word's one just as it is: without a dot, only the ones everybody has are.
fn directive_word(w: &str) -> bool {
    let w = w.to_lowercase();
    w.strip_prefix('.').map_or_else(|| directive(&w) && !DOTTED.contains(&w.as_str()), directive)
}
/// The ones that are likelier to be a name if they haven't got a dot.
const DOTTED: [&str; 15] = ["section", "bank", "output", "name", "print", "fail", "struct", "block", "dots", "colours", "export", "asc", "outname", "start", "fill"];

/// What a label's worth, which of the ROM's banks it's in, and whether it's somewhere rather than a number.
type Label = (i64, u32, bool);

struct Pass<'a> {
    out: Program,
    outer: &'a dyn Scope,
    labels: HashMap<String, Label>,
    /// Every way of writing each name with its capitals, by it without them.
    lower: HashMap<String, String>,
    /// Where the `-`s and `+`s are, by how far through the source they were, from this time through and the last.
    nameless: HashMap<String, Vec<(u32, i64)>>,
    nameless_was: HashMap<String, Vec<(u32, i64)>>,
    macros: HashMap<String, (Vec<String>, Vec<Source>)>,
    seen: HashSet<String>,
    here: u16,
    /// Where what's at `from` goes: a place, for one that's told where; or how far into the ROM. (Before its start, or after its end, for what's not in one.)
    base: u32,
    from: u16,
    /// It's going somewhere already there, not into a ROM of its own.
    patch: bool,
    /// The last main label, for local ones.
    parent: String,
    guess: bool,
    step: u32,
    ifs: Vec<(bool, bool)>,
    /// It's to run somewhere other than where it's put, and this is where it'd be if it wasn't.
    phase: Option<u16>,
    phased_from: u16,
    banked: bool,
    letters: Option<Box<[u8; 256]>>,
    expansions: u32,
    total: usize,
    done: bool,
    depth: u32,
    /// In a list of what memory's for: nothing goes in the ROM.
    listing: Option<(u16, u32, u16)>,
    blocks: Vec<(String, u16)>,
    structs: HashMap<String, (i64, Vec<(String, i64)>)>,
}

pub fn assemble(text: &str, at: u32, outer: &dyn Scope) -> Result<Program, String> {
    settle(text, "", Some(at), outer)
}
pub fn assemble_file(path: &Path) -> Result<Program, String> {
    let b = std::fs::read(path).map_err(|e| format!("“{}” can’t be read: {e}.", path.display()))?;
    settle(&String::from_utf8_lossy(&b), &path.to_string_lossy(), None, &Nothing)
}

fn settle(text: &str, path: &str, at: Option<u32>, outer: &dyn Scope) -> Result<Program, String> {
    let source: Vec<Source> = plain_lines(text).into_iter().enumerate().map(|(i, l)| Source { text: l, file: 0, line: i as u32 + 1 }).collect();
    let mut labels = HashMap::new();
    let mut lower = HashMap::new();
    let mut nameless = HashMap::new();
    // Until the labels settle, then once more to be strict.
    let mut settled = false;
    for pass in 0..24 {
        let from = at.map_or(0x4000, place::logical);
        let before: HashMap<String, Label> = std::mem::take(&mut labels);
        let mut p = Pass {
            out: Program { files: vec![path.into()], fill: 0xFF, ..Program::default() }, outer, labels: before.clone(), lower: std::mem::take(&mut lower), nameless: HashMap::new(), nameless_was: std::mem::take(&mut nameless), macros: HashMap::new(), seen: HashSet::new(), here: from, base: at.unwrap_or(0), from,
            patch: at.is_some(), parent: String::new(), guess: !settled, step: 0, ifs: vec![], phase: None, phased_from: 0, banked: false, letters: None, expansions: 0, total: 0, done: false, depth: 0, listing: None, blocks: vec![], structs: HashMap::new(),
        };
        p.lines(&source)?;
        if !p.ifs.is_empty() {
            return Err("There’s an IF with no ENDIF.".into());
        }
        let same = before == p.labels;
        (labels, lower, nameless) = (p.labels, p.lower, p.nameless);
        if !settled || !same {
            settled = same && pass > 1;
            continue;
        }
        {
            let mut out = p.out;
            // (A program for memory's all in the 64K that's usually there.)
            let cart = at.is_none() && out.is_cartridge();
            let start = out.start();
            let bank = if out.sixteen() { 0x4000 } else { 0x2000 };
            let place_of = |a: u16, offset: u32| if cart && (0x4000..0xC000).contains(&a) || cart && a < 0x4000 && start == 0 { place::at(place::CARTS[0] + offset, a) } else { memory(a) };
            if at.is_none() {
                for l in &mut out.lines {
                    let a = place::logical(l.address);
                    // (What runs somewhere else is where it's been copied to.)
                    l.address = place_of(a, if l.offset & 0x1FFF == a as u32 & 0x1FFF { l.offset } else { a as u32 });
                }
            }
            out.labels = labels.into_iter().filter(|l| (0..0x1_0000).contains(&l.1.0)).map(|(n, (v, b, is))| {
                let a = v as u16;
                (n, if !is { v as u32 } else if let Some(at) = at { along(at, a) } else { place_of(a, b * bank + (a as u32 & (bank - 1))) }, is)
            }).collect();
            out.labels.sort_by(|a, b| (a.1, &a.0).cmp(&(b.1, &b.0)));
            return Ok(out);
        }
    }
    Err("The labels won’t settle: something depends on itself.".into())
}
fn memory(a: u16) -> u32 {
    place::at(place::RAM + ((3 - (a as u32 >> 14)) << 14) + (a as u32 & 0x3FFF), a)
}
/// Somewhere near a place, at another address.
fn along(at: u32, a: u16) -> u32 {
    if at & place::PLACE == 0 { a as u32 } else { place::at(place::physical(at).wrapping_add(a.wrapping_sub(place::logical(at)) as i16 as u32), a) }
}

impl Pass<'_> {
    /// A label's name as it's kept: ones that start with a dot, a line or an @ belong to the last that didn't.
    fn key(&self, n: &str) -> String {
        if n.starts_with(['.', '_', '@']) && !n.starts_with("__") && !self.parent.is_empty() { format!("{}.{}", self.parent, n.trim_start_matches(['.', '_', '@'])) } else { n.into() }
    }
    /// The label that's meant, if there is one: just as it's written, or never mind its capitals.
    fn find(&self, n: &str) -> Option<String> {
        for k in [self.key(n), n.to_string(), n.replace('@', "."), n.replace("._", "."), format!("{}.{n}", self.parent)] {
            if self.labels.contains_key(&k) {
                return Some(k);
            }
            if let Some(k) = self.lower.get(&k.to_lowercase()) {
                return Some(k.clone());
            }
        }
        None
    }
    fn label(&mut self, name: &str, v: Label) -> Result<(), String> {
        let k = self.key(name);
        if v.2 && !self.seen.insert(k.clone()) && self.depth < 100 {
            return Err(format!("“{name}” is there twice."));
        }
        self.lower.entry(k.to_lowercase()).or_insert(k.clone());
        self.labels.insert(k, v);
        Ok(())
    }
    /// The address it'd be at but for a PHASE.
    fn unphased(&self) -> u16 {
        self.phase.map_or(self.here, |p| p.wrapping_add(self.here.wrapping_sub(self.phased_from)))
    }
    /// How far into the ROM it's got.
    fn offset(&self) -> u32 {
        self.base.wrapping_add(self.here.wrapping_sub(self.from) as u32)
    }
    /// Which of the ROM's banks it's putting things in.
    fn bank(&self) -> u32 {
        if self.patch || self.phase.is_none() && self.here >= 0xC000 { 0 } else { self.offset() >> if self.out.sixteen() { 14 } else { 13 } & 0x1FF }
    }
    /// Where what's next goes.
    fn at(&self) -> u32 {
        if self.patch { along(self.base, self.here) } else { self.here as u32 }
    }

    /// Puts other ways of saying things as numbers.
    fn plain(&self, e: &str) -> Result<String, String> {
        let e = e.trim();
        if !e.is_empty() && (e.chars().all(|c| c == '-') || e.chars().all(|c| c == '+')) {
            // The nearest `-` before, or `+` after.
            let found = if e.starts_with('-') { self.nameless.get(e).and_then(|l| l.last()) } else { self.nameless_was.get(e).and_then(|l| l.iter().find(|x| x.0 > self.step)) };
            return match found {
                Some(v) => Ok(v.1.to_string()),
                None if self.guess => Ok(self.here.to_string()),
                None => Err(format!("There’s no “{e}” that way.")),
            };
        }
        // A byte of an address: of what's in the brackets that follow, or if there aren't any, of everything.
        let whole = |r: &str| {
            let mut depth = 0;
            !r.trim_start().starts_with('(') || r.trim().char_indices().find(|c| { depth += (c.1 == '(') as i32 - (c.1 == ')') as i32; depth == 0 }).is_none_or(|c| c.0 + 1 == r.trim().len())
        };
        for (c, name) in [('<', "low"), ('>', "high")] {
            if let Some(r) = e.strip_prefix(c).filter(|r| !r.starts_with(c) && whole(r)) {
                return Ok(format!("{name}({})", self.plain(r)?));
            }
        }
        let mut out = String::new();
        let b: Vec<char> = e.chars().collect();
        let word = |c: char| c.is_ascii_alphanumeric() || "_.@".contains(c);
        let mut i = 0;
        while i < b.len() {
            let c = b[i];
            if (c == '"' || c == '\'') && !out.to_lowercase().ends_with("af") {
                let end = (i + 1..b.len()).find(|k| b[*k] == c).unwrap_or(b.len() - 1);
                let length = b[end + 1..].iter().take(7).collect::<String>().eq_ignore_ascii_case(".length");
                if length { out += &(end - i - 1).to_string() } else { out.extend(&b[i..=end]) }
                i = end + 1 + if length { 7 } else { 0 };
                continue;
            }
            // The same, inside something: up to the end of the brackets it's in.
            if matches!(c, '<' | '>') && b.get(i + 1) != Some(&c) && (out.trim().is_empty() || out.trim_end().ends_with(['(', '|', '&', '+', ','])) {
                let own = b[i + 1..].iter().find(|c| **c != ' ') == Some(&'(');
                let mut depth = 0;
                let end = (i + 1..b.len()).find(|k| {
                    depth += (b[*k] == '(') as i32 - (b[*k] == ')') as i32;
                    depth < own as i32 && (!own || b[*k] == ')')
                }).map_or(b.len(), |k| k + own as usize);
                out += &self.plain(&b[i..end].iter().collect::<String>())?;
                i = end;
                continue;
            }
            let bank_of = c == ':' && b.get(i + 1).is_some_and(|c| c.is_ascii_alphabetic() || "_.@".contains(*c)) && out.trim_end().chars().last().is_none_or(|c| "(+-*/,&|".contains(c));
            if bank_of || word(c) {
                let from = i + bank_of as usize;
                let end = (from..b.len()).find(|k| !word(b[*k])).unwrap_or(b.len());
                let w: String = b[from..end].iter().collect();
                if matches!(w.as_str(), "_f" | "_b") && self.find(&w).is_none() {
                    let v = if w == "_b" { self.nameless.get("__").and_then(|l| l.last()) } else { self.nameless_was.get("__").and_then(|l| l.iter().find(|x| x.0 > self.step)) };
                    out += &match v {
                        Some(v) => v.1,
                        None if self.guess => self.here as i64,
                        None => return Err(format!("There’s no “__” that way from “{w}”.")),
                    }.to_string();
                } else if bank_of {
                    out += &self.bank_of(&w)?.to_string();
                } else if w.eq_ignore_ascii_case("bank") && b.get(end) == Some(&'(') {
                    let close = (end..b.len()).find(|k| b[*k] == ')').ok_or("There’s a bracket missing.")?;
                    out += &self.bank_of(b[end + 1..close].iter().collect::<String>().trim())?.to_string();
                    i = close + 1;
                    continue;
                } else if w.len() > 1 && w.starts_with(|c: char| c.is_ascii_digit()) && w.ends_with(['h', 'H']) && w[..w.len() - 1].chars().all(|c| c.is_ascii_hexdigit()) && !out.ends_with(['$', '&', '%']) {
                    out += &format!("${}", &w[..w.len() - 1]);
                } else {
                    out += &w;
                }
                i = end;
                continue;
            }
            // (Between two things, ~ is their XOR.)
            let between = c == '~' && out.trim_end().ends_with(|c: char| c.is_ascii_alphanumeric() || "_)".contains(c));
            out.push(if between { '^' } else { c });
            i += 1;
        }
        Ok(out)
    }
    fn bank_of(&self, n: &str) -> Result<u32, String> {
        match self.find(n) {
            Some(k) => Ok(self.labels[&k].1),
            None if self.guess => Ok(0),
            None => Err(format!("There’s nothing called “{n}”.")),
        }
    }
    fn value(&self, e: &str) -> Result<i64, String> {
        expr::eval(&self.plain(e)?, &Labels { pass: self, guess: self.guess })
    }

    /// The lines from one that starts a block to the one that ends it, which might have others like it inside.
    fn block(source: &[Source], from: usize, starts: &[&str], ends: &[&str]) -> Option<usize> {
        let mut depth = 0;
        for (i, s) in source.iter().enumerate().skip(from) {
            let t = strip(&s.text).trim().trim_start_matches('.').to_lowercase();
            let w = t.split(|c: char| c.is_whitespace() || c == '(').next().unwrap_or("");
            if starts.contains(&w) {
                depth += 1;
            } else if ends.contains(&w) {
                if depth == 0 {
                    return Some(i);
                }
                depth -= 1;
            }
        }
        None
    }

    fn lines(&mut self, source: &[Source]) -> Result<(), String> {
        let mut i = 0;
        while i < source.len() && !self.done {
            let s = &source[i];
            i += 1;
            self.step += 1;
            let r = self.line(source, &mut i);
            r.map_err(|e| {
                // (What went wrong in something that was brought in says where already.)
                if e.contains(", line ") || e.starts_with("Line ") {
                    return e;
                }
                let f = Path::new(&self.out.files[s.file]).file_name().map(|f| format!("{}, line {}", f.to_string_lossy(), s.line));
                format!("{}: {e}", f.unwrap_or(format!("Line {}", s.line)))
            })?;
        }
        Ok(())
    }

    fn put(&mut self, s: &Source, bytes: Vec<u8>, shown: &mut bool) -> Result<(), String> {
        self.total += bytes.len();
        if self.total > 4 << 20 {
            return Err("There’s more than fits on a cartridge.".into());
        }
        let n = bytes.len();
        let source = if *shown { String::new() } else { s.text.clone() };
        *shown = true;
        let (address, offset) = (self.at(), self.offset());
        self.out.lines.push(Line { address, offset, bytes: if self.listing.is_some() { vec![] } else { bytes }, source, file: s.file, line: s.line });
        self.here = self.here.wrapping_add(n as u16);
        Ok(())
    }

    fn line(&mut self, source: &[Source], i: &mut usize) -> Result<(), String> {
        let s = source[*i - 1].clone();
        let mut rest = strip(&s.text).trim();
        let mut shown = false;
        let mut labelled = false;
        let running = |p: &Self| p.ifs.iter().all(|f| f.0);
        // A label that's only a direction.
        let n = rest.find(|c| c != '-').unwrap_or(rest.len()).max(rest.find(|c| c != '+').unwrap_or(rest.len()));
        if n > 0 && (n == rest.len() || rest[n..].starts_with([' ', '\t', ':'])) {
            if running(self) {
                self.nameless.entry(rest[..n].into()).or_default().push((self.step, self.here as i64));
            }
            rest = rest[n..].trim_start_matches(':').trim_start();
            labelled = true;
        }
        if rest.strip_prefix("__").is_some_and(|r| r.is_empty() || r.starts_with([':', ' '])) {
            if running(self) {
                self.nameless.entry("__".into()).or_default().push((self.step, self.here as i64));
            }
            rest = rest[2..].trim_start_matches(':').trim_start();
        }
        // A line can have several, with colons between.
        loop {
            let word_end = rest.find(|c: char| !(c.is_ascii_alphanumeric() || "_.@'".contains(c))).unwrap_or(rest.len());
            let word = &rest[..word_end];
            if word.is_empty() {
                if rest.starts_with(':') {
                    rest = rest[1..].trim();
                    continue;
                }
                if rest.is_empty() || !running(self) {
                    return Ok(());
                }
                return Err(format!("“{rest}” doesn’t make sense."));
            }
            let lower = word.to_lowercase();
            let bare = lower.strip_prefix('.').unwrap_or(&lower).to_string();
            let after = rest[word_end..].trim_start();
            let after_word = after.split(|c: char| c.is_whitespace() || c == '(').next().unwrap_or("").to_lowercase();
            let after_word = after_word.trim_start_matches('.');
            // (`text:` is a label, though TEXT with something after it is DB.)
            let is_label = after.starts_with(':') && !word.starts_with('.') && !ALONE.contains(&bare.as_str()) && directive(&bare) || after_word == "equ" || after.starts_with('=') && !after.starts_with("==");
            let known = directive_word(word) || !word.starts_with('.') && forms().contains_key(&lower) || self.macros.contains_key(&lower);
            if !known || is_label && !(directive(&bare) && word.starts_with('.')) {
                if !running(self) {
                    return Ok(());
                }
                if after_word == "instanceof" {
                    let w: Vec<&str> = after.split_whitespace().collect();
                    let kind = w.get(1).ok_or("An instance of what?")?;
                    let n = w.get(2).map_or(Ok(None), |n| self.value(n).map(Some))?;
                    self.instance(word, kind, n)?;
                    return self.put(&s, vec![], &mut shown);
                }
                if after_word == "equ" || after.starts_with('=') {
                    let e = if after.starts_with('=') { &after[1..] } else { &after[after.to_lowercase().find("equ").unwrap() + 3..] };
                    let v = self.value(e)?;
                    self.label(word, (v, 0, false))?;
                    return Ok(());
                }
                let starts = after.trim_start_matches(':').trim_start();
                let next = starts.split(|c: char| c.is_whitespace() || c == '(').next().unwrap_or("").to_lowercase();
                let fine = after.is_empty() || after.starts_with(':') || word.starts_with(['.', '_', '@']) || directive(next.trim_start_matches('.')) || forms().contains_key(&next) || self.macros.contains_key(&next);
                if !fine || labelled && !after.starts_with(':') && !after.is_empty() {
                    return Err(format!("There’s no instruction “{word}”."));
                }
                labelled = true;
                if self.listing.is_none() && !word.starts_with(['.', '_', '@']) || word.starts_with("__") {
                    self.parent = word.into();
                    let v = (self.here as i64, self.bank(), true);
                    self.label_as(word, v)?;
                } else {
                    let v = (self.here as i64, self.bank(), self.listing.is_none() || self.here >= 0xC000);
                    self.label(word, v)?;
                }
                if !shown {
                    let (address, offset) = (self.at(), self.offset());
                    self.out.lines.push(Line { address, offset, bytes: vec![], source: s.text.clone(), file: s.file, line: s.line });
                    shown = true;
                }
                rest = starts;
                continue;
            }
            // Up to a colon, except in quotes, or where it's asking for something's bank.
            let (mut end, mut quote) = (after.len(), None);
            for (k, c) in after.char_indices() {
                match (quote, c) {
                    (Some(q), c) if q == c => quote = None,
                    (Some(_), _) => {}
                    (None, '"') => quote = Some('"'),
                    (None, '\'') if !after[..k].to_lowercase().ends_with("af") => quote = Some('\''),
                    (None, ':') => {
                        let before = after[..k].trim_end().chars().last();
                        let asks = after[k + 1..].starts_with(|c: char| c.is_ascii_alphabetic() || "_.@".contains(c)) && if k == 0 { directive(&bare) } else { before.is_some_and(|c| ",(+-*/&|".contains(c)) };
                        if !asks {
                            end = k;
                            break;
                        }
                    }
                    _ => {}
                }
            }
            let arguments = after[..end].trim().to_string();
            rest = after[end..].trim_start_matches(':').trim_start();
            if !directive_word(word) || !word.starts_with('.') && self.macros.contains_key(&lower) {
                if !running(self) {
                    continue;
                }
                let list = split(&arguments);
                if self.macros.contains_key(&lower) {
                    self.expand(&lower, &arguments, &s)?;
                    continue;
                }
                let operands = list.iter().map(|o| self.plain(o)).collect::<Result<Vec<_>, _>>()?;
                let b = instruction(&lower, &operands, self.here, &Labels { pass: self, guess: self.guess })?;
                self.put(&s, b, &mut shown)?;
                continue;
            }
            if self.directive(&bare, &arguments, source, i, &s, &mut shown)? {
                return Ok(());
            }
        }
    }
    /// A main label, whatever it starts with.
    fn label_as(&mut self, name: &str, v: Label) -> Result<(), String> {
        if !self.seen.insert(name.into()) {
            return Err(format!("“{name}” is there twice."));
        }
        self.lower.entry(name.to_lowercase()).or_insert(name.into());
        self.labels.insert(name.into(), v);
        Ok(())
    }

    /// Room for a struct, or several, with a name for each part.
    fn instance(&mut self, name: &str, kind: &str, n: Option<i64>) -> Result<(), String> {
        let (size, parts) = self.structs.get(&kind.to_lowercase()).cloned().ok_or(format!("There’s no struct “{kind}”."))?;
        let place = self.here >= 0xC000 || self.listing.is_none();
        self.label(name, (self.here as i64, self.bank(), place))?;
        for i in 0..n.unwrap_or(1).clamp(0, 4096) {
            let at = self.here as i64;
            for (p, o) in &parts {
                if i == 0 {
                    self.label(&format!("{name}.{p}"), (at + o, self.bank(), place))?;
                }
                if n.is_some() {
                    self.label(&format!("{name}.{}.{p}", i + 1), (at + o, self.bank(), place))?;
                }
            }
            if n.is_some() {
                self.label(&format!("{name}.{}", i + 1), (at, self.bank(), place))?;
            }
            self.here = self.here.wrapping_add(size as u16);
        }
        Ok(())
    }

    fn expand(&mut self, name: &str, arguments: &str, s: &Source) -> Result<(), String> {
        let (names, body) = self.macros[name].clone();
        // (Some assemblers let there be spaces between them instead of commas.)
        let given: Vec<String> = split_loose(arguments).into_iter().filter(|a| !a.is_empty()).collect();
        self.expansions += 1;
        self.depth += 1;
        if self.depth % 100 > 30 {
            return Err(format!("“{name}” goes round in circles."));
        }
        let number = self.expansions;
        let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
        let body: Vec<Source> = body.iter().map(|l| {
            let mut out = String::new();
            let c: Vec<char> = l.text.chars().collect();
            let mut k = 0;
            while k < c.len() {
                if c[k] == '\\' && k + 1 < c.len() {
                    if c[k + 1].is_ascii_digit() {
                        let end = (k + 1..c.len()).find(|e| !c[*e].is_ascii_digit()).unwrap_or(c.len());
                        let n: usize = c[k + 1..end].iter().collect::<String>().parse().unwrap_or(0);
                        out += given.get(n.wrapping_sub(1)).map_or("", |g| g);
                        k = end;
                        continue;
                    } else if c[k + 1] == '@' {
                        out += &number.to_string();
                    } else {
                        out.push(c[k + 1]);
                    }
                    k += 2;
                } else if word(c[k]) {
                    let end = (k..c.len()).find(|e| !word(c[*e])).unwrap_or(c.len());
                    let w: String = c[k..end].iter().collect();
                    match names.iter().position(|n| n.eq_ignore_ascii_case(&w)) {
                        Some(n) if n < given.len() => out += &given[n],
                        _ if w == "NARGS" => out += &given.len().to_string(),
                        _ => out += &w,
                    }
                    k = end;
                } else {
                    out.push(c[k]);
                    k += 1;
                }
            }
            Source { text: out, file: s.file, line: s.line }
        }).collect();
        // (Labels in it are its own.)
        let parent = std::mem::take(&mut self.parent);
        self.parent = format!("{parent}.{name}{number}");
        let r = self.lines(&body);
        self.parent = parent;
        self.depth -= 1;
        r
    }

    /// True if there's nothing else to do with the line.
    #[allow(clippy::too_many_arguments)]
    fn directive(&mut self, name: &str, arguments: &str, source: &[Source], i: &mut usize, s: &Source, shown: &mut bool) -> Result<bool, String> {
        let running = self.ifs.iter().all(|f| f.0);
        let list = if matches!(name, "db" | "dw" | "dd" | "dsb" | "dsw" | "byte" | "word" | "asc") { split_loose(arguments).into_iter().filter(|a| !a.is_empty()).collect() } else { split(arguments) };
        let first = || list.first().map_or("", |s| s.as_str());
        let words: Vec<&str> = arguments.split_whitespace().collect();
        let text = |s: &str| s.trim().trim_matches(['"', '\'']).to_string();
        match name {
            "if" | "ifdef" | "ifndef" | "ifeq" | "ifneq" | "ifgr" | "ifge" | "ifgreq" | "ifle" | "ifleeq" | "ifdefm" | "ifndefm" => {
                let yes = running && match name {
                    "ifdef" => self.find(arguments).is_some(),
                    "ifndef" => self.find(arguments).is_none(),
                    // (An argument that was given has been put in place of its name.)
                    "ifdefm" | "ifndefm" => (arguments.starts_with('\\') || arguments.is_empty()) == (name == "ifndefm"),
                    "if" => self.value(arguments)? != 0,
                    _ => {
                        let l = if list.len() == 2 { list.clone() } else { words.iter().map(|w| w.to_string()).collect() };
                        let [a, b] = &l[..] else { return Err("It needs two things to compare.".into()) };
                        let (a, b) = (self.value(a)?, self.value(b)?);
                        match name { "ifeq" => a == b, "ifneq" => a != b, "ifgr" => a > b, "ifle" => a < b, "ifleeq" => a <= b, _ => a >= b }
                    }
                };
                self.ifs.push((yes, yes || !running));
                return Ok(false);
            }
            "elif" | "else" => {
                let f = *self.ifs.last().ok_or("There’s no IF for that.")?;
                let yes = !f.1 && (name == "else" || self.value(arguments)? != 0);
                *self.ifs.last_mut().unwrap() = (yes, f.1 || yes);
                return Ok(false);
            }
            "endif" => {
                self.ifs.pop().ok_or("There’s no IF for that.")?;
                return Ok(false);
            }
            _ if !running => return Ok(false),
            _ => {}
        }
        match name {
            "org" => {
                let v = self.value(first())? as u16;
                if self.patch {
                    self.base = along(self.base, v);
                } else if self.banked && (self.from..=self.from + 0x3FFF).contains(&v) {
                    // (Still in the bank it was told.)
                } else {
                    // (Out of the banks again, if it was in them.)
                    (self.base, self.from, self.banked) = ((v as u32).wrapping_sub(0x4000), v, false);
                }
                self.here = v;
            }
            // Which bank, and where it'll be when it's used: `bank 3, $8000`.
            "bank" => {
                let b = self.value(first())? as u32;
                let to = match list.get(1) { Some(a) => self.value(a)? as u16, None => [0x4000, 0x6000, 0x8000, 0xA000][if self.out.sixteen() { (b as usize).min(1) * 2 } else { (b as usize).min(3) }] };
                (self.base, self.from, self.here, self.banked) = (b * if self.out.sixteen() { 0x4000 } else { 0x2000 }, to, to, true);
            }
            "mapper" => {
                let n = text(arguments);
                self.out.mapper = Some(Mapper::named(&n).ok_or(format!("There’s no mapper called “{n}”. They’re: {}.", crate::cart::MAPPERS.map(|m| m.0).join(", ")))?);
                if n.eq_ignore_ascii_case("plain0000") && !self.banked {
                    (self.base, self.from, self.here) = (0, 0, 0);
                }
            }
            "phase" => {
                let v = self.value(first())? as u16;
                let was = self.unphased();
                (self.base, self.from, self.here, self.phase) = (if self.patch { self.base } else { self.offset() }, v, v, Some(was));
                self.phased_from = v;
            }
            "dephase" => {
                self.phase.ok_or("There’s no PHASE for that.")?;
                let (offset, a) = (self.offset(), self.unphased());
                (self.base, self.from, self.here, self.phase) = (offset, a, a, None);
            }
            "start" => self.out.entry = Some(self.value(first())? as u16),
            "include" => {
                let f = beside(&self.out.files[s.file], &text(first()));
                let b = std::fs::read(&f).map_err(|e| format!("{} can’t be read: {e}", text(first())))?;
                self.depth += 1;
                if self.depth % 100 > 16 {
                    return Err("The INCLUDEs go round in circles.".into());
                }
                let name = f.to_string_lossy().to_string();
                let file = self.out.files.iter().position(|x| *x == name).unwrap_or(self.out.files.len());
                if file == self.out.files.len() {
                    self.out.files.push(name);
                }
                let l: Vec<Source> = plain_lines(&String::from_utf8_lossy(&b)).into_iter().enumerate().map(|(k, l)| Source { text: l, file, line: k as u32 + 1 }).collect();
                self.lines(&l)?;
                self.depth -= 1;
            }
            "incbin" => {
                let quoted = arguments.strip_prefix('"').and_then(|a| a.split_once('"'));
                let f = beside(&self.out.files[s.file], &quoted.map_or_else(|| text(words.first().map_or("", |w| w.trim_end_matches(','))), |q| q.0.into()));
                let mut b = std::fs::read(&f).map_err(|e| format!("{} can’t be read: {e}", f.display()))?;
                let named = |k: &str| words.iter().position(|w| w.eq_ignore_ascii_case(k)).and_then(|p| words.get(p + 1));
                if let Some(n) = named("fsize") {
                    self.label(n, (b.len() as i64, 0, false))?;
                }
                let skip = match (named("skip"), list.get(1)) { (Some(n), _) => self.value(n)?, (None, Some(n)) if !n.contains(' ') => self.value(n)?, _ => 0 };
                b.drain(..(skip.max(0) as usize).min(b.len()));
                let read = match (named("read"), list.get(2)) { (Some(n), _) => Some(self.value(n)?), (None, Some(n)) if !n.contains(' ') => Some(self.value(n)?), _ => None };
                if let Some(n) = read {
                    b.truncate(n.max(0) as usize);
                }
                self.put(s, b, shown)?;
            }
            "macro" => {
                let end = Self::block(source, *i, &["macro"], &["endm"]).ok_or("That macro has no ENDM.")?;
                let mut w = words.iter().map(|w| w.trim_matches(',')).filter(|w| !w.is_empty() && !w.eq_ignore_ascii_case("args"));
                let n = w.next().ok_or("What’s it called?")?;
                let names = w.flat_map(|w| w.split(',')).map(String::from).collect();
                self.macros.insert(n.to_lowercase(), (names, source[*i..end].to_vec()));
                *i = end + 1;
            }
            "repeat" | "rept" => {
                let end = Self::block(source, *i, &["repeat", "rept"], &["rend", "endr"]).ok_or("There’s no end to that REPEAT.")?;
                let k = words.iter().position(|w| w.eq_ignore_ascii_case("index"));
                let n = self.value(&words[..k.unwrap_or(words.len())].join(" "))?;
                // (The same labels can come round again.)
                self.depth += 100;
                for t in 0..n.clamp(0, 65536) {
                    if let Some(x) = k.and_then(|k| words.get(k + 1)) {
                        self.label(x, (t, 0, false))?;
                    }
                    self.lines(&source[*i..end])?;
                }
                self.depth -= 100;
                *i = end + 1;
            }
            "define" | "def" | "redefine" | "equ" => {
                let w = arguments.split(|c: char| c.is_whitespace() || c == '=').next().unwrap_or("");
                let e = arguments[w.len()..].trim().trim_start_matches('=').trim();
                let v = if e.is_empty() { 0 } else { self.value(e)? };
                self.label(w, (v, 0, false))?;
            }
            "undef" | "undefine" => {
                let k = self.key(arguments);
                self.labels.remove(&k);
                self.lower.remove(&k.to_lowercase());
            }
            "struct" => {
                let end = Self::block(source, *i, &["struct"], &["endst"]).ok_or("It doesn’t end.")?;
                let (mut at, mut parts) = (0, vec![]);
                for l in &source[*i..end] {
                    let l = strip(&l.text).trim();
                    let w: Vec<&str> = l.split_whitespace().collect();
                    let [n, kind, ..] = w[..] else {
                        // (A part with no room of its own.)
                        if let [n] = w[..] { parts.push((n.trim_end_matches(':').to_string(), at)) }
                        continue;
                    };
                    let count = || w.get(2).map_or(Ok(1), |_| self.value(&w[2..].join(" ")));
                    let n = n.trim_end_matches(':');
                    parts.push((n.into(), at));
                    at += match kind.trim_start_matches('.').to_lowercase().as_str() {
                        "db" | "byte" => 1,
                        "dw" | "word" => 2,
                        "dd" => 4,
                        "ds" | "dsb" => count()?,
                        "dsw" => count()? * 2,
                        "instanceof" => {
                            let (size, inner) = self.structs.get(&w.get(2).unwrap_or(&"").to_lowercase()).cloned().ok_or("There’s no struct called that.")?;
                            parts.extend(inner.iter().map(|(p, o)| (format!("{n}.{p}"), at + o)));
                            size * w.get(3).map_or(Ok(1), |c| self.value(c))?
                        }
                        k => return Err(format!("“{k}” can’t go in a struct.")),
                    };
                }
                let n = words.first().ok_or("What’s it called?")?.to_string();
                for (p, o) in &parts {
                    self.label_as(&format!("{n}.{p}"), (*o, 0, false))?;
                }
                self.label_as(&format!("_sizeof_{n}"), (at, 0, false))?;
                self.structs.insert(n.to_lowercase(), (at, parts));
                *i = end + 1;
            }
            // Only a name for how big what's in it is.
            "block" => {
                self.blocks.push((text(first()), self.here));
                return Ok(true);
            }
            "endb" => {
                let (n, from) = self.blocks.pop().ok_or("There’s no BLOCK for that.")?;
                self.label_as(&format!("_sizeof_{n}"), (self.here.wrapping_sub(from) as i64, 0, false))?;
            }
            // Its parts' values, in order: `name instanceof Kind data 1, 2`, or `name, Kind, 1, 2`.
            "dstruct" => {
                let l = arguments.replacen(" data ", ", ", 1).replacen(" DATA ", ", ", 1).replacen(" instanceof ", ", ", 1).replacen(" INSTANCEOF ", ", ", 1);
                let mut l = split_loose(&l);
                if l.len() < 2 {
                    return Err("It needs a name and what it’s an instance of.".into());
                }
                let (n, kind) = (l.remove(0), l.remove(0));
                let (size, parts) = self.structs.get(&kind.to_lowercase()).cloned().ok_or(format!("There’s no struct “{kind}”."))?;
                self.parent = n.clone();
                self.label_as(&n, (self.here as i64, self.bank(), true))?;
                let mut b = vec![0; size as usize];
                let mut values = l.iter();
                for (k, (p, o)) in parts.iter().enumerate() {
                    self.label_as(&format!("{n}.{p}"), (self.here as i64 + o, self.bank(), true))?;
                    let end = parts.get(k + 1).map_or(size, |x| x.1);
                    // (One made of others has only what they have.)
                    if parts.get(k + 1).is_some_and(|x| x.0.starts_with(&format!("{p}."))) {
                        continue;
                    }
                    if let Some(e) = values.next() {
                        let v = self.value(e)?.to_le_bytes();
                        (*o..end.min(o + 4)).for_each(|x| b[x as usize] = v[(x - o) as usize]);
                    }
                }
                self.put(s, b, shown)?;
            }
            "enum" => {
                self.listing = Some((self.here, self.base, self.from));
                let at = self.value(words.first().ok_or("Where from?")?)? as u16;
                (self.here, self.from) = (at, at);
            }
            "ende" => {
                if let Some(l) = self.listing.take() {
                    (self.here, self.base, self.from) = l;
                }
            }
            "db" | "defb" | "dm" | "defm" | "byte" | "text" | "asc" | "dbm" => {
                let mut b = vec![];
                for a in &list {
                    let q = a.chars().next().filter(|c| matches!(c, '"' | '\''));
                    match q {
                        Some(q) if (a.chars().count() != 3 || name == "asc" || q == '"') && a.ends_with(q) && a.len() > 1 => b.extend(a[1..a.len() - 1].chars().map(|c| {
                            let c = c as u32 as u8;
                            if name == "asc" { self.letters.as_ref().map_or(c, |l| l[c as usize]) } else { c }
                        })),
                        _ => {
                            let v = self.value(a)?;
                            if !self.guess && !(-128..256).contains(&v) {
                                return Err(format!("{v} is too big for a byte."));
                            }
                            b.push(v as u8);
                        }
                    }
                }
                // (In a list of what memory's for, there needn't be anything to put there.)
                if list.is_empty() {
                    b.push(0);
                }
                self.put(s, b, shown)?;
            }
            "dd" => {
                let mut b = vec![];
                for a in &list {
                    b.extend((self.value(a)? as u32).to_le_bytes());
                }
                if list.is_empty() {
                    b = vec![0; 4];
                }
                self.put(s, b, shown)?;
            }
            // Eight dots that are there or not, to a byte; and two dots to a byte, each a colour from 1 to F or a full stop for none.
            "dots" | "colours" => {
                let mut b = vec![];
                let each = if name == "dots" { 8 } else { 2 };
                for a in &list {
                    let row = a.strip_prefix('"').and_then(|a| a.strip_suffix('"')).filter(|r| r.len() % each == 0 && r.is_ascii()).ok_or(format!("It needs {each} dots at a time, in quotes."))?;
                    for part in row.as_bytes().chunks(each) {
                        let c = part.iter().map(|c| if *c == b'.' || *c == b' ' { Some(0) } else if name == "dots" { Some(1) } else { (*c as char).to_digit(16) }).collect::<Option<Vec<_>>>().ok_or("A dot’s a colour from 1 to F, or a full stop.")?;
                        b.push(c.iter().fold(0, |b, c| b << (8 / each) | *c as u8));
                    }
                }
                self.put(s, b, shown)?;
            }
            "dw" | "defw" | "word" => {
                let mut b = vec![];
                for a in &list {
                    b.extend((self.value(a)? as u16).to_le_bytes());
                }
                if list.is_empty() {
                    b = vec![0; 2];
                }
                self.put(s, b, shown)?;
            }
            "ds" | "defs" | "rb" | "rw" | "dsb" | "dsw" => {
                let n = self.value(first())?;
                let fill = if list.len() > 1 { self.value(&list[1])? as u16 } else { 0 };
                if !(0..=65536).contains(&n) {
                    return Err("That’s too much space.".into());
                }
                let b = if matches!(name, "dsw" | "rw") { fill.to_le_bytes().repeat(n as usize) } else { vec![fill as u8; n as usize] };
                self.put(s, b, shown)?;
            }
            "align" => {
                let n = self.value(first())?.clamp(1, 16384) as usize;
                self.put(s, vec![0; (n - self.here as usize % n) % n], shown)?;
            }
            "asciitable" => {
                let end = Self::block(source, *i, &[], &["enda"]).ok_or("It doesn’t end.")?;
                let mut l: Box<[u8; 256]> = Box::new(std::array::from_fn(|i| i as u8));
                for x in &source[*i..end] {
                    let t = strip(&x.text).trim().to_string();
                    let Some((k, v)) = t.rsplit_once('=').filter(|x| x.0.to_lowercase().starts_with("map")) else { continue };
                    let v = self.value(v)?;
                    let ends: Vec<i64> = k[3..].replace(" to ", " TO ").split(" TO ").map(|c| {
                        let c = c.trim();
                        match c.strip_prefix('"').and_then(|c| c.chars().next()) { Some(c) => Ok(c as i64), None => self.value(c) }
                    }).collect::<Result<_, _>>()?;
                    let (a, b) = (ends[0], *ends.last().unwrap());
                    (a..=b.min(255)).for_each(|c| l[c as usize & 255] = (v + c - a) as u8);
                }
                self.letters = Some(l);
                *i = end + 1;
            }
            "fill" => self.out.fill = self.value(first())? as u8,
            "print" | "name" | "title" | "output" | "outname" | "export" | "globl" | "section" | "ends" => return Ok(true),
            "fail" => return Err(if arguments.is_empty() { "The program says to stop.".into() } else { text(arguments) }),
            "end" => {
                if !arguments.is_empty() {
                    self.out.entry = Some(self.value(first())? as u16);
                }
                self.done = true;
            }
            "nolist" | "list" | "enda" => return Ok(true),
            "rend" | "endr" | "endm" => return Err(format!("There’s nothing for that {} to end.", name.to_uppercase())),
            _ => return Err(format!("“{name}” isn’t something this assembler does.")),
        }
        Ok(false)
    }
}

impl Program {
    fn sixteen(&self) -> bool {
        use Mapper::*;
        matches!(self.mapper, Some(Ascii16 | Ascii16Save2 | Ascii16Save8 | RType | CrossBlaim | HarryFox | Synthesizer | SuperLodeRunner | Neo16 | Ascii16X))
    }
    /// What's at two addresses that are next to each other.
    fn pair(&self, a: u32) -> Option<[u8; 2]> {
        let at = |a: u32| self.lines.iter().find_map(|l| l.bytes.get(a.wrapping_sub(place::logical(l.address) as u32) as usize)).copied();
        Some([at(a)?, at(a + 1)?])
    }
    pub fn is_cartridge(&self) -> bool {
        self.mapper.is_some() || self.pair(0x4000) == Some(*b"AB") || self.pair(0x8000) == Some(*b"AB") && self.pair(0x4000).is_none()
    }
    /// Where the ROM's first byte is, for one without banks.
    fn start(&self) -> u32 {
        match self.mapper {
            Some(Mapper::Plain0000) => 0,
            Some(Mapper::Plain8000) => 0x8000,
            None if self.pair(0x4000) != Some(*b"AB") => 0x8000,
            _ => 0x4000,
        }
    }

    /// The whole thing, as a cartridge.
    pub fn rom(&self) -> Result<Vec<u8>, String> {
        let shift = self.start().wrapping_sub(0x4000);
        let named = |l: &Line| format!("{}, line {}", Path::new(&self.files[l.file]).file_name().unwrap_or_default().to_string_lossy(), l.line);
        let mut rom = vec![];
        let mut used = vec![];
        for l in self.lines.iter().filter(|l| !l.bytes.is_empty()) {
            let at = if self.start() == 0 { l.offset } else { l.offset.wrapping_sub(shift) } as usize;
            if at + l.bytes.len() > crate::cart::BIGGEST || at >= 0x8000 && place::logical(l.address) >= 0xC000 && l.offset == place::logical(l.address) as u32 - 0x4000 {
                // (Room in memory for things needn't be anywhere.)
                if l.bytes.iter().all(|b| *b == 0) {
                    continue;
                }
                return Err(format!("{}: that’s not where the cartridge is, and memory has nothing in it when the program starts.", named(l)));
            }
            let end = at + l.bytes.len();
            if rom.len() < end {
                rom.resize(end, self.fill);
                used.resize(end, false);
            }
            if used[at..end].iter().any(|u| *u) {
                return Err(format!("{}: there’s already something at {}.", named(l), place::text(l.address)));
            }
            rom[at..end].copy_from_slice(&l.bytes);
            used[at..end].fill(true);
        }
        if rom.is_empty() {
            return Err("There’s no program in it.".into());
        }
        let n = rom.len();
        let n = if self.mapper.is_none() && n > 0x8000 && n <= 0xC000 { 0xC000 } else { n.next_power_of_two().max(0x2000) };
        rom.resize(n, self.fill);
        Ok(rom)
    }
    /// A program for memory: where each part of it goes.
    pub fn parts(&self) -> Vec<(u16, Vec<u8>)> {
        let mut out: Vec<(u16, Vec<u8>)> = vec![];
        for l in self.lines.iter().filter(|l| !l.bytes.is_empty()) {
            // (What's to run somewhere else is put where the rest is.)
            let a = l.offset.wrapping_add(0x4000) as u16;
            match out.last_mut() {
                Some(p) if p.0 as usize + p.1.len() == a as usize => p.1.extend(&l.bytes),
                _ => out.push((a, l.bytes.clone())),
            }
        }
        out
    }
    /// Where to start one: where it says, or at its first instruction.
    pub fn first(&self) -> u16 {
        self.entry.unwrap_or_else(|| self.parts().first().map_or(0, |p| p.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Everything the disassembler writes, the assembler reads back as the same bytes (or a shorter way to say it).
    #[test]
    fn reads_what_the_disassembler_writes() {
        let mut wrong = vec![];
        let mut tried = 0;
        for prefix in [&[][..], &[0xCB], &[0xED], &[0xDD], &[0xFD], &[0xDD, 0xCB, 0xFE], &[0xFD, 0xCB, 5]] {
            for op in 0..=255u8 {
                let mut b = prefix.to_vec();
                b.extend([op, 0x34, 0x12, 0x56]);
                let show = |b: &[u8]| disasm::disassemble(0x8000, &|a| b.get((a - 0x8000) as usize).copied().unwrap_or(0), &|_| None);
                let d = show(&b);
                if d.text.starts_with("db") {
                    continue;
                }
                tried += 1;
                match assemble(&format!(" {}", d.text), 0x8000, &Nothing) {
                    Ok(p) => {
                        let got: Vec<u8> = p.lines.iter().flat_map(|l| l.bytes.clone()).collect();
                        if got != d.bytes && show(&got).text != d.text {
                            wrong.push(format!("{}: {:02X?} not {:02X?}", d.text, got, d.bytes));
                        }
                    }
                    Err(e) => wrong.push(format!("{}: {e}", d.text)),
                }
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
        assert!(tried > 1200, "{tried}");
    }

    #[test]
    fn halves_of_addresses() {
        let bytes = |s: &str| assemble(s, 0x8000, &Nothing).unwrap().lines.iter().flat_map(|l| l.bytes.clone()).collect::<Vec<u8>>();
        assert_eq!(bytes(" db <$1234, >$1234, >($1234)|$40, 1|<($1234), >$1234+$100, (>($1200+$100))+1, >($3800|$4000)"), [0x34, 0x12, 0x52, 0x35, 0x13, 0x14, 0x78]);
    }

    #[test]
    fn a_label_can_be_a_directive() {
        let p = assemble("ld hl,text\nret\ntext: db \"it's: a, b\",0", 0x8000, &Nothing).unwrap();
        assert_eq!(p.lines.iter().flat_map(|l| l.bytes.clone()).collect::<Vec<_>>(), b"\x21\x04\x80\xC9it's: a, b\0");
    }
    #[test]
    fn assembles_programs() {
        let p = assemble("org $8000\nstart: ld hl,message\n.loop ld a,(hl) : or a : ret z\n inc hl\n call txt\n jr loop\nmessage db \"Hi, you: it's\",13,10,0 ; hello\ntxt equ $BB5A\nif 1\n repeat 2\n nop\n rend\nelse\n halt\nendif\n ld a,'A'\n ld (ix-3),low+1\nlow equ 4\n\n", 0, &Nothing).unwrap();
        let b: Vec<u8> = p.lines.iter().flat_map(|l| l.bytes.clone()).collect();
        assert_eq!(b[..12], [0x21, 0x0C, 0x80, 0x7E, 0xB7, 0xC8, 0x23, 0xCD, 0x5A, 0xBB, 0x18, 0xF7]);
        assert_eq!(b[12..], [&b"Hi, you: it's\r\n\0\0\0\x3E"[..], &[65, 0xDD, 0x36, 0xFD, 5]].concat());
        for bad in ["ld b,300", "jr $9000", "foo a", "ld hl,nowhere", "a1:\na1:", "ld (ix+200),1", "if 1"] {
            assert!(assemble(bad, 0x8000, &Nothing).is_err(), "{bad}");
        }
    }

    #[test]
    fn whole_programs() {
        let d = std::env::temp_dir().join(format!("macmsx-asm-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let made = |t: &str| { std::fs::write(d.join("a.asm"), t).unwrap(); assemble_file(&d.join("a.asm")) };
        let p = made(" org 4000h\n db \"AB\"\n dw start,0,0,0,0,0,0\nenum $c000\nscore dw\nlives db\nende\nmacro out2 port, what\n ld a,what\n out (port),a\nendm\nstart:\n out2 VDP_DATA 7\n ld hl,(score)\n call CHPUT\n-: djnz -\n jr z,+\n nop\n+: ld bc,_end-_from\n_from: db \"ab\", 1\n_end:\n ld hl,moved\nmoved: phase $d000\nthere: jp there\n dephase\nafter: ret\n").unwrap();
        let rom = p.rom().unwrap();
        assert!(p.is_cartridge() && rom.len() == 0x2000);
        assert_eq!(rom[0x10..0x32], [0x3E, 7, 0xD3, 0x98, 0x2A, 0, 0xC0, 0xCD, 0xA2, 0, 0x10, 0xFE, 0x28, 1, 0, 1, 3, 0, b'a', b'b', 1, 0x21, 0x28, 0x40, 0xC3, 0, 0xD0, 0xC9, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF]);
        let label = |p: &Program, n: &str| p.labels.iter().find(|l| l.0 == n).map(|l| place::text(l.1));
        assert_eq!([label(&p, "start"), label(&p, "lives"), label(&p, "there"), label(&p, "after")].map(|l| l.unwrap()), ["A00:4010", "$C002", "$D000", "A00:402B"]);
        // Banks.
        let p = made(".mapper konamiscc\n org $4000\n db \"AB\"\n dw far\n ld a,:far\n.bank 5, $8000\nfar: db 1,:far\n.bank 6, $a000\n db 2\n org $a100\n db 3\n").unwrap();
        let rom = p.rom().unwrap();
        assert_eq!((rom.len(), &rom[2..6], &rom[0xA000..0xA002], rom[0xC000], rom[0xC100]), (0x1_0000, &[0, 0x80, 0x3E, 5][..], &[1, 5][..], 2, 3));
        assert_eq!(label(&p, "far").unwrap(), "A05:8000");
        // One for memory.
        let p = made(" org $c000\nstart: ld a,1\n ret\n org $d000\n db 9\n end start\n").unwrap();
        assert_eq!((p.is_cartridge(), p.parts(), p.first()), (false, vec![(0xC000, vec![0x3E, 1, 0xC9]), (0xD000, vec![9])], 0xC000));
        for (t, says) in [("nop\nld a,(ix+300)\n", "line 2"), ("org $100\njr $400\n", "line 2"), ("org $4000\n db \"AB\"\n org $4000\n nop\n", "already"), ("call nowhere\n", "nowhere"), ("if 1\n", "ENDIF"), ("a1:\na1:\n", "twice"), ("org $4000\n db \"AB\"\n org $c000\n db 5\n", "memory")] {
            let e = made(t).and_then(|p| p.rom()).unwrap_err();
            assert!(e.contains(says), "{t}: {e}");
        }
        std::fs::remove_dir_all(&d).unwrap();
    }
}
