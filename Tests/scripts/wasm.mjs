#!/usr/bin/env node
// The browser's build, without a browser: every included program starts, draws, makes a sound,
// and does the same again from a saved state.
//
//   Tests/scripts/wasm.mjs WEBSITE [MODULE]
//
// WEBSITE is the site's folder, whose own loader (src/player) is used as it is.
import assert from "node:assert/strict";
import crypto from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import { pathToFileURL } from "node:url";

const root = path.resolve(import.meta.dirname, "../..");
const [website, file = path.join(root, "build/wasm/msx.wasm")] = process.argv.slice(2);
if (!website) {
  console.error("Usage: Tests/scripts/wasm.mjs WEBSITE [MODULE]");
  process.exit(2);
}
const { Core } = await import(pathToFileURL(path.resolve(website, "src/player/core.js")));
const module = new WebAssembly.Module(fs.readFileSync(file));
const programs = path.join(root, "resources/programs");
const rom = new Uint8Array(fs.readFileSync(path.join(root, "resources/roms/roms.zip")));

let failed = 0;
for (const name of fs.readdirSync(programs).filter((f) => /\.(asm|bas)$/.test(f))) {
  try {
    const core = await Core.load(module, "msx_");
    for (const f of fs.readdirSync(programs, { recursive: true })) {
      const p = path.join(programs, f);
      if (fs.statSync(p).isFile()) core.files.put("programs/" + f, new Uint8Array(fs.readFileSync(p)));
    }
    const s = core.create((e) => core.with(rom, (p, n) => core.call("new", p, n, e)));
    core.command(s, "open", { path: "/programs/" + name });
    const hz = core.call("hz", s), frame = Math.round(hz / core.call("refresh_rate", s));
    // All the sound of so many seconds and the last picture, and what they come to.
    const run = (seconds, keys = []) => {
      const hash = crypto.createHash("sha256"), end = Number(core.call("now", s)) + seconds * hz, colours = new Set();
      let loudest = 0, picture;
      while (Number(core.call("now", s)) < end) {
        // (A joystick in each port, with nothing pressed.)
        const held = new Uint8Array(20);
        held[12] = held[16] = 1;
        for (const k of keys) held[k >> 4] |= 1 << (k & 7);
        core.with(held, (p) => core.call("keys", s, p));
        core.call("run", s, BigInt(frame));
        const n = core.call("audio", s, core.sound, 16384), sound = core.bytes(core.sound, n * 2).slice();
        for (const v of new Int16Array(sound.buffer)) loudest = Math.max(loudest, Math.abs(v));
        const a = core.scratch, at = core.call("frame", s, a, a + 4, a + 8), [width, height] = [core.view.getUint32(a, true), core.view.getUint32(a + 4, true)];
        assert.equal(width, 568);
        picture = core.bytes(at, width * height * 4).slice();
        for (const c of new Uint32Array(picture.buffer)) colours.add(c);
        hash.update(sound);
      }
      hash.update(picture);
      return { hash: hash.digest("hex"), colours: colours.size, loudest };
    };
    const from = performance.now();
    run(9);
    // Space: some of them wait for it.
    const space = name === "Kaleidoscope.bas" ? [] : [0x80];
    const played = [run(0.2, space), run(4), run(0.2, space), run(3)];
    const speed = 16.4 / ((performance.now() - from) / 1000);
    assert.ok(Math.max(...played.map((p) => p.colours)) > (name === "Round.bas" ? 1 : 4), "it’s drawn something");
    const silent = Math.max(...played.map((p) => p.loudest)) < 500;
    assert.equal(silent, name === "Kaleidoscope.bas", "it makes a sound, if it’s meant to");
    const state = core.saveState(s), once = run(1);
    core.loadState(s, state);
    assert.equal(run(1).hash, once.hash, "the same again from a saved state");
    console.log(`pass  ${name}  (${Math.max(...played.map((p) => p.colours))} colours${silent ? ", and it’s a silent one" : ""}, at ${speed.toFixed(1)} times a real one’s speed)`);
  } catch (e) {
    failed++;
    console.log(`FAIL  ${name}  ${e.message}`);
  }
}
process.exit(failed ? 1 : 0);
