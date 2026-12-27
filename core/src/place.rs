//! Addresses, as everything that looks at the machine writes them.
//!
//! The processor's are sixteen bits, and what's at most of them changes as
//! slots and banks do. So a place says both: `A03:6120` is $6120 when the
//! first cartridge's fourth 8K is there, `BIOS:0038` is in the main ROM, and
//! `M05:8000` is in the sixth 16K of the machine's memory. The 64K that's
//! usually there is just `$C120`.
//!
//! As a number that's where it is among everything there could be, in 24
//! bits; then which eighth of the processor's addresses it was seen in, in
//! three; then a 1 to say that's what it is. Any number that fits in sixteen
//! bits is whatever the processor sees there now.

pub const PLACE: u32 = 1 << 27;

// What there could be.
pub const CARTS: [u32; 2] = [0, 0x40_0000];
pub const RAM: u32 = 0x80_0000;
/// The main ROM, and what the included ones put in the 16K after it.
pub const MAIN: u32 = 0xC0_0000;
/// The sub-ROM, and the kanji driver after it.
pub const SUB: u32 = 0xC1_0000;
pub const DISK: u32 = 0xC2_0000;
pub const MUSIC: u32 = 0xC3_0000;
pub const KANJI: u32 = 0xC4_0000;
/// The cartridges' own memory.
pub const SAVES: [u32; 2] = [0xD0_0000, 0xD8_0000];
pub const VRAM: u32 = 0xE0_0000;
/// Nothing at all; and the ports, for breakpoints on them.
pub const NOTHING: u32 = 0xF0_0000;
pub const PORT: u32 = 0xF1_0000;

pub fn at(physical: u32, a: u16) -> u32 {
    PLACE | (a as u32 >> 13) << 24 | physical & 0xFF_FFFF
}
pub fn physical(a: u32) -> u32 {
    a & 0xFF_FFFF
}
/// The sixteen bits the processor has for it.
pub fn logical(a: u32) -> u16 {
    if a & PLACE == 0 { a as u16 } else { ((a >> 24 & 7) << 13 | a & 0x1FFF) as u16 }
}
/// Which bank of whatever it's in: 8K for a cartridge's, 16K for memory.
pub fn bank(a: u32) -> u32 {
    let p = physical(a);
    match p {
        _ if a & PLACE == 0 => 0,
        0..RAM => (p & 0x3F_FFFF) >> 13,
        RAM..MAIN => (p - RAM) >> 14,
        0xD0_0000..VRAM => (p & 0x7_FFFF) >> 13,
        _ => 0,
    }
}
/// The 16K of memory that's usually at an address.
fn usual(a: u16) -> u32 {
    3 - (a as u32 >> 14)
}
pub fn text(a: u32) -> String {
    if a & PLACE == 0 {
        return if a < 0x1_0000 { format!("${a:04X}") } else { format!("${a:X}") };
    }
    let (p, l) = (physical(a), logical(a));
    match p {
        0..RAM => format!("{}{:02X}:{l:04X}", if p < CARTS[1] { 'A' } else { 'B' }, bank(a)),
        // (A half that's not where it should be can't be: they only move by 16K.)
        RAM..MAIN if bank(a) == usual(l) => format!("${l:04X}"),
        RAM..MAIN => format!("M{:02X}:{l:04X}", bank(a)),
        MAIN..SUB => format!("BIOS:{l:04X}"),
        SUB..DISK => format!("SUB:{l:04X}"),
        DISK..MUSIC => format!("DISK:{l:04X}"),
        MUSIC..KANJI => format!("FM:{l:04X}"),
        KANJI..0xD0_0000 => format!("KANJI:{:05X}", p - KANJI),
        0xD0_0000..VRAM => format!("S{}{:X}:{l:04X}", if p < SAVES[1] { 'A' } else { 'B' }, bank(a)),
        VRAM..NOTHING => format!("VRAM:{:05X}", p - VRAM),
        PORT.. => format!("port ${:02X}", p & 0xFF),
        _ => format!("${l:04X}"),
    }
}
/// `A03:6120`, `M05:8000`, `BIOS:0038` or `VRAM:01800`; dollar signs are allowed.
pub fn parse(s: &str) -> Option<u32> {
    let (b, a) = s.trim().split_once(':')?;
    let hex = |s: &str, max: usize| {
        let s = s.trim().trim_start_matches('$');
        (!s.is_empty() && s.len() <= max && s.bytes().all(|c| c.is_ascii_hexdigit())).then(|| u32::from_str_radix(s, 16).ok()).flatten()
    };
    let b = b.trim().to_ascii_uppercase();
    if let Some((base, size)) = match b.as_str() { "VRAM" => Some((VRAM, 0x3_0000)), "KANJI" => Some((KANJI, 0x4_0000)), _ => None } {
        return hex(a, 5).filter(|a| *a < size).map(|a| at(base + a, a as u16));
    }
    let l = hex(a, 4)? as u16;
    let a = l as u32;
    if let Some(base) = match b.as_str() { "BIOS" => Some(MAIN + a), "SUB" => Some(SUB + a), "DISK" => Some(DISK + (a & 0x3FFF)), "FM" => Some(MUSIC + (a & 0x3FFF)), _ => None } {
        return Some(at(base, l));
    }
    let bank = |base: u32, n: &str, most: u32, size: u32| hex(n, 4).filter(|n| *n < most).map(|n| at(base + n * size + (a & (size - 1)), l));
    match (b.as_bytes().first()?, b.get(1..).unwrap_or("")) {
        (b'S', n) if n.starts_with('A') => bank(SAVES[0], &n[1..], 16, 0x2000),
        (b'S', n) if n.starts_with('B') => bank(SAVES[1], &n[1..], 16, 0x2000),
        (b'M', n) => bank(RAM, n, 256, 0x4000),
        (b'B', n) => bank(CARTS[1], n, 512, 0x2000),
        (b'A', n) => bank(CARTS[0], n, 512, 0x2000),
        // (Just a number's the first cartridge's.)
        _ => bank(CARTS[0], &b, 512, 0x2000),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn there_and_back() {
        for s in ["A00:4000", "A1F:BFFF", "B03:6120", "M05:8000", "M00:0100", "BIOS:0038", "BIOS:8000", "SUB:0010", "DISK:4010", "FM:7FFF", "SA0:8000", "SB1:BFFF", "VRAM:1F800", "KANJI:3FFFF"] {
            assert_eq!(text(parse(s).unwrap()), s);
        }
        assert_eq!(parse("3:$6120"), parse("A03:6120"));
        assert_eq!((text(at(RAM + 0x0123, 0xC123)), text(at(RAM + 0xC123, 0x0123))), ("$C123".into(), "$0123".into()));
        assert_eq!((parse("A03:"), parse("VRAM:40000"), parse("X03:4000")), (None, None, None));
    }
}
