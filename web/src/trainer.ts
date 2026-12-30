/* Tonus Web Trainer Module — consumes `tonus_core.wasm` SSOT chord/pattern/progression
 * libraries directly and drives the sample-accurate AudioWorklet `PatternSequencer`
 * (zero `setInterval` rhythm jitter, zero duplicated music-theory tables). */

export type ChordInstId = 0 | 1 | 2; // 0=Guitar, 1=Uke Hi-G, 2=Uke Lo-G
export type TrainerMode = "demo" | "chordDrill" | "patternDrill" | "presets";
export type ChordDisplayMode = "fingers" | "intervals" | "both";
export type ChordCatFilter = "all" | "triads" | "seventh" | "susColor" | "slash";

export interface LibChordVoicing {
  inst: number;
  root: number;
  q: number;
  bass: number;
  style: number;
  caged: number;
  ns: number;
  base: number;
  bf: number;
  bfrom: number;
  bto: number;
  rm: number;
  low: number;
  pb: number;
  ab: number;
  diff: number;
  exact: number;
  f: number[];
  fg: number[];
  iv: number[];
}

export interface LibPatternStep {
  a: number;   // 0=rest,1=tie,2=D,3=U,4=X,5=pluck
  acc: number; // 0=soft,1=normal,2=accent,3=macro
  fm: number;  // bitmask p/i/m/a
  tm: number;  // 0=all,1=bass,2=treble,3=explicit
  r: number[];
}

export interface LibPatternDef {
  index: number;
  id: string;
  title?: string;
  category: number;
  genre: number;
  difficulty: number;
  instrument_hint: number;
  time_sig_num: number;
  time_sig_den: number;
  compound_6_8: number;
  bpm_ref: number;
  subdivision: number;
  default_bpm: number;
  swing_bps: number;
  steps: LibPatternStep[];
}

export const PATTERN_GENRES: Array<[number, string]> = [
  [-1, "All Styles"],
  [0, "Essential"],
  [1, "Pop"],
  [2, "Rock & Blues"],
  [3, "Folk & Country"],
  [4, "Funk & Reggae"],
  [5, "Latin & Jazz"],
  [6, "Classical"],
  [7, "Ukulele"],
];

export function patternGenreLabel(genre: number): string {
  return PATTERN_GENRES.find(([id]) => id === genre)?.[1] || "Style";
}

export function patternDifficultyLabel(diff: number): string {
  return diff === 1 ? "Easy" : diff === 3 ? "Adv" : "Mid";
}

export function patternDisplayTitle(pat: LibPatternDef | undefined | null): string {
  if (!pat) return "";
  return pat.title || PATTERN_TITLES[pat.id] || pat.id;
}

export interface LibProgression {
  id: string;
  name: string;
  default_bpm: number;
  suggested_pattern_id: string;
  chords: Array<{ semi_offset: number; quality: number; beats: number; roman: string }>;
}

export interface LibPracticePresetStep {
  id: string;
  title: string;
  pattern_id: string;
  start_bpm: number;
  target_bpm: number;
  beats_per_chord: number;
  chords: Array<{ root_pc: number; quality: number }>;
}

export interface LibPracticePreset {
  id: string;
  name: string;
  instrument_preset_id: string;
  level: string;
  min_bpm: number;
  target_bpm: number;
  steps: LibPracticePresetStep[];
}

export interface TrainerLiveFrame {
  playing: boolean;
  inCountIn: boolean;
  countInBeatsLeft: number;
  activeChordSlot: number;
  nextChordSlot: number;
  beatsUntilChange: number;
  activeFingerMask: number;
  activeAction: number;
  activeStep: number;
  pluckedStringMask: number;
  micMatchScoreQ8: number;
  practiceBar: number;
  currentBpmMilli: number;
  lastOnsetErrMs: number;
  paused: boolean;
  stringPulseQ8: number[];
}

export interface TrainerProgressData {
  preset_progress: Record<string, { completed_steps: string[]; best_bpm: number; last_practiced_unix_s: number; mastery_pct: number }>;
  pattern_best_bpm: Record<string, number>;
  chord_pair_best_bpm: Record<string, number>;
  streak_days: number;
  last_session_day: string;
  total_practice_s: number;
}

export const SHARP_ROOTS = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
export const FLAT_ROOTS = ["C", "Db", "D", "Eb", "E", "F", "Gb", "G", "Ab", "A", "Bb", "B"];
export const QUALITY_SYMS = ["", "m", "7", "maj7", "m7", "sus4", "add9", "sus2", "dim", "aug", "5", "6", "m6"];
export const QUALITY_NAMES = ["Major", "Minor", "Dom 7", "Maj 7", "Min 7", "Sus4", "Add9", "Sus2", "Dim", "Aug", "Power 5", "Maj 6", "Min 6"];
export const STYLE_NAMES = ["Open", "Barre", "Easy", "Slash", "High"];
export const CAGED_NAMES = ["", "C", "A", "G", "E", "D"];
export const INTERVAL_LABELS = ["", "R", "b2", "2", "b3", "3", "4", "b5", "5", "#5", "6", "b7", "7", "9"];

export const INST_OPEN_MIDIS: Record<ChordInstId, number[]> = {
  0: [40, 45, 50, 55, 59, 64],
  1: [67, 60, 64, 69],
  2: [55, 60, 64, 69],
};

export const PATTERN_TITLES: Record<string, string> = {
  "strum-folk-basic": "Folk Basic",
  "strum-folk-island": "Island Strum",
  "strum-uke-island-chuck": "Uke Island Chuck",
  "strum-pop-8": "Pop 8th Chuck",
  "strum-pop-driving": "Pop Driving",
  "strum-ballad-44": "4/4 Ballad",
  "strum-rock-drive": "Rock Drive",
  "strum-funk-16": "Funk 16th",
  "strum-reggae-skank": "Reggae Skank",
  "strum-waltz-34": "Waltz 3/4",
  "strum-ballad-68": "6/8 Ballad",
  "strum-blues-shuffle": "Blues Shuffle",
  "pick-classical-pima": "Classical p-i-m-a",
  "pick-pop-arpeggio": "Pop Arpeggio",
  "pick-travis": "Travis Picking",
  "pick-folk-alt-bass": "Alt-Bass Folk",
  "pick-68-ballad": "6/8 Fingerpick",
  "pick-waltz-34": "3/4 Fingerpick",
  "pick-bossa": "Bossa Nova",
  "pick-uke-cima": "Uke T-I-M-A Roll",
};

const STORAGE_KEY = "tonus_trainer_progress_v1";

export function emptyTrainerFrame(): TrainerLiveFrame {
  return {
    playing: false,
    inCountIn: false,
    countInBeatsLeft: 0,
    activeChordSlot: 0,
    nextChordSlot: 0,
    beatsUntilChange: 4,
    activeFingerMask: 0,
    activeAction: 0,
    activeStep: -1,
    pluckedStringMask: 0,
    micMatchScoreQ8: 0,
    practiceBar: 0,
    currentBpmMilli: 96000,
    lastOnsetErrMs: 0,
    paused: false,
    stringPulseQ8: [0, 0, 0, 0, 0, 0, 0, 0],
  };
}

export function loadTrainerProgress(): TrainerProgressData {
  try {
    const raw = window.localStorage.getItem(STORAGE_KEY);
    if (raw) {
      const parsed = JSON.parse(raw) as Partial<TrainerProgressData>;
      return {
        preset_progress: parsed.preset_progress || {},
        pattern_best_bpm: parsed.pattern_best_bpm || {},
        chord_pair_best_bpm: parsed.chord_pair_best_bpm || {},
        streak_days: Number(parsed.streak_days || 0),
        last_session_day: String(parsed.last_session_day || ""),
        total_practice_s: Number(parsed.total_practice_s || 0),
      };
    }
  } catch {
    // Ignore storage errors in private browsing.
  }
  return { preset_progress: {}, pattern_best_bpm: {}, chord_pair_best_bpm: {}, streak_days: 0, last_session_day: "", total_practice_s: 0 };
}

export function saveTrainerProgress(data: TrainerProgressData): void {
  try {
    window.localStorage.setItem(STORAGE_KEY, JSON.stringify(data));
  } catch {
    // Ignore quota errors.
  }
}

export function rootLabel(pc: number, useFlats: boolean): string {
  const i = ((pc % 12) + 12) % 12;
  return useFlats ? FLAT_ROOTS[i] : SHARP_ROOTS[i];
}

export function chordSymbol(root: number, q: number, bass: number, useFlats: boolean): string {
  const flatKey = useFlats || (q === 1 && (root === 0 || root === 2 || root === 5 || root === 7 || root === 10));
  const base = rootLabel(root, flatKey) + (QUALITY_SYMS[q] || "");
  return bass >= 0 ? `${base}/${rootLabel(bass, flatKey)}` : base;
}

export function escHtml(v: string): string {
  return v.replace(/[&<>"']/g, (ch) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", "\"": "&quot;", "'": "&#39;" }[ch] || ch));
}

export interface WasmTheoryClient {
  midiToHz?(midi: number, a4MilliHz: number, temperament: number): number;
  queryChords(inst: ChordInstId, root: number, quality: number, bass: number): LibChordVoicing[];
  patterns: LibPatternDef[];
  progressions: LibProgression[];
  presets: LibPracticePreset[];
}

export async function initWasmTheoryClient(): Promise<WasmTheoryClient | null> {
  try {
    const wasmBytes = await fetch("./public/tonus_core.wasm").then((r) => r.arrayBuffer());
    const { instance } = await WebAssembly.instantiate(wasmBytes, {});
    const exp = instance.exports as Record<string, any>;
    const mem = exp.memory as WebAssembly.Memory;
    const dec = new TextDecoder();

    const readJson = (fn: (ptr: number, cap: number) => number, initCap: number): string => {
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
      return "[]";
    };

    const patBundle = JSON.parse(readJson((p, c) => exp.tonus_wasm_patterns_json(p, c), 32768));
    const chordCache = new Map<string, LibChordVoicing[]>();

    const queryChords = (inst: ChordInstId, root: number, quality: number, bass: number): LibChordVoicing[] => {
      const key = `${inst}-${root}-${quality}-${bass}`;
      const hit = chordCache.get(key);
      if (hit) return hit;
      const raw = readJson((p, c) => exp.tonus_wasm_query_chords_json(inst, root, quality, bass, p, c), 16384);
      const parsed = JSON.parse(raw) as LibChordVoicing[];
      chordCache.set(key, parsed);
      return parsed;
    };

    return {
      midiToHz: exp.tonus_wasm_midi_to_hz,
      queryChords,
      patterns: patBundle.patterns || [],
      progressions: patBundle.progressions || [],
      presets: patBundle.practice_presets || [],
    };
  } catch (err) {
    console.error("Failed to initialize WASM theory client", err);
    return null;
  }
}

export function encodeTrainerConfigBuffer(opts: {
  mode: number;
  patternIndex: number;
  beatsPerChord: number;
  countInBars: number;
  speedPct: number;
  clickMix: number;
  material: number;
  micCheckEnabled: boolean;
  baseBpmMilli: number;
  rampEnabled: boolean;
  rampBarsPerStep: number;
  rampTargetBpmMilli: number;
  rampStepBpmMilli: number;
  swingBps: number;
  slots: Array<LibChordVoicing & { beats?: number }>;
}): ArrayBuffer {
  const slotCount = Math.max(1, Math.min(8, opts.slots.length));
  const buf = new ArrayBuffer(28 + 8 * 48);
  const dv = new DataView(buf);
  const u8 = new Uint8Array(buf);
  u8[0] = opts.mode & 0xff;
  u8[1] = slotCount & 0xff;
  dv.setUint16(2, opts.patternIndex, true);
  u8[4] = opts.beatsPerChord & 0xff;
  u8[5] = opts.countInBars & 0xff;
  u8[6] = opts.speedPct & 0xff;
  u8[7] = opts.clickMix & 0xff;
  u8[8] = opts.material & 0xff;
  u8[9] = opts.micCheckEnabled ? 1 : 0;
  u8[10] = opts.rampEnabled ? 1 : 0;
  u8[11] = opts.rampBarsPerStep & 0xff;
  dv.setUint32(12, opts.baseBpmMilli >>> 0, true);
  dv.setUint32(16, opts.rampTargetBpmMilli >>> 0, true);
  dv.setUint32(20, opts.rampStepBpmMilli >>> 0, true);
  dv.setUint16(24, opts.swingBps, true);

  for (let si = 0; si < slotCount; si++) {
    const v = opts.slots[si];
    const open = INST_OPEN_MIDIS[(v.inst as ChordInstId) || 0] || INST_OPEN_MIDIS[0];
    const base = 28 + si * 48;
    for (let i = 0; i < 8; i++) {
      dv.setInt32(base + i * 4, open[i] || 0, true);
      dv.setInt8(base + 32 + i, i < v.f.length ? v.f[i] : -1);
    }
    u8[base + 40] = v.ns;
    u8[base + 41] = v.root;
    dv.setInt8(base + 42, v.bass);
    u8[base + 43] = v.pb;
    u8[base + 44] = v.ab;
    u8[base + 45] = v.low;
    u8[base + 46] = Math.max(0, Math.min(255, Math.round(v.beats ?? 0))) & 0xff;
  }
  return buf;
}

const FINGER_COLORS = ["", "var(--tonus-finger-1)", "var(--tonus-finger-2)", "var(--tonus-finger-3)", "var(--tonus-finger-4)"];

export function renderFretboardSvg(
  v: LibChordVoicing,
  opts: { size: "hero" | "compact" | "mini"; displayMode: ChordDisplayMode; leftHanded: boolean; capoFret?: number; pulses?: number[]; interactive?: boolean }
): string {
  const sCount = Math.max(4, v.ns);
  const w = opts.size === "hero" ? 228 : opts.size === "mini" ? 104 : 136;
  const h = opts.size === "hero" ? 236 : opts.size === "mini" ? 112 : 148;
  const left = opts.size === "hero" ? 34 : opts.size === "mini" ? 16 : 24;
  const right = opts.size === "mini" ? 8 : 14;
  const top = opts.size === "hero" ? 28 : opts.size === "mini" ? 16 : 22;
  const bot = opts.size === "mini" ? 8 : 20;
  const gw = w - left - right;
  const gh = h - top - bot;
  const sDx = gw / Math.max(1, sCount - 1);
  const fDy = gh / 4;
  const base = Math.max(1, v.base);
  const capo = opts.capoFret || 0;
  const showNut = capo === 0 && base <= 1;
  const showFretLabel = base > 1;
  const capoClampH = opts.size === "hero" ? 8 : opts.size === "mini" ? 4.5 : 6;
  const dotR = opts.size === "hero" ? 13 : opts.size === "mini" ? 6.5 : 8.5;
  const bh = opts.size === "hero" ? 22 : opts.size === "mini" ? 11 : 15;
  const colOf = (s: number) => (opts.leftHanded ? sCount - 1 - s : s);

  let out = `<svg class="tonus-lib-fretboard tonus-lib-fretboard-${opts.size} ${opts.interactive ? "tonus-lib-fretboard-interactive" : ""}" viewBox="0 0 ${w} ${h}" role="img" aria-label="${escHtml(chordSymbol(v.root, v.q, v.bass, false))} fretboard diagram">`;
  if (capo > 0) {
    out += `<rect class="tonus-capo-bar" data-capo="${capo}" x="${left - 6}" y="${(top - capoClampH * 0.5).toFixed(1)}" width="${gw + 12}" height="${capoClampH}" rx="${(capoClampH * 0.5).toFixed(1)}" fill="var(--tonus-root-ring)"/>`;
    if (opts.size !== "mini") {
      out += `<text x="${left * 0.45}" y="${(top + 3.5).toFixed(1)}" text-anchor="middle" font-size="${opts.size === "hero" ? 10 : 8.5}" font-weight="700" fill="var(--tonus-root-ring)">C${capo}</text>`;
    }
  } else {
    out += `<line x1="${left}" y1="${top}" x2="${left + gw}" y2="${top}" stroke="var(--tonus-text)" stroke-width="${showNut ? 4 : 1.5}"/>`;
  }
  if (showFretLabel) {
    out += `<text x="${left * 0.4}" y="${top + fDy * 0.55}" text-anchor="middle" font-size="${opts.size === "mini" ? 9 : 11}" font-weight="600" fill="var(--tonus-text-muted)">${base}fr</text>`;
  }
  for (let f = 1; f <= 4; f++) {
    out += `<line x1="${left}" y1="${top + f * fDy}" x2="${left + gw}" y2="${top + f * fDy}" stroke="var(--tonus-border-strong)" stroke-width="1"/>`;
  }
  for (let s = 0; s < sCount; s++) {
    const x = left + colOf(s) * sDx;
    const pulse = opts.pulses && s < opts.pulses.length ? Math.max(0, Math.min(1, opts.pulses[s] / 255)) : 0;
    const sw = sCount >= 6 ? 2 - s * 0.2 : 1.6 - s * 0.14;
    if (pulse > 0.05) {
      out += `<line x1="${x}" y1="${top}" x2="${x}" y2="${top + gh}" stroke="var(--tonus-pulse-glow)" stroke-width="${(2 + pulse * 5).toFixed(1)}" opacity="${(0.35 + pulse * 0.65).toFixed(2)}" stroke-linecap="round"/>`;
    }
    out += `<line x1="${x}" y1="${top}" x2="${x}" y2="${top + gh}" stroke="${pulse > 0.08 ? "var(--tonus-accent-bright)" : "var(--tonus-text-muted)"}" stroke-width="${Math.max(1, sw + pulse * 1.4).toFixed(1)}" opacity="${pulse > 0.08 ? 1 : 0.72}"/>`;
  }
  if (v.bf > 0) {
    const c1 = colOf(v.bfrom);
    const c2 = colOf(v.bto);
    const cMin = Math.min(c1, c2);
    const cMax = Math.max(c1, c2);
    const rel = Math.max(1, Math.min(4, v.bf - base + 1));
    out += `<rect x="${left + cMin * sDx - dotR * 0.85}" y="${top + (rel - 0.5) * fDy - bh * 0.5}" width="${(cMax - cMin) * sDx + dotR * 1.7}" height="${bh}" rx="${bh * 0.5}" fill="var(--tonus-accent)" opacity="0.72"/>`;
  }
  for (let s = 0; s < sCount; s++) {
    const fret = v.f[s] ?? -1;
    const fg = v.fg[s] ?? 0;
    const iv = INTERVAL_LABELS[v.iv[s] ?? 0] || "";
    const isRoot = (v.rm & (1 << s)) !== 0;
    const x = left + colOf(s) * sDx;
    const pulse = opts.pulses && s < opts.pulses.length ? opts.pulses[s] / 255 : 0;
    const my = top * 0.45;
    if (fret < 0) {
      out += `<text x="${x}" y="${my + 4}" text-anchor="middle" font-size="${opts.size === "mini" ? 9 : 12}" font-weight="700" fill="var(--tonus-text-muted)">×</text>`;
    } else if (fret === 0) {
      out += `<circle cx="${x}" cy="${my}" r="${opts.size === "mini" ? 3.5 : 5.5}" fill="${pulse > 0.1 ? "var(--tonus-pulse-glow)" : "none"}" stroke="${isRoot ? "var(--tonus-root-ring)" : "var(--tonus-accent-bright)"}" stroke-width="${isRoot ? 2 : 1.5}"/>`;
      if (opts.size !== "mini" && opts.displayMode !== "fingers" && iv) {
        out += `<text x="${x}" y="${top + gh + 14}" text-anchor="middle" font-size="10" font-weight="600" fill="${isRoot ? "var(--tonus-root-ring)" : "var(--tonus-text-muted)"}">${iv}</text>`;
      }
    } else {
      const rel = Math.max(1, Math.min(4, fret - base + 1));
      const y = top + (rel - 0.5) * fDy;
      const r = dotR * (1 + pulse * 0.14);
      const fill = pulse > 0.18 ? "var(--tonus-pulse-glow)" : (opts.displayMode === "intervals" && isRoot ? "var(--tonus-root-ring)" : FINGER_COLORS[fg] || "var(--tonus-accent-bright)");
      if (isRoot) {
        out += `<circle cx="${x}" cy="${y}" r="${(r + 3).toFixed(1)}" fill="none" stroke="var(--tonus-root-ring)" stroke-width="2"/>`;
      }
      out += `<circle cx="${x}" cy="${y}" r="${r.toFixed(1)}" fill="${fill}"/>`;
      if (opts.size !== "mini") {
        const lbl = opts.displayMode === "intervals" ? iv : (fg > 0 ? String(fg) : iv);
        if (lbl) {
          const darkInk = pulse > 0.18 || fg === 3 || (opts.displayMode === "intervals" && isRoot);
          out += `<text x="${x}" y="${y + (opts.size === "hero" ? 4.5 : 3.5)}" text-anchor="middle" font-size="${opts.size === "hero" ? 12 : 10}" font-weight="700" fill="${darkInk ? "var(--tonus-dot-ink-dark)" : "var(--tonus-dot-ink-light)"}">${lbl}</text>`;
        }
        if (opts.displayMode !== "fingers" && iv) {
          out += `<text x="${x}" y="${top + gh + 14}" text-anchor="middle" font-size="10" font-weight="600" fill="${isRoot ? "var(--tonus-root-ring)" : "var(--tonus-text-muted)"}">${iv}</text>`;
        }
      }
    }
    if (opts.interactive) {
      out += `<rect class="tonus-string-hit" data-pluck-str="${s}" x="${x - sDx * 0.45}" y="0" width="${sDx * 0.9}" height="${h}" fill="transparent"/>`;
    }
  }
  out += `</svg>`;
  return out;
}

function fingerTokens(mask: number, isUke: boolean): string[] {
  const out: string[] = [];
  if (mask & 1) out.push(isUke ? "T" : "p");
  if (mask & 2) out.push(isUke ? "I" : "i");
  if (mask & 4) out.push(isUke ? "M" : "m");
  if (mask & 8) out.push(isUke ? "A" : "a");
  return out;
}

export function renderRightHandTimelineHtml(pat: LibPatternDef, activeStep: number, isUke: boolean, focus = false): string {
  const beatLabel = (idx: number): string => {
    if (pat.compound_6_8) return String(idx + 1);
    const sub = Math.max(1, pat.subdivision);
    const beat = Math.floor(idx / sub) + 1;
    const rem = idx % sub;
    if (sub === 2) return rem === 0 ? String(beat) : "&";
    if (sub === 3) return rem === 0 ? String(beat) : rem === 1 ? "&" : "a";
    if (sub === 4) return ["", "e", "&", "a"][rem] || String(beat);
    return String(beat);
  };
  const slots = pat.steps.map((st, idx) => {
    const act = activeStep === idx;
    const acc = st.acc === 2 || st.acc === 3;
    const ft = fingerTokens(st.fm, isUke);
    const sub = st.tm === 1 ? "·B" : st.tm === 2 ? "·T" : "";
    let sym = "–";
    let cap = "Rest";
    if (st.a === 1) { sym = "~"; cap = "Tie"; }
    else if (st.a === 2) { sym = "↓"; cap = `D${sub}`; }
    else if (st.a === 3) { sym = "↑"; cap = `U${sub}`; }
    else if (st.a === 4) { sym = "×"; cap = "Mute"; }
    else if (st.a === 5) {
      sym = ft.join("+") || "p";
      cap = acc ? "Accent" : st.tm === 1 ? "Bass" : st.tm === 2 ? "Treble" : ft.length >= 2 ? "Pinch" : (st.fm & 1) ? "Bass" : "Pluck";
    }
    return `<div class="tonus-step-slot ${act ? "tonus-step-slot-active" : ""} ${acc ? "tonus-step-slot-accent" : ""} ${focus ? "tonus-step-slot-focus" : ""}">
      <span class="tonus-muted tonus-step-beat">${beatLabel(idx)}${acc ? ' <b class="tonus-accent-amber">&gt;</b>' : ""}</span>
      <strong class="tonus-step-glyph ${st.a === 4 ? "tonus-step-chuck" : ""}">${sym}</strong>
      <span class="tonus-step-cap">${cap}</span>
    </div>`;
  }).join("");
  const hasPick = pat.category === 1 || pat.steps.some((s) => s.a === 5);
  const activeMask = activeStep >= 0 && activeStep < pat.steps.length ? pat.steps[activeStep].fm : 0;
  const pillBar = hasPick
    ? `<div class="tonus-finger-strip"><span class="tonus-muted">${isUke ? "T-I-M-A" : "p-i-m-a"}</span>${[
        [1, isUke ? "T" : "p", "var(--tonus-finger-1)"],
        [2, isUke ? "I" : "i", "var(--tonus-finger-2)"],
        [4, isUke ? "M" : "m", "var(--tonus-finger-3)"],
        [8, isUke ? "A" : "a", "var(--tonus-finger-4)"],
      ].map(([bit, lbl, col]) => `<span class="tonus-finger-pill ${(activeMask & Number(bit)) ? "tonus-finger-pill-lit" : ""}" style="${(activeMask & Number(bit)) ? `background:${col};color:var(--tonus-on-accent);` : ""}">${lbl}</span>`).join("")}</div>`
    : "";
  return `<div class="tonus-rhythm-steps">${slots}</div>${pillBar}`;
}
