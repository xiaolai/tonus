import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const WEB_ROOT = path.resolve(__dirname, "..");
const REPO_ROOT = path.resolve(WEB_ROOT, "..");

async function loadWasmPipeline() {
  const wasmPath = path.join(WEB_ROOT, "public", "tonus_core.wasm");
  const wasmBytes = fs.readFileSync(wasmPath);
  const { instance } = await WebAssembly.instantiate(wasmBytes, {});
  const exp = instance.exports;
  const mem = exp.memory;
  const dec = new TextDecoder();

  const readJson = (fn, initCap) => {
    let cap = initCap;
    for (let attempt = 0; attempt < 3; attempt++) {
      const ptr = exp.tonus_wasm_alloc(cap);
      const needed = fn(ptr, cap);
      if (needed <= cap) {
        const text = dec.decode(new Uint8Array(mem.buffer, ptr, needed));
        exp.tonus_wasm_dealloc(ptr, cap);
        return text;
      }
      exp.tonus_wasm_dealloc(ptr, cap);
      cap = needed + 64;
    }
    throw new Error("readJson buffer overflow");
  };

  const bundle = JSON.parse(readJson((p, c) => exp.tonus_wasm_patterns_json(p, c), 32768));
  const queryChords = (inst, root, q, bass) =>
    JSON.parse(readJson((p, c) => exp.tonus_wasm_query_chords_json(inst, root, q, bass, p, c), 16384));

  return { exp, mem, bundle, queryChords };
}

function replayProgressionInWasm(exp, mem, encodeTrainerConfigBuffer, opts) {
  const sr = 48000;
  const bpm = opts.bpm ?? 100;
  const handle = exp.tonus_wasm_new(sr, 440000, 0, 0, 0, 1);
  const blockFrames = 2880; // 60 ms blocks at 48 kHz (matches audit repro setup)
  const inPtr = exp.tonus_wasm_alloc(blockFrames * 4);
  const outPtr = exp.tonus_wasm_alloc(blockFrames * 4);
  const snapPtr = exp.tonus_wasm_alloc(13 * 8);
  const trainerPtr = exp.tonus_wasm_alloc(32);

  try {
    // Mute chime/sound so only sequencer logic runs cleanly
    exp.tonus_wasm_set_config(handle, 440000, 400, 900, 0.0012, -1, 0, 0, 0, 0, 0, 1, 0, 0);

    const buf = encodeTrainerConfigBuffer({
      mode: opts.mode ?? 1,
      patternIndex: opts.patternIndex ?? 1,
      beatsPerChord: opts.beatsPerChord ?? 4,
      countInBars: opts.countInBars ?? 0,
      speedPct: 100,
      clickMix: 0,
      material: 0,
      micCheckEnabled: false,
      baseBpmMilli: bpm * 1000,
      rampEnabled: false,
      rampBarsPerStep: 4,
      rampTargetBpmMilli: 120000,
      rampStepBpmMilli: 4000,
      swingBps: 5000,
      slots: opts.slots,
    });
    const cfgBytes = new Uint8Array(buf);
    const cfgPtr = exp.tonus_wasm_alloc(cfgBytes.length);
    new Uint8Array(mem.buffer, cfgPtr, cfgBytes.length).set(cfgBytes);
    exp.tonus_wasm_trainer_configure(handle, cfgPtr, cfgBytes.length);
    exp.tonus_wasm_dealloc(cfgPtr, cfgBytes.length);

    exp.tonus_wasm_trainer_transport(handle, 0);

    // At 100 BPM and 48 kHz, 1 beat = 0.6s = 28,800 frames = 10 blocks of 2,880 frames.
    // Note: PatternSequencer starts beat 0 on the first block (t=0), then advances every beat.
    // Render 128-frame sub-blocks inside each beat window so we sample right after each beat boundary.
    const framesPerBeat = Math.round((sr * 60) / bpm);
    const observedByBeat = [];
    let renderedFrames = 0;

    for (let beat = 0; beat < opts.totalBeats; beat++) {
      const targetFrames = beat * framesPerBeat + 128;
      while (renderedFrames < targetFrames) {
        const chunk = Math.min(blockFrames, Math.max(128, targetFrames - renderedFrames));
        new Float32Array(mem.buffer, inPtr, chunk).fill(0);
        const rc = exp.tonus_wasm_process_block(handle, inPtr, chunk, outPtr, snapPtr);
        assert.equal(rc, 0);
        renderedFrames += chunk;
      }
      const rcFrame = exp.tonus_wasm_trainer_read_frame(handle, trainerPtr);
      assert.equal(rcFrame, 0);
      const tf = new Uint8Array(mem.buffer, trainerPtr, 32);
      observedByBeat.push(tf[3]); // active_chord_slot
    }
    return observedByBeat;
  } finally {
    exp.tonus_wasm_dealloc(inPtr, blockFrames * 4);
    exp.tonus_wasm_dealloc(outPtr, blockFrames * 4);
    exp.tonus_wasm_dealloc(snapPtr, 13 * 8);
    exp.tonus_wasm_dealloc(trainerPtr, 32);
    exp.tonus_wasm_free(handle);
  }
}

test("WASM + trainer.ts preserves progression slot durations (12-Bar Blues 48b, Jazz ii-V-I 16b, Pop 1564 16b, Custom uniform)", async () => {
  const { encodeTrainerConfigBuffer } = await import(path.join(WEB_ROOT, "dist", "trainer.js"));
  const { exp, mem, bundle, queryChords } = await loadWasmPipeline();

  const buildProgSlots = (progId, keyPc = 0) => {
    const prog = bundle.progressions.find((p) => p.id === progId);
    assert.ok(prog, `Missing progression ${progId}`);
    return prog.chords.map((c) => {
      const root = (keyPc + c.semi_offset) % 12;
      const v = queryChords(0, root, c.quality, -1)[0];
      assert.ok(v, `Missing voicing for ${progId}`);
      return { ...v, beats: c.beats };
    });
  };

  // 1. 12-Bar Blues = 48 beats: changes at beats 0, 16, 24, 32, 36, 40, 44, wraps at 48
  const bluesSlots = buildProgSlots("blues-12bar", 0);
  assert.deepEqual(bluesSlots.map((s) => s.beats), [16, 8, 8, 4, 4, 4, 4]);
  const bluesObserved = replayProgressionInWasm(exp, mem, encodeTrainerConfigBuffer, {
    bpm: 100,
    mode: 1,
    patternIndex: 1,
    beatsPerChord: 4,
    slots: bluesSlots,
    totalBeats: 52,
  });
  const bluesTransitions = [];
  for (let b = 0; b < bluesObserved.length; b++) {
    if (b === 0 || bluesObserved[b] !== bluesObserved[b - 1]) {
      bluesTransitions.push([b, bluesObserved[b]]);
    }
  }
  assert.deepEqual(bluesTransitions, [
    [0, 0],
    [16, 1],
    [24, 2],
    [32, 3],
    [36, 4],
    [40, 5],
    [44, 6],
    [48, 0],
  ]);

  // 2. Jazz ii-V-I = 16 beats: changes at beats 0, 4, 8, wraps at 16
  const jazzSlots = buildProgSlots("jazz-251", 0);
  assert.deepEqual(jazzSlots.map((s) => s.beats), [4, 4, 8]);
  const jazzObserved = replayProgressionInWasm(exp, mem, encodeTrainerConfigBuffer, {
    bpm: 100,
    mode: 1,
    patternIndex: 1,
    beatsPerChord: 4,
    slots: jazzSlots,
    totalBeats: 20,
  });
  const jazzTransitions = [];
  for (let b = 0; b < jazzObserved.length; b++) {
    if (b === 0 || jazzObserved[b] !== jazzObserved[b - 1]) {
      jazzTransitions.push([b, jazzObserved[b]]);
    }
  }
  assert.deepEqual(jazzTransitions, [
    [0, 0],
    [4, 1],
    [8, 2],
    [16, 0],
  ]);

  // 3. Pop 1564 = 16 beats: changes at beats 0, 4, 8, 12, wraps at 16
  const popSlots = buildProgSlots("pop-1564", 0);
  assert.deepEqual(popSlots.map((s) => s.beats), [4, 4, 4, 4]);
  const popObserved = replayProgressionInWasm(exp, mem, encodeTrainerConfigBuffer, {
    bpm: 100,
    mode: 1,
    patternIndex: 1,
    beatsPerChord: 4,
    slots: popSlots,
    totalBeats: 20,
  });
  const popTransitions = [];
  for (let b = 0; b < popObserved.length; b++) {
    if (b === 0 || popObserved[b] !== popObserved[b - 1]) {
      popTransitions.push([b, popObserved[b]]);
    }
  }
  assert.deepEqual(popTransitions, [
    [0, 0],
    [4, 1],
    [8, 2],
    [12, 3],
    [16, 0],
  ]);

  // 4. Custom drills (beats = 0 -> uniform beatsPerChord = 2)
  const customSlots = [
    queryChords(0, 0, 0, -1)[0],
    queryChords(0, 7, 0, -1)[0],
    queryChords(0, 9, 1, -1)[0],
    queryChords(0, 5, 0, -1)[0],
  ];
  const customObserved = replayProgressionInWasm(exp, mem, encodeTrainerConfigBuffer, {
    bpm: 100,
    mode: 3,
    patternIndex: 1,
    beatsPerChord: 2,
    countInBars: 0,
    slots: customSlots,
    totalBeats: 10,
  });
  const customTransitions = [];
  for (let b = 0; b < customObserved.length; b++) {
    if (b === 0 || customObserved[b] !== customObserved[b - 1]) {
      customTransitions.push([b, customObserved[b]]);
    }
  }
  assert.deepEqual(customTransitions, [
    [0, 0],
    [2, 1],
    [4, 2],
    [6, 3],
    [8, 0],
  ]);
});

test("Web app.ts Live/Stop, concurrent toggleMic, worklet error, cold Tone button, and activeTrainerSlots", async () => {
  const appJsSrc = fs.readFileSync(path.join(WEB_ROOT, "dist", "app.js"), "utf8");
  const trainerJsSrc = fs.readFileSync(path.join(WEB_ROOT, "dist", "trainer.js"), "utf8");
  const pickerJsSrc = fs.readFileSync(path.join(WEB_ROOT, "dist", "tuning_picker.js"), "utf8");
  const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), "tonus-web-test-"));

  try {
    fs.writeFileSync(path.join(tmpDir, "package.json"), JSON.stringify({ type: "module" }));
    fs.writeFileSync(path.join(tmpDir, "trainer.js"), trainerJsSrc);
    fs.writeFileSync(path.join(tmpDir, "tuning_picker.js"), pickerJsSrc);
    const probeSrc = appJsSrc.replace(/^applyQueryParams\(\);[\s\S]*$/m, "");
    const driver = `
${probeSrc}
import fs from "node:fs";
presets = JSON.parse(fs.readFileSync(${JSON.stringify(path.join(REPO_ROOT, "contracts", "tunings_seed.json"))})).presets;
const getAudioCtx = () => audioCtx;
const getWorkletNode = () => workletNode;
const setTheory = (v) => { theory = v; };
export {
  state, render, toggleMic, playReferenceTone, activeTrainerSlots,
  startOrStopTrainer, setTrainerMicCheck, resolveTargetString,
  getAudioCtx, getWorkletNode, setTheory
};
`;
    fs.writeFileSync(path.join(tmpDir, "probe.mjs"), driver);

    // Minimal DOM + Audio mocks
    const listeners = new Map();
    const notice = {};
    const toneBtn = {
      addEventListener(ev, fn) { listeners.set("gauge-tone-btn:" + ev, fn); },
    };
    const main = {
      innerHTML: "",
      querySelectorAll: () => [],
    };
    const canvas = {
      getContext: () => new Proxy({}, { get: (t, k) => t[k] || (() => {}) }),
    };
    globalThis.getComputedStyle = () => ({ getPropertyValue: () => "#34d399" });
    globalThis.window = { addEventListener() {} };
    globalThis.document = {
      documentElement: { dataset: {} },
      querySelectorAll: () => [],
      getElementById: (id) => {
        if (id === "app-main") return main;
        if (id === "mic-error") return notice;
        if (id === "tonus-trail-canvas") return canvas;
        if (id === "gauge-tone-btn") return toneBtn;
        return null;
      },
    };

    const tracks = [];
    const postedMessages = [];
    let workletMode = "ready";
    Object.defineProperty(globalThis, "navigator", {
      value: {
        mediaDevices: {
          getUserMedia: async () => {
            const track = { stopped: false, stop() { this.stopped = true; } };
            tracks.push(track);
            return { getTracks: () => [track] };
          },
        },
      },
      configurable: true,
    });
    globalThis.fetch = async () => ({ ok: false, arrayBuffer: async () => new ArrayBuffer(0) });
    globalThis.AudioContext = class {
      constructor() { this.audioWorklet = { addModule: async () => {} }; this.closed = false; }
      createMediaStreamSource() { return { connect() {}, disconnect() {} }; }
      async close() { this.closed = true; }
    };
    globalThis.AudioWorkletNode = class {
      constructor() {
        this.port = { postMessage(msg) { postedMessages.push(msg); } };
      }
      connect() {
        queueMicrotask(() => this.port.onmessage({ data: { type: workletMode } }));
      }
      disconnect() {}
    };

    const mod = await import(path.join(tmpDir, "probe.mjs"));

    // 1. Worklet error rejects cleanly: live=false, wasmReady=false, streams=0
    workletMode = "error";
    await mod.toggleMic();
    assert.equal(mod.state.wasmReady, false);
    assert.equal(mod.state.micActive, false);
    assert.equal(tracks.length, 0);
    assert.match(notice.textContent, /Audio could not start/);

    // 2. Cold Tone button click initializes worklet and dispatches pluck
    workletMode = "ready";
    mod.render();
    const toneHandler = listeners.get("gauge-tone-btn:click");
    assert.equal(typeof toneHandler, "function");
    toneHandler();
    await new Promise((r) => setTimeout(r, 20));
    assert.equal(mod.state.wasmReady, true);
    assert.equal(notice.textContent, "");
    assert.equal(mod.state.micActive, false);
    assert.ok(postedMessages.some((m) => m.type === "pluck" && m.midi === 40));

    // 3. Concurrent toggleMic() starts open only 1 stream
    await Promise.all([mod.toggleMic(), mod.toggleMic()]);
    assert.equal(mod.state.wasmReady, true);
    assert.equal(mod.state.micActive, true);
    assert.equal(tracks.length, 1);

    // 4. 110 Hz frame updates DOM markup directly, Stop clears 110 & preserves metroRunning
    const beforeFrame = main.innerHTML;
    mod.getWorkletNode().port.onmessage({
      data: {
        type: "frame", frameRevision: mod.state.frameRevision,
        signalState: 5,
        direction: 3,
        frequencyHz: 110,
        targetFrequencyHz: 110,
        detectedMidi: 45,
        matchedStringIndex: 1,
        rms: 0.1,
        cents: 0,
        inTune: true,
        metroBeatIndex: 1,
      },
    });
    assert.notEqual(beforeFrame, main.innerHTML);
    assert.ok(main.innerHTML.includes("110"));
    const live = { type: "frame", frameRevision: mod.state.frameRevision, signalState: 5, direction: 3, frequencyHz: 146.83, matchedStringIndex: 2, inTune: true, cents: 0 };
    mod.getWorkletNode().port.onmessage({data: live});
    assert.equal(mod.state.tunedStrings.size, 2, "consecutive tuned strings need no silent gap");
    mod.getWorkletNode().port.onmessage({data: {...live, inTune: false, direction: 1, cents: -14}});
    assert.equal(mod.state.tunedStrings.size, 1, "flat string must not stay marked tuned");

    mod.state.metroRunning = true;
    const ctx = mod.getAudioCtx();
    await mod.toggleMic();
    assert.equal(mod.state.micActive, false);
    assert.equal(tracks.filter((t) => !t.stopped).length, 0);
    assert.equal(ctx.closed, false);
    assert.equal(mod.state.tunedStrings.size, 0);
    assert.equal(mod.state.metroRunning, true);
    assert.equal(main.innerHTML.includes("110"), false);

    // 5. Verify activeTrainerSlots preserves progression slot beats and uses 0 for chordDrill
    const { bundle, queryChords } = await loadWasmPipeline();
    mod.setTheory({
      queryChords,
      patterns: bundle.patterns,
      progressions: bundle.progressions,
      presets: bundle.practice_presets,
    });
    mod.state.trainerMode = "demo";
    mod.state.useProgression = true;
    mod.state.progressionId = "blues-12bar";
    assert.deepEqual(mod.activeTrainerSlots().map((s) => s.beats), [16, 8, 8, 4, 4, 4, 4]);
    mod.state.progressionId = "jazz-251";
    assert.deepEqual(mod.activeTrainerSlots().map((s) => s.beats), [4, 4, 8]);
    mod.state.progressionId = "pop-1564";
    assert.deepEqual(mod.activeTrainerSlots().map((s) => s.beats), [4, 4, 4, 4]);
    mod.state.trainerMode = "chordDrill";
    assert.deepEqual(mod.activeTrainerSlots().map((s) => s.beats), [0, 0, 0, 0]);
  } finally {
    fs.rmSync(tmpDir, { recursive: true, force: true });
  }
});

test("Web app.ts mic cleanup on source/connect throw, track ended, dynamic Tone with #tonus-gauge-freq, and Tone Match", async () => {
  const appJsSrc = fs.readFileSync(path.join(WEB_ROOT, "dist", "app.js"), "utf8");
  const trainerJsSrc = fs.readFileSync(path.join(WEB_ROOT, "dist", "trainer.js"), "utf8");
  const pickerJsSrc = fs.readFileSync(path.join(WEB_ROOT, "dist", "tuning_picker.js"), "utf8");
  const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), "tonus-web-repro-"));

  try {
    fs.writeFileSync(path.join(tmpDir, "package.json"), JSON.stringify({ type: "module" }));
    fs.writeFileSync(path.join(tmpDir, "trainer.js"), trainerJsSrc);
    fs.writeFileSync(path.join(tmpDir, "tuning_picker.js"), pickerJsSrc);
    const probeSrc = appJsSrc.replace(/^applyQueryParams\(\);[\s\S]*$/m, "");
    const driver = `
${probeSrc}
import fs from "node:fs";
presets = JSON.parse(fs.readFileSync(${JSON.stringify(path.join(REPO_ROOT, "contracts", "tunings_seed.json"))})).presets;
const getWorkletNode = () => workletNode;
const setTheory = (v) => { theory = v; };
export {
  state, render, toggleMic, startOrStopTrainer, setTrainerMicCheck,
  resolveTargetString, getWorkletNode, setTheory
};
`;
    fs.writeFileSync(path.join(tmpDir, "probe.mjs"), driver);

    const listeners = new Map();
    const mkEl = (id) => ({
      textContent: "",
      innerHTML: "",
      style: {},
      setAttribute() {},
      removeAttribute() {},
      querySelectorAll: () => [],
      addEventListener(ev, fn) { listeners.set(`${id}:${ev}`, fn); },
    });
    const els = {
      "app-main": mkEl("app-main"),
      "mic-error": mkEl("mic-error"),
      "tuner-capo-toggle": mkEl("smart"),
      "auto-mode-btn": mkEl("auto"),
      "gauge-tone-btn": mkEl("gauge-tone-btn"),
      "tonus-gauge-freq": mkEl("tonus-gauge-freq"),
      "tonus-gauge-status": mkEl("tonus-gauge-status"),
      "tonus-gauge-note": mkEl("tonus-gauge-note"),
      "tonus-gauge-cents": mkEl("tonus-gauge-cents"),
      "tonus-trail-canvas": {
        getContext: () => new Proxy({}, { get: (t, k) => t[k] || (() => {}) }),
      },
    };
    const cells = Array.from({ length: 6 }, (_, i) => mkEl(`offset-${i}`));
    const dPeg = { ...mkEl("D"), dataset: { peg: "2" } };
    els["app-main"].querySelectorAll = (selector) => selector === "[data-peg]" ? [dPeg] : [];
    globalThis.getComputedStyle = () => ({ getPropertyValue: () => "#34d399" });
    globalThis.window = { addEventListener() {} };
    globalThis.document = {
      documentElement: { dataset: {} },
      querySelectorAll: (selector) => selector === "[data-string-cents]" ? cells : [],
      getElementById: (id) => els[id] || null,
    };

    const tracks = [];
    const postedMessages = [];
    let denyMic = false;
    let throwCreateSource = false;
    let throwConnect = false;
    Object.defineProperty(globalThis, "navigator", {
      value: {
        mediaDevices: {
          getUserMedia: async () => {
            if (denyMic) throw new Error("Permission denied");
            const trackListeners = new Map();
            const track = {
              stopped: false,
              readyState: "live",
              stop() { this.stopped = true; this.readyState = "ended"; },
              addEventListener(ev, fn) { trackListeners.set(ev, fn); },
              removeEventListener(ev) { trackListeners.delete(ev); },
              emitEnded() {
                this.readyState = "ended";
                const fn = trackListeners.get("ended");
                if (fn) fn();
              },
            };
            tracks.push(track);
            return { getTracks: () => [track] };
          },
        },
      },
      configurable: true,
    });
    globalThis.fetch = async () => ({ ok: false, arrayBuffer: async () => new ArrayBuffer(0) });
    globalThis.AudioContext = class {
      constructor() { this.audioWorklet = { addModule: async () => {} }; this.closed = false; }
      createMediaStreamSource() {
        if (throwCreateSource) throw new Error("createMediaStreamSource boom");
        return {
          connect() { if (throwConnect) throw new Error("connect boom"); },
          disconnect() {},
        };
      }
      async close() { this.closed = true; }
    };
    globalThis.AudioWorkletNode = class {
      constructor() {
        this.port = { postMessage(msg) { postedMessages.push(msg); } };
      }
      connect() { queueMicrotask(() => this.port.onmessage({ data: { type: "ready", hasStringCents: true } })); }
      disconnect() {}
    };

    const mod = await import(path.join(tmpDir, "probe.mjs"));

    // 1. createMediaStreamSource throwing cleans up track (0 surviving) and allows retry.
    throwCreateSource = true;
    await mod.toggleMic();
    assert.equal(mod.state.micActive, false);
    assert.equal(tracks.length, 1);
    assert.equal(tracks.filter((t) => !t.stopped).length, 0);

    // 2. connect throwing cleans up track (0 surviving) and allows retry.
    throwCreateSource = false;
    throwConnect = true;
    await mod.toggleMic();
    assert.equal(mod.state.micActive, false);
    assert.equal(tracks.length, 2);
    assert.equal(tracks.filter((t) => !t.stopped).length, 0);

    // 3. Successful retry opens live track, then external `ended` stops mic cleanly.
    throwConnect = false;
    await mod.toggleMic();
    assert.equal(mod.state.micActive, true);
    assert.equal(tracks.filter((t) => !t.stopped).length, 1);
    tracks[2].emitEnded();
    await new Promise((r) => setTimeout(r, 15));
    assert.equal(mod.state.micActive, false);
    assert.equal(tracks.filter((t) => !t.stopped).length, 0);

    // 4. Incremental DOM path WITH #tonus-gauge-freq: E2 -> feed A2@110Hz (idx 1) -> click Tone => MIDI 45!
    await mod.toggleMic();
    assert.equal(mod.state.micActive, true);
    mod.state.presetId = "guitar-standard";
    mod.state.selectedStringIdx = 0; // E2
    mod.state.autoMode = true;
    mod.render();
    postedMessages.length = 0;
    mod.getWorkletNode().port.onmessage({
      data: {
        type: "frame", frameRevision: mod.state.frameRevision,
        signalState: 5,
        direction: 3,
        frequencyHz: 110,
        targetFrequencyHz: 110,
        detectedMidi: 45,
        matchedStringIndex: 1,
        rms: 0.12,
        cents: 0,
        inTune: true,
        metroBeatIndex: 0,
      },
    });
    assert.equal(els["tonus-gauge-freq"].textContent, "110.0 Hz");
    const toneHandler = listeners.get("gauge-tone-btn:click");
    assert.equal(typeof toneHandler, "function");
    toneHandler();
    await new Promise((r) => setTimeout(r, 15));
    const lastPluck = [...postedMessages].reverse().find((m) => m.type === "pluck");
    assert.equal(lastPluck?.midi, 45, "Tone click must request A2 (45), not stale E2 (40)");

    const frame = (data) => mod.getWorkletNode().port.onmessage({ data });
    const g = { type: "frame", frameRevision: mod.state.frameRevision, signalState: 5, direction: 2,
      frequencyHz: 197.4, targetFrequencyHz: 196, detectedMidi: 55, matchedStringIndex: 3, cents: 12 };
    frame(g);
    assert.equal(els["tonus-gauge-cents"].textContent, "+12 ¢");
    listeners.get("D:click")();
    assert.equal(mod.state.signalState, 0, "manual selection invalidates the current gauge immediately");
    frame(g);
    assert.equal(mod.state.matchedStringIdx, -1, "queued G must not relabel itself as D");
    assert.equal(mod.state.selectedStringIdx, 2);

    // Manual override to G3 (55) and B3 (59) while frame still reports E2 (0).
    mod.state.autoMode = false;
    mod.state.selectedStringIdx = 3;
    toneHandler();
    await new Promise((r) => setTimeout(r, 15));
    assert.equal([...postedMessages].reverse().find((m) => m.type === "pluck")?.midi, 55);
    mod.state.selectedStringIdx = 4;
    toneHandler();
    await new Promise((r) => setTimeout(r, 15));
    assert.equal([...postedMessages].reverse().find((m) => m.type === "pluck")?.midi, 59);

    const { initWasmTheoryClient } = await import(path.join(tmpDir, "trainer.js"));
    globalThis.fetch = async () => new Response(fs.readFileSync(path.join(WEB_ROOT, "public", "tonus_core.wasm")));
    mod.setTheory(await initWasmTheoryClient());
    mod.state.temperament = "just";
    mod.state.a4Hz = 432;
    listeners.get("smart:click")();
    const pass = { type: "frame", frameRevision: mod.state.frameRevision, capoRevision: mod.state.capoRevision, tunerCapo: 2, stringCents: [-7, 4, 9, null, null, null] };
    mod.getWorkletNode().port.onmessage({ data: { ...pass, signalState: 0 } });
    assert.match(els["app-main"].innerHTML, /id="tuner-string-summary"/);
    const e = { ...pass, signalState: 5, direction: 2, frequencyHz: 93.3, targetFrequencyHz: 92.5,
      matchedStringIndex: 0, cents: 15, detectedMidi: 42 };
    frame(e);
    assert.equal(cells[0].textContent, "+15¢", "live beats the retained -7¢");
    assert.equal(cells[1].textContent, "+4¢", "inactive strings keep their own reading");
    frame({ ...e, cents: 1, direction: 3, inTune: true });
    assert.equal(cells[0].textContent, "+1¢");
    assert.equal(mod.state.tunedStrings.size, 2);
    frame(e);
    assert.equal(mod.state.tunedStrings.size, 1);
    frame({ ...pass, signalState: 0 });
    assert.equal(cells[0].textContent, "-7¢", "silence restores the settled reading only as history");
    listeners.get("auto:click")();
    assert.doesNotMatch(els["app-main"].innerHTML, /id="tuner-string-summary"/);
    frame({ ...pass, frameRevision: mod.state.frameRevision, signalState: 7 });
    assert.equal(els["tonus-gauge-status"].textContent, "Re-pluck C#4 string");
    // Just B3 (+3.91¢), capo 2: 272.758 Hz, not the Just C#4 pitch class (+27.37¢).
    assert.equal(els["tonus-gauge-freq"].textContent, "272.8 Hz");
    toneHandler();
    await new Promise(r => setImmediate(r));
    assert.equal(postedMessages.at(-1).midi, 272758, "the reference ABI accepts millihertz");
    listeners.get("auto:click")();
    assert.equal(postedMessages.at(-1).manualStringIndex, -1);
    assert.equal(mod.state.capoRevision, pass.capoRevision);
    assert.equal(mod.state.tunerCapo, 2);

    // 5. Tone Match: fresh launch with denial falls back & marks unavailable; enable during playback works & handles denial.
    await mod.toggleMic(); // stop mic
    assert.equal(mod.state.micActive, false);
    mod.state.tab = "rhythms";
    mod.state.trainerMode = "chordDrill";
    denyMic = true;
    await mod.setTrainerMicCheck(true);
    assert.equal(mod.state.trainerMicCheck, true);
    await mod.startOrStopTrainer(); // fresh launch with mic denied -> stays playing, shows unavailable
    assert.equal(mod.state.trainerPlaying, true);
    assert.equal(mod.state.micActive, false);
    assert.equal(mod.state.trainerMicCheck, false);
    assert.ok(mod.state.trainerMicNotice.length > 0);
    assert.ok(els["app-main"].innerHTML.includes("trainer-mic-notice"));
    assert.equal(mod.state.tunerCapo, -1, "denied trainer mic must not disable smart tuning");

    // Enabling Tone Match during playback when denied stays unavailable.
    await mod.setTrainerMicCheck(true);
    assert.equal(mod.state.trainerMicCheck, false);
    assert.equal(mod.state.micActive, false);
    assert.ok(mod.state.trainerMicNotice.length > 0);

    // Enabling Tone Match during playback when granted connects mic cleanly.
    denyMic = false;
    await mod.setTrainerMicCheck(true);
    assert.equal(mod.state.trainerMicCheck, true);
    assert.equal(mod.state.micActive, true);
    assert.equal(mod.state.trainerMicNotice, "");
    const training = postedMessages.findLast(m => m.type === "config");
    assert.equal(training.smartTuning, false, "Tone Match runs without a capo scan");
    frame({ type: "frame", frameRevision: training.frameRevision, tunerCapo: -2 });
    assert.equal(mod.state.tunerCapo, -1, "trainer frames cannot replace the tuner preference");
    await mod.setTrainerMicCheck(false);
    assert.equal(tracks.at(-1).stopped, true);
    assert.equal(mod.state.trainerPlaying, true);
    await mod.setTrainerMicCheck(true);
    await mod.startOrStopTrainer(); // stop
    assert.equal(tracks.at(-1).stopped, true);
    assert.equal(mod.state.micActive, false);
    assert.equal(mod.state.tunerCapo, -1, "release returns to smart tuning without stale readings");

    await mod.setTrainerMicCheck(false);
    await mod.startOrStopTrainer();
    let resolve;
    const promise = new Promise(r => { resolve = r; });
    const late = { stopped: false, stop() { this.stopped = true; } };
    navigator.mediaDevices.getUserMedia = () => promise;
    const pending = mod.setTrainerMicCheck(true);
    await new Promise(r => setImmediate(r));
    await mod.startOrStopTrainer();
    resolve({ getTracks: () => [late] });
    await pending;
    assert.equal(late.stopped, true);
    assert.equal(mod.state.micActive, false);
    assert.equal(mod.state.trainerPlaying, false);
  } finally {
    fs.rmSync(tmpDir, { recursive: true, force: true });
  }
});

test("Capo bar anchors at nut line and chord library forbids high-neck Easy label", async () => {
  const { renderFretboardSvg } = await import(path.join(WEB_ROOT, "dist", "trainer.js"));
  const { queryChords } = await loadWasmPipeline();

  const cMajor = queryChords(0, 0, 0, -1);
  assert.ok(cMajor.length >= 3);
  assert.equal(
    cMajor.some((v) => v.style === 2 && v.base >= 5),
    false,
    "No C Major voicing at >= 5fr may carry Easy style"
  );
  const expectedNutY = { mini: 16, compact: 22, hero: 28 };
  for (const size of ["mini", "compact", "hero"]) {
    for (const capoFret of [1, 2, 5]) {
      const svg = renderFretboardSvg(cMajor[0], {
        size,
        displayMode: "both",
        leftHanded: false,
        capoFret,
      });
      const tagMatch = svg.match(/<rect[^>]*class="tonus-capo-bar"[^>]*>/);
      assert.ok(tagMatch, `Expected .tonus-capo-bar rect for size=${size} capo=${capoFret}`);
      const tag = tagMatch[0];
      const y = Number(tag.match(/\by="([^"]+)"/)?.[1]);
      const h = Number(tag.match(/\bheight="([^"]+)"/)?.[1]);
      const dataCapo = Number(tag.match(/\bdata-capo="([^"]+)"/)?.[1]);
      assert.equal(dataCapo, capoFret, `Expected data-capo=${capoFret}`);
      const centerY = y + h / 2;
      assert.ok(
        Math.abs(centerY - expectedNutY[size]) <= 0.1,
        `Capo bar center must equal nut y=${expectedNutY[size]} for size=${size} capo=${capoFret}, got ${centerY} (y=${y}, h=${h})`
      );
      assert.equal(svg.includes(">1fr<"), false, `Capo ${capoFret} open shape must not print misleading 1fr label`);
    }
  }
  const cMinor = queryChords(0, 0, 1, -1);
  assert.ok(cMinor.length >= 2);
  assert.equal(cMinor.some((v) => v.style === 2 && v.base >= 5), false, "No Cm voicing at >= 5fr may carry Easy style");
  const lowCm = cMinor.find((v) => v.base < 5);
  assert.ok(lowCm, "Expected low-fret Cm voicing");
  const stdGuitar = [40, 45, 50, 55, 59, 64];
  const cmLowestMidi = Math.min(...lowCm.f.map((f, i) => (f >= 0 ? stdGuitar[i] + f : 999)));
  assert.equal(cmLowestMidi % 12, 0, `Root-position Cm must have C bass, got midi ${cmLowestMidi}`);
  const highCm = cMinor.find((v) => v.base >= 5) || cMajor.find((v) => v.base >= 5);
  assert.ok(highCm, "Expected movable high-position chord voicing");
  const highSvg = renderFretboardSvg(highCm, { size: "hero", displayMode: "both", leftHanded: false, capoFret: 5 });
  const hTag = highSvg.match(/<rect[^>]*class="tonus-capo-bar"[^>]*>/);
  assert.ok(hTag, "Expected .tonus-capo-bar rect on movable high-position voicing with capoFret=5");
  const hy = Number(hTag[0].match(/\by="([^"]+)"/)?.[1]);
  const hh = Number(hTag[0].match(/\bheight="([^"]+)"/)?.[1]);
  assert.ok(Math.abs(hy + hh / 2 - expectedNutY.hero) <= 0.1, `High-pos capo bar center mismatch: ${hy + hh / 2}`);
});

test("WASM trainer pause/resume sets byte 22 and zeroes pulses, and Demo renders clickable chord buttons", async () => {
  const { encodeTrainerConfigBuffer } = await import(path.join(WEB_ROOT, "dist", "trainer.js"));
  const { exp, mem, bundle, queryChords } = await loadWasmPipeline();
  const sr = 48000;
  const handle = exp.tonus_wasm_new(sr, 440000, 0, 0, 0, 1);
  const blockFrames = 512;
  const inPtr = exp.tonus_wasm_alloc(blockFrames * 4);
  const outPtr = exp.tonus_wasm_alloc(blockFrames * 4);
  const snapPtr = exp.tonus_wasm_alloc(14 * 8);
  const trainerPtr = exp.tonus_wasm_alloc(32);

  try {
    exp.tonus_wasm_set_config(handle, 440000, 400, 900, 0.004, -1, 0, 0, 0, 0, 0, 1, 0, 0);
    const prog = bundle.progressions.find((p) => p.id === "pop-1564");
    const slots = prog.chords.map((c) => ({ ...queryChords(0, c.semi_offset % 12, c.quality, -1)[0], beats: c.beats }));
    const buf = encodeTrainerConfigBuffer({
      mode: 1, patternIndex: 1, beatsPerChord: 4, countInBars: 0, speedPct: 100,
      clickMix: 1, material: 0, micCheckEnabled: false, baseBpmMilli: 96000,
      rampEnabled: false, rampBarsPerStep: 4, rampTargetBpmMilli: 120000, rampStepBpmMilli: 4000,
      swingBps: 5000, slots,
    });
    const cfgBytes = new Uint8Array(buf);
    const cfgPtr = exp.tonus_wasm_alloc(cfgBytes.length);
    new Uint8Array(mem.buffer, cfgPtr, cfgBytes.length).set(cfgBytes);
    exp.tonus_wasm_trainer_configure(handle, cfgPtr, cfgBytes.length);
    exp.tonus_wasm_dealloc(cfgPtr, cfgBytes.length);

    exp.tonus_wasm_trainer_transport(handle, 0);
    new Float32Array(mem.buffer, inPtr, blockFrames).fill(0);
    for (let i = 0; i < 6; i++) {
      exp.tonus_wasm_process_block_v2(handle, inPtr, blockFrames, outPtr, snapPtr);
    }
    exp.tonus_wasm_trainer_transport(handle, 3); // PAUSE
    exp.tonus_wasm_process_block_v2(handle, inPtr, blockFrames, outPtr, snapPtr);
    assert.equal(exp.tonus_wasm_trainer_read_frame(handle, trainerPtr), 0);
    let tf = new Uint8Array(mem.buffer, trainerPtr, 32);
    assert.equal(tf[0], 1, "playing stays 1 while paused");
    assert.equal(tf[22], 1, "paused byte 22 must be 1");
    assert.deepEqual([...tf.slice(24, 32)], [0, 0, 0, 0, 0, 0, 0, 0], "pulses zeroed while paused");

    exp.tonus_wasm_trainer_transport(handle, 4); // RESUME
    exp.tonus_wasm_process_block_v2(handle, inPtr, blockFrames, outPtr, snapPtr);
    exp.tonus_wasm_trainer_read_frame(handle, trainerPtr);
    tf = new Uint8Array(mem.buffer, trainerPtr, 32);
    assert.equal(tf[0], 1);
    assert.equal(tf[22], 0, "paused byte 22 clears on resume");

    exp.tonus_wasm_trainer_transport(handle, 1); // STOP
    exp.tonus_wasm_process_block_v2(handle, inPtr, blockFrames, outPtr, snapPtr);
    exp.tonus_wasm_trainer_read_frame(handle, trainerPtr);
    tf = new Uint8Array(mem.buffer, trainerPtr, 32);
    assert.equal(tf[0], 0);
    assert.equal(tf[22], 0);
  } finally {
    exp.tonus_wasm_dealloc(inPtr, blockFrames * 4);
    exp.tonus_wasm_dealloc(outPtr, blockFrames * 4);
    exp.tonus_wasm_dealloc(snapPtr, 14 * 8);
    exp.tonus_wasm_dealloc(trainerPtr, 32);
    exp.tonus_wasm_free(handle);
  }
  // Exercise real Demo click flow (pause at G, inspect F, resume from G) in compiled app.js.
  const appJsSrc = fs.readFileSync(path.join(WEB_ROOT, "dist", "app.js"), "utf8");
  const trainerJsSrc = fs.readFileSync(path.join(WEB_ROOT, "dist", "trainer.js"), "utf8");
  const pickerJsSrc = fs.readFileSync(path.join(WEB_ROOT, "dist", "tuning_picker.js"), "utf8");
  const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), "tonus-web-pause-"));
  try {
    fs.writeFileSync(path.join(tmpDir, "package.json"), JSON.stringify({ type: "module" }));
    fs.writeFileSync(path.join(tmpDir, "trainer.js"), trainerJsSrc);
    fs.writeFileSync(path.join(tmpDir, "tuning_picker.js"), pickerJsSrc);
    const probeSrc = appJsSrc.replace(/^applyQueryParams\(\);[\s\S]*$/m, "");
    const driver = `
${probeSrc}
import fs from "node:fs";
presets = JSON.parse(fs.readFileSync(${JSON.stringify(path.join(REPO_ROOT, "contracts", "tunings_seed.json"))})).presets;
const setTheory = (v) => { theory = v; };
const setWorklet = (n) => { workletNode = n; };
export { state, render, setTheory, setWorklet, startOrStopTrainer, pauseTrainerPlayback, resumeTrainerPlayback };
`;
    fs.writeFileSync(path.join(tmpDir, "probe.mjs"), driver);
    const posted = [];
    const handlers = new Map();
    const demoSlotButtons = [0, 1, 2, 3].map((i) => ({
      dataset: { demoSlot: String(i) },
      addEventListener(ev, fn) { handlers.set(`demo-slot-${i}:${ev}`, fn); },
    }));
    const main = {
      innerHTML: "",
      querySelectorAll(sel) { return sel === "[data-demo-slot]" ? demoSlotButtons : []; },
    };
    globalThis.getComputedStyle = () => ({ getPropertyValue: () => "#34d399" });
    globalThis.window = { addEventListener() {} };
    globalThis.document = {
      documentElement: { dataset: {} },
      querySelectorAll: () => [],
      getElementById(id) {
        if (id === "app-main") return main;
        if (id === "trainer-play-btn") return { addEventListener(ev, fn) { handlers.set(`play:${ev}`, fn); } };
        if (id === "trainer-stop-btn") return { addEventListener(ev, fn) { handlers.set(`stop:${ev}`, fn); } };
        return null;
      },
    };
    globalThis.fetch = async () => ({ ok: false, arrayBuffer: async () => new ArrayBuffer(0) });
    globalThis.AudioContext = class { constructor() { this.audioWorklet = { addModule: async () => {} }; } createMediaStreamSource() { return { connect() {}, disconnect() {} }; } async close() {} };
    globalThis.AudioWorkletNode = class { constructor() { this.port = { postMessage(m) { posted.push(m); } }; } connect() { queueMicrotask(() => this.port.onmessage({ data: { type: "ready" } })); } disconnect() {} };
    const mod = await import(path.join(tmpDir, "probe.mjs"));
    mod.setTheory({ queryChords, patterns: bundle.patterns, progressions: bundle.progressions, presets: bundle.practice_presets });
    mod.setWorklet({ port: { postMessage(m) { posted.push(m); } } });
    mod.state.tab = "rhythms";
    mod.state.trainerMode = "demo";
    mod.state.useProgression = true;
    mod.state.progressionId = "pop-1564";
    mod.state.trainerPlaying = true;
    mod.state.trainerPaused = false;
    mod.state.trainerFrame = { ...mod.state.trainerFrame, playing: true, paused: false, activeChordSlot: 1, nextChordSlot: 2 };
    mod.render();

    // Click slot 3 (F) while playing at slot 1 (G) -> pauses (cmd 3), keeps held slot 1, shows preview badge.
    handlers.get("demo-slot-3:click")();
    await new Promise((r) => setTimeout(r, 10));
    assert.equal(mod.state.trainerPaused, true);
    assert.equal(mod.state.inspectedChordSlot, 3);
    assert.equal(mod.state.trainerFrame.activeChordSlot, 1);
    assert.ok(posted.some((m) => m.type === "trainerTransport" && m.cmd === 3));
    assert.ok(main.innerHTML.includes("Previewing F · Paused at G"));
    assert.ok(main.innerHTML.includes('data-paused-slot="true"'));

    // Click Resume -> sends cmd 4, clears inspected slot, keeps activeChordSlot at 1.
    handlers.get("play:click")();
    await new Promise((r) => setTimeout(r, 10));
    assert.equal(mod.state.trainerPaused, false);
    assert.equal(mod.state.inspectedChordSlot, null);
    assert.equal(mod.state.trainerFrame.activeChordSlot, 1);
    assert.ok(posted.some((m) => m.type === "trainerTransport" && m.cmd === 4));
  } finally {
    fs.rmSync(tmpDir, { recursive: true, force: true });
  }
});
