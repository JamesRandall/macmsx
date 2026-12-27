//! What the hardware's ports, and the places in memory that every MSX has,
//! are called: from the MSX Technical Data Book.

use crate::place;

/// The ports: for programs, and for whoever's reading them.
pub const PORTS: [(u8, &str); 29] = [
    (0x7C, "FM_ADDRESS"), (0x7D, "FM_DATA"), (0x90, "PRINTER_STATUS"), (0x91, "PRINTER_DATA"), (0x98, "VDP_DATA"), (0x99, "VDP_CONTROL"), (0x9A, "VDP_PALETTE"), (0x9B, "VDP_INDIRECT"),
    (0xA0, "PSG_ADDRESS"), (0xA1, "PSG_WRITE"), (0xA2, "PSG_READ"), (0xA8, "PPI_SLOTS"), (0xA9, "PPI_KEYS"), (0xAA, "PPI_ROW"), (0xAB, "PPI_CONTROL"), (0xB4, "RTC_ADDRESS"), (0xB5, "RTC_DATA"),
    (0xD8, "KANJI_COLUMN"), (0xD9, "KANJI_ROW"), (0xDA, "KANJI2_COLUMN"), (0xDB, "KANJI2_ROW"), (0xF3, "VDP_MODE"), (0xF4, "RESET_STATUS"), (0xF5, "SYSTEM_CONTROL"),
    (0xFC, "MAPPER_0"), (0xFD, "MAPPER_1"), (0xFE, "MAPPER_2"), (0xFF, "MAPPER_3"), (0xE6, "TIMER"),
];
pub fn port(p: u8) -> &'static str {
    PORTS.iter().find(|x| x.0 == p).map_or("", |x| x.1)
}

/// The BIOS's entries, which are at the same addresses on every one.
pub const BIOS: [(u16, &str); 99] = [
    (0x0000, "CHKRAM"), (0x0004, "CGTABL"), (0x0006, "VDP_READ"), (0x0007, "VDP_WRITE"), (0x0008, "SYNCHR"), (0x000C, "RDSLT"), (0x0010, "CHRGTR"), (0x0014, "WRSLT"), (0x0018, "OUTDO"), (0x001C, "CALSLT"), (0x0020, "DCOMPR"), (0x0024, "ENASLT"), (0x0028, "GETYPR"), (0x002B, "IDBYT0"), (0x002C, "IDBYT1"), (0x002D, "MSXVER"), (0x0030, "CALLF"), (0x0038, "KEYINT"),
    (0x003B, "INITIO"), (0x003E, "INIFNK"), (0x0041, "DISSCR"), (0x0044, "ENASCR"), (0x0047, "WRTVDP"), (0x004A, "RDVRM"), (0x004D, "WRTVRM"), (0x0050, "SETRD"), (0x0053, "SETWRT"), (0x0056, "FILVRM"), (0x0059, "LDIRMV"), (0x005C, "LDIRVM"),
    (0x005F, "CHGMOD"), (0x0062, "CHGCLR"), (0x0066, "NMI"), (0x0069, "CLRSPR"), (0x006C, "INITXT"), (0x006F, "INIT32"), (0x0072, "INIGRP"), (0x0075, "INIMLT"), (0x0078, "SETTXT"), (0x007B, "SETT32"), (0x007E, "SETGRP"), (0x0081, "SETMLT"),
    (0x0084, "CALPAT"), (0x0087, "CALATR"), (0x008A, "GSPSIZ"), (0x008D, "GRPPRT"), (0x0090, "GICINI"), (0x0093, "WRTPSG"), (0x0096, "RDPSG"), (0x0099, "STRTMS"), (0x009C, "CHSNS"), (0x009F, "CHGET"), (0x00A2, "CHPUT"), (0x00A5, "LPTOUT"),
    (0x00A8, "LPTSTT"), (0x00AB, "CNVCHR"), (0x00AE, "PINLIN"), (0x00B1, "INLIN"), (0x00B4, "QINLIN"), (0x00B7, "BREAKX"), (0x00BA, "ISCNTC"), (0x00BD, "CKCNTC"), (0x00C0, "BEEP"), (0x00C3, "CLS"), (0x00C6, "POSIT"), (0x00C9, "FNKSB"),
    (0x00CC, "ERAFNK"), (0x00CF, "DSPFNK"), (0x00D2, "TOTEXT"), (0x00D5, "GTSTCK"), (0x00D8, "GTTRIG"), (0x00DB, "GTPAD"), (0x00DE, "GTPDL"), (0x00E1, "TAPION"), (0x00E4, "TAPIN"), (0x00E7, "TAPIOF"), (0x00EA, "TAPOON"), (0x00ED, "TAPOUT"),
    (0x00F0, "TAPOOF"), (0x00F3, "STMOTR"), (0x0132, "CHGCAP"), (0x0135, "CHGSND"), (0x0138, "RSLREG"), (0x013B, "WSLREG"), (0x013E, "RDVDP"), (0x0141, "SNSMAT"), (0x0144, "PHYDIO"), (0x0156, "KILBUF"), (0x0159, "CALBAS"),
    (0x015C, "SUBROM"), (0x015F, "EXTROM"), (0x0168, "EOL"), (0x016B, "BIGFIL"), (0x016E, "NSETRD"), (0x0171, "NSTWRT"), (0x0174, "NRDVRM"), (0x0177, "NWRVRM"), (0x017A, "RDRES"), (0x017D, "WRRES"),
];

/// Where the BIOS and BASIC keep things.
pub const WORK: [(u16, &str); 64] = [
    (0xF3AE, "LINL40"), (0xF3AF, "LINL32"), (0xF3B0, "LINLEN"), (0xF3B1, "CRTCNT"), (0xF3B3, "TXTNAM"), (0xF3DB, "CLIKSW"), (0xF3DC, "CSRY"), (0xF3DD, "CSRX"), (0xF3DE, "CNSDFG"), (0xF3DF, "RG0SAV"), (0xF3E0, "RG1SAV"), (0xF3E7, "STATFL"),
    (0xF3E8, "TRGFLG"), (0xF3E9, "FORCLR"), (0xF3EA, "BAKCLR"), (0xF3EB, "BDRCLR"), (0xF3F8, "PUTPNT"), (0xF3FA, "GETPNT"), (0xF41C, "CURLIN"), (0xF672, "MEMSIZ"), (0xF674, "STKTOP"), (0xF676, "TXTTAB"), (0xF6C2, "VARTAB"), (0xF6C4, "ARYTAB"),
    (0xF6C6, "STREND"), (0xF87F, "FNKSTR"), (0xF91F, "CGPNT"), (0xF922, "NAMBAS"), (0xF924, "CGPBAS"), (0xF926, "PATBAS"), (0xF928, "ATRBAS"), (0xFAF7, "DPPAGE"), (0xFAF8, "ACPAGE"), (0xFB35, "PLYCNT"), (0xFBB0, "ENSTOP"), (0xFBB1, "BASROM"),
    (0xFBDA, "OLDKEY"), (0xFBE5, "NEWKEY"), (0xFBF0, "KEYBUF"), (0xFC48, "BOTTOM"), (0xFC4A, "HIMEM"), (0xFC9E, "JIFFY"), (0xFCA0, "INTVAL"), (0xFCA2, "INTCNT"), (0xFCA6, "GRPHED"), (0xFCA7, "ESCCNT"), (0xFCAB, "CAPST"), (0xFCAC, "KANAST"),
    (0xFCAF, "SCRMOD"), (0xFCB0, "OLDSCR"), (0xFCC1, "EXPTBL"), (0xFCC5, "SLTTBL"), (0xFCC9, "SLTATR"), (0xFD09, "SLTWRK"), (0xFD89, "PROCNM"), (0xFD99, "DEVICE"), (0xFD9A, "H_KEYI"), (0xFD9F, "H_TIMI"), (0xFDA4, "H_CHPU"), (0xFDC2, "H_CHGE"),
    (0xFEDA, "H_STKE"), (0xFFE7, "RG8SAV"), (0xFFE8, "RG9SAV"), (0xFFFF, "SECONDARY_SLOTS"),
];

/// What's at an address, whichever slot it's in, for one of the machine's own.
pub fn hardware(a: u32) -> Option<String> {
    let (l, p) = (place::logical(a), place::physical(a));
    if a & place::PLACE == 0 || (place::RAM..place::MAIN).contains(&p) {
        return WORK.iter().find(|w| w.0 == l).map(|w| w.1.into());
    }
    (p >> 16 == place::MAIN >> 16).then(|| BIOS.iter().find(|b| b.0 == l).map(|b| b.1.into())).flatten()
}
pub fn address(n: &str) -> Option<u32> {
    all().find(|r| r.0.eq_ignore_ascii_case(n)).map(|r| r.1).or_else(|| PORTS.iter().find(|p| p.1.eq_ignore_ascii_case(n)).map(|p| p.0 as u32))
}
pub fn all() -> impl Iterator<Item = (String, u32)> {
    BIOS.iter().chain(&WORK).map(|(a, n)| (n.to_string(), *a as u32))
}

/// The video chip's registers.
pub const VDP: [&str; 47] = [
    "Mode 0", "Mode 1", "Names address", "Colours address", "Patterns address", "Sprites address", "Sprite patterns", "Text and border colours", "Mode 2", "Mode 3", "Colours address, high", "Sprites address, high", "Blinking colours", "Blinking times",
    "Memory pointer, high", "Which status", "Which colour", "Which register, for port $9B", "Picture’s place", "Line interrupt", "Colour burst 1", "Colour burst 2", "Colour burst 3", "Scroll down", "", "Mode 4", "Scroll across", "Scroll across, dots", "", "", "", "",
    "From X", "From X, high", "From Y", "From Y, high", "To X", "To X, high", "To Y", "To Y, high", "Width", "Width, high", "Height", "Height, high", "Colour", "Which way", "Command",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn in_order() {
        assert!(BIOS.windows(2).all(|w| w[0].0 < w[1].0) && WORK.windows(2).all(|w| w[0].0 < w[1].0));
        assert_eq!((address("chput"), address("VDP_DATA"), hardware(0xF3DB)), (Some(0xA2), Some(0x98), Some("CLIKSW".into())));
    }
}
