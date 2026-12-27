//! Names for addresses: programs' own, symbol files', the hardware's, and where source lines are.

use crate::{names, place};
use std::collections::{BTreeMap, HashMap};
use std::path::Path;

#[derive(Default)]
pub struct Symbols {
    /// By where they really are: see `fold`. The last named wins.
    by_address: BTreeMap<u32, (String, u32)>,
    by_name: HashMap<String, u32>,
    pub files: Vec<String>,
    /// Address, file, line, and the address as it was given; in order. Line 0 ends some code.
    lines: Vec<(u32, u32, u32, u32)>,
}

impl Symbols {
    /// One address for the places that are the same place, whatever they were seen through.
    fn fold(a: u32) -> u32 {
        place::physical(if a & place::PLACE == 0 { place_of(a) } else { a })
    }

    pub fn len(&self) -> usize {
        self.by_name.len()
    }
    pub fn is_empty(&self) -> bool {
        self.by_name.is_empty()
    }
    pub fn clear(&mut self) {
        *self = Symbols::default();
    }
    pub fn add(&mut self, name: &str, address: u32) {
        self.by_name.insert(name.to_lowercase(), address);
        self.by_address.insert(Self::fold(address), (name.into(), address));
    }
    pub fn address(&self, name: &str) -> Option<u32> {
        // (A C compiler's names have an underscore before them.)
        let l = name.to_lowercase();
        self.by_name.get(&l).or_else(|| self.by_name.get(&format!("_{l}"))).copied().or_else(|| names::address(name))
    }
    pub fn exact(&self, a: u32) -> Option<&str> {
        self.by_address.get(&Self::fold(a)).map(|s| s.0.as_str())
    }
    /// A name of its own, or the hardware's.
    pub fn label(&self, a: u32) -> Option<String> {
        self.exact(a).map(String::from).or_else(|| names::hardware(a))
    }
    /// The symbol an address is in, where that is, and how far in.
    pub fn at(&self, a: u32) -> Option<(&str, u32, u32)> {
        let a = Self::fold(a);
        let (from, n) = self.by_address.range(a & !0x3FFF..=a).next_back()?;
        // (Memory's names are for small things.)
        let most = if a >= place::RAM { 0x100 } else { 0x1000 };
        (a - from < most).then_some((n.0.as_str(), n.1, a - from))
    }
    /// "main", "main+$14".
    pub fn describe(&self, a: u32) -> Option<String> {
        names::hardware(a).or_else(|| self.at(a).map(|(s, _, off)| if off == 0 { s.into() } else { format!("{s}+${off:X}") }))
    }
    pub fn name(&self, a: u32) -> String {
        self.describe(a).unwrap_or_else(|| place::text(a))
    }

    pub fn search(&self, text: &str, max: usize) -> Vec<(String, u32)> {
        let t = text.to_lowercase();
        let mut v: Vec<(String, u32)> = self.by_address.values().cloned().chain(names::all()).filter(|s| s.0.to_lowercase().contains(&t)).collect();
        v.sort_by_key(|s| (s.0.to_lowercase() != t, !s.0.to_lowercase().starts_with(&t), s.1));
        v.truncate(max);
        v
    }

    pub fn line(&self, a: u32) -> Option<(&str, u32)> {
        let a = Self::fold(a);
        let i = self.lines.partition_point(|l| l.0 <= a);
        let l = self.lines[..i].last()?;
        (l.2 != 0).then(|| (self.files[l.1 as usize].as_str(), l.2))
    }
    /// The first address of a line, or the next with any code.
    pub fn line_address(&self, file: &str, line: u32) -> Option<(u32, u32)> {
        let tail = |p: &str| p.rsplit(['/', '\\']).next().unwrap_or(p).to_lowercase();
        let exact: Vec<u32> = (0..self.files.len() as u32).filter(|&i| self.files[i as usize] == file).collect();
        let files = if exact.is_empty() { (0..self.files.len() as u32).filter(|&i| tail(&self.files[i as usize]) == tail(file)).collect() } else { exact };
        self.lines.iter().filter(|l| files.contains(&l.1) && l.2 >= line && l.2 < line + 20).min_by_key(|l| (l.2, l.0)).map(|l| (l.3, l.2))
    }

    /// Lines of source: where each is, how long, its file, and its number.
    fn take_lines(&mut self, mut v: Vec<(u32, u32, u32, u32)>) {
        v.sort_by_key(|l| (Self::fold(l.0), l.1, l.2, l.3));
        let mut end = None;
        for (whole, length, file, line) in v {
            let at = Self::fold(whole);
            if let Some(e) = end.filter(|e| *e < at) {
                self.lines.push((e, 0, 0, 0));
            }
            self.lines.push((at, file, line, whole));
            end = Some(at + length);
        }
        if let Some(e) = end {
            self.lines.push((e, 0, 0, 0));
        }
        self.lines.sort_by_key(|l| (l.0, l.2 != 0));
    }

    /// Takes in what's known of a program that's been assembled here.
    pub fn take(&mut self, p: &crate::z80asm::Program) {
        // (A constant has a value but isn't the name of a place. If they're called the same but for capitals, it's the place that's wanted.)
        p.labels.iter().filter(|l| !l.2).for_each(|(n, a, _)| { self.by_name.insert(n.to_lowercase(), *a); });
        p.labels.iter().filter(|l| l.2).for_each(|(n, a, _)| self.add(n, *a));
        let base = self.files.len() as u32;
        self.files.extend(p.files.iter().cloned());
        // (Room that's only set aside isn't code, and has no end to say where it stops.)
        self.take_lines(p.lines.iter().filter(|l| l.line > 0 && !l.bytes.is_empty()).map(|l| (l.address, l.bytes.len() as u32, base + l.file as u32, l.line)).collect());
    }

    /// Reads a symbol file: one with sections, as WLA-DX's has, or a name and an address to a line however it's put, as SDCC's and others' are.
    /// Says how many names and lines there were.
    pub fn load(&mut self, path: &Path) -> Result<(usize, usize), String> {
        let b = std::fs::read(path).map_err(|e| e.to_string())?;
        let t = String::from_utf8_lossy(&b);
        let before = (self.len(), self.lines.len());
        let base = self.files.len() as u32;
        let (mut section, mut files, mut lines) = (String::new(), HashMap::new(), vec![]);
        let hex = |s: &str| u32::from_str_radix(s, 16).ok();
        for l in t.lines() {
            let l = l.split(';').next().unwrap().trim();
            if l.starts_with('[') && l.ends_with(']') {
                section = l.trim_matches(['[', ']']).to_lowercase();
                continue;
            }
            let w: Vec<&str> = l.split_whitespace().collect();
            match section.as_str() {
                // Its number, a checksum, and its name. (Newer ones have a number for what it was linked from as well.)
                s if s.starts_with("source files") => {
                    if let [n, _, ..] = w[..] {
                        let name = l.splitn(3, ' ').nth(2).unwrap_or("");
                        files.insert(n.to_lowercase(), base + files.len() as u32);
                        self.files.push(name.trim().into());
                    }
                }
                // Where, then the file and line. (Newer ones say how far into the ROM first, and the processor's address as well.)
                s if s.starts_with("addr-to-line") => {
                    let mut read = || {
                        let (f, n) = w.last()?.rsplit_once(':')?;
                        let at = if w.len() >= 4 { place::at(hex(w[0])?, hex(w[2])? as u16) } else { sorted(place::parse(w[0])?) };
                        lines.push((at, *files.get(&f.to_lowercase())?, hex(n)?));
                        Some(())
                    };
                    read();
                }
                "" | "labels" | "symbols" | "definitions" => {
                    if let Some((n, a)) = parse(l) {
                        if section == "definitions" { self.by_name.insert(n.to_lowercase(), a); } else { self.add(&n, if a & place::PLACE == 0 { place_of(a) } else { sorted(a) }) }
                    }
                }
                _ => {}
            }
        }
        // (It doesn't say how long each line's code is: just where the next one's starts. There aren't any this long.)
        lines.sort();
        let ends: Vec<u32> = lines.iter().skip(1).map(|l| Self::fold(l.0)).chain([u32::MAX]).collect();
        self.take_lines(lines.into_iter().zip(ends).map(|((at, f, n), end)| (at, end.saturating_sub(Self::fold(at)).clamp(1, 64), f, n)).collect());
        if (self.len(), self.lines.len()) == before && before.0 == 0 {
            return Err("There are no symbols in it.".into());
        }
        Ok((self.len() - before.0, self.lines.len() - before.1))
    }
}

/// The place an address is most likely to be, when nothing says which bank.
fn place_of(a: u32) -> u32 {
    match a {
        0..0x4000 => place::at(place::MAIN + a, a as u16),
        // (Most are for cartridges.)
        0x4000..0xC000 => place::at(place::CARTS[0] + a - 0x4000, a as u16),
        0xC000..0x1_0000 => place::at(place::RAM | a & 0x3FFF, a as u16),
        // (Some have the bank above the address.)
        _ => place::at(place::CARTS[0] + ((a >> 16 & 0xFF) << 13 | a & 0x1FFF), a as u16),
    }
}
/// Memory's never in one of the ROM's banks, though some say it's in the first.
fn sorted(a: u32) -> u32 {
    if place::logical(a) >= 0xC000 { place_of(place::logical(a) as u32) } else { a }
}

/// A line with a name and an address, whichever way round.
fn parse(l: &str) -> Option<(String, u32)> {
    let w: Vec<&str> = l.split([' ', '\t', '=', ',']).filter(|w| !w.is_empty()).collect();
    // (Pasmo's, sjasm's and Glass's end in an H.)
    let hex = |h: &str| u32::from_str_radix(h.trim_end_matches(['h', 'H']), 16).ok();
    let named = |w: &str| {
        let n = w.trim_end_matches(':');
        (n.starts_with(|c: char| c.is_ascii_alphabetic() || "_@.!".contains(c)) && n.len() > 1 && !n.eq_ignore_ascii_case("equ") && n != "DEF").then(|| n.to_string())
    };
    // "00:4000", "$4000", "0x4000"
    let marked = |w: &str| place::parse(w).or_else(|| hex(w.strip_prefix('$').or(w.strip_prefix("0x"))?.trim_end_matches(':')));
    let bare = |w: &str| if (4..=8).contains(&w.len()) && w.starts_with(|c: char| c.is_ascii_hexdigit()) { hex(w) } else { None };
    let i = w.iter().position(|w| marked(w).is_some()).or_else(|| w.iter().position(|w| bare(w).is_some() && w.starts_with(|c: char| c.is_ascii_digit()))).or_else(|| w.iter().rposition(|w| bare(w).is_some()))?;
    let a = marked(w[i]).or_else(|| bare(w[i]))?;
    let n = w.iter().enumerate().filter(|(k, _)| *k != i).find_map(|(_, w)| named(w))?;
    Some((n, a))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_of_symbols() {
        let p = |b: u32, a: u16| place::at(b << 13 | a as u32 & 0x1FFF, a);
        for (l, n, a) in [("00:4000 main", "main", p(0, 0x4000)), ("0003:8123 deep", "deep", p(3, 0x8123)), ("DEF _main 0x0200", "_main", 0x200), ("     00000200  _main   main", "_main", 0x200), ("main = $C080", "main", 0xC080), ("Reset E0FF", "Reset", 0xE0FF), ("start: equ 04010h", "start", 0x4010)] {
            assert_eq!(parse(l), Some((n.into(), a)), "{l}");
        }
        assert_eq!(parse("nothing here"), None);
    }

    #[test]
    fn files_of_symbols() {
        let d = std::env::temp_dir().join(format!("macmsx-symbols-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let write = |n: &str, t: &str| { std::fs::write(d.join(n), t).unwrap(); d.join(n) };
        let mut s = Symbols::default();
        let p = write("a.sym", "; this file was created with wlalink by Ville Helin\n[labels]\n01:4000 start\n00:c005 score\n00:c005 score_twice\n\n[definitions]\n00000040 LINES\n\n[source files]\n0001 a0ec2f56 game.asm\n\n[addr-to-line mapping]\n01:4000 0001:0000000a\n01:4002 0001:0000000b\n");
        assert_eq!(s.load(&p).unwrap().0, 4);
        let at = |a: u16| place::at(0x2000 | a as u32 & 0x1FFF, a);
        // (Bank 1's the same whichever slot it's in.)
        assert_eq!((s.line(at(0x8001)), s.line(at(0x5000)), s.line_address("game.asm", 11)), (Some(("game.asm", 10)), None, Some((at(0x4002), 11))));
        assert_eq!((s.describe(at(0x4012)).as_deref(), s.address("lines"), s.exact(0xC005)), (Some("start+$12"), Some(0x40), Some("score_twice")));
        s.clear();
        let p = write("b.sym", "[labels]\n0001:4000 start\n[source files v2]\n0000:0001 a0ec2f56 src/b.asm\n[addr-to-line mapping v2]\n00004000 01:0000 4000 0000:0001:00000007\n");
        s.load(&p).unwrap();
        assert_eq!(s.address("start"), Some(at(0x4000)));
        std::fs::remove_dir_all(&d).unwrap();
    }
}
