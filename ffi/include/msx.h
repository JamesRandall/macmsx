// The emulator core (Rust) as C: see ffi/src/lib.rs.
#pragma once
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

/// An MSX, its debugger and rewind. Use it from one thread at a time.
typedef struct MsxSession MsxSession;

#define MSX_SOUND_RATE 48000
#define MSX_THUMB_WIDTH 80
#define MSX_THUMB_HEIGHT 60

/// `roms` is the ZIP of free ones that comes with it. NULL if they aren't right, with why in `error` (free it with msx_string_free).
MsxSession *msx_new(const uint8_t *roms, size_t length, char **error);
void msx_free(MsxSession *s);
void msx_string_free(char *s);
void msx_bytes_free(uint8_t *p, size_t length);

/// Runs for at most `clocks`: 0 it did, 1 a frame ended, 2 the debugger stopped it.
int32_t msx_run(MsxSession *s, uint64_t clocks);
uint64_t msx_now(const MsxSession *s);
/// Its clocks, a second.
double msx_hz(const MsxSession *s);
double msx_refresh_rate(const MsxSession *s);
/// Whether the program's stopped the processor for good, or lost its way.
bool msx_crashed(const MsxSession *s);
/// The last whole frame, RGBA, until it next runs, borders and all: 568 by 240, or 480 if it's interlaced.
/// Its shape is 568 by 480 either way, with very nearly square dots.
const uint32_t *msx_frame(const MsxSession *s, uint32_t *width, uint32_t *height, uint64_t *number);
/// Video memory as a picture, RGBA: "tiles", "map", "sprites", "sprite", "palette" or "screen". Free it with msx_bytes_free. NULL if there isn't one.
uint8_t *msx_picture(const MsxSession *s, const char *what, const char *arguments, uint32_t *width, uint32_t *height, size_t *length);
/// Takes the sound made since last time: 48 kHz, left and right (the same). Says how many numbers.
size_t msx_audio(MsxSession *s, int16_t *out, size_t max);

/// What's held down, in 20 bytes: the keyboard's 11 rows (a bit set is a key down) and a spare; then for each joystick port
/// what's in it (0 nothing, 1 a joystick, 2 a mouse), its buttons (from bit 0: up, down, left, right, A, B), and how far a
/// mouse there has moved since last time, across and down.
void msx_keys(MsxSession *s, const uint8_t *keys);
/// Bits: 0 CAPS, 1 kana, 2 tape running, 3 recording, 4 drive A busy, 5 drive B, 6 writing, 7 typing, 8 something's loading.
uint32_t msx_lights(const MsxSession *s);
/// Changes whenever something's saved to: the disc in drive 0 or 1, or 2 and 3 the cartridge in slot 1 or 2.
uint32_t msx_writes(const MsxSession *s, uint32_t which);
/// How many characters have ever been printed.
uint64_t msx_printed(const MsxSession *s);

/// Everything else, as JSON: {"ok": …} or {"error": "…"}. With no session, the few that don't need one.
char *msx_command(MsxSession *s, const char *name, const char *arguments);
void msx_peek(const MsxSession *s, uint32_t address, uint8_t *out, size_t length);
bool msx_poke(MsxSession *s, uint32_t address, const uint8_t *data, size_t length);

/// Free it with msx_bytes_free.
uint8_t *msx_save_state(MsxSession *s, size_t *length);
/// NULL if it worked, or why it didn't.
char *msx_load_state(MsxSession *s, const uint8_t *data, size_t length);

/// What the cartridge in slot 0 or 1 keeps; or none, if nothing's been written there. Free it with msx_bytes_free.
uint8_t *msx_ram(const MsxSession *s, uint32_t slot, size_t *length);
bool msx_load_ram(MsxSession *s, uint32_t slot, const uint8_t *data, size_t length);

/// A small picture of a moment there is to go back to, and when it was.
uint64_t msx_thumbnail(const MsxSession *s, size_t index, uint32_t *out);
/// The screen as text. Free it with msx_string_free.
char *msx_screen_text(const MsxSession *s);
