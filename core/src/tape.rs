//! Tapes: CAS, TSX (and TZX), CSW and WAV, as the edges a cassette recorder
//! would play; and what's saved to one, as a CAS if it can be.
//!
//! An MSX's own way with them: a nought's a cycle at 1,200 Hz, and a one is
//! two at 2,400. Each byte has a nought in front, its lowest bit first and
//! two ones after, and each block has a long run of ones to find it by.

use crate::state::{State, Sync};
use flate2::read::ZlibDecoder;
use std::io::Read;

/// The top bit is the level; the rest is how long, in the processor's clocks. No time at all stops the tape.
const HIGH: u32 = 1 << 31;
use crate::board::HZ;
/// Half a cycle at 1,200 Hz.
const LONG: u64 = HZ / 2400;

#[derive(Clone, Debug)]
pub struct Block {
    /// The first pulse.
    pub pulse: usize,
    pub at: u64,
    pub name: String,
    /// What's in it, if it's bytes.
    pub data: Vec<u8>,
}

#[derive(Default)]
pub struct Tape {
    pub pulses: Vec<u32>,
    pub blocks: Vec<Block>,
    /// When each 4096th pulse starts, to find a time quickly.
    index: Vec<u64>,
    pub length: u64,
}

struct Builder {
    t: Tape,
    level: bool,
    /// Its clocks, in ours: a TSX's are at 3.5 MHz.
    scale: (u64, u64),
}

impl Builder {
    /// A block in the MSX's own way: how long the tone before it is, and each half cycle.
    fn standard(&mut self, d: &[u8], tone: usize, long: u64, short: u64) {
        for _ in 0..tone {
            self.pulse(short);
        }
        for b in d {
            let bits = 0x600 | (*b as u16) << 1;
            for i in 0..11 {
                if bits >> i & 1 == 0 {
                    (0..2).for_each(|_| self.pulse(long));
                } else {
                    (0..4).for_each(|_| self.pulse(short));
                }
            }
        }
    }
    fn pulse(&mut self, t: u64) {
        let mut d = t * self.scale.0 / self.scale.1;
        self.level = !self.level;
        self.t.length += d;
        while d > 0 {
            let part = d.min(0x7FFF_FFFF);
            self.t.pulses.push(if self.level { HIGH } else { 0 } | part as u32);
            d -= part;
        }
    }
    fn begin(&mut self, name: String, data: Vec<u8>) {
        self.t.blocks.push(Block { pulse: self.t.pulses.len(), at: self.t.length, name, data });
    }
    /// The last edge finishes, then it's quiet.
    fn pause(&mut self, ms: u64) {
        if ms == 0 {
            return;
        }
        self.pulse(3500);
        if self.level {
            self.pulse(3500);
        }
        self.level = true;
        self.pulse(ms * 3500);
    }
    fn stop(&mut self) {
        self.t.pulses.push(0);
    }
    fn bits(&mut self, d: &[u8], used: u8, zero: u64, one: u64) {
        for (i, b) in d.iter().enumerate() {
            let n = if i + 1 == d.len() && (1..8).contains(&used) { used } else { 8 };
            for k in 0..n {
                let t = if b << k & 0x80 != 0 { one } else { zero };
                self.pulse(t);
                self.pulse(t);
            }
        }
    }
}

struct Reader<'a> {
    d: &'a [u8],
    at: usize,
}
impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        let r = self.d.get(self.at..self.at.saturating_add(n)).ok_or("The tape’s file ends too soon.")?;
        self.at += n;
        Ok(r)
    }
    fn n(&mut self, bytes: usize) -> Result<u64, String> {
        Ok(self.take(bytes)?.iter().rev().fold(0, |v, b| v << 8 | *b as u64))
    }
}

impl Tape {
    pub fn is(d: &[u8]) -> bool {
        d.starts_with(b"ZXTape!\x1A") || d.starts_with(b"Compressed Square Wave\x1A") || d.starts_with(b"RIFF") && d.get(8..12) == Some(b"WAVE") || d.starts_with(&CAS)
    }

    pub fn open(d: &[u8]) -> Result<Tape, String> {
        let mut b = Builder { t: Tape::default(), level: false, scale: (HZ, 3_500_000) };
        if d.starts_with(b"ZXTape!\x1A") {
            tzx(d, &mut b)?;
        } else if d.starts_with(b"Compressed Square Wave\x1A") {
            csw(d, &mut b)?;
        } else if d.starts_with(b"RIFF") {
            wav(d, &mut b)?;
        } else if d.chunks(8).any(|c| c == CAS) {
            cas(d, &mut b);
        } else {
            return Err("That isn’t a tape: they’re CAS, TSX, TZX, CSW or WAV.".into());
        }
        if b.t.pulses.is_empty() {
            return Err("There’s nothing on that tape.".into());
        }
        if b.t.blocks.iter().all(|b| b.data.is_empty()) {
            // Only a sound: what's in it has to be listened for.
            let (l, _) = decode(&b.t.pulses);
            if !l.is_empty() {
                let mut at = 0;
                let mut starts = vec![0u64];
                b.t.pulses.iter().for_each(|p| { at += (p & !HIGH) as u64; starts.push(at) });
                b.t.blocks = l.into_iter().map(|(i, d)| Block { pulse: i, at: starts[i], name: String::new(), data: d }).collect();
            }
        }
        b.t.name();
        Ok(b.t.indexed())
    }
    /// A new one, of one BASIC program, or of whatever else with its header.
    pub fn of(kind: u8, name: &str, parts: &[Vec<u8>]) -> Vec<u8> {
        let mut n = [b' '; 6];
        n.iter_mut().zip(name.bytes().filter(|c| c.is_ascii_graphic())).for_each(|(n, c)| *n = c);
        let mut out = to_cas(&[[&[kind; 10][..], &n].concat()]);
        out.extend(to_cas(parts));
        out
    }
    /// Says what each block is.
    fn name(&mut self) {
        let mut last: Option<(String, u8)> = None;
        for b in &mut self.blocks {
            if let Some((kind, name)) = header(&b.data) {
                b.name = format!("“{name}”: {}", kind_name(kind));
                last = Some((name, kind));
            } else if !b.data.is_empty() {
                let word = |i: usize| b.data.get(i..i + 2).map_or(0, |d| u16::from_le_bytes([d[0], d[1]]));
                b.name = match last.take() {
                    Some((_, 0xD0)) => format!("${:04X} to ${:04X}, starting at ${:04X}", word(0), word(2), word(4)),
                    Some((n, 0xEA)) => {
                        last = Some((n, 0xEA));
                        "Text".into()
                    }
                    _ => format!("{} bytes", b.data.len()),
                };
            }
        }
    }

    fn indexed(mut self) -> Tape {
        let mut at = 0;
        for (i, p) in self.pulses.iter().enumerate() {
            if i % 4096 == 0 {
                self.index.push(at);
            }
            at += (p & !HIGH) as u64;
        }
        self.length = at;
        self
    }

    /// The pulse playing at a time, and when it started.
    fn find(&self, t: u64) -> (usize, u64) {
        let k = self.index.partition_point(|x| *x <= t).saturating_sub(1);
        let (mut i, mut at) = (k * 4096, self.index.get(k).copied().unwrap_or(0));
        while let Some(p) = self.pulses.get(i) {
            let d = (p & !HIGH) as u64;
            if at + d > t {
                break;
            }
            at += d;
            i += 1;
        }
        (i, at)
    }

    /// The files on it that BASIC would see, by their headers.
    pub fn files(&self) -> Vec<File> {
        let mut out: Vec<File> = vec![];
        for b in &self.blocks {
            if let Some((kind, name)) = header(&b.data) {
                out.push(File { name, kind, load: 0, end: 0, entry: 0, length: 0, at: b.at });
            } else if let Some(f) = out.last_mut().filter(|_| !b.data.is_empty()) {
                let word = |i: usize| b.data.get(i..i + 2).map_or(0, |d| u16::from_le_bytes([d[0], d[1]]));
                if f.kind == 0xD0 && f.length == 0 {
                    (f.load, f.end, f.entry) = (word(0), word(2), word(4));
                }
                // (Only the first block's a BASIC program's or some machine code's: any more are for a loader of its own.)
                if f.length == 0 || f.kind == 0xEA {
                    f.length += b.data.len() as u32;
                }
            }
        }
        out
    }
}

/// What a file's header says it is.
pub fn kind_name(kind: u8) -> &'static str {
    match kind { 0xD3 => "BASIC", 0xD0 => "machine code", _ => "BASIC, as text" }
}
/// What to type to run one.
pub fn command(kind: u8) -> &'static str {
    match kind { 0xD3 => "CLOAD\nRUN\n", 0xD0 => "BLOAD\"CAS:\",R\n", _ => "RUN\"CAS:\"\n" }
}

pub struct File {
    pub name: String,
    pub kind: u8,
    pub load: u16,
    pub end: u16,
    pub entry: u16,
    pub length: u32,
    pub at: u64,
}

/// A file's header: ten of the same to say what sort it is, and six letters.
fn header(d: &[u8]) -> Option<(u8, String)> {
    let k = *d.first()?;
    (matches!(k, 0xD3 | 0xD0 | 0xEA) && d.len() >= 16 && d[..10].iter().all(|c| *c == k)).then(|| (k, d[10..16].iter().map(|c| if c.is_ascii_graphic() { *c as char } else { ' ' }).collect::<String>().trim().into()))
}

/// What each block of a CAS starts with, always at a multiple of eight.
const CAS: [u8; 8] = [0x1F, 0xA6, 0xDE, 0xBA, 0xCC, 0x13, 0x7D, 0x74];

fn cas(d: &[u8], b: &mut Builder) {
    let starts: Vec<usize> = (0..d.len()).step_by(8).filter(|i| d[*i..].starts_with(&CAS)).chain([d.len()]).collect();
    let scale = std::mem::replace(&mut b.scale, (1, 1));
    for w in starts.windows(2) {
        let data = &d[w[0] + 8..w[1]];
        let first = header(data).is_some();
        // (Quiet first, for whatever was read last to be dealt with.)
        b.pulse(if b.t.pulses.is_empty() { HZ / 4 } else if first { HZ * 3 / 2 } else { HZ });
        b.begin(String::new(), data.to_vec());
        b.standard(data, if first { 16_000 } else { 6_000 }, LONG, LONG / 2);
    }
    b.pulse(LONG);
    b.pulse(HZ);
    b.scale = scale;
}
fn to_cas(blocks: &[Vec<u8>]) -> Vec<u8> {
    let mut out = vec![];
    for b in blocks {
        out.extend(CAS);
        out.extend(b);
        out.resize(out.len().next_multiple_of(8), 0);
    }
    out
}

fn tzx(d: &[u8], b: &mut Builder) -> Result<(), String> {
    let mut r = Reader { d, at: 10 };
    let mut repeat: Option<(usize, u64)> = None;
    let mut calls: Option<(usize, Vec<i16>)> = None;
    let mut starts = vec![];
    // (Where each block is, for the ones that jump.)
    {
        let mut s = Reader { d, at: 10 };
        while s.at < d.len() {
            starts.push(s.at);
            if skip(&mut s).is_err() {
                break;
            }
        }
    }
    let mut steps = 0;
    while r.at < d.len() {
        steps += 1;
        if steps > 100_000 || b.t.pulses.len() > 200_000_000 {
            return Err("That tape goes round for ever.".into());
        }
        let here = starts.iter().position(|s| *s == r.at).unwrap_or(0);
        let id = r.n(1)?;
        match id {
            0x10 => {
                let (pause, n) = (r.n(2)?, r.n(2)? as usize);
                let data = r.take(n)?;
                b.begin("A Spectrum’s sort".into(), vec![]);
                for _ in 0..if data.first().is_some_and(|f| *f < 128) { 8063 } else { 3223 } {
                    b.pulse(2168);
                }
                b.pulse(667);
                b.pulse(735);
                b.bits(data, 8, 855, 1710);
                b.pause(pause);
            }
            0x11 => {
                let p: Vec<u64> = (0..6).map(|_| r.n(2)).collect::<Result<_, _>>()?;
                let (used, pause, n) = (r.n(1)? as u8, r.n(2)?, r.n(3)? as usize);
                let data = r.take(n)?;
                b.begin(format!("{n} bytes, its own way"), vec![]);
                for _ in 0..p[5] {
                    b.pulse(p[0]);
                }
                b.pulse(p[1]);
                b.pulse(p[2]);
                b.bits(data, used, p[3], p[4]);
                b.pause(pause);
            }
            0x12 => {
                let (t, n) = (r.n(2)?, r.n(2)?);
                b.begin("Tone".into(), vec![]);
                for _ in 0..n {
                    b.pulse(t);
                }
            }
            0x13 => {
                let n = r.n(1)?;
                b.begin("Pulses".into(), vec![]);
                for _ in 0..n {
                    let t = r.n(2)?;
                    b.pulse(t);
                }
            }
            0x14 => {
                let (zero, one, used, pause, n) = (r.n(2)?, r.n(2)?, r.n(1)? as u8, r.n(2)?, r.n(3)? as usize);
                let data = r.take(n)?;
                b.begin(format!("{n} bytes, its own way"), vec![]);
                b.bits(data, used, zero, one);
                b.pause(pause);
            }
            0x15 => {
                let (t, pause, used, n) = (r.n(2)?, r.n(2)?, r.n(1)? as u8, r.n(3)? as usize);
                let data = r.take(n)?;
                b.begin("Recording".into(), vec![]);
                let (mut run, mut was) = (0, None);
                for (i, byte) in data.iter().enumerate() {
                    let bits = if i + 1 == n && (1..8).contains(&used) { used } else { 8 };
                    for k in 0..bits {
                        let v = byte << k & 0x80 != 0;
                        if was.is_some_and(|w| w != v) {
                            b.level = v;
                            b.pulse(run * t);
                            run = 0;
                        }
                        was = Some(v);
                        run += 1;
                    }
                }
                if let Some(w) = was {
                    b.level = !w;
                    b.pulse(run * t);
                }
                b.pause(pause);
            }
            0x18 => {
                let n = r.n(4)? as usize;
                let mut c = Reader { d: r.take(n)?, at: 0 };
                let (pause, rate, how) = (c.n(2)?, c.n(3)?, c.n(1)?);
                c.n(4)?;
                b.begin("Recording".into(), vec![]);
                let was = b.scale;
                b.scale = (HZ, rate.max(1));
                rle(&c.d[c.at..], how, b)?;
                b.scale = was;
                b.pause(pause);
            }
            0x19 => {
                let n = r.n(4)? as usize;
                let g = r.take(n)?;
                generalised(g, b)?;
            }
            0x20 => {
                let ms = r.n(2)?;
                b.begin(if ms == 0 { "Stop the tape".into() } else { format!("Pause, {:.1} s", ms as f64 / 1000.0) }, vec![]);
                if ms == 0 { b.stop() } else { b.pause(ms) }
            }
            0x23 => {
                let to = here as i64 + r.n(2)? as u16 as i16 as i64;
                r.at = *starts.get(to.max(0) as usize).ok_or("That tape jumps to nowhere.")?;
            }
            0x24 => repeat = Some((r.at + 2, r.n(2)?)),
            0x25 => {
                if let Some((at, n)) = repeat {
                    if n > 1 {
                        repeat = Some((at, n - 1));
                        r.at = at;
                    } else {
                        repeat = None;
                    }
                }
            }
            0x26 => {
                let n = r.n(2)?;
                let mut l: Vec<i16> = (0..n).map(|_| r.n(2).map(|v| v as u16 as i16)).collect::<Result<_, _>>()?;
                l.reverse();
                if let Some(first) = l.pop() {
                    calls = Some((here, l));
                    r.at = *starts.get((here as i64 + first as i64).max(0) as usize).ok_or("That tape jumps to nowhere.")?;
                }
            }
            0x27 => {
                if let Some((from, l)) = &mut calls {
                    let to = match l.pop() {
                        Some(n) => *from as i64 + n as i64,
                        None => *from as i64 + 1,
                    };
                    r.at = starts.get(to.max(0) as usize).copied().unwrap_or(d.len());
                }
            }
            0x4B => {
                let n = r.n(4)? as usize;
                let mut c = Reader { d: r.take(n)?, at: 0 };
                let p: Vec<u64> = (0..5).map(|_| c.n(2)).collect::<Result<_, _>>()?;
                let (pause, tone, count, zero, one) = (p[0], p[1], p[2], p[3], p[4]);
                let (bit, byte) = (c.n(1)?, c.n(1)?);
                let data = &c.d[c.at..];
                b.begin(String::new(), data.to_vec());
                (0..count).for_each(|_| b.pulse(tone));
                let times = |n: u64| if n == 0 { 16 } else { n };
                let mut put = |on: bool| {
                    let (t, n) = if on { (one, times(bit & 15)) } else { (zero, times(bit >> 4)) };
                    (0..n).for_each(|_| b.pulse(t));
                };
                for d in data {
                    (0..byte >> 6).for_each(|_| put(byte & 0x20 != 0));
                    (0..8).for_each(|i| put(if byte & 1 == 0 { d >> i & 1 != 0 } else { d << i & 0x80 != 0 }));
                    (0..byte >> 3 & 3).for_each(|_| put(byte & 4 != 0));
                }
                b.pause(pause);
            }
            // Only for a Spectrum: not here.
            0x2A => r.at += 4,
            0x2B => {
                r.n(4)?;
                b.level = r.n(1)? == 0;
            }
            _ => {
                r.at -= 1;
                if skip(&mut r).is_err() {
                    break;
                }
            }
        }
    }
    Ok(())
}

/// Passes over a block.
fn skip(r: &mut Reader) -> Result<(), String> {
    let id = r.n(1)?;
    let n = match id {
        0x10 => { r.n(2)?; r.n(2)? }
        0x11 => { r.take(15)?; r.n(3)? }
        0x12 => 4,
        0x13 => r.n(1)? * 2,
        0x14 => { r.take(7)?; r.n(3)? }
        0x15 => { r.take(5)?; r.n(3)? }
        0x18 | 0x19 | 0x2A | 0x2B | 0x4B => r.n(4)?,
        0x20 | 0x23 | 0x24 => 2,
        0x21 | 0x30 => r.n(1)?,
        0x22 | 0x25 | 0x27 => 0,
        0x26 => r.n(2)? * 2,
        0x28 | 0x32 => r.n(2)?,
        0x31 => { r.n(1)?; r.n(1)? }
        0x33 => r.n(1)? * 3,
        0x34 => 8,
        0x35 => { r.take(16)?; r.n(4)? }
        0x40 => { r.n(1)?; r.n(3)? }
        0x5A => 9,
        // Anything newer says how long it is.
        _ => r.n(4)?,
    };
    r.take(n as usize).map(|_| ())
}

fn generalised(d: &[u8], b: &mut Builder) -> Result<(), String> {
    let mut r = Reader { d, at: 0 };
    let pause = r.n(2)?;
    let (totp, npp, asp) = (r.n(4)?, r.n(1)? as usize, r.n(1)? as usize);
    let (totd, npd, asd) = (r.n(4)?, r.n(1)? as usize, r.n(1)? as usize);
    let count = |n: usize| if n == 0 { 256 } else { n };
    let table = |r: &mut Reader, n: usize, pulses: usize| -> Result<Vec<(u8, Vec<u64>)>, String> {
        (0..n).map(|_| Ok((r.n(1)? as u8, (0..pulses).map(|_| r.n(2)).collect::<Result<_, String>>()?))).collect()
    };
    let play = |b: &mut Builder, (flags, l): &(u8, Vec<u64>)| {
        // (A pulse flips the level first.)
        match flags & 3 {
            1 => b.level = !b.level,
            2 => b.level = true,
            3 => b.level = false,
            _ => {}
        }
        for t in l.iter().take_while(|t| **t > 0) {
            b.pulse(*t);
        }
    };
    b.begin("Data (generalised)".into(), vec![]);
    if totp > 0 {
        let t = table(&mut r, count(asp), npp)?;
        for _ in 0..totp {
            let (s, n) = (r.n(1)? as usize, r.n(2)?);
            let s = t.get(s).ok_or("That tape’s damaged.")?;
            for _ in 0..n {
                play(b, s);
            }
        }
    }
    if totd > 0 {
        let n = count(asd);
        let t = table(&mut r, n, npd)?;
        let bits = usize::BITS - (n - 1).leading_zeros();
        let bits = bits.max(1) as usize;
        let data = &d[r.at..];
        for i in 0..totd as usize {
            let v = (0..bits).fold(0, |v, k| {
                let at = i * bits + k;
                v << 1 | (data.get(at / 8).copied().unwrap_or(0) >> (7 - at % 8) & 1) as usize
            });
            play(b, t.get(v).ok_or("That tape’s damaged.")?);
        }
    }
    b.pause(pause);
    Ok(())
}

fn rle(d: &[u8], how: u64, b: &mut Builder) -> Result<(), String> {
    let mut un = vec![];
    let d = if how == 2 {
        ZlibDecoder::new(d).take(1 << 30).read_to_end(&mut un).map_err(|e| e.to_string())?;
        &un[..]
    } else {
        d
    };
    let mut r = Reader { d, at: 0 };
    while r.at < d.len() {
        let n = match r.n(1)? {
            0 => r.n(4)?,
            n => n,
        };
        b.pulse(n);
    }
    Ok(())
}

fn csw(d: &[u8], b: &mut Builder) -> Result<(), String> {
    let mut r = Reader { d, at: 23 };
    let major = r.n(1)?;
    r.n(1)?;
    let (rate, how, flags);
    if major == 1 {
        (rate, how, flags) = (r.n(2)?, r.n(1)?, r.n(1)?);
        r.n(3)?;
    } else {
        rate = r.n(4)?;
        r.n(4)?;
        (how, flags) = (r.n(1)?, r.n(1)?);
        let extra = r.n(1)? as usize;
        r.take(16 + extra)?;
    }
    b.level = flags & 1 == 0;
    b.scale = (HZ, rate.max(1));
    b.begin("Recording".into(), vec![]);
    rle(&d[r.at..], how, b)
}

fn wav(d: &[u8], b: &mut Builder) -> Result<(), String> {
    let mut r = Reader { d, at: 12 };
    let (mut channels, mut rate, mut bits, mut kind) = (1usize, 44_100, 8usize, 1);
    while r.at + 8 <= d.len() {
        let id = r.take(4)?;
        let n = (r.n(4)? as usize).min(d.len() - r.at);
        let c = r.take(n)?;
        r.at += n & 1;
        if id == b"fmt " {
            let mut f = Reader { d: c, at: 0 };
            (kind, channels, rate) = (f.n(2)?, f.n(2)?.max(1) as usize, f.n(4)?.max(1));
            f.n(6)?;
            bits = f.n(2)? as usize;
        } else if id == b"data" {
            if !matches!((kind, bits), (1 | 0xFFFE, 8 | 16 | 24) | (3, 32)) {
                return Err("That WAV’s in a format MacMSX can’t read: use 8 or 16 bits.".into());
            }
            let size = bits / 8 * channels;
            let samples = c.chunks_exact(size).map(|s| match bits {
                8 => s[0] as f32 - 128.0,
                16 => i16::from_le_bytes([s[0], s[1]]) as f32 / 256.0,
                24 => i16::from_le_bytes([s[1], s[2]]) as f32 / 256.0,
                _ => f32::from_le_bytes([s[0], s[1], s[2], s[3]]) * 128.0,
            });
            b.begin("Recording".into(), vec![]);
            b.scale = (HZ, rate);
            // Off centre, or hissing: follow the middle, and want a real swing.
            let (mut mid, mut level, mut run) = (0f32, false, 0u64);
            let mut peak = 8f32;
            for v in samples {
                mid += (v - mid) * 0.002;
                let x = v - mid;
                peak = (peak * 0.9995).max(x.abs()).max(4.0);
                if (level && x < -peak * 0.12) || (!level && x > peak * 0.12) {
                    b.level = !level;
                    if run > 0 {
                        b.pulse(run);
                    }
                    level = !level;
                    run = 0;
                }
                run += 1;
            }
            b.level = !level;
            b.pulse(run);
        }
    }
    Ok(())
}

/// The cassette recorder.
#[derive(Default)]
pub struct Deck {
    pub tape: Option<std::sync::Arc<Tape>>,
    pub motor: bool,
    pub playing: bool,
    pub recording: bool,
    pulse: usize,
    left: u64,
    pub at: u64,
    pub level: bool,
    now: u64,
    /// What's being saved: how long between edges.
    recorded: Vec<u32>,
    last_edge: u64,
    out: bool,
    /// Edges the program has listened to: it's loading.
    pub heard: u64,
}

impl Sync for Deck {
    fn sync(&mut self, s: &mut State) {
        self.motor.sync(s);
        self.playing.sync(s);
        self.recording.sync(s);
        self.pulse.sync(s);
        self.left.sync(s);
        self.at.sync(s);
        self.level.sync(s);
        self.now.sync(s);
        self.last_edge.sync(s);
        self.out.sync(s);
        // (It's as long as it was then; what's come since goes.)
        let mut n = self.recorded.len();
        n.sync(s);
        if s.loading() {
            self.recorded.truncate(n);
        }
    }
}

impl Deck {
    pub fn insert(&mut self, t: Option<std::sync::Arc<Tape>>) {
        self.playing = t.is_some();
        self.recording = false;
        self.tape = t;
        self.seek(0);
    }

    /// Winds it to a time.
    pub fn seek(&mut self, t: u64) {
        let Some(tape) = &self.tape else {
            (self.pulse, self.left, self.at) = (0, 0, 0);
            return;
        };
        let (i, start) = tape.find(t);
        self.pulse = i;
        self.at = t.min(tape.length);
        self.left = tape.pulses.get(i).map_or(0, |p| (p & !HIGH) as u64 - (self.at - start).min((p & !HIGH) as u64));
        self.level = tape.pulses.get(i).is_some_and(|p| p & HIGH != 0);
    }

    pub fn running(&self) -> bool {
        self.motor && self.playing && !self.recording && self.tape.is_some()
    }

    /// Brings it up to now.
    #[inline]
    pub fn run(&mut self, now: u64) {
        let mut d = now - self.now;
        self.now = now;
        if !self.running() {
            return;
        }
        let tape = self.tape.as_ref().unwrap();
        while d > 0 {
            if self.left > d {
                self.left -= d;
                self.at += d;
                return;
            }
            d -= self.left;
            self.at += self.left;
            self.pulse += 1;
            let Some(p) = tape.pulses.get(self.pulse) else {
                (self.left, self.playing) = (0, false);
                return;
            };
            self.left = (p & !HIGH) as u64;
            if self.left == 0 {
                // It asks to be stopped here.
                self.playing = false;
                self.pulse += 1;
                self.left = tape.pulses.get(self.pulse).map_or(0, |p| (p & !HIGH) as u64);
                return;
            }
            self.level = p & HIGH != 0;
        }
    }

    pub fn set_motor(&mut self, now: u64, on: bool) {
        self.run(now);
        if on && !self.motor {
            self.last_edge = now;
        }
        if !on && self.motor && self.recording {
            self.recorded.push((now - self.last_edge).min(HIGH as u64 - 1) as u32);
        }
        self.motor = on;
    }

    pub fn write(&mut self, now: u64, level: bool) {
        if level != self.out && self.motor && self.recording {
            self.recorded.push((now - self.last_edge).min(HIGH as u64 - 1) as u32);
            self.last_edge = now;
        }
        self.out = level;
    }

    pub fn record(&mut self, on: bool) {
        self.recording = on;
        if on {
            self.recorded.clear();
        }
    }
    pub fn recorded_time(&self) -> u64 {
        self.recorded.iter().map(|p| *p as u64).sum()
    }
    /// What's been saved, as a file: a CAS, or a TSX of how it sounded if it wasn't in the MSX's own way.
    pub fn finish_recording(&mut self) -> Option<Vec<u8>> {
        self.recording = false;
        let p = std::mem::take(&mut self.recorded);
        (p.len() > 100).then(|| match decode(&p) {
            (l, true) if !l.is_empty() => to_cas(&l.into_iter().map(|b| b.1).collect::<Vec<_>>()),
            _ => to_tsx(&p),
        })
    }
    pub fn output(&self) -> bool {
        self.out
    }
}

/// Finds blocks in the MSX's own way among the edges, whatever speed they're at; and whether that's all there was.
fn decode(p: &[u32]) -> (Vec<(usize, Vec<u8>)>, bool) {
    let len = |i: usize| p.get(i).map_or(u32::MAX, |p| p & !HIGH);
    let (mut out, mut all) = (vec![], true);
    let mut i = 0;
    while i < p.len() {
        // The tone: a long run of much the same.
        let mut n = i;
        let mut total = 0u64;
        while n < p.len() && n - i < 200 || n < p.len() && (len(n) as u64) * 10 < total / (n - i) as u64 * 14 {
            total += len(n) as u64;
            n += 1;
            if n - i == 200 {
                let each = total / 200;
                if (i..n).any(|k| (len(k) as u64).abs_diff(each) * 3 > each) || each > LONG * 2 {
                    break;
                }
            }
        }
        let run = n - i;
        let each = total / run.max(1) as u64;
        if run <= 200 {
            i += 1;
            continue;
        }
        let start = i;
        let long = |k: usize| len(k) as u64 * 10 > each * 14 && (len(k) as u64) < each * 3;
        let short = |k: usize| len(k) as u64 * 10 <= each * 14;
        let mut data = vec![];
        let mut k = n;
        'bytes: loop {
            // (Any more ones before the start bit don't matter.)
            while short(k) {
                k += 1;
            }
            if !(long(k) && (long(k + 1))) {
                break;
            }
            k += 2;
            let mut v = 0u8;
            for bit in 0..8 {
                if long(k) && long(k + 1) {
                    k += 2;
                } else if (0..4).all(|j| short(k + j)) {
                    v |= 1 << bit;
                    k += 4;
                } else {
                    all = false;
                    break 'bytes;
                }
            }
            data.push(v);
        }
        if data.is_empty() { all &= run < 400 } else { out.push((start, data)) }
        i = k.max(n);
    }
    (out, all)
}

/// How it sounded, at a 32nd of the processor's clock.
fn to_tsx(p: &[u32]) -> Vec<u8> {
    let mut d = vec![];
    for t in p {
        match (t + 16) / 32 {
            n @ 1..=255 => d.push(n as u8),
            n => {
                d.push(0);
                d.extend(n.max(1).to_le_bytes());
            }
        }
    }
    let mut out = b"ZXTape!\x1A\x01\x15".to_vec();
    out.push(0x18);
    out.extend((d.len() as u32 + 10).to_le_bytes());
    out.extend(0u16.to_le_bytes());
    out.extend(&((HZ / 32) as u32).to_le_bytes()[..3]);
    out.push(1);
    out.extend((p.len() as u32).to_le_bytes());
    out.extend(d);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn there_and_back() {
        let program = vec![0x0D, 0x80, 0x0A, 0x00, 0x91, 0x22, 0xFF, 0x00, 0x00];
        let d = Tape::of(0xD3, "HELLO", &[program.clone()]);
        let t = Tape::open(&d).unwrap();
        let f = t.files();
        assert_eq!((f.len(), f[0].name.as_str(), f[0].kind), (1, "HELLO", 0xD3));
        let (l, all) = decode(&t.pulses);
        assert!(all && l.len() == 2 && l[1].1.starts_with(&program));
        // The same as a sound.
        let pulses: Vec<u32> = t.pulses.iter().map(|p| p & !HIGH).collect();
        let t = Tape::open(&to_tsx(&pulses)).unwrap();
        assert_eq!(t.files()[0].name, "HELLO");
        let mut wav = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x44\xAC\0\0\x44\xAC\0\0\x01\0\x08\0data".to_vec();
        let mut s = vec![];
        let mut at = 0u64;
        for (i, p) in pulses.iter().enumerate() {
            at += *p as u64;
            s.resize((at * 44_100 / HZ) as usize, if i & 1 == 0 { 200u8 } else { 60 });
        }
        wav.extend((s.len() as u32).to_le_bytes());
        wav.extend(s);
        let t = Tape::open(&wav).unwrap();
        assert_eq!((t.files()[0].name.as_str(), t.blocks.len()), ("HELLO", 2));
        assert!(t.blocks[1].data.starts_with(&program));
    }
}
