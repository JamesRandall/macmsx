//! What's inside the machine, for the debugger's windows and for agents: as JSON, and its video memory as pictures.

use crate::board::HZ;
use crate::cart::Cart;
use crate::disc::Disc;
use crate::machine::Machine;
use crate::pads::{BUTTONS, PORTS};
use crate::roms::{Rom, MACHINES};
use crate::sound::{self, FM_VOICES, SCC, VOICES};
use crate::tape::{self, Tape};
use crate::vdp::{self, Vdp, COMMANDS};
use crate::{basic, debug, fdc, names, place, ym2413};
use serde_json::{json, Value};

pub fn flags(f: u8) -> String {
    "sz5h3pnc".chars().enumerate().map(|(i, c)| if f << i & 0x80 != 0 { c.to_ascii_uppercase() } else { c }).collect()
}

pub fn registers(c: &Machine) -> Value {
    let z = &c.cpu;
    let r = |n: &str, v: u32, bits: u32| json!({"name": n, "value": v, "bits": bits});
    let pair = |s: &[u8; 8], h: usize, l: usize| (s[h] as u32) << 8 | s[l] as u32;
    let four = |s: &[u8; 8], q: &str| [("AF", 7, 6), ("BC", 0, 1), ("DE", 2, 3), ("HL", 4, 5)].map(|(n, h, l)| r(&format!("{n}{q}"), pair(s, h, l), 16));
    let mut main = four(&z.r, "").to_vec();
    main.extend([r("IX", z.ix as u32, 16), r("IY", z.iy as u32, 16), r("SP", z.sp as u32, 16), r("PC", z.pc as u32, 16)]);
    json!({
        "pc": c.pc(), "flags": flags(z.r[crate::z80::F]), "iff": z.iff1, "im": z.im, "halted": z.halted, "instructions": z.instructions, "interrupts": z.interrupts,
        "main": main, "alternate": four(&z.alt, "'"), "more": [r("I", z.i as u32, 8), r("R", z.refresh as u32, 8)], "banks": banks(c),
    })
}
/// What's in each part of what the processor sees: 16K at a time, if that's how it's divided.
pub fn banks(c: &Machine) -> Vec<Value> {
    let b = &c.board;
    let whole = (0..4u32).all(|i| b.physical((i * 0x4000 + 0x2000) as u16) == b.physical((i * 0x4000) as u16) + 0x2000);
    let size = if whole { 0x4000u32 } else { 0x2000 };
    (0..0x1_0000 / size).map(|i| {
        let from = i * size;
        let p = c.place(from as u16);
        let name = place::text(p);
        let short = if name.starts_with('$') { String::new() } else { name.split(':').next().unwrap_or("").into() };
        let (slot, part) = b.slot(from as u16);
        json!({"name": format!("${from:04X}"), "from": from, "size": size, "value": place::bank(p), "text": if short == b.what(p) { String::new() } else { short }, "what": b.what(p), "slot": part.map_or(slot.to_string(), |s| format!("{slot}-{s}"))})
    }).collect()
}

fn chip(v: &Vdp, now: u64) -> Value {
    let r = &v.regs;
    let mode = v.mode();
    let (size, twice) = v.sprite_size();
    let (sprites, _) = tables(v);
    let e = &v.engine;
    let word = |i: usize| r[i] as u16 | (r[i + 1] as u16) << 8;
    let (yjk, both) = v.yjk();
    json!({
        "name": v.kind.name(), "mode": v.mode_name(), "kind": mode.name(), "screen": mode.screen(), "on": v.on(), "bitmap": mode.bitmap(), "text": mode.text(), "yjk": yjk, "yjkWithPalette": both, "across": mode.across(), "lines": v.height(), "interlaced": v.interlaced(),
        "names": if mode.bitmap() { Value::Null } else { json!(v.names() & !0x3FF & (v.vram.len() - 1)) }, "page": if mode.bitmap() { json!(r[2] >> 5 & if mode.planar() { 1 } else { 3 }) } else { Value::Null },
        "patterns": if mode.bitmap() { Value::Null } else { json!(v.patterns() & !0x7FF & (v.vram.len() - 1)) }, "colours": if mode.bitmap() || mode == vdp::Mode::Text1 { Value::Null } else { json!(v.colour_table() & !0x3F & (v.vram.len() - 1)) },
        "sprites": sprites, "spritePatterns": v.sprite_patterns() & !0x7FF & (v.vram.len() - 1), "spriteMode": if r[8] & 2 != 0 && !v.is_old() { 0 } else { v.sprite_mode() }, "spriteSize": [size, size], "spritesDoubled": twice != 0, "backdrop": v.backdrop(),
        "scroll": [(r[26] as u32 & 63) * 8 + (r[27] as u32 & 7), r[23]], "moved": [v.moved().0, v.moved().1],
        "status": {"frame": v.flags & vdp::F != 0, "overflow": v.flags & vdp::TOO_MANY != 0, "collision": v.flags & vdp::COLLISION != 0, "registers": (0..if v.is_old() { 1 } else { 10 }).map(|i| v.status(i)).collect::<Vec<_>>()},
        "port": {"address": v.pointer as u32 | if v.is_old() { 0 } else { (r[14] as u32 & 7) << 14 }, "buffer": v.buffer, "half": v.half}, "hidden": v.hidden, "dot": v.dot(now),
        "command": if v.is_old() { Value::Null } else { json!({
            "running": e.on, "name": COMMANDS[e.op as usize >> 4], "logic": e.op & 15, "count": e.count, "from": [word(32) & 511, word(34) & 1023], "to": [word(36) & 511, word(38) & 1023], "size": [word(40) & 1023, word(42) & 1023], "colour": r[44],
        }) },
        "registers": (0..names::VDP.len()).filter(|i| if v.is_old() { *i < 8 } else { !names::VDP[*i].is_empty() && (v.kind == vdp::Kind::V9958 || !(25..32).contains(i)) }).map(|i| json!({"register": i, "name": names::VDP[i], "value": r[i]})).collect::<Vec<_>>(),
    })
}

pub fn hardware(c: &Machine) -> Value {
    let b = &c.board;
    let v = &b.vdp;
    let (frame, line) = v.waiting();
    let picture = json!({
        "width": v.frame.width, "height": v.frame.height, "line": v.line, "lines": v.lines(), "first": v.first(), "dot": v.dot(b.now), "frame": v.frame_number, "vblank": v.vblank(), "refresh": b.refresh_rate(), "pal": v.pal(), "part": [v.part().0, v.part().1, v.part().2, v.part().3],
    });
    let pads: Vec<Value> = b.ports.iter().map(|p| json!({"kind": PORTS[p.kind as usize % 3], "buttons": BUTTONS.iter().enumerate().filter(|(i, _)| p.buttons >> i & 1 != 0).map(|x| *x.1).collect::<Vec<_>>()})).collect();
    let t = &b.clock.time;
    json!({
        "picture": picture, "chip": chip(v, b.now),
        "interrupts": {"on": c.cpu.iff1, "mode": c.cpu.im, "list": ([("Frame", "The end of the picture", frame, v.regs[1] & 0x20 != 0), ("Line", "A line of the picture", line, v.regs[0] & 0x10 != 0)].iter().take(if v.is_old() { 1 } else { 2 }).map(|(n, w, asking, on)| json!({"name": n, "what": w, "asking": asking, "enabled": on})).collect::<Vec<_>>())},
        "slots": {"primary": b.primary, "secondary": b.secondary, "expanded": b.expanded(), "banks": banks(c), "mapper": if b.has_mapper() { json!(b.mapper) } else { Value::Null }},
        "cartridges": (0..2).map(|n| cartridge(c, n)).collect::<Vec<_>>(),
        "pads": pads, "sound": {"voices": voices(c), "psg": b.sound.psg.regs, "fm": b.sound.fitted, "scc": b.sound.scc.iter().any(|s| s.is_some()), "drums": b.sound.fitted && b.sound.fm.drums()},
        "ppi": {"row": b.ppi & 15, "motor": b.ppi & 0x10 == 0, "caps": b.caps_light(), "kana": b.kana_light(), "click": b.ppi & 0x80 != 0},
        "keyboard": &b.keys[..11],
        "clock": if b.make.generation == 0 { Value::Null } else { json!({"time": format!("{}-{:02}-{:02} {:02}:{:02}:{:02}", 1980 + t[6] as u32, t[5], t[4], t[2], t[1], t[0]), "running": b.clock.mode & 8 != 0}) },
        "tape": tape_deck(c), "drives": (0..b.make.drives as usize).map(|n| drive(c, n)).collect::<Vec<_>>(), "controller": b.fdc.wiring.name(), "controllerDoing": b.fdc.describe(),
        "machine": machine(c),
    })
}

fn voices(c: &Machine) -> Vec<Value> {
    let s = &c.board.sound;
    let scc = s.scc.iter().any(|s| s.is_some());
    let drums = s.fitted && s.fm.drums();
    (0..VOICES.len()).filter(|i| match *i {
        i if (SCC..FM_VOICES).contains(&i) => scc,
        i if (FM_VOICES..17).contains(&i) => s.fitted && !(drums && i > FM_VOICES + 5),
        17..=21 => drums,
        sound::SAMPLES => c.board.slots.iter().any(|s| matches!(s.mapper(), Some(crate::cart::Mapper::Majutsushi | crate::cart::Mapper::Synthesizer))),
        _ => true,
    }).map(|i| {
        let (level, hz) = s.voice(i);
        let mixer = s.psg.regs[7] >> i.min(2);
        let kind = match i {
            0..=2 => match (mixer & 1 == 0, mixer & 8 == 0) { (true, true) => "square and noise", (_, false) => "square", _ => "noise" },
            _ if (SCC..FM_VOICES).contains(&i) => "wave",
            _ if (FM_VOICES..17).contains(&i) => ym2413::NAMES[s.fm.voice(i - FM_VOICES, HZ as f64 / 72.0).0 as usize],
            17..=21 => "drum",
            _ => "",
        };
        json!({"voice": i, "name": VOICES[i], "kind": kind, "phase": if level > 0 { "on" } else { "off" }, "level": level.min(1023), "hz": hz, "muted": s.muted >> i & 1 != 0, "envelope": i < 3 && s.psg.regs[8 + i] & 16 != 0})
    }).collect()
}

fn rom(r: &Rom, own: bool) -> Value {
    json!({"kind": r.kind.name(), "title": r.kind.title(), "name": r.name, "crc": format!("{:08x}", r.crc), "known": r.known, "bundled": !own, "unlocks": r.unlocks()})
}
/// How it's made up, and what it can do.
pub fn machine(c: &Machine) -> Value {
    let (b, s) = (&c.board, &c.setup);
    let own = |r: &Rom| c.library.own.iter().any(|o| o.crc == r.crc);
    json!({
        "machine": (["msx1", "msx2", "msx2+"][s.generation as usize]), "name": MACHINES[s.generation as usize], "region": s.region.map_or("auto", |r| r.name()), "sold": b.roms.main.as_ref().map(|m| m.region().name()), "system": s.system.name(), "ram": b.make.ram, "drives": s.drives, "music": s.fm, "fastDiscs": s.fast_discs, "hz": HZ, "pal": b.vdp.pal(),
        "japanese": b.make.japanese_keys, "basic": b.roms.has_basic(), "tapes": b.roms.has_basic(), "discs": b.make.drives > 0 && b.roms.disk.is_some(), "own": b.roms.own,
        "roms": b.roms.all().map(|r| rom(r, own(r))).collect::<Vec<_>>(), "advice": c.library.advice(s.generation), "cartridges": (0..2).map(|n| cartridge(c, n)).collect::<Vec<_>>(),
    })
}

pub fn cart(c: &Cart) -> Value {
    json!({"kind": "cartridge", "name": c.title, "mapper": c.mapper.name(), "type": c.mapper.title(), "how": c.how, "size": c.size, "start": c.start, "starts": c.starts, "basic": c.basic, "id": format!("{:08x}", c.id), "crc": format!("{:08x}", c.id), "battery": c.mapper.keeps(), "scc": matches!(c.mapper, crate::cart::Mapper::KonamiScc | crate::cart::Mapper::SoundCartridge)})
}
/// What's in a slot, with how it's set.
pub fn cartridge(c: &Machine, n: usize) -> Value {
    let s = &c.board.slots[n];
    s.cart.as_ref().map_or(Value::Null, |x| {
        let mut v = cart(x);
        v["slot"] = json!(n + 1);
        v["banks"] = if s.is_plain() { json!([]) } else { json!(s.banks) };
        v["writes"] = json!(c.board.save_writes[n]);
        v
    })
}

pub fn tape_deck(c: &Machine) -> Value {
    let d = &c.board.tape;
    let hz = HZ as f64;
    json!({
        "tape": d.tape.is_some(), "motor": d.motor, "playing": d.playing, "recording": d.recording, "seconds": d.at as f64 / hz,
        "length": d.tape.as_ref().map_or(0.0, |t| t.length as f64 / hz), "recorded": d.recorded_time() as f64 / hz,
        "block": d.tape.as_ref().map(|t| t.blocks.iter().rposition(|b| b.at <= d.at)),
    })
}
pub fn tape(t: &Tape) -> Value {
    let hz = HZ as f64;
    let files = t.files();
    json!({
        "kind": "tape", "seconds": t.length as f64 / hz, "start": files.first().map(|f| tape::command(f.kind).trim()),
        "blocks": t.blocks.iter().map(|b| json!({"name": b.name, "seconds": b.at as f64 / hz, "bytes": b.data.len()})).collect::<Vec<_>>(),
        "files": files.iter().map(|f| json!({"name": f.name, "kind": tape::kind_name(f.kind), "load": f.load, "length": f.length, "seconds": f.at as f64 / hz, "command": tape::command(f.kind).trim()})).collect::<Vec<_>>(),
    })
}

fn drive(c: &Machine, n: usize) -> Value {
    let f = &c.board.fdc;
    let d: &fdc::Drive = &f.drives[n];
    json!({"name": if n == 0 { "A" } else { "B" }, "disc": d.disc.is_some(), "label": d.disc.as_ref().map(|d| d.label()), "track": d.track, "motor": d.motor, "selected": f.selected == Some(n as u8), "writes": d.disc.as_ref().map(|d| d.writes), "protected": d.disc.as_ref().is_some_and(|d| d.protected)})
}
pub fn disc(d: &Disc) -> Value {
    fn list(d: &Disc, l: &[crate::disc::File], under: &str, deep: u8) -> Vec<Value> {
        l.iter().flat_map(|f| {
            let name = format!("{under}{}", f.name());
            let mut out = vec![json!({"name": name, "kind": if f.is_folder() { "folder" } else { kind(d, f) }, "size": f.size, "written": f.written(), "hidden": f.attributes & 6 != 0, "readOnly": f.attributes & 1 != 0})];
            if f.is_folder() && deep < 4 {
                out.extend(list(d, &d.folder(f), &format!("{name}/"), deep + 1));
            }
            out
        }).collect()
    }
    json!({
        "kind": "disc", "label": d.label(), "tracks": d.tracks, "sides": d.sides, "sectors": d.sectors, "size": d.data.len(), "free": d.free(), "formatted": d.has_files(), "protected": d.protected, "start": start_command(d),
        "files": list(d, &d.files(), "", 0),
    })
}
fn kind(d: &Disc, f: &crate::disc::File) -> &'static str {
    let first = d.read(f).first().copied();
    match (first, f.name().to_ascii_uppercase().rsplit('.').next()) {
        (Some(0xFF), _) => "BASIC",
        (Some(0xFE), _) => "machine code",
        (_, Some("COM")) => "MSX-DOS program",
        (_, Some("BAT")) => "MSX-DOS commands",
        (_, Some("BAS" | "ASC")) => "BASIC, as text",
        (_, Some("TXT" | "DOC" | "ASM" | "MAC")) => "text",
        _ => "file",
    }
}
/// What to type to start a disc that doesn't start itself: nothing, if there's nothing on it that would.
pub fn start_command(d: &Disc) -> Option<String> {
    let files = d.files();
    let named = |n: &str| files.iter().any(|f| f.name().eq_ignore_ascii_case(n));
    if named("AUTOEXEC.BAS") || named("MSXDOS.SYS") || named("MSXDOS2.SYS") {
        return None;
    }
    let of = |k: &str| files.iter().filter(|f| !f.is_folder()).find(|f| kind(d, f).starts_with(k)).map(|f| f.name());
    of("BASIC").map(|n| format!("RUN\"{n}\"")).or(of("machine code").map(|n| format!("BLOAD\"{n}\",R")))
}

/// Whether a disc has nothing to start but what BASIC would: it goes on to that if MSX-DOS isn't there.
pub fn needs_basic(d: &Disc) -> bool {
    let boot = &d.data[..512.min(d.data.len())];
    let plain = boot.windows(6).any(|w| w == b"MSXDOS") || matches!(boot.get(0x1E..0x20), Some([0xC9, _] | [0xD0, 0xC9]));
    plain && !d.files().iter().any(|f| matches!(f.name().to_ascii_uppercase().as_str(), "MSXDOS.SYS" | "MSXDOS2.SYS"))
}

/// BASIC's program, wherever it's been put.
pub fn program(c: &Machine) -> (u16, Vec<u8>) {
    let word = |a: u16| u16::from_le_bytes([c.board.peek16(a), c.board.peek16(a + 1)]);
    let at = word(basic::START);
    if !c.board.roms.has_basic() || !(0x8001..0xF000).contains(&at) {
        return (basic::PROGRAM, vec![]);
    }
    let mut d: Vec<u8> = (at..0xF380).map(|a| c.board.peek16(a)).collect();
    basic::numbered(&mut d, at);
    (at, d)
}
pub fn listing(c: &Machine) -> Value {
    let (at, p) = program(c);
    json!({"lines": basic::list(&p, c.board.roms.japanese()).iter().map(|l| json!({"number": l.number, "address": at as usize + l.at, "text": l.text})).collect::<Vec<_>>(), "current": debug::basic_line(c), "basic": c.board.roms.has_basic()})
}

// MARK: Pictures

/// Where the sprites' list is, and their colours if they've a table of those; as the chip counts them.
fn tables(v: &Vdp) -> (usize, usize) {
    if v.sprite_mode() == 2 { (v.attributes() & 0x1FE00, v.attributes() & 0x1FC00) } else { (v.attributes() & !0x7F & (v.vram.len() - 1), 0) }
}
pub fn sprites(c: &Machine) -> Value {
    let v = &c.board.vdp;
    let (at, colours) = tables(v);
    let two = v.sprite_mode() == 2;
    let read = |a: usize| if two { v.vram[v.real(a & 0x1FFFF)] } else { v.vram[a & (v.vram.len() - 1)] };
    let (size, twice) = v.sprite_size();
    let wide = (size as i32) << twice;
    let mut over = v.sprite_mode() == 0;
    (0..32).map(|n| {
        let b: Vec<u8> = (0..4).map(|i| read(at + n * 4 + i)).collect();
        over |= b[0] == if two { 0xD8 } else { 0xD0 };
        let c = if two { read(colours + n * 16) } else { b[3] };
        let y = b[0].wrapping_sub(v.regs[23] & if v.is_old() { 0 } else { 255 });
        let (x, y) = (b[1] as i32 - ((c & 0x80) >> 2) as i32, if y > 0xE0 { y as i32 - 255 } else { y as i32 + 1 });
        let name = b[2] as usize & if size == 16 { 0xFC } else { 0xFF };
        json!({"number": n, "x": x, "y": y, "width": wide, "height": wide, "pattern": b[2], "address": (v.sprite_patterns() & !0x7FF & (v.vram.len() - 1)) + name * 8, "attributes": at + n * 4, "palette": c & 15, "mixes": two && c & 0x40 != 0, "visible": !over && x > -wide && x < 256 && y < v.height() as i32})
    }).collect()
}

const CLEAR: u32 = 0;

/// Video memory as a picture: `tiles`, `map`, `sprites`, `sprite`, `palette` or `screen`. RGBA, clear where there's nothing.
pub fn picture(c: &Machine, what: &str, a: &Value) -> Result<(usize, usize, Vec<u32>), String> {
    let v = &c.board.vdp;
    let number = |k: &str, or: usize| a[k].as_u64().map_or(or, |v| v as usize);
    let planar = v.mode().planar();
    let byte = |a: usize| v.vram[if planar { v.real(a & 0x1FFFF) } else { a & (v.vram.len() - 1) }];
    let tile = |out: &mut [u32], w: usize, x: usize, y: usize, at: usize, colour: &dyn Fn(usize) -> u8| {
        for dy in 0..8 {
            let b = byte(at + dy);
            for dx in (0..8).filter(|dx| b << dx & 0x80 != 0) {
                out[(y + dy) * w + x + dx] = v.seen(colour(dy) as usize & 15);
            }
        }
    };
    let (size, _) = v.sprite_size();
    let size = size as usize;
    let sprite = |out: &mut [u32], w: usize, n: usize, ox: usize, oy: usize| {
        let (at, colours) = tables(v);
        let name = byte(at + n * 4 + 2) as usize & if size == 16 { 0xFC } else { 0xFF };
        for i in 0..size * size / 64 {
            let y = i % 2 * 8;
            let colour = |dy: usize| if v.sprite_mode() == 2 { byte(colours + n * 16 + y + dy) } else { byte(at + n * 4 + 3) };
            tile(out, w, ox + i / 2 * 8, oy + y, (v.sprite_patterns() & !0x7FF) + (name + i) * 8, &colour);
        }
    };
    Ok(match what {
        "screen" => (v.frame.width, v.frame.height, v.frame.pixels.clone()),
        "palette" => (16, 1, (0..16).map(|i| v.seen(i)).collect()),
        // Eight by eight, a bit to a dot, from wherever: characters' shapes, or sprites'.
        "tiles" => {
            let (at, palette) = (number("address", if v.mode().bitmap() { v.sprite_patterns() } else { v.patterns() } & !0x7FF), number("palette", 15) as u8);
            let columns = number("columns", 32).clamp(1, 64);
            let rows = number("rows", 8).clamp(1, 256);
            let mut out = vec![CLEAR; columns * 8 * rows * 8];
            for t in (0..columns * rows).filter(|t| at + t * 8 < v.vram.len()) {
                tile(&mut out, columns * 8, t % columns * 8, t / columns * 8, at + t * 8, &|_| palette);
            }
            (columns * 8, rows * 8, out)
        }
        "map" => {
            let (w, out) = v.page(a["page"].as_u64().map(|p| p as usize));
            (w, out.len() / w, out)
        }
        "sprite" => {
            let mut out = vec![CLEAR; size * size];
            sprite(&mut out, size, number("number", 0).min(31), 0, 0);
            (size, size, out)
        }
        // All of them, sixteen to a row, each in as much room as the largest takes.
        "sprites" => {
            let mut out = vec![CLEAR; 256 * 32];
            (0..32).for_each(|n| sprite(&mut out, 256, n, n % 16 * 16, n / 16 * 16));
            (256, 32, out)
        }
        _ => return Err(format!("There’s no picture of “{what}”: it’s screen, tiles, map, sprites, sprite or palette.")),
    })
}

/// What the picture log calls one of its registers.
pub fn logged(r: u16) -> String {
    match r {
        vdp::COLOUR => "Colour".into(),
        vdp::MEMORY => "Video memory".into(),
        r => names::VDP.get(r as usize).map_or(format!("Register {r}"), |n| n.to_string()),
    }
}
