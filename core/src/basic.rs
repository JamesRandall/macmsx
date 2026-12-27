//! MSX BASIC's programs: listing them, and making them from text; and what's in its variables.
//!
//! The machine's own pictures are written as whatever's nearest in Unicode, and characters that do things and
//! aren't seen by their codes, as in {$1b}.

use crate::keys;

/// Where a program goes, unless it's been moved.
pub const PROGRAM: u16 = 0x8001;
/// Where BASIC keeps its places: the program, its variables, its arrays, and what's free after them.
pub const START: u16 = 0xF676;
pub const VARIABLES: u16 = 0xF6C2;
pub const ARRAYS: u16 = 0xF6C4;
pub const FREE: u16 = 0xF6C6;
/// The line it's running, or $FFFF if it's none.
pub const CURRENT: u16 = 0xF41C;
/// What it calls before each statement, with where that is in HL.
pub const STATEMENT: u16 = 0xFF43;

/// From $81.
const WORDS: [&str; 124] = [
    "END", "FOR", "NEXT", "DATA", "INPUT", "DIM", "READ", "LET", "GOTO", "RUN", "IF", "RESTORE", "GOSUB", "RETURN", "REM", "STOP", "PRINT", "CLEAR", "LIST", "NEW", "ON", "WAIT", "DEF", "POKE", "CONT", "CSAVE", "CLOAD", "OUT", "LPRINT", "LLIST", "CLS",
    "WIDTH", "ELSE", "TRON", "TROFF", "SWAP", "ERASE", "ERROR", "RESUME", "DELETE", "AUTO", "RENUM", "DEFSTR", "DEFINT", "DEFSNG", "DEFDBL", "LINE", "OPEN", "FIELD", "GET", "PUT", "CLOSE", "LOAD", "MERGE", "FILES", "LSET", "RSET", "SAVE", "LFILES", "CIRCLE",
    "COLOR", "DRAW", "PAINT", "BEEP", "PLAY", "PSET", "PRESET", "SOUND", "SCREEN", "VPOKE", "SPRITE", "VDP", "BASE", "CALL", "TIME", "KEY", "MAX", "MOTOR", "BLOAD", "BSAVE", "DSKO$", "SET", "NAME", "KILL", "IPL", "COPY", "CMD", "LOCATE", "TO", "THEN", "TAB(", "STEP",
    "USR", "FN", "SPC(", "NOT", "ERL", "ERR", "STRING$", "USING", "INSTR", "'", "VARPTR", "CSRLIN", "ATTR$", "DSKI$", "OFF", "INKEY$", "POINT", ">", "=", "<", "+", "-", "*", "/", "^", "AND", "OR", "XOR", "EQV", "IMP", "MOD", "\\",
];
/// From $81 too, after an $FF.
const FUNCTIONS: [&str; 48] = [
    "LEFT$", "RIGHT$", "MID$", "SGN", "INT", "ABS", "SQR", "RND", "SIN", "LOG", "EXP", "COS", "TAN", "ATN", "FRE", "INP", "POS", "LEN", "STR$", "VAL", "ASC", "CHR$", "PEEK", "VPEEK", "SPACE$", "OCT$", "HEX$", "LPOS", "BIN$", "CINT", "CSNG", "CDBL", "FIX", "STICK",
    "STRIG", "PDL", "PAD", "DSKF", "FPOS", "CVI", "CVS", "CVD", "EOF", "LOC", "LOF", "MKI$", "MKS$", "MKD$",
];
const DATA: u8 = 0x84;
const REM: u8 = 0x8F;
const PRINT: u8 = 0x91;
const ELSE: u8 = 0xA1;
const CALL: u8 = 0xCA;
const QUOTE: u8 = 0xE6;
/// What can have a line's number after it.
const JUMPS: [&str; 14] = ["GOTO", "GOSUB", "THEN", "ELSE", "RUN", "LIST", "LLIST", "RESTORE", "RESUME", "RETURN", "DELETE", "AUTO", "RENUM", "ERL"];

// MARK: Numbers

/// A decimal number, of 4 or 8 bytes: its figures, and where the point goes in them.
fn parts(b: &[u8]) -> (bool, String, i32) {
    if b[0] & 0x7F == 0 {
        return (false, "0".into(), 1);
    }
    let digits: String = b[1..].iter().flat_map(|b| [b >> 4, b & 15]).map(|d| char::from(b'0' + d.min(9))).collect();
    let digits = digits.trim_end_matches('0');
    (b[0] & 0x80 != 0, if digits.is_empty() { "0".into() } else { digits.into() }, (b[0] & 0x7F) as i32 - 64)
}
/// As PRINT shows them.
pub fn show(b: &[u8]) -> String {
    let (minus, d, e) = parts(b);
    let n = d.len() as i32;
    let s = if (-1..=14).contains(&e) {
        if e <= 0 {
            if d == "0" { d } else { format!(".{}{d}", "0".repeat(-e as usize)) }
        } else if e >= n {
            format!("{d}{}", "0".repeat((e - n) as usize))
        } else {
            format!("{}.{}", &d[..e as usize], &d[e as usize..])
        }
    } else {
        let x = e - 1;
        format!("{}{}{}E{}{:02}", &d[..1], if n > 1 { "." } else { "" }, &d[1..], if x < 0 { '-' } else { '+' }, x.abs())
    };
    if minus { format!("-{s}") } else { s }
}
/// The bytes for some figures: `size` is 4 or 8.
fn number(digits: &str, exponent: i32, size: usize) -> Result<Vec<u8>, String> {
    let (whole, part) = digits.split_once('.').unwrap_or((digits, ""));
    let all: Vec<u8> = whole.bytes().chain(part.bytes()).map(|c| c - b'0').collect();
    let first = all.iter().position(|d| *d != 0);
    let mut out = vec![0; size];
    let Some(first) = first else { return Ok(out) };
    let mut e = whole.len() as i32 - first as i32 + exponent;
    let n = (size - 1) * 2;
    let mut d = all[first..].to_vec();
    let up = d.get(n).is_some_and(|d| *d >= 5);
    d.resize(n, 0);
    if up {
        let mut i = n;
        loop {
            if i == 0 {
                d.insert(0, 1);
                d.pop();
                e += 1;
                break;
            }
            i -= 1;
            if d[i] < 9 {
                d[i] += 1;
                break;
            }
            d[i] = 0;
        }
    }
    if e > 63 {
        return Err("there’s a number that’s too big.".into());
    }
    if e < -63 {
        return Ok(out);
    }
    out[0] = (e + 64) as u8;
    d.chunks(2).enumerate().for_each(|(i, p)| out[i + 1] = p[0] << 4 | p[1]);
    Ok(out)
}

// MARK: Variables

pub struct Variable {
    pub name: String,
    pub value: String,
    /// Where its value is.
    pub address: u16,
    pub kind: &'static str,
}

/// All that there are, in memory as `byte` finds it.
pub fn variables(byte: &dyn Fn(u16) -> u8, japanese: bool) -> Vec<Variable> {
    let word = |a: u16| u16::from_le_bytes([byte(a), byte(a.wrapping_add(1))]);
    let value = |size: u8, at: u16| match size {
        2 => (word(at) as i16).to_string(),
        3 => format!("\"{}\"", {
            let from = word(at.wrapping_add(1));
            characters(&(0..byte(at) as u16).map(|i| byte(from.wrapping_add(i))).collect::<Vec<_>>(), japanese)
        }),
        n => show(&(0..n as u16).map(|i| byte(at.wrapping_add(i))).collect::<Vec<_>>()),
    };
    let mut out = vec![];
    for (from, to, array) in [(VARIABLES, ARRAYS, false), (ARRAYS, FREE, true)] {
        let (mut at, end) = (word(from) as u32, word(to) as u32);
        if at < 0x8000 || end > 0xF380 {
            break;
        }
        while at + 5 <= end && out.len() < 1000 {
            let here = at as u16;
            let size = byte(here);
            let (suffix, kind) = match size { 2 => ("%", "Integer"), 3 => ("$", "String"), 4 => ("!", "Single"), 8 => ("", "Double"), _ => break };
            // (The first letter of a function that's been defined isn't quite one.)
            let function = byte(here + 1) & 0x80 != 0;
            let name: String = [byte(here + 1) & 0x7F, byte(here + 2)].iter().filter(|c| **c > 32).map(|c| *c as char).collect::<String>() + suffix;
            if array {
                let (length, n) = (word(here + 3) as u32, byte(here + 5) as u32);
                let mut d: Vec<String> = (0..n).map(|i| (word((at + 6 + i * 2) as u16) as i32 - 1).to_string()).collect();
                d.reverse();
                let first = at + 6 + n * 2;
                let mut v: Vec<String> = (first..at + 5 + length).step_by(size as usize).take(17).map(|k| value(size, k as u16)).collect();
                if v.len() > 16 {
                    v[16] = "…".into();
                }
                out.push(Variable { name: format!("{name}({})", d.join(",")), value: v.join(", "), address: first as u16, kind: "Array" });
                at += 5 + length;
            } else {
                if !function {
                    out.push(Variable { name, value: value(size, here + 3), address: here + 3, kind });
                }
                at += 3 + size as u32;
            }
        }
    }
    out
}

// MARK: Listing

pub struct Line {
    pub number: u16,
    /// Where it is, from the start of the program.
    pub at: usize,
    pub text: String,
}

/// How many bytes what's at the start of something in a line takes, which might have noughts in it.
fn width(b: &[u8]) -> usize {
    match b[0] { 0x0B..=0x0E | 0x1C => 3, 0x0F | 0xFF => 2, 0x1D => 5, 0x1F => 9, _ => 1 }
}
/// Each line's number, where it is, and what's in it.
fn lines(d: &[u8]) -> Vec<(u16, usize, &[u8])> {
    let mut out = vec![];
    let mut at = 0;
    // (Each starts with where the next is, but only whether that's 0 matters: it might not be where it was made.)
    while at + 4 < d.len() && (d[at] | d[at + 1]) != 0 {
        let b = &d[at + 4..];
        let (mut n, mut quote, mut rem) = (0, false, false);
        while n < b.len() && b[n] != 0 {
            match b[n] {
                b'"' => quote = !quote,
                REM | DATA if !quote => rem = true,
                b':' if !quote => rem = false,
                _ => {}
            }
            n += if quote || rem { 1 } else { width(&b[n..]) };
        }
        if n >= b.len() {
            break;
        }
        out.push((u16::from_le_bytes([d[at + 2], d[at + 3]]), at, &b[..n]));
        at += n + 5;
    }
    out
}

/// Puts back the line numbers that running it has replaced with where those lines are, for a program that's at an address.
pub fn numbered(d: &mut [u8], from: u16) {
    let places: Vec<(u16, usize, usize)> = lines(d).iter().map(|l| (l.0, l.1, l.2.len())).collect();
    for &(_, at, n) in &places {
        let (mut i, end, mut quote, mut rem) = (at + 4, at + 4 + n, false, false);
        while i < end {
            match d[i] {
                b'"' => quote = !quote,
                REM | DATA if !quote => rem = true,
                b':' if !quote => rem = false,
                0x0D if !quote && !rem && i + 2 < end => {
                    // (It's the nought before the line.)
                    let to = (u16::from_le_bytes([d[i + 1], d[i + 2]]).wrapping_sub(from) as usize + 1) & 0xFFFF;
                    if let Some(l) = places.iter().find(|l| l.1 == to || l.1 + 1 == to) {
                        d[i] = 0x0E;
                        d[i + 1..i + 3].copy_from_slice(&l.0.to_le_bytes());
                    }
                }
                _ => {}
            }
            i += if quote || rem { 1 } else { width(&d[i..]) };
        }
    }
}

/// A tokenised program's lines.
pub fn list(d: &[u8], japanese: bool) -> Vec<Line> {
    let mut d = d.to_vec();
    numbered(&mut d, PROGRAM);
    lines(&d).into_iter().map(|(number, at, b)| Line { number, at, text: line_text(b, japanese) }).collect()
}
/// How long it is, with the two noughts at its end.
pub fn length(d: &[u8]) -> usize {
    lines(d).last().map_or(0, |l| l.1 + l.2.len() + 5) + 2
}
pub fn text(d: &[u8], japanese: bool) -> String {
    list(d, japanese).iter().map(|l| format!("{} {}\n", l.number, l.text)).collect()
}

/// Some characters as they'd be printed.
pub fn characters(d: &[u8], japanese: bool) -> String {
    let mut o = String::new();
    let mut i = 0;
    while i < d.len() {
        match (d[i], d.get(i + 1)) {
            (1, Some(c @ 0x41..=0x5F)) => {
                o.push(keys::shown(c - 0x40, japanese));
                i += 1;
            }
            (c @ (0..=31 | 127), _) => o += &format!("{{${c:02x}}}"),
            (c, _) => o.push(keys::shown(c, japanese)),
        }
        i += 1;
    }
    o
}

fn line_text(d: &[u8], japanese: bool) -> String {
    let mut o = String::new();
    let (mut i, mut quote, mut rem) = (0, false, false);
    let mut plain: Vec<u8> = vec![];
    while i < d.len() {
        let c = d[i];
        if c == b'"' {
            quote = !quote;
        }
        if c == b':' && !quote && rem {
            rem = false;
        }
        if quote || rem || (0x20..0x7F).contains(&c) && c != b':' {
            plain.push(c);
            i += 1;
            continue;
        }
        o += &characters(&std::mem::take(&mut plain), japanese);
        let n = width(&d[i..]).min(d.len() - i);
        let b = &d[i..i + n];
        let word = |b: &[u8]| u16::from_le_bytes([b[1], b[2]]);
        // (REM takes in all that's left, but DATA only as far as a colon.)
        if c == b':' && d[i + 1..].starts_with(&[REM, QUOTE]) {
            o += "'";
            o += &characters(&d[i + 3..], japanese);
            return o;
        }
        match c {
            b':' if d.get(i + 1) == Some(&ELSE) => {}
            REM => {
                o += "REM";
                o += &characters(&d[i + 1..], japanese);
                return o;
            }
            0x0B if n == 3 => o += &format!("&O{:o}", word(b)),
            0x0C if n == 3 => o += &format!("&H{:X}", word(b)),
            0x0D | 0x0E | 0x1C if n == 3 => o += &word(b).to_string(),
            0x0F if n == 2 => o += &b[1].to_string(),
            0x11..=0x1A => o.push((b'0' + c - 0x11) as char),
            0x1D if n == 5 => o += &marked(show(&b[1..]), '!'),
            0x1F if n == 9 => o += &marked(show(&b[1..]), '#'),
            0xFF if n == 2 => o += (b[1] as usize).checked_sub(0x81).and_then(|i| FUNCTIONS.get(i)).unwrap_or(&"?"),
            0x81..=0xFC => {
                o += WORDS[c as usize - 0x81];
                rem = c == DATA;
            }
            _ => o += &characters(b, japanese),
        }
        i += n;
    }
    o + &characters(&plain, japanese)
}
/// A number that looks like a whole one says which sort it is.
fn marked(s: String, with: char) -> String {
    if with == '!' && s.contains(['.', 'E']) { s } else if with == '#' { if s.contains('E') { s.replace('E', "D") } else if s.contains('.') && s.len() > 7 { s } else { s + "#" } } else { s + "!" }
}

// MARK: From text

/// Makes a program from text, as if each line were typed.
pub fn tokenise(text: &str, japanese: bool) -> Result<Vec<u8>, String> {
    let mut lines = std::collections::BTreeMap::new();
    for (i, l) in text.lines().enumerate() {
        let l = l.trim_start().trim_end_matches('\r');
        if l.trim().is_empty() || l.starts_with('\x1A') {
            continue;
        }
        let digits = l.bytes().take_while(|c| c.is_ascii_digit()).count();
        let n: u32 = l[..digits].parse().map_err(|_| format!("Line {} of the text has no line number.", i + 1))?;
        if n > 65529 {
            return Err(format!("There can’t be a line {n}: they go up to 65529."));
        }
        // (One space after it's just to look at; any more are kept.)
        let rest = &l[digits..];
        let body = tokenise_line(rest.strip_prefix(' ').unwrap_or(rest), japanese).map_err(|e| format!("Line {n}: {e}"))?;
        if body.len() > 254 {
            return Err(format!("Line {n} is too long."));
        }
        // (Typing just a number takes the line out.)
        if body.is_empty() {
            lines.remove(&(n as u16));
        } else {
            lines.insert(n as u16, body);
        }
    }
    let mut out = vec![];
    for (n, b) in lines {
        let next = PROGRAM as usize + out.len() + b.len() + 5;
        if next > 0xF000 {
            return Err("That program’s too big.".into());
        }
        out.extend((next as u16).to_le_bytes());
        out.extend(n.to_le_bytes());
        out.extend(b);
        out.push(0);
    }
    out.extend([0, 0]);
    Ok(out)
}

fn tokenise_line(text: &str, japanese: bool) -> Result<Vec<u8>, String> {
    // First the characters, with any that are in brackets as what they are.
    let mut s: Vec<u8> = vec![];
    let mut it = text.chars();
    while let Some(c) = it.next() {
        if c == '{' && it.as_str().starts_with('$') {
            let n: String = it.by_ref().take_while(|c| *c != '}').collect();
            s.push(u8::from_str_radix(&n[1..], 16).map_err(|_| format!("there’s no “{{{n}}}”."))?);
            continue;
        }
        let b = keys::bytes(&c.to_string(), japanese);
        if b == b"?" && c != '?' {
            return Err(format!("an MSX has no “{c}”."));
        }
        s.extend(b);
    }
    let (mut o, mut i) = (vec![], 0);
    // Whether a number now would be a line's, and whether it'd be part of a name.
    let (mut jump, mut name) = (false, false);
    while i < s.len() {
        let c = s[i];
        let rest = &s[i..];
        let until = |stop: &dyn Fn(u8) -> bool| {
            let mut quote = false;
            rest.iter().position(|c| {
                quote ^= *c == b'"';
                !quote && stop(*c)
            }).unwrap_or(rest.len())
        };
        if c == b'"' {
            let n = rest[1..].iter().position(|c| *c == b'"').map_or(rest.len(), |n| n + 2);
            o.extend(&rest[..n]);
            i += n;
            continue;
        }
        if c.is_ascii_digit() && name {
            o.push(c);
            i += 1;
            continue;
        }
        if c.is_ascii_digit() || c == b'.' {
            i += figures(rest, jump, &mut o)?;
            continue;
        }
        let upper: Vec<u8> = rest.iter().take(8).map(|c| c.to_ascii_uppercase()).collect();
        if c == b'&' {
            let (base, code) = match upper.get(1) { Some(b'H') => (16, 0x0C), Some(b'B') => (2, 0), _ => (8, 0x0B) };
            let from = if base == 8 && upper.get(1) != Some(&b'O') { 1 } else { 2 };
            let n = rest[from.min(rest.len())..].iter().take_while(|c| (**c as char).is_digit(base)).count();
            let figures = String::from_utf8_lossy(&rest[from.min(rest.len())..][..n]).to_string();
            if base == 2 {
                o.extend(&upper[..2]);
                o.extend(figures.bytes());
            } else {
                let v = if n == 0 { 0 } else { u32::from_str_radix(&figures, base).ok().filter(|v| *v < 0x1_0000).ok_or(format!("&{figures} is too big."))? };
                o.push(code);
                o.extend((v as u16).to_le_bytes());
            }
            i += from + n;
            continue;
        }
        if c == b'?' {
            o.push(PRINT);
            (i, name, jump) = (i + 1, false, false);
            continue;
        }
        if c == b'\'' {
            o.extend([b':', REM, QUOTE]);
            o.extend(&rest[1..]);
            break;
        }
        // CALL's names aren't BASIC's, even if they've some of its words in.
        if c == b'_' {
            let n = until(&|c| matches!(c, b'(' | b':'));
            o.extend(rest[..n].iter().map(|c| c.to_ascii_uppercase()));
            i += n;
            continue;
        }
        // (The longest that fits, as INPUT isn't IN and then PUT.)
        let fits = |list: &[&str]| list.iter().enumerate().filter(|w| upper.starts_with(w.1.as_bytes())).max_by_key(|w| w.1.len()).map(|w| (w.0 as u8 + 0x81, w.1.len()));
        let (a, b) = (fits(&WORDS), fits(&FUNCTIONS));
        let word = if b.is_some_and(|b| a.is_none_or(|a| b.1 > a.1)) { b.map(|b| (b.0, b.1, true)) } else { a.map(|a| (a.0, a.1, false)) };
        if let Some((t, n, function)) = word {
            let sign = t >= 0xEE && !function && n == 1;
            if function {
                o.push(0xFF);
            }
            if t == ELSE && !function {
                o.push(b':');
            }
            o.push(t);
            i += n;
            name = false;
            // (`LIST 10-20`)
            if !sign {
                jump = !function && JUMPS.contains(&WORDS[t as usize - 0x81]);
            }
            if !function && matches!(t, REM | DATA | CALL) {
                let rest = &s[i..];
                let mut quote = false;
                let n = if t == REM { rest.len() } else {
                    rest.iter().position(|c| {
                        quote ^= *c == b'"';
                        !quote && (*c == b':' || t == CALL && *c == b'(')
                    }).unwrap_or(rest.len())
                };
                o.extend(rest[..n].iter().map(|c| if t == CALL { c.to_ascii_uppercase() } else { *c }));
                i += n;
            }
            continue;
        }
        if c.is_ascii_alphabetic() {
            (name, jump) = (true, false);
        } else if c != b' ' || !name {
            name = false;
        }
        // (A picture's two, and the second looks like a letter.)
        if c == 1 && rest.len() > 1 {
            o.extend(&rest[..2]);
            i += 2;
            continue;
        }
        o.push(c.to_ascii_uppercase());
        if c == b':' {
            jump = false;
        }
        i += 1;
    }
    Ok(o)
}

/// A number, however it's kept. How much of the text it was.
fn figures(s: &[u8], jump: bool, o: &mut Vec<u8>) -> Result<usize, String> {
    let digits = |s: &[u8]| s.iter().take_while(|c| c.is_ascii_digit()).count();
    let whole = digits(s);
    let as_text = |s: &[u8]| String::from_utf8_lossy(s).to_string();
    if jump && whole > 0 {
        let v: u32 = as_text(&s[..whole]).parse().unwrap_or(u32::MAX);
        if v > 65529 {
            return Err(format!("there can’t be a line {}.", as_text(&s[..whole])));
        }
        o.push(0x0E);
        o.extend((v as u16).to_le_bytes());
        return Ok(whole);
    }
    let mut n = whole;
    if s.get(n) == Some(&b'.') {
        n += 1 + digits(&s[n + 1..]);
    }
    let figures = as_text(&s[..n]);
    let mut exponent = 0;
    let mut double = figures.bytes().filter(|c| *c != b'.').skip_while(|c| *c == b'0').count() > 6;
    let mut real = n > whole;
    // (Not the start of ELSE, or of EQV.)
    if let Some(e @ (b'E' | b'D')) = s.get(n).map(|c| c.to_ascii_uppercase()) {
        let sign = matches!(s.get(n + 1), Some(b'+' | b'-')) as usize;
        let d = digits(&s[(n + 1 + sign).min(s.len())..]);
        if d > 0 || sign > 0 {
            exponent = as_text(&s[n + 1 + sign..n + 1 + sign + d]).parse::<i32>().unwrap_or(0).min(999) * if s[n + 1] == b'-' { -1 } else { 1 };
            n += 1 + sign + d;
            (real, double) = (true, e == b'D' || double);
        }
    }
    match s.get(n) {
        Some(b'%') if !real => {
            n += 1;
        }
        Some(c @ (b'!' | b'#')) => {
            (real, double) = (true, *c == b'#');
            n += 1;
        }
        _ => {}
    }
    match figures.parse::<u32>().ok().filter(|v| !real && *v < 0x8000) {
        Some(v @ 0..=9) => o.push(0x11 + v as u8),
        Some(v @ 10..=255) => o.extend([0x0F, v as u8]),
        Some(v) => {
            o.push(0x1C);
            o.extend((v as u16).to_le_bytes());
        }
        None => {
            o.push(if double { 0x1F } else { 0x1D });
            o.extend(number(&figures, exponent, if double { 8 } else { 4 })?);
        }
    }
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn there_and_back() {
        let t = "10 PRINT \"HELLO\";A1%:GOTO 10\n20 IF A=1 THEN 30 ELSE PRINT &HFF+&O17+&B101:GOSUB 40000\n30 REM print this\n40 DATA 1,\"a:b\",TO:READ A$\n50 X=1.5+40000!+123456789#+.001+1E+20:POKE 1000,255:'it’s\n60 CIRCLE(128,96),50:A$=LEFT$(B$,2)+MID$(C$,1)+INKEY$\n70 FOR I=ATOB STEP-1:NEXT:CALL MUSIC(1,0,1):_PRINT\n80 ON X GOTO 10,20,30:PRINT\"☺é\":SPRITE OFF\n";
        let d = tokenise(t, false).unwrap();
        assert_eq!(text(&d, false), t.replace('’', "'").replace(".001", "1E-03"));
        assert_eq!(length(&d), d.len());
        // Again from what it lists comes out the same.
        assert_eq!(tokenise(&text(&d, false), false).unwrap(), d);
        for (t, b) in [
            ("GOTO 100", &[0x89, b' ', 0x0E, 100, 0][..]), ("A=100", &[b'A', 0xEF, 0x0F, 100]), ("A=1000", &[b'A', 0xEF, 0x1C, 0xE8, 3]), ("a=7", &[b'A', 0xEF, 0x18]), ("A=1.5", &[b'A', 0xEF, 0x1D, 0x41, 0x15, 0, 0]),
            ("B1=2", &[b'B', b'1', 0xEF, 0x13]), ("?PEEK(1)", &[0x91, 0xFF, 0x97, b'(', 0x12, b')']), ("ELSE5", &[b':', 0xA1, 0x0E, 5, 0]), ("'hi", &[b':', 0x8F, 0xE6, b'h', b'i']),
        ] {
            assert_eq!(tokenise_line(t, false).unwrap(), b, "{t}");
        }
        assert!(tokenise("PRINT", false).unwrap_err().contains("number"));
        assert!(tokenise("10 PRINT \"中\"", false).unwrap_err().contains('中'));
    }

    #[test]
    fn numbers() {
        let one = |s: &str, e, n| show(&number(s, e, n).unwrap());
        assert_eq!([one("3.14159265358979", 0, 8), one("3.14159265", 0, 4), one("0.05", 0, 4), one("999999.9", 0, 4), one("1", 20, 8), one("0", 0, 4), one("1.5", -10, 4), one("250", 0, 4)], ["3.1415926535898", "3.14159", ".05", "1000000", "1E+20", "0", "1.5E-10", "250"]);
    }

    /// Running it turns the numbers after GOTO and the like into addresses.
    #[test]
    fn lines_by_address() {
        let mut p = tokenise("10 SC=99\n20 PRINT \"Over\":GOTO 20\n30 GOTO 10", false).unwrap();
        let n = p.windows(3).rposition(|w| w == [0x0E, 20, 0]).unwrap();
        p[n..n + 3].copy_from_slice(&[0x0D, 0x0A, 0x80]);
        assert_eq!(text(&p, false), "10 SC=99\n20 PRINT \"Over\":GOTO 20\n30 GOTO 10\n");
    }
}
