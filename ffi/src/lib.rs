//! The C API: see include/msx.h.
//!
//! A session isn't thread-safe: whoever has it uses it from one thread at a time.

use msx_core::board::HZ;
use msx_core::inspect;
use msx_core::machine::Stop;
use msx_core::rewind::THUMB;
use msx_core::session::{lone_command, Session};
use serde_json::{json, Value};
use std::ffi::{c_char, CStr, CString};
use std::slice;

fn string(s: String) -> *mut c_char {
    CString::new(s.replace('\0', "")).unwrap().into_raw()
}
unsafe fn word(p: *const c_char) -> String {
    if p.is_null() { String::new() } else { unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned() }
}
unsafe fn bytes<'a>(p: *const u8, n: usize) -> &'a [u8] {
    if p.is_null() || n == 0 { &[] } else { unsafe { slice::from_raw_parts(p, n) } }
}
fn give(v: Vec<u8>, length: &mut usize) -> *mut u8 {
    *length = v.len();
    Box::into_raw(v.into_boxed_slice()) as *mut u8
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn msx_new(roms: *const u8, length: usize, error: *mut *mut c_char) -> *mut Session {
    match Session::new(unsafe { bytes(roms, length) }) {
        Ok(s) => Box::into_raw(Box::new(s)),
        Err(e) => {
            if !error.is_null() {
                unsafe { *error = string(e) };
            }
            std::ptr::null_mut()
        }
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn msx_free(s: *mut Session) {
    if !s.is_null() {
        drop(unsafe { Box::from_raw(s) });
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn msx_string_free(s: *mut c_char) {
    if !s.is_null() {
        drop(unsafe { CString::from_raw(s) });
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn msx_bytes_free(p: *mut u8, length: usize) {
    if !p.is_null() {
        drop(unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(p, length)) });
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn msx_run(s: &mut Session, clocks: u64) -> i32 {
    match s.run(clocks) {
        Stop::Done => 0,
        Stop::Frame => 1,
        Stop::Debugger => 2,
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn msx_now(s: &Session) -> u64 {
    s.machine.board.now
}
#[unsafe(no_mangle)]
pub extern "C" fn msx_hz(_: &Session) -> f64 {
    HZ as f64
}
#[unsafe(no_mangle)]
pub extern "C" fn msx_refresh_rate(s: &Session) -> f64 {
    s.machine.board.refresh_rate()
}
#[unsafe(no_mangle)]
pub extern "C" fn msx_crashed(s: &Session) -> bool {
    s.machine.crashed()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn msx_frame(s: &Session, width: *mut u32, height: *mut u32, number: *mut u64) -> *const u32 {
    let f = &s.machine.board.vdp.frame;
    unsafe {
        *width = f.width as u32;
        *height = f.height as u32;
        *number = s.machine.board.vdp.frame_number;
    }
    f.pixels.as_ptr()
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn msx_picture(s: &Session, what: *const c_char, arguments: *const c_char, width: &mut u32, height: &mut u32, length: &mut usize) -> *mut u8 {
    let a = serde_json::from_str(&unsafe { word(arguments) }).unwrap_or(Value::Null);
    match inspect::picture(&s.machine, &unsafe { word(what) }, &a) {
        Ok((w, h, p)) => {
            (*width, *height) = (w as u32, h as u32);
            give(p.iter().flat_map(|p| p.to_le_bytes()).collect(), length)
        }
        Err(_) => std::ptr::null_mut(),
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn msx_audio(s: &mut Session, out: *mut i16, max: usize) -> usize {
    let o = &mut s.machine.board.sound.output;
    let n = o.len().min(max) & !1;
    unsafe { std::ptr::copy_nonoverlapping(o.as_ptr(), out, n) };
    o.clear();
    n
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn msx_keys(s: &mut Session, keys: *const u8) {
    if let Ok(k) = unsafe { bytes(keys, 20) }.try_into() {
        s.input(k);
    }
}
/// Bits: 0 CAPS, 1 kana, 2 the tape's running, 3 it's recording, 4 drive A, 5 drive B, 6 a drive's writing, 7 typing, 8 something's loading.
#[unsafe(no_mangle)]
pub extern "C" fn msx_lights(s: &Session) -> u32 {
    let (c, b) = (&s.machine, &s.machine.board);
    let drive = |n: u8| b.fdc.active(b.now) && b.fdc.selected.unwrap_or(0) == n;
    [
        b.caps_light(), b.kana_light(), b.tape.running(), b.tape.recording && b.tape.motor, drive(0), drive(1),
        b.fdc.writing(), c.is_typing(), c.is_loading(),
    ].iter().enumerate().fold(0, |v, (i, on)| v | (*on as u32) << i)
}
/// How many times each thing that can be saved to has been: the discs, then the cartridges.
#[unsafe(no_mangle)]
pub extern "C" fn msx_writes(s: &Session, which: u32) -> u32 {
    let b = &s.machine.board;
    match which {
        0 | 1 => b.fdc.drives[which as usize].disc.as_ref().map_or(0, |d| d.writes),
        2 | 3 => b.save_writes[which as usize - 2],
        _ => 0,
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn msx_printed(s: &Session) -> u64 {
    s.machine.board.printed_total as u64
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn msx_command(s: *mut Session, name: *const c_char, arguments: *const c_char) -> *mut c_char {
    let (name, a) = unsafe { (word(name), serde_json::from_str(&word(arguments)).unwrap_or(Value::Null)) };
    let r = match unsafe { s.as_mut() } {
        Some(s) => s.command(&name, &a),
        None => lone_command(&name, &a),
    };
    string(match r {
        Ok(v) => json!({"ok": v}).to_string(),
        Err(e) => json!({"error": e}).to_string(),
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn msx_peek(s: &Session, address: u32, out: *mut u8, length: usize) {
    if length > 0 {
        s.peek(address, unsafe { slice::from_raw_parts_mut(out, length) });
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn msx_poke(s: &mut Session, address: u32, data: *const u8, length: usize) -> bool {
    s.write(address, unsafe { bytes(data, length) })
}

#[unsafe(no_mangle)]
pub extern "C" fn msx_save_state(s: &mut Session, length: &mut usize) -> *mut u8 {
    give(s.machine.save_state(), length)
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn msx_load_state(s: &mut Session, data: *const u8, length: usize) -> *mut c_char {
    match s.load_state(unsafe { bytes(data, length) }) {
        Ok(()) => std::ptr::null_mut(),
        Err(e) => string(e),
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn msx_ram(s: &Session, slot: u32, length: &mut usize) -> *mut u8 {
    give(if slot < 2 { s.machine.board.saved(slot as usize) } else { vec![] }, length)
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn msx_load_ram(s: &mut Session, slot: u32, data: *const u8, length: usize) -> bool {
    s.load_ram(slot as usize, unsafe { bytes(data, length) })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn msx_thumbnail(s: &Session, index: usize, out: *mut u32) -> u64 {
    match s.rewind.snapshots.get(index) {
        Some(p) => {
            unsafe { std::ptr::copy_nonoverlapping(p.thumbnail.as_ptr(), out, THUMB.0 * THUMB.1) };
            p.at
        }
        None => 0,
    }
}
/// The screen as text. Free it with msx_string_free.
#[unsafe(no_mangle)]
pub extern "C" fn msx_screen_text(s: &Session) -> *mut c_char {
    string(s.machine.screen_text().join("\n"))
}
