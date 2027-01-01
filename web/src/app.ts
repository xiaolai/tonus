import {
  CATEGORY_ORDER,
  DEFAULT_FAMILIES,
  MAX_CUSTOM_STRINGS,
  TuningFamilyDef,
  TuningPickerState,
  TuningPreset as CatalogTuningPreset,
  TuningStringDef as CatalogTuningStringDef,
  buildCustomTuningFromDraft,
  buildPresetChipGroups,
  buildTuningPickerDialogHtml,
  compactPresetBadge,
  createBlankCustomDraft,
  createDefaultPickerState,
  duplicatePresetIntoDraft,
  loadStoredCustomTunings,
  localizedPresetName,
  presetCategory,
  presetFamily,
  presetVariant,
  resolveDspInstrumentCode,
  saveStoredCustomTunings,
  variantsForFamily,
} from "./tuning_picker.js";
import {
  CAGED_NAMES,
  ChordCatFilter,
  ChordDisplayMode,
  ChordInstId,
  INST_OPEN_MIDIS,
  LibChordVoicing,
  PATTERN_GENRES,
  PATTERN_TITLES,
  QUALITY_NAMES,
  STYLE_NAMES,
  TrainerLiveFrame,
  TrainerMode,
  TrainerProgressData,
  WasmTheoryClient,
  chordSymbol,
  emptyTrainerFrame,
  encodeTrainerConfigBuffer,
  escHtml,
  initWasmTheoryClient,
  loadTrainerProgress,
  patternDifficultyLabel,
  patternDisplayTitle,
  patternGenreLabel,
  renderFretboardSvg,
  renderRightHandTimelineHtml,
  rootLabel,
  saveTrainerProgress,
} from "./trainer.js";

const SUPPORTED_LANGS: ReadonlyArray<readonly [LangCode, string]> = [
  ["en", "English"],
  ["zh", "简体中文"],
  ["zh-Hant", "繁體中文"],
  ["ja", "日本語"],
  ["ko", "한국어"],
  ["es", "Español"],
  ["fr", "Français"],
  ["de", "Deutsch"],
  ["it", "Italiano"],
  ["pt-BR", "Português (Brasil)"],
  ["ru", "Русский"],
  ["uk", "Українська"],
  ["pl", "Polski"],
  ["nl", "Nederlands"],
  ["sv", "Svenska"],
  ["tr", "Türkçe"],
  ["ar", "العربية"],
  ["he", "עברית"],
  ["hi", "हिन्दी"],
  ["id", "Bahasa Indonesia"],
  ["th", "ไทย"],
  ["vi", "Tiếng Việt"],
];

type LangCode =
  | "en" | "zh" | "zh-Hant" | "ja" | "ko" | "es" | "fr" | "de" | "it" | "pt-BR"
  | "ru" | "uk" | "pl" | "nl" | "sv" | "tr" | "ar" | "he" | "hi" | "id" | "th" | "vi";

const RTL_LANGS = new Set<LangCode>(["ar", "he"]);

function normalizeLangCode(raw: string | null | undefined): LangCode | null {
  if (!raw) return null;
  const lower = raw.trim().replace(/_/g, "-").toLowerCase();
  if (lower === "zh-hans" || lower === "zh-cn" || lower === "zh-sg" || lower === "zh-hans-cn" || lower === "zh-hans-sg") return "zh";
  if (lower === "zh-hant" || lower === "zh-tw" || lower === "zh-hk" || lower === "zh-mo" || lower === "zh-hant-tw" || lower === "zh-hant-hk" || lower === "zh-hant-mo") return "zh-Hant";
  if (lower === "pt" || lower === "pt-br") return "pt-BR";
  if (lower === "iw") return "he";
  if (lower === "in") return "id";
  const found = SUPPORTED_LANGS.find(([code]) => code.toLowerCase() === lower);
  return found ? found[0] : null;
}

type ThemeId = "emerald" | "amber" | "paper" | "cobalt";
type HeadstockStyle = "acoustic" | "electric" | "classical" | "minimal";
type TabId = "tuner" | "metronome" | "chords" | "rhythms" | "settings";

type LocalizedText = { zh?: string; en?: string; ja?: string; es?: string; [code: string]: string | undefined; };
type StringDef = CatalogTuningStringDef;
type TuningPreset = CatalogTuningPreset;
interface ChordBarre { fret: number; from_string: number; to_string: number; }
interface ChordDef { id: string; name: string; category: string; frets: number[]; base_fret: number; barre?: ChordBarre; tip: LocalizedText; }
interface RhythmStep { label: string; type: string; accent?: boolean; }
interface RhythmPattern { id: string; category: string; name: LocalizedText; subtitle: LocalizedText; time_sig_num: number; time_sig_den: number; bpm: number; steps: RhythmStep[]; }

const SHARPS = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
const FLATS = ["C", "Db", "D", "Eb", "E", "F", "Gb", "G", "Ab", "A", "Bb", "B"];
const TEMPERAMENTS = ["equal", "just", "pythagorean", "meantone", "sweetened"];

const state = {
  tab: "tuner" as TabId,
  lang: "en" as LangCode,
  theme: (typeof window !== "undefined" && window.matchMedia && window.matchMedia("(prefers-color-scheme: light)").matches ? "paper" : "emerald") as ThemeId,
  headstock: "acoustic" as HeadstockStyle,
  leftHanded: false,
  material: "steel" as "steel" | "nylon",
  a4Hz: 440,
  toleranceCents: 4,
  temperament: "equal",
  accidental: "auto" as "auto" | "sharps" | "flats",
  soundEnabled: true,
  hapticsEnabled: true,
  chimeBlankMs: 900,
  presetId: "guitar-standard",
  selectedStringIdx: 0,
  autoMode: true,
  tunerCapo: -2, // -2 legacy, -1 listening, 0..12 confirmed. Separate from the chord viewer.
  capoRevision: 0,
  frameRevision: 0,
  stringCents: [] as (number | null)[],
  hasChorda: true,
  tunedStrings: new Set<string>(),
  micActive: false,
  wasmReady: false,
  signalState: 0,
  direction: 0,
  frequencyHz: 0,
  targetHz: 0,
  cents: 0,
  rms: 0,
  db: -80,
  detectedMidi: 0,
  matchedStringIdx: -1,
  decayFrozen: false,
  lockBurstKey: 0,
  prevInTune: false,
  pegPulseId: null as string | null,
  pegPulseKey: 0,
  selfTesting: false,
  fixtureLocked: false,
  trail: [] as Array<{ cents: number; inTune: boolean; time: number }>,
  bpm: 100,
  sigNum: 4,
  sigDen: 4,
  compound68: false,
  swingBps: 5000,
  trainerEnabled: false,
  trainerTargetBpm: 140,
  metroRunning: false,
  metroBeatIndex: 0,
  metroBarCount: 1,
  chordCategory: "all",
  capoFret: 0,
  capoViewMode: "shape" as "shape" | "sounding",
  metroVoice: 0,
  metroVolume: 0.7,
  tapTimestamps: [] as number[],
  progPickerOpen: false,
  selectedChordId: "C",
  rhythmCategory: "all",
  selectedRhythmId: "folk-island",
  rhythmPlaying: false,
  rhythmActiveStep: -1,
  chordInst: 0 as ChordInstId,
  chordRoot: 0,
  chordQuality: 0,
  chordBass: -1,
  chordCat: "all" as ChordCatFilter,
  chordDisplay: "fingers" as ChordDisplayMode,
  chordVoicingIdx: 0,
  trainerMode: "demo" as TrainerMode,
  trainerFilter: "all",
  trainerGenre: -1,
  patternIndex: 1,
  progressionId: "pop-1564",
  useProgression: true,
  trainerKey: 0,
  trainerBpm: 96,
  trainerSpeedPct: 100,
  trainerBeatsPerChord: 4,
  trainerCountInBars: 1,
  trainerClickMix: 1,
  trainerSingleBar: false,
  trainerRamp: false,
  trainerRampTarget: 120,
  trainerMicCheck: false,
  trainerMicNotice: "",
  trainerPlaying: false,
  trainerPaused: false,
  inspectedChordSlot: null as number | null,
  trainerFrame: emptyTrainerFrame() as TrainerLiveFrame,
  trainerProgress: loadTrainerProgress() as TrainerProgressData,
  trainerCustomSlots: [[0, 0], [7, 0], [9, 1], [5, 0]] as Array<[number, number]>,
  trainerActivePresetId: "",
  trainerActiveStepId: "",
};

let families: TuningFamilyDef[] = DEFAULT_FAMILIES;
let presets: TuningPreset[] = [];
let customPresets: TuningPreset[] = [];
const pickerState: TuningPickerState = createDefaultPickerState();
let chords: ChordDef[] = [];
let rhythms: RhythmPattern[] = [];
let theory: WasmTheoryClient | null | undefined;
let i18n: Partial<Record<LangCode, Record<string, any>>> = {};
let audioCtx: AudioContext | null = null;
let workletNode: AudioWorkletNode | null = null;
let micStream: MediaStream | null = null;
let micSourceNode: MediaStreamAudioSourceNode | null = null;
let micTrackCleanup: Array<() => void> = [];
let micStartPromise: Promise<boolean> | null = null;
let micStopPromise: Promise<void> | null = null;
let micSessionEpoch = 0;
let trainerOwnsMic = false;
let trainerEpoch = 0;

let metroTimer: number | null = null;
let lastTrainerRenderMs = 0;
let prevMetroBeat = -1;
let lastHeadstockSig = "";

function esc(value: string): string {
  return value.replace(/[&<>"']/g, (ch) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", "\"": "&quot;", "'": "&#39;" }[ch] || ch));
}

function stopVisualTimers(): void {
  if (metroTimer !== null && typeof window !== "undefined" && typeof window.clearInterval === "function") {
    window.clearInterval(metroTimer);
  }
  metroTimer = null;
}

function clearTunerReadings(): void {
  if (state.fixtureLocked || state.selfTesting) return;
  state.signalState = 0;
  state.direction = 0;
  state.frequencyHz = 0;
  state.targetHz = 0;
  state.cents = 0;
  state.rms = 0;
  state.db = -80;
  state.detectedMidi = 0;
  state.matchedStringIdx = -1;
  state.decayFrozen = false;
  state.prevInTune = false;
  state.trail = [];
}

function pushMetroConfig(): void {
  const isCompound68 = state.sigNum === 6 && state.sigDen === 8 && state.compound68;
  const subdivision = state.swingBps > 5000 && !isCompound68 ? 2 : 1;
  workletNode?.port.postMessage({
    type: "metroConfig",
    bpmMilli: Math.round(state.bpm * 1000),
    timeSigNum: state.sigNum,
    timeSigDen: state.sigDen,
    compound68: state.compound68,
    bpmRef: isCompound68 ? 1 : 0,
    subdivision,
    voice: state.metroVoice,
    swingBps: state.swingBps,
    trainerEnabled: state.trainerEnabled,
    trainerBarsPerStep: 4,
    trainerTargetBpmMilli: Math.round(state.trainerTargetBpm * 1000),
    trainerStepBpmMilli: 4000,
  });
}

function syncMetroVisualTimer(): void {
  stopVisualTimers();
  if (!state.metroRunning) return;
  // When the AudioWorklet is active, incoming `frame` messages drive metroBeatIndex directly.
  if (workletNode && state.wasmReady) return;
  if (typeof window === "undefined" || typeof window.setInterval !== "function") return;
  const beats = state.sigNum === 6 && state.sigDen === 8 && state.compound68 ? 2 : state.sigNum;
  const intervalMs = Math.max(120, Math.round(60000 / Math.max(20, state.bpm)));
  metroTimer = window.setInterval(() => {
    state.metroBeatIndex = (state.metroBeatIndex + 1) % beats;
    if (state.metroBeatIndex === 0) state.metroBarCount += 1;
    if (state.tab === "metronome") renderMetroFrameDom();
  }, intervalMs);
}

function activeTrainerSlots(): Array<{ symbol: string; roman: string; voicing: LibChordVoicing; beats: number }> {
  if (!theory) return [];
  const flats = state.accidental === "flats";
  if (state.trainerMode === "patternDrill" || (!state.useProgression && state.trainerMode === "demo")) {
    const vs = theory.queryChords(state.chordInst, state.chordRoot, state.chordQuality, state.chordBass);
    const v = vs[Math.min(state.chordVoicingIdx, Math.max(0, vs.length - 1))] || vs[0];
    return v ? [{ symbol: chordSymbol(v.root, v.q, v.bass, flats), roman: "I", voicing: v, beats: 0 }] : [];
  }
  if (state.trainerMode === "chordDrill") {
    return state.trainerCustomSlots.map(([r, q]) => {
      const v = theory!.queryChords(state.chordInst, r, q, -1)[0];
      return v ? { symbol: chordSymbol(r, q, -1, flats), roman: "", voicing: v, beats: 0 } : null;
    }).filter((x): x is { symbol: string; roman: string; voicing: LibChordVoicing; beats: number } => x !== null);
  }
  const prog = theory.progressions.find((p) => p.id === state.progressionId) || theory.progressions[0];
  if (!prog) return [];
  return prog.chords.map((c) => {
    const r = (state.trainerKey + c.semi_offset) % 12;
    const v = theory!.queryChords(state.chordInst, r, c.quality, -1)[0];
    return v ? { symbol: chordSymbol(r, c.quality, -1, flats), roman: c.roman, voicing: v, beats: c.beats || 0 } : null;
  }).filter((x): x is { symbol: string; roman: string; voicing: LibChordVoicing; beats: number } => x !== null);
}

function pushTrainerConfigToWorklet(): void {
  if (!workletNode || !theory) return;
  const slots = activeTrainerSlots().map((s) => ({ ...s.voicing, beats: s.beats }));
  if (!slots.length) return;
  const pat = theory.patterns[state.patternIndex] || theory.patterns[0];
  const modeCode = state.trainerMode === "chordDrill" ? 3 : (state.trainerMode === "patternDrill" && state.trainerSingleBar ? 2 : 1);
  const buffer = encodeTrainerConfigBuffer({
    mode: modeCode,
    patternIndex: state.patternIndex,
    beatsPerChord: state.trainerBeatsPerChord,
    countInBars: state.trainerMode === "chordDrill" ? state.trainerCountInBars : 0,
    speedPct: state.trainerMode === "patternDrill" ? state.trainerSpeedPct : 100,
    clickMix: state.trainerClickMix,
    material: state.material === "nylon" ? 1 : 0,
    micCheckEnabled: state.trainerMode === "chordDrill" && state.trainerMicCheck && state.micActive,
    baseBpmMilli: Math.round(state.trainerBpm * 1000),
    rampEnabled: state.trainerMode === "chordDrill" && state.trainerRamp,
    rampBarsPerStep: 4,
    rampTargetBpmMilli: Math.round(state.trainerRampTarget * 1000),
    rampStepBpmMilli: 4000,
    swingBps: pat?.swing_bps || 5000,
    slots,
  });
  workletNode.port.postMessage({ type: "trainerConfigure", buffer }, [buffer]);
}

async function stopTrainerPlayback(): Promise<void> {
  trainerEpoch++;
  if (!state.trainerPlaying && !state.trainerPaused && !trainerOwnsMic) return;
  state.trainerPlaying = false;
  state.trainerFrame = emptyTrainerFrame();
  state.trainerPaused = false;
  state.inspectedChordSlot = null;
  state.rhythmPlaying = false;
  workletNode?.port.postMessage({ type: "trainerTransport", cmd: 1 });
  if (trainerOwnsMic) await stopMicCapture();
  else render();
}

async function pauseTrainerPlayback(): Promise<void> {
  if (!state.trainerPlaying || state.trainerPaused) return;
  state.trainerPaused = true;
  state.rhythmPlaying = false;
  state.trainerFrame = { ...state.trainerFrame, paused: true, stringPulseQ8: [0, 0, 0, 0, 0, 0, 0, 0] };
  workletNode?.port.postMessage({ type: "trainerTransport", cmd: 3 });
  render();
}

async function resumeTrainerPlayback(): Promise<void> {
  if (!state.trainerPlaying || !state.trainerPaused) return;
  state.trainerPaused = false;
  state.inspectedChordSlot = null;
  state.rhythmPlaying = true;
  state.trainerFrame = { ...state.trainerFrame, paused: false };
  workletNode?.port.postMessage({ type: "trainerTransport", cmd: 4 });
  render();
}

async function startOrStopTrainer(): Promise<void> {
  if (state.trainerPlaying) {
    if (state.trainerMode === "demo") {
      if (state.trainerPaused) await resumeTrainerPlayback();
      else await pauseTrainerPlayback();
      return;
    }
    await stopTrainerPlayback();
    return;
  }
  const epoch = ++trainerEpoch;
  state.trainerMicNotice = "";
  if (state.trainerMode === "chordDrill" && state.trainerMicCheck && !state.micActive) {
    const micOk = await ensureMicCapture(true);
    if (epoch !== trainerEpoch) return;
    if (!micOk && state.trainerMicCheck) {
      state.trainerMicCheck = false;
      state.trainerMicNotice = t("practice", "micUnavailable", "Microphone unavailable — audio demo still works");
    }
  }
  let node: AudioWorkletNode | null = null;
  try {
    node = await ensureSynthWorklet();
  } catch (err) {
    console.error("Trainer worklet start failed", err);
    return;
  }
  if (!node || epoch !== trainerEpoch) return;
  state.trainerPlaying = true;
  state.trainerPaused = false;
  state.inspectedChordSlot = null;
  state.rhythmPlaying = true;
  pushTrainerConfigToWorklet();
  node.port.postMessage({ type: "trainerTransport", cmd: 0 });
  render();
}

async function setTrainerMicCheck(enabled: boolean): Promise<void> {
  state.trainerMicNotice = "";
  state.trainerMicCheck = enabled;
  if (!enabled && trainerOwnsMic) await stopMicCapture();
  if (enabled && state.trainerPlaying && !state.micActive) {
    const epoch = trainerEpoch;
    render();
    const ok = await ensureMicCapture(true);
    if (epoch !== trainerEpoch || !state.trainerMicCheck) return;
    if (!ok) {
      state.trainerMicCheck = false;
      state.trainerMicNotice = t("practice", "micUnavailable", "Microphone unavailable — audio demo still works");
    }
  }
  if (state.trainerPlaying) pushTrainerConfigToWorklet();
  render();
}

function auditionLibVoicing(v: LibChordVoicing, direction = 0, spreadMs = 18, capoOffset = 0): void {
  void ensureSynthWorklet().then((node) => {
    if (!node) return;
    const open = INST_OPEN_MIDIS[(v.inst as ChordInstId) || 0] || INST_OPEN_MIDIS[0];
    const midis = v.f.map((fr, i) => (fr >= 0 ? open[i] + fr + capoOffset : -1)).filter((m) => m >= 0);
    if (!midis.length) return;
    node.port.postMessage({
      type: "chord",
      midis,
      direction,
      velocity: direction >= 2 ? 0.78 : 0.88,
      spreadMs,
      material: state.material === "nylon" ? 1 : 0,
      dampPrev: true,
    });
  }).catch((err) => console.error("Chord audition failed", err));
}

function pluckLibString(v: LibChordVoicing, sIdx: number, capoOffset = 0): void {
  const fr = v.f[sIdx] ?? -1;
  if (fr < 0) return;
  const open = INST_OPEN_MIDIS[(v.inst as ChordInstId) || 0] || INST_OPEN_MIDIS[0];
  const midi = open[sIdx] + fr + capoOffset;
  void ensureSynthWorklet().then((node) => {
    if (!node) return;
    node.port.postMessage({ type: "stringPluck", midi, stringIndex: sIdx, velocity: 0.86, material: state.material === "nylon" ? 1 : 0 });
  }).catch((err) => console.error("String pluck failed", err));
}

function loc(obj: LocalizedText | undefined, fallback: string): string {
  if (!obj) return fallback;
  return obj[state.lang] || obj.en || fallback;
}

function t(section: string, key: string, fallback: string): string {
  const dict = i18n[state.lang] || i18n.en;
  return (dict && dict[section] && dict[section][key]) || fallback;
}

function spell(midi: number): string {
  const preset = currentPreset();
  const pc = ((midi % 12) + 12) % 12;
  const useFlats = state.accidental === "flats" || (state.accidental === "auto" && preset?.accidental_context === "flats");
  return useFlats ? FLATS[pc] : SHARPS[pc];
}

function allPresets(): TuningPreset[] {
  return [...presets, ...customPresets];
}

function currentPreset(): TuningPreset | undefined {
  return allPresets().find((p) => p.id === state.presetId) || presets[0];
}

function cssVar(name: string): string {
  return getComputedStyle(document.documentElement).getPropertyValue(name).trim();
}

const GAUGE_INNER_CENTS = 50;
const GAUGE_INNER_ARC_FRAC = 0.70;
const GAUGE_OUTER_CENTS = 230;

function needleNorm(cents: number, hasSignal = true): number {
  if (!hasSignal || !Number.isFinite(cents)) return 0;
  const sign = cents < 0 ? -1 : 1;
  const absC = Math.abs(cents);
  if (absC <= GAUGE_INNER_CENTS) {
    return sign * (absC / GAUGE_INNER_CENTS) * GAUGE_INNER_ARC_FRAC;
  }
  const t = Math.min(1, (absC - GAUGE_INNER_CENTS) / (GAUGE_OUTER_CENTS - GAUGE_INNER_CENTS));
  const smoothOuter = t * (2 - t);
  return sign * (GAUGE_INNER_ARC_FRAC + (1 - GAUGE_INNER_ARC_FRAC) * smoothOuter);
}

function needleAngleDeg(cents: number, hasSignal = true, maxAngle = 54): number {
  return needleNorm(cents, hasSignal) * maxAngle;
}

function parseColorRgb(raw: string): [number, number, number] {
  const s = raw.trim();
  if (s.startsWith("#")) {
    const h = s.slice(1);
    if (h.length === 6) {
      return [parseInt(h.slice(0, 2), 16), parseInt(h.slice(2, 4), 16), parseInt(h.slice(4, 6), 16)];
    }
    if (h.length === 3) {
      return [parseInt(h[0] + h[0], 16), parseInt(h[1] + h[1], 16), parseInt(h[2] + h[2], 16)];
    }
  }
  const m = s.match(/rgba?\((\d+)[,\s]+(\d+)[,\s]+(\d+)/);
  if (m) return [Number(m[1]), Number(m[2]), Number(m[3])];
  return [52, 211, 153];
}

function lerpColorCss(a: [number, number, number], b: [number, number, number], t: number): string {
  const u = Math.max(0, Math.min(1, t));
  const r = Math.round(a[0] + (b[0] - a[0]) * u);
  const g = Math.round(a[1] + (b[1] - a[1]) * u);
  const bl = Math.round(a[2] + (b[2] - a[2]) * u);
  return `rgb(${r}, ${g}, ${bl})`;
}

function pitchColorCss(cents: number, toleranceCents: number, inTune: boolean): string {
  const accent = cssVar("--tonus-accent-bright");
  const absC = Number.isFinite(cents) ? Math.abs(cents) : 0;
  if (inTune || absC <= toleranceCents || !accent) return accent || "var(--tonus-accent-bright)";
  const greenRgb = parseColorRgb(accent);
  const limeRgb = parseColorRgb(cssVar("--tonus-pitch-lime"));
  const amberRgb = parseColorRgb(cssVar("--tonus-flat"));
  const coralRgb = parseColorRgb(cssVar("--tonus-pitch-coral"));
  const d = Math.max(0, absC - Math.max(0, toleranceCents));
  if (d < 14) return lerpColorCss(greenRgb, limeRgb, d / 14);
  if (d < 36) return lerpColorCss(limeRgb, amberRgb, (d - 14) / 22);
  return lerpColorCss(amberRgb, coralRgb, Math.min(1, (d - 36) / 54));
}

function applyQueryParams(): void {
  const qs = new URLSearchParams(window.location.search);
  const tab = qs.get("tab") as TabId | null;
  if (tab && ["tuner", "metronome", "chords", "rhythms", "settings"].includes(tab)) state.tab = tab;
  const th = qs.get("theme") as ThemeId | null;
  if (th && ["emerald", "amber", "paper", "cobalt"].includes(th)) state.theme = th;
  const lg = normalizeLangCode(qs.get("lang"));
  if (lg) state.lang = lg;
  const hs = qs.get("headstock") as HeadstockStyle | null;
  if (hs && ["acoustic", "electric", "classical", "minimal"].includes(hs)) state.headstock = hs;
  const pr = qs.get("preset");
  if (pr) state.presetId = pr;
  if (qs.get("leftHanded") === "1" || qs.get("leftHanded") === "true") state.leftHanded = true;

  const fx = qs.get("fixture");
  if (!fx) return;
  const now = performance.now();
  if (fx === "active_pitch_lock") {
    state.fixtureLocked = true;
    state.tab = "tuner";
    state.tunedStrings = new Set(["E2", "A2"]);
    state.selectedStringIdx = 2;
    state.signalState = 5;
    state.direction = 3;
    state.frequencyHz = 146.832;
    state.targetHz = 146.832;
    state.cents = 0.4;
    state.rms = 0.24;
    state.db = -12.4;
    state.detectedMidi = 50;
    state.matchedStringIdx = 2;
    state.lockBurstKey = 1;
    state.prevInTune = true;
    state.trail = Array.from({ length: 32 }, (_, i) => {
      const c = i > 22 ? 0.35 : (22 - i) * -0.95 * Math.cos(i * 0.35);
      return { cents: c, inTune: Math.abs(c) <= state.toleranceCents, time: now - (31 - i) * 55 };
    });
  } else if (fx === "active_pitch_flat") {
    state.fixtureLocked = true;
    state.tab = "tuner";
    state.tunedStrings = new Set(["E2"]);
    state.selectedStringIdx = 1;
    state.signalState = 5;
    state.direction = 1;
    state.frequencyHz = 108.45;
    state.targetHz = 110.0;
    state.cents = -24.6;
    state.rms = 0.19;
    state.db = -15.2;
    state.detectedMidi = 45;
    state.matchedStringIdx = 1;
    state.trail = Array.from({ length: 28 }, (_, i) => ({
      cents: -24.6 - (27 - i) * 0.45 * Math.sin(i * 0.4),
      inTune: false,
      time: now - (27 - i) * 60,
    }));
  } else if (fx === "active_pitch_sharp") {
    state.fixtureLocked = true;
    state.tab = "tuner";
    state.tunedStrings = new Set(["E2", "A2", "D3"]);
    state.selectedStringIdx = 3;
    state.signalState = 5;
    state.direction = 2;
    state.frequencyHz = 198.48;
    state.targetHz = 196.0;
    state.cents = 21.8;
    state.rms = 0.21;
    state.db = -13.8;
    state.detectedMidi = 55;
    state.matchedStringIdx = 3;
    state.trail = Array.from({ length: 28 }, (_, i) => ({
      cents: 21.8 + (27 - i) * 0.35 * Math.sin(i * 0.45),
      inTune: false,
      time: now - (27 - i) * 60,
    }));
  } else if (fx === "bass_b0_lock") {
    state.fixtureLocked = true;
    state.tab = "tuner";
    state.presetId = "bass-5-standard";
    state.headstock = "electric";
    state.selectedStringIdx = 0;
    state.signalState = 5;
    state.direction = 3;
    state.frequencyHz = 30.868;
    state.targetHz = 30.868;
    state.cents = -0.3;
    state.rms = 0.19;
    state.db = -14.1;
    state.detectedMidi = 23;
    state.matchedStringIdx = 0;
    state.lockBurstKey = 1;
    state.prevInTune = true;
    state.trail = Array.from({ length: 28 }, (_, i) => {
      const c = i > 20 ? -0.3 : (i - 20) * 0.65;
      return { cents: c, inTune: Math.abs(c) <= state.toleranceCents, time: now - (27 - i) * 55 };
    });
  } else if (fx === "metronome_mid_beat_trainer_on") {
    state.tab = "metronome";
    state.sigNum = 6;
    state.sigDen = 8;
    state.compound68 = true;
    state.bpm = 72;
    state.swingBps = 5800;
    state.trainerEnabled = true;
    state.trainerTargetBpm = 112;
    state.metroRunning = true;
    state.metroBeatIndex = 1;
    state.metroBarCount = 7;
  } else if (fx === "chord_capo_base_fret") {
    state.tab = "chords";
    state.capoFret = 2;
    state.selectedChordId = "Bm";
  } else if (fx === "rhythm_playback") {
    state.tab = "rhythms";
    state.selectedRhythmId = "folk-island";
    state.rhythmPlaying = true;
    state.rhythmActiveStep = 3;
  } else if (fx === "chords_guitar_voicings") {
    state.fixtureLocked = true;
    state.tab = "chords";
    state.chordInst = 0;
    state.chordRoot = 0;
    state.chordQuality = 0;
    state.chordDisplay = "both";
  } else if (fx === "chords_ukulele_high_g") {
    state.fixtureLocked = true;
    state.tab = "chords";
    state.chordInst = 1;
    state.chordCat = "slash";
    state.chordRoot = 0;
    state.chordQuality = 0;
    state.chordBass = 4;
    state.chordDisplay = "both";
  } else if (fx === "trainer_demo_active") {
    state.fixtureLocked = true;
    state.tab = "rhythms";
    state.trainerMode = "demo";
    state.chordInst = 0;
    state.progressionId = "pop-1564";
    state.patternIndex = 14;
    state.trainerPlaying = true;
    state.trainerFrame = {
      ...emptyTrainerFrame(),
      playing: true, activeChordSlot: 0, nextChordSlot: 1, beatsUntilChange: 2,
      activeFingerMask: 0x05, activeAction: 5, activeStep: 2, practiceBar: 3, currentBpmMilli: 92000,
      stringPulseQ8: [20, 220, 80, 140, 240, 60, 0, 0],
    };
  } else if (fx === "trainer_chord_drill") {
    state.fixtureLocked = true;
    state.tab = "rhythms";
    state.trainerMode = "chordDrill";
    state.trainerRamp = true;
    state.trainerRampTarget = 112;
    state.trainerMicCheck = true;
    state.trainerPlaying = true;
    state.trainerFrame = {
      ...emptyTrainerFrame(),
      playing: true, activeChordSlot: 1, nextChordSlot: 2, beatsUntilChange: 2,
      activeStep: 4, micMatchScoreQ8: 204, practiceBar: 5, currentBpmMilli: 88000,
      stringPulseQ8: [210, 180, 160, 150, 130, 190, 0, 0],
    };
  } else if (fx === "trainer_pattern_drill_slow") {
    state.fixtureLocked = true;
    state.tab = "rhythms";
    state.trainerMode = "patternDrill";
    state.patternIndex = 2;
    state.chordInst = 1;
    state.trainerSpeedPct = 70;
    state.trainerSingleBar = true;
    state.trainerClickMix = 2;
    state.trainerPlaying = true;
    state.trainerFrame = {
      ...emptyTrainerFrame(),
      playing: true, activeAction: 4, activeStep: 2, practiceBar: 2, currentBpmMilli: 70000,
    };
  } else if (fx === "trainer_presets_progress") {
    state.fixtureLocked = true;
    state.tab = "rhythms";
    state.trainerMode = "presets";
    state.leftHanded = true;
    state.trainerProgress = {
      preset_progress: {
        "beginner-open-guitar": { completed_steps: ["g-open-1", "g-open-2"], best_bpm: 84, last_practiced_unix_s: 1766000000, mastery_pct: 67 },
        "ukulele-beginner-open": { completed_steps: ["u-open-1"], best_bpm: 82, last_practiced_unix_s: 1766000000, mastery_pct: 50 },
      },
      pattern_best_bpm: {}, chord_pair_best_bpm: {}, streak_days: 5, last_session_day: "2026-12-22", total_practice_s: 2400,
    };
  } else if (fx === "settings_toggles_on") {
    state.tab = "settings";
    state.theme = "amber";
    state.headstock = "classical";
    state.temperament = "sweetened";
    state.leftHanded = true;
    state.soundEnabled = true;
    state.hapticsEnabled = true;
    state.trainerEnabled = true;
  }
}

async function loadData(): Promise<void> {
  const [tDoc, cDoc, rDoc, enDoc] = await Promise.all([
    fetch("./public/contracts/tunings_seed.json").then((r) => r.json()),
    fetch("./public/contracts/chords_seed.json").then((r) => r.json()),
    fetch("./public/contracts/rhythms_seed.json").then((r) => r.json()),
    fetch("./public/contracts/i18n/en.json").then((r) => r.json()),
  ]);
  const optionalLocales = SUPPORTED_LANGS.filter(([code]) => code !== "en");
  const settledLocales = await Promise.allSettled(
    optionalLocales.map(([code]) =>
      fetch(`./public/contracts/i18n/${code}.json`).then((r) => {
        if (!r.ok) throw new Error(`HTTP ${r.status}`);
        return r.json();
      })
    )
  );
  families = Array.isArray(tDoc.families) && tDoc.families.length > 0 ? tDoc.families : DEFAULT_FAMILIES;
  presets = tDoc.presets || [];
  customPresets = loadStoredCustomTunings(presets);
  chords = cDoc.chords || [];
  rhythms = rDoc.patterns || [];
  const nextI18n: Partial<Record<LangCode, Record<string, any>>> = { en: enDoc || {} };
  optionalLocales.forEach(([code], idx) => {
    const res = settledLocales[idx];
    if (res.status === "fulfilled" && res.value && typeof res.value === "object") {
      nextI18n[code] = res.value;
    } else if (res.status === "rejected") {
      console.warn(`Failed to load locale ${code}:`, res.reason);
    }
  });
  i18n = nextI18n;
  theory = await initWasmTheoryClient();
}

let workletReadyPromise: Promise<AudioWorkletNode | null> | null = null;
let loadedBanks = false;

function audioNotice(message: string): void {
  let notice = document.getElementById("mic-error");
  if (!notice && message) {
    notice = document.createElement("p");
    notice.id = "mic-error";
    notice.setAttribute("role", "alert");
    document.getElementById("app-main")!.before(notice);
  }
  if (notice) {
    notice.textContent = message;
    notice.hidden = !message;
  }
}

async function ensureSynthWorklet(): Promise<AudioWorkletNode | null> {
  if (workletNode && state.wasmReady) {
    if (audioCtx && audioCtx.state === "suspended") {
      await audioCtx.resume().catch(() => {});
    }
    return workletNode;
  }
  if (workletReadyPromise) {
    return workletReadyPromise;
  }
  workletReadyPromise = (async () => {
    let localCtx: AudioContext | null = null;
    let localNode: AudioWorkletNode | null = null;
    try {
      localCtx = new AudioContext({ latencyHint: "interactive" });
      if (localCtx.state === "suspended") {
        await localCtx.resume();
      }
      const wasmBytes = await fetch("./public/tonus_core.wasm").then((r) => r.arrayBuffer());
      await localCtx.audioWorklet.addModule("./worklet/tonus-audio-processor.js?frame=2");
      localNode = new AudioWorkletNode(localCtx, "tonus-processor", {
        numberOfInputs: 1,
        numberOfOutputs: 1,
        outputChannelCount: [2],
        processorOptions: { wasmBytes },
      });
      const readyNode = localNode;
      const readyCtx = localCtx;
      const readyWait = new Promise<void>((resolve, reject) => {
        readyNode.onprocessorerror = () => reject(new Error("AudioWorklet processor failed to start"));
        readyNode.port.onmessage = (ev) => {
          const d = ev.data;
          if (d.type === "ready") {
            audioCtx = readyCtx;
            workletNode = readyNode;
            state.wasmReady = true;
            audioNotice("");
            state.hasChorda = Boolean(d.hasStringCents);
            if (!state.hasChorda) {
              state.tunerCapo = -2;
              state.capoRevision = 0;
            }
            pushWorkletConfig();
            syncMetroVisualTimer();
            if (!loadedBanks) {
              loadedBanks = true;
              void loadSampleBanksIntoWorklet(readyNode);
            }
            resolve();
          } else if (d.type === "frame") {
            const beatIdx = Number(d.metroBeatIndex ?? 0);
            if (state.metroRunning && prevMetroBeat > 0 && beatIdx === 0 && beatIdx !== prevMetroBeat) {
              state.metroBarCount += 1;
            }
            prevMetroBeat = beatIdx;
            state.metroBeatIndex = beatIdx;

            // Ignore queued frames from an earlier scan, tuning or microphone session.
            const current = !trainerOwnsMic && d.frameRevision === state.frameRevision;
            const capoChanged = current && state.micActive && state.tunerCapo !== -2 && d.tunerCapo !== state.tunerCapo;
            if (capoChanged) {
              state.tunerCapo = d.tunerCapo;
              clearTunerReadings();
              state.pegPulseId = null;
              state.stringCents = [];
              state.tunedStrings.clear();
            }
            if (current && (state.micActive || state.selfTesting || state.fixtureLocked)) {
              state.rms = Number(d.rms || 0);
              state.db = state.rms > 1e-4 ? 20 * Math.log10(state.rms) : -80;
            }
            if (current && state.tunerCapo !== -1 && (state.micActive || state.selfTesting || state.fixtureLocked)) {
              state.signalState = d.signalState;
              state.direction = d.direction;
              state.frequencyHz = d.frequencyHz;
              state.targetHz = d.targetFrequencyHz;
              state.cents = d.cents;
              state.detectedMidi = d.detectedMidi;
              state.matchedStringIdx = d.matchedStringIndex;
              state.decayFrozen = Boolean(d.decayFrozen);
              if (d.inTune && !state.prevInTune) state.lockBurstKey += 1;
              if (state.tunerCapo >= 0) {
                state.stringCents = d.stringCents;
                // Chorda's settled readings are historical. For the active string
                // the gauge, grid and tuned count share the same live decision.
                currentPreset()?.strings.forEach((s, i) => {
                  const { tuned } = stringReading(i);
                  if (tuned !== state.tunedStrings.has(s.id)) lastHeadstockSig = "";
                  if (tuned) state.tunedStrings.add(s.id);
                  else state.tunedStrings.delete(s.id);
                });
              }
              if (state.tunerCapo === -2 && d.signalState === 5 && d.frequencyHz > 0 && !d.micBlankActive) {
                const sd = currentPreset()?.strings[d.matchedStringIndex];
                if (sd && d.inTune) state.tunedStrings.add(sd.id);
                else if (sd && (d.direction === 1 || d.direction === 2)) state.tunedStrings.delete(sd.id);
              }
              state.prevInTune = Boolean(d.inTune);
              if (d.signalState === 5 && d.frequencyHz > 0) {
                const now = performance.now();
                spectrumPhase = now * 0.001;
                state.trail.push({ cents: d.cents, inTune: Boolean(d.inTune), time: now });
                state.trail = state.trail.filter((pt) => now - pt.time <= 2200).slice(-120);
              }
            }

            if (capoChanged && state.tab === "tuner") render();
            if (d.trainer && state.trainerPlaying && !state.fixtureLocked) {
              const pausedNow = state.trainerPaused || Boolean(d.trainer.paused);
              state.trainerFrame = pausedNow
                ? { ...d.trainer, paused: true, stringPulseQ8: [0, 0, 0, 0, 0, 0, 0, 0] }
                : d.trainer;
              if (d.trainer.playing && !pausedNow) {
                state.rhythmActiveStep = d.trainer.activeStep;
              }
              const nowMs = performance.now();
              if (state.tab === "rhythms" && d.trainer.playing && !pausedNow && nowMs - lastTrainerRenderMs >= 65 && !document.getElementById("speed-slider")?.matches(":active")) {
                lastTrainerRenderMs = nowMs;
                render();
              }
            }
            if (state.tab === "metronome" && state.metroRunning) {
              renderMetroFrameDom();
            }
            renderGaugeOnly();
          } else if (d.type === "error") {
            reject(new Error(d.message || "AudioWorklet WASM initialization failed"));
          }
        };
      });
      // Expose workletNode before connect() so synchronous/microtask test harnesses can observe it,
      // while cleaning it up cleanly below if readyWait rejects.
      audioCtx = readyCtx;
      workletNode = readyNode;
      readyNode.connect(readyCtx.destination);
      await readyWait;
      return readyNode;
    } catch (err) {
      try { (localNode as { disconnect?: () => void } | null)?.disconnect?.(); } catch { /* ignore */ }
      try { await localCtx?.close(); } catch { /* ignore */ }
      if (audioCtx === localCtx) audioCtx = null;
      if (workletNode === localNode) workletNode = null;
      state.wasmReady = false;
      audioNotice(state.lang.startsWith("zh") ? "无法启动音频，请检查网络和音频设备后重试。" : "Audio could not start. Check your connection and audio device, then retry.");
      loadedBanks = false;
      throw err;
    }
  })();
  try {
    return await workletReadyPromise;
  } finally {
    workletReadyPromise = null;
  }
}

async function loadSampleBanksIntoWorklet(node: AudioWorkletNode): Promise<void> {
  const specs: Array<[string, number]> = [
    ["./public/audio/steel_guitar.tnbank", 0],
    ["./public/audio/nylon_guitar.tnbank", 1],
  ];
  await Promise.all(specs.map(async ([url, material]) => {
    try {
      const resp = await fetch(url);
      if (!resp.ok) return;
      const bytes = await resp.arrayBuffer();
      node.port.postMessage({ type: "loadBank", material, bytes }, [bytes]);
    } catch {
      // Fallback waveguide remains active if sample bank fetch fails offline.
    }
  }));
}

function chordMidis(ch: ChordDef): number[] {
  const base = currentPreset()?.strings.map((s) => s.midi) || [40, 45, 50, 55, 59, 64];
  const out: number[] = [];
  for (let i = 0; i < ch.frets.length && i < base.length; i++) {
    if (ch.frets[i] >= 0) out.push(base[i] + ch.frets[i] + state.capoFret);
  }
  return out;
}

async function playChord(ch: ChordDef, direction = 0, velocity = 0.86, spreadMs = 20, dampPrev = true): Promise<void> {
  const node = await ensureSynthWorklet();
  if (!node) return;
  const midis = chordMidis(ch);
  if (!midis.length) return;
  node.port.postMessage({
    type: "chord",
    midis,
    direction,
    velocity,
    spreadMs,
    material: state.material === "nylon" ? 1 : 0,
    dampPrev,
  });
}

function detachMicTrackListeners(): void {
  const cleanups = micTrackCleanup;
  micTrackCleanup = [];
  for (const fn of cleanups) {
    try { fn(); } catch { /* ignore */ }
  }
}

function stopStreamTracks(stream: MediaStream | null): void {
  if (!stream) return;
  stream.getTracks().forEach((tr) => {
    try { tr.stop(); } catch { /* ignore */ }
  });
}

async function stopMicCapture(fromTrackEnded = false): Promise<void> {
  if (micStopPromise) {
    return micStopPromise;
  }
  micStopPromise = (async () => {
    micSessionEpoch += 1;
    trainerOwnsMic = false;
    detachMicTrackListeners();
    try { (micSourceNode as { disconnect?: () => void } | null)?.disconnect?.(); } catch { /* ignore */ }
    micSourceNode = null;
    stopStreamTracks(micStream);
    micStream = null;
    state.micActive = false;
    if (state.trainerMicCheck && (state.trainerPlaying || fromTrackEnded)) {
      state.trainerMicCheck = false;
      state.trainerMicNotice = t("practice", "micUnavailable", "Microphone unavailable — audio demo still works");
      if (state.trainerPlaying) {
        pushTrainerConfigToWorklet();
      }
    }
    clearTunerReadings();
    state.tunedStrings.clear();
    if (state.tunerCapo !== -2) configureTuner();
    syncMetroVisualTimer();
    render();
  })();
  try {
    await micStopPromise;
  } finally {
    micStopPromise = null;
  }
}

async function ensureMicCapture(forTrainer = false): Promise<boolean> {
  if (micStopPromise) {
    await micStopPromise;
  }
  if (state.micActive && micStream) {
    return true;
  }
  if (micStartPromise) {
    return micStartPromise;
  }
  trainerOwnsMic = forTrainer;
  micStartPromise = (async (): Promise<boolean> => {
    const epoch = ++micSessionEpoch;
    let node: AudioWorkletNode | null = null;
    try {
      node = await ensureSynthWorklet();
    } catch (err) {
      console.error("AudioWorklet start failed", err);
      state.micActive = false;
      render();
      return false;
    }
    if (!node || !audioCtx || !state.wasmReady || epoch !== micSessionEpoch) {
      state.micActive = false;
      render();
      return false;
    }
    let stream: MediaStream;
    try {
      stream = await navigator.mediaDevices.getUserMedia({
        audio: { echoCancellation: false, noiseSuppression: false, autoGainControl: false },
      });
    } catch (err) {
      if (epoch !== micSessionEpoch) return false;
      if (!forTrainer) audioNotice(state.lang.startsWith("zh") ? "请检查输入设备，并在浏览器的网站设置中允许使用麦克风，然后重试。" : "Check your input device and allow microphone access in your browser, then retry.");
      state.micActive = false;
      render();
      return false;
    }
    if (epoch !== micSessionEpoch || !audioCtx || !workletNode || !state.wasmReady) {
      stopStreamTracks(stream);
      state.micActive = false;
      render();
      return false;
    }
    let localSource: MediaStreamAudioSourceNode | null = null;
    try {
      localSource = audioCtx.createMediaStreamSource(stream);
      localSource.connect(node);
    } catch (err) {
      try { (localSource as { disconnect?: () => void } | null)?.disconnect?.(); } catch { /* ignore */ }
      stopStreamTracks(stream);
      state.micActive = false;
      console.error("Microphone source setup failed", err);
      audioNotice(state.lang.startsWith("zh") ? "无法连接麦克风，请检查输入设备。" : "Microphone unavailable. Check your input device.");
      render();
      return false;
    }
    detachMicTrackListeners();
    try { (micSourceNode as { disconnect?: () => void } | null)?.disconnect?.(); } catch { /* ignore */ }
    stopStreamTracks(micStream);
    micStream = stream;
    micSourceNode = localSource;

    const tracks = stream.getTracks();
    const handleTrackEnded = () => {
      if (micStream !== stream) return;
      const alive = stream.getTracks().some((tr) => tr.readyState !== "ended");
      if (!alive) {
        void stopMicCapture(true);
      }
    };
    tracks.forEach((tr) => {
      if (typeof tr.addEventListener === "function") {
        tr.addEventListener("ended", handleTrackEnded);
        micTrackCleanup.push(() => {
          if (typeof tr.removeEventListener === "function") {
            tr.removeEventListener("ended", handleTrackEnded);
          }
        });
      }
    });

    audioNotice("");
    state.micActive = true;
    if (state.tunerCapo !== -2) configureTuner();
    else pushWorkletConfig();
    state.trainerMicNotice = "";
    syncMetroVisualTimer();
    render();
    return true;
  })();
  try {
    return await micStartPromise;
  } finally {
    if (!state.micActive) trainerOwnsMic = false;
    micStartPromise = null;
  }
}

async function toggleMic(): Promise<void> {
  if (state.selfTesting || selfTestTimer !== null || selfTestCleanupTimer !== null) {
    stopSelfTestState();
  }
  if (micStopPromise) {
    await micStopPromise;
  }
  if (state.micActive) {
    await stopMicCapture();
    return;
  }
  await ensureMicCapture();
}

function tunerReferenceHz(midi: number): number | null {
  if (state.temperament === "equal") return state.a4Hz * 2 ** ((midi - 69) / 12);
  if (!theory?.midiToHz) return null;
  // The capo raises a tempered open string, not the temperament's next pitch class.
  const capo = Math.max(0, state.tunerCapo);
  return theory.midiToHz(midi - capo, state.a4Hz * 1000, TEMPERAMENTS.indexOf(state.temperament)) * 2 ** (capo / 12);
}

async function playReferenceTone(midi: number, preview = false): Promise<void> {
  // tonus_wasm_trigger_pluck accepts either MIDI (0–127) or millihertz.
  if (!preview && state.tunerCapo > 0 && state.temperament !== "equal") {
    const hz = tunerReferenceHz(midi);
    if (hz === null) {
      audioNotice(state.lang.startsWith("zh") ? "请刷新页面以播放参考音。" : "Reload the page to play the reference tone.");
      return;
    }
    midi = Math.round(hz * 1000);
  }
  try {
    const node = await ensureSynthWorklet();
    if (!node || !state.wasmReady) return;
    node.port.postMessage({ type: "pluck", midi, material: state.material === "nylon" ? 1 : 0 });
  } catch (err) {
    console.error("Reference tone failed", err);
  }
}

function supportsSmartTuning(preset: TuningPreset | undefined): boolean {
  return !!preset && ["guitar", "bass", "ukulele"].includes(preset.instrument)
    && preset.strings.length >= 3 && preset.strings.length <= 12
    && new Set(preset.strings.map((s) => s.midi)).size >= 3;
}

function configureTuner(smart = state.tunerCapo !== -2): void {
  state.tunedStrings.clear();
  if (smart || state.tunerCapo !== -2) {
    stopSelfTestState();
    state.stringCents = [];
    state.pegPulseId = null;
    state.autoMode = true;
    state.tunerCapo = smart && supportsSmartTuning(currentPreset()) ? -1 : -2;
    state.capoRevision++;
  }
  clearTunerReadings();
  pushWorkletConfig();
}

function pushWorkletConfig(): void {
  if (!workletNode) return;
  const preset = currentPreset();
  workletNode.port.postMessage({
    type: "config",
    // Discard queued frames without restarting Chorda on each peg selection.
    frameRevision: ++state.frameRevision,
    capoRevision: state.capoRevision,
    smartTuning: state.tunerCapo !== -2 && state.micActive && !trainerOwnsMic,
    a4MilliHz: Math.round(state.a4Hz * 1000),
    tolCentiCents: Math.round(state.toleranceCents * 100),
    chimeBlankMs: state.chimeBlankMs,
    noiseGateRms: 0.0040,
    manualStringIndex: state.autoMode ? -1 : state.selectedStringIdx,
    instrument: resolveDspInstrumentCode(preset),
    material: state.material === "nylon" ? 1 : 0,
    temperament: TEMPERAMENTS.indexOf(state.temperament),
    accidentalPref: state.accidental === "sharps" ? 1 : state.accidental === "flats" ? 2 : 0,
    soundEnabled: state.soundEnabled,
    routeIsSpeaker: true,
    stringMidis: (preset?.strings || []).map((s) => s.midi),
  });
}

interface PegPoint { postX: number; postY: number; knobX: number; knobY: number; }
interface HeadstockPhotoConfig {
  src: string;
  bg: string;
  layout: "3x3" | "6inline" | "4inline" | "2x2";
  smallDial?: boolean;
  left: PegPoint[];
  right: PegPoint[];
}

const HEADSTOCK_CONFIGS: Record<"acoustic" | "classical" | "minimal" | "electric" | "bass" | "ukulele", HeadstockPhotoConfig> = {
  acoustic: {
    src: "./public/headstocks/headstock_acoustic.jpg",
    bg: "var(--tonus-studio-acoustic)",
    layout: "3x3",
    left: [
      { postX: 37.8, postY: 25.0, knobX: 20.5, knobY: 25.0 },
      { postX: 39.0, postY: 43.3, knobX: 21.5, knobY: 43.3 },
      { postX: 39.2, postY: 61.5, knobX: 22.5, knobY: 61.5 },
    ],
    right: [
      { postX: 63.5, postY: 25.0, knobX: 81.5, knobY: 25.0 },
      { postX: 62.4, postY: 43.3, knobX: 80.5, knobY: 43.3 },
      { postX: 62.2, postY: 61.5, knobX: 79.5, knobY: 61.5 },
    ],
  },
  classical: {
    src: "./public/headstocks/headstock_classical.jpg",
    bg: "var(--tonus-studio-classical)",
    layout: "3x3",
    left: [
      { postX: 40.5, postY: 33.8, knobX: 19.5, knobY: 33.8 },
      { postX: 40.5, postY: 48.2, knobX: 19.9, knobY: 48.2 },
      { postX: 41.2, postY: 62.8, knobX: 20.5, knobY: 62.8 },
    ],
    right: [
      { postX: 60.5, postY: 33.8, knobX: 82.6, knobY: 33.8 },
      { postX: 60.5, postY: 48.2, knobX: 81.9, knobY: 48.2 },
      { postX: 60.2, postY: 62.8, knobX: 81.2, knobY: 62.8 },
    ],
  },
  minimal: {
    src: "./public/headstocks/headstock_minimal.jpg",
    bg: "var(--tonus-studio-minimal)",
    layout: "3x3",
    left: [
      { postX: 38.0, postY: 27.0, knobX: 20.0, knobY: 27.0 },
      { postX: 38.4, postY: 43.6, knobX: 20.6, knobY: 43.6 },
      { postX: 38.0, postY: 60.3, knobX: 20.0, knobY: 60.3 },
    ],
    right: [
      { postX: 63.0, postY: 27.0, knobX: 80.9, knobY: 27.0 },
      { postX: 62.4, postY: 43.6, knobX: 80.4, knobY: 43.6 },
      { postX: 62.8, postY: 60.3, knobX: 80.6, knobY: 60.3 },
    ],
  },
  electric: {
    src: "./public/headstocks/headstock_electric.jpg",
    bg: "var(--tonus-studio-electric)",
    layout: "6inline",
    smallDial: true,
    left: [
      { postX: 56.5, postY: 15.2, knobX: 40.0, knobY: 15.2 },
      { postX: 53.0, postY: 25.0, knobX: 35.6, knobY: 25.0 },
      { postX: 49.2, postY: 35.2, knobX: 32.0, knobY: 35.2 },
      { postX: 45.2, postY: 45.4, knobX: 28.5, knobY: 45.4 },
      { postX: 41.2, postY: 55.5, knobX: 25.0, knobY: 55.5 },
      { postX: 37.2, postY: 65.5, knobX: 21.4, knobY: 65.5 },
    ],
    right: [],
  },
  bass: {
    src: "./public/headstocks/headstock_bass.jpg",
    bg: "var(--tonus-studio-bass)",
    layout: "4inline",
    left: [
      { postX: 54.4, postY: 20.6, knobX: 31.9, knobY: 20.6 },
      { postX: 49.4, postY: 36.2, knobX: 27.2, knobY: 36.2 },
      { postX: 44.5, postY: 51.8, knobX: 22.6, knobY: 51.8 },
      { postX: 39.5, postY: 67.5, knobX: 17.4, knobY: 67.5 },
    ],
    right: [],
  },
  ukulele: {
    src: "./public/headstocks/headstock_ukulele.jpg",
    bg: "var(--tonus-studio-ukulele)",
    layout: "2x2",
    left: [
      { postX: 37.2, postY: 28.5, knobX: 17.8, knobY: 28.5 },
      { postX: 38.2, postY: 57.0, knobX: 18.8, knobY: 57.0 },
    ],
    right: [
      { postX: 63.0, postY: 28.5, knobX: 82.2, knobY: 28.5 },
      { postX: 62.0, postY: 57.0, knobX: 81.2, knobY: 57.0 },
    ],
  },
};

let selfTestTimer: number | null = null;
let selfTestCleanupTimer: number | null = null;
let spectrumPhase = 1.25;

function stopSelfTestState(): void {
  if (selfTestTimer !== null) {
    window.clearInterval(selfTestTimer);
    selfTestTimer = null;
  }
  if (selfTestCleanupTimer !== null) {
    window.clearTimeout(selfTestCleanupTimer);
    selfTestCleanupTimer = null;
  }
  state.selfTesting = false;
  if (!state.fixtureLocked && !state.micActive) {
    state.signalState = 0;
    state.frequencyHz = 0;
    state.detectedMidi = 0;
    state.matchedStringIdx = -1;
    state.rms = 0;
    state.db = -80;
    state.trail = [];
    state.prevInTune = false;
  }
}

function polarToCartesian(cx: number, cy: number, r: number, angleDeg: number): { x: number; y: number } {
  const rad = ((angleDeg - 90) * Math.PI) / 180;
  return { x: cx + r * Math.cos(rad), y: cy + r * Math.sin(rad) };
}

function describeArc(cx: number, cy: number, r: number, startAngle: number, endAngle: number): string {
  const start = polarToCartesian(cx, cy, r, endAngle);
  const end = polarToCartesian(cx, cy, r, startAngle);
  const largeArc = endAngle - startAngle <= 180 ? "0" : "1";
  return `M ${start.x.toFixed(2)} ${start.y.toFixed(2)} A ${r} ${r} 0 ${largeArc} 0 ${end.x.toFixed(2)} ${end.y.toFixed(2)}`;
}

function displayNoteForString(s: StringDef, isGuitar: boolean, includeOctave = false): string {
  const sp = spell(s.midi);
  if (includeOctave) return `${sp}${Math.floor(s.midi / 12) - 1}`;
  if (isGuitar && s.string_number === 1 && sp === "E") return "e";
  return sp;
}

function notePegSvg(noteText: string, pegState: "idle" | "selected" | "tuned" | "sounding" | "locked"): string {
  const fill = pegState === "locked" ? "var(--tonus-accent)"
    : pegState === "sounding" ? "var(--tonus-peg-sounding-fill)"
    : pegState === "selected" ? "var(--tonus-peg-selected-fill)"
    : pegState === "tuned" ? "var(--tonus-peg-tuned-fill)"
    : "var(--tonus-peg-idle-fill)";
  const outerStroke = pegState === "locked" ? "var(--tonus-accent-bright)"
    : pegState === "sounding" ? "var(--tonus-peg-sounding-stroke)"
    : pegState === "selected" ? "var(--tonus-peg-selected-fill)"
    : pegState === "tuned" ? "var(--tonus-accent)"
    : "var(--tonus-peg-idle-stroke)";
  const textColor = pegState === "locked" ? "var(--tonus-accent-contrast)"
    : pegState === "sounding" ? "var(--tonus-peg-sounding-text)"
    : pegState === "selected" ? "var(--tonus-peg-selected-text)"
    : pegState === "tuned" ? "var(--tonus-accent-bright)"
    : "var(--tonus-peg-idle-text)";
  const sw = pegState === "locked" || pegState === "sounding" || pegState === "selected" ? "3" : "2";
  const fontSize = noteText.length >= 3 ? 17 : noteText.length > 1 ? 21 : 27;
  const specOpacity = pegState === "selected" ? "0.55" : "0.28";
  return `<svg viewBox="0 0 64 64" aria-hidden="true"><circle cx="32" cy="32" r="28.5" fill="var(--tonus-peg-backing)" stroke="${outerStroke}" stroke-width="${sw}"/><circle cx="32" cy="32" r="24.5" fill="${fill}"/><path d="M16 20 A 19 19 0 0 1 48 20" fill="none" stroke="rgba(255,255,255,${specOpacity})" stroke-width="1.4" stroke-linecap="round"/><text x="32" y="33.5" text-anchor="middle" dominant-baseline="central" fill="${textColor}" font-size="${fontSize}" font-weight="700">${esc(noteText)}</text></svg>`;
}

function runSelfTest(): void {
  if (state.selfTesting || selfTestTimer !== null || selfTestCleanupTimer !== null) {
    stopSelfTestState();
    render();
    return;
  }
  const preset = currentPreset();
  if (!preset || preset.strings.length === 0) return;
  const idx = Math.min(Math.max(0, state.selectedStringIdx), preset.strings.length - 1);
  const str = preset.strings[idx];
  const targetHz = tunerReferenceHz(str.midi);
  if (targetHz === null) return;
  state.selfTesting = true;
  state.fixtureLocked = false;
  state.trail = [];
  state.prevInTune = false;
  state.pegPulseId = str.id;
  state.pegPulseKey += 1;
  let step = 0;
  const total = 90;
  render();
  selfTestTimer = window.setInterval(() => {
    const u = step / total;
    const cents = u < 0.72
      ? -24 * Math.pow(1 - u / 0.72, 1.8) + Math.sin((u / 0.72) * Math.PI * 5) * 1.4 * (1 - u / 0.72)
      : Math.sin(u * Math.PI * 8) * 0.6;
    const inTune = Math.abs(cents) <= state.toleranceCents;
    const env = u < 0.08 ? u / 0.08 : Math.max(0.08, 1 - (u - 0.08) * 0.62);
    state.signalState = 5;
    state.matchedStringIdx = idx;
    state.detectedMidi = str.midi;
    state.targetHz = targetHz;
    state.frequencyHz = targetHz * Math.pow(2, cents / 1200);
    state.cents = cents;
    state.direction = inTune ? 3 : cents < 0 ? 1 : 2;
    state.rms = 0.24 * env;
    state.db = 20 * Math.log10(Math.max(state.rms, 1e-4));
    const now = performance.now();
    state.trail.push({ cents, inTune, time: now });
    state.trail = state.trail.filter((pt) => now - pt.time <= 2200);
    if (inTune && !state.prevInTune) {
      state.lockBurstKey += 1;
      state.tunedStrings.add(str.id);
    }
    state.prevInTune = inTune;
    spectrumPhase = now * 0.001;
    renderGaugeOnly();
    step += 1;
    if (step > total) {
      if (selfTestTimer !== null) window.clearInterval(selfTestTimer);
      selfTestTimer = null;
      selfTestCleanupTimer = window.setTimeout(() => {
        selfTestCleanupTimer = null;
        if (state.selfTesting) {
          state.selfTesting = false;
          if (!state.micActive && !state.fixtureLocked) {
            state.signalState = 0;
            state.frequencyHz = 0;
            state.rms = 0;
            state.db = -80;
            state.trail = [];
            state.prevInTune = false;
          }
          render();
        }
      }, 650);
    }
  }, 25);
}

function renderGaugeOnly(updateDom = true): void {
  if (updateDom) {
    renderTunerFrameDom();
  }
  const trailCanvas = document.getElementById("tonus-trail-canvas") as HTMLCanvasElement | null;
  if (!trailCanvas) return;
  const dpr = Math.min(window.devicePixelRatio || 1, 2);
  const w = trailCanvas.clientWidth || 420;
  const h = trailCanvas.clientHeight || 104;
  if (trailCanvas.width !== Math.round(w * dpr) || trailCanvas.height !== Math.round(h * dpr)) {
    trailCanvas.width = Math.round(w * dpr);
    trailCanvas.height = Math.round(h * dpr);
  }
  const ctx = trailCanvas.getContext("2d")!;
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  ctx.clearRect(0, 0, w, h);

  const accent = cssVar("--tonus-accent-bright");
  const borderStrong = cssVar("--tonus-border-strong");
  const centerX = w * 0.5;
  const usableHalfW = Math.min(w * 0.44, 210);
  const durationMs = 2000;

  // Tolerance band
  const tolW = needleNorm(state.toleranceCents, true) * usableHalfW * 2;
  ctx.globalAlpha = 0.09;
  ctx.fillStyle = accent;
  ctx.fillRect(centerX - tolW / 2, 0, tolW, h);
  ctx.globalAlpha = 1;

  // Center dashed axis
  ctx.strokeStyle = accent;
  ctx.globalAlpha = 0.53;
  ctx.lineWidth = 1.25;
  ctx.setLineDash([4, 4]);
  ctx.beginPath();
  ctx.moveTo(centerX, 0);
  ctx.lineTo(centerX, h);
  ctx.stroke();
  ctx.setLineDash([]);
  ctx.globalAlpha = 1;

  // Inner-zone ticks (-50 / -25 / +25 / +50) aligned to dual-zone needleNorm
  ctx.strokeStyle = borderStrong;
  ctx.lineWidth = 1;
  [-50, -25, 25, 50].forEach((c) => {
    ctx.globalAlpha = Math.abs(c) === 25 ? 0.55 : 0.35;
    const x = centerX + needleNorm(c, true) * usableHalfW;
    ctx.beginPath();
    ctx.moveTo(x, 0);
    ctx.lineTo(x, h);
    ctx.stroke();
  });
  ctx.globalAlpha = 1;

  // Reactive 28-bar harmonic spectrum & smooth oscilloscope wave
  if (state.rms > 0.002) {
    const bars = 28;
    const innerW = Math.max(1, w - 24);
    const slotW = innerW / bars;
    const barW = Math.max(2, slotW - 3);
    const ampScale = Math.min(1, state.rms * 3.8);
    const freqFactor = state.frequencyHz > 0 ? Math.min(3.2, Math.max(0.8, state.frequencyHz / 140)) : 1;
    ctx.fillStyle = accent;
    ctx.globalAlpha = 0.27;
    for (let b = 0; b < bars; b++) {
      const normX = b / (bars - 1);
      const centered = (normX - 0.5) * 2.4;
      const bell = Math.exp(-(centered * centered));
      const ripple = 0.5 + 0.5 * Math.sin(spectrumPhase * 7.2 + normX * 14 * freqFactor);
      const overtone = 0.5 + 0.5 * Math.cos(spectrumPhase * 4.1 - normX * 22);
      const bh = Math.max(2, h * 0.42 * ampScale * (0.28 + 0.72 * bell) * (0.45 + 0.35 * ripple + 0.2 * overtone));
      ctx.fillRect(12 + b * slotW, h - bh, barW, bh);
    }
    const midY = h * 0.5;
    const waveAmp = Math.min(h * 0.3, Math.max(3, h * 0.28 * ampScale));
    ctx.globalAlpha = ampScale > 0.2 ? 0.56 : 0.34;
    ctx.strokeStyle = accent;
    ctx.lineWidth = ampScale > 0.2 ? 1.8 : 1.2;
    ctx.beginPath();
    for (let i = 0; i <= 96; i++) {
      const u = i / 96;
      const env = Math.sin(u * Math.PI);
      const y = midY + (Math.sin(u * Math.PI * 6 * freqFactor + spectrumPhase * 11) * 0.68 + Math.sin(u * Math.PI * 12 * freqFactor - spectrumPhase * 7) * 0.32) * env * waveAmp;
      if (i === 0) ctx.moveTo(u * w, y);
      else ctx.lineTo(u * w, y);
    }
    ctx.stroke();
    ctx.globalAlpha = 1;
  }

  // Scrolling vertical pitch trail
  const points = state.trail;
  if (points.length > 1) {
    const anchor = state.fixtureLocked ? points[points.length - 1].time : performance.now();
    for (let i = 1; i < points.length; i++) {
      const prev = points[i - 1];
      const curr = points[i];
      const age = anchor - curr.time;
      const prevAge = anchor - prev.time;
      if (age > durationMs || curr.time - prev.time > 280) continue;
      const y1 = 10 + (Math.max(0, prevAge) / durationMs) * (h - 18);
      const y2 = 10 + (Math.max(0, age) / durationMs) * (h - 18);
      const x1 = centerX + needleNorm(prev.cents, true) * usableHalfW;
      const x2 = centerX + needleNorm(curr.cents, true) * usableHalfW;
      const alpha = Math.max(0, 1 - Math.max(0, age) / durationMs);
      ctx.globalAlpha = alpha * 0.92;
      ctx.strokeStyle = pitchColorCss(curr.cents, state.toleranceCents, curr.inTune);
      ctx.lineWidth = 2 + alpha * 3;
      ctx.lineCap = "round";
      ctx.beginPath();
      ctx.moveTo(x1, y1);
      ctx.lineTo(x2, y2);
      ctx.stroke();
    }
    ctx.globalAlpha = 1;
    const head = points[points.length - 1];
    const headAge = anchor - head.time;
    if (headAge < 250) {
      const hx = centerX + needleNorm(head.cents, true) * usableHalfW;
      const hy = 10 + (Math.max(0, headAge) / durationMs) * (h - 18);
      ctx.fillStyle = pitchColorCss(head.cents, state.toleranceCents, head.inTune);
      ctx.beginPath();
      ctx.arc(hx, hy, 4.5, 0, Math.PI * 2);
      ctx.fill();
    }
  }
}

// Only the tuner display and reference synth use sounding notes. DSP and preset
// editing always consume the original tuning in physical string order.
function soundingPreset(): TuningPreset | undefined {
  const preset = currentPreset();
  if (!preset || state.tunerCapo <= 0) return preset;
  return { ...preset, strings: preset.strings.map((s) => ({ ...s, midi: s.midi + state.tunerCapo })) };
}

function resolveTargetString(preset = soundingPreset()): StringDef | null {
  if (state.tunerCapo === -1) return null;
  if (!preset || preset.strings.length === 0) return null;
  const hasPitch = (state.micActive || state.selfTesting || state.fixtureLocked) && state.signalState === 5 && state.frequencyHz > 0;
  if (state.autoMode && hasPitch && state.matchedStringIdx >= 0 && state.matchedStringIdx < preset.strings.length) {
    return preset.strings[state.matchedStringIdx];
  }
  const idx = Math.min(Math.max(0, state.selectedStringIdx), preset.strings.length - 1);
  return preset.strings[idx];
}

function computeTunerDisplay() {
  const preset = soundingPreset();
  const hasPitch = state.signalState === 5 && state.frequencyHz > 0;
  const isActive = state.micActive || state.selfTesting || hasPitch;
  const hasLiveAudio = isActive && state.db > -62;
  const effectiveDir = state.direction;
  const calmInTune = hasPitch && effectiveDir === 3;
  const MAX_ANGLE = 54;
  const needleAngle = needleAngleDeg(state.cents, hasPitch, MAX_ANGLE);
  const targetStr = resolveTargetString(preset);
  const targetFreqHz = hasPitch && state.targetHz > 0 && (state.autoMode || state.matchedStringIdx === state.selectedStringIdx)
    ? state.targetHz
    : targetStr ? tunerReferenceHz(targetStr.midi) : null;
  const matchedStr = hasPitch && state.autoMode && preset && state.matchedStringIdx >= 0 && state.matchedStringIdx < preset.strings.length
    ? preset.strings[state.matchedStringIdx]
    : null;
  const heroLabel = hasPitch
    ? (matchedStr ? spell(matchedStr.midi) : (!state.autoMode && targetStr ? spell(targetStr.midi) : spell(state.detectedMidi)))
    : isActive && targetStr ? spell(targetStr.midi) : "—";
  const roundedCents = hasPitch ? Math.round(state.cents) : 0;
  const centsDisplay = hasPitch ? `${roundedCents > 0 ? "+" : ""}${roundedCents}` : "—";
  const freqDisplay = hasPitch ? `${state.frequencyHz.toFixed(1)} Hz` : isActive && targetFreqHz ? `${targetFreqHz.toFixed(1)} Hz` : "— Hz";
  const levelPct = isActive ? Math.max(0, Math.min(100, Math.round(((state.db + 70) / 62) * 100))) : 0;
  const status = state.signalState === 7 && !state.autoMode && targetStr
    ? t("tuner", "wrongStringPrompt", "Re-pluck %@ string").replace("%@", displayNoteForString(targetStr, preset?.instrument === "guitar", true))
    : hasPitch
    ? calmInTune ? t("tuner", "inTune", "In Tune") : effectiveDir === 1 ? t("tuner", "tooLow", "Flat · Tighten") : effectiveDir === 2 ? t("tuner", "tooHigh", "Sharp · Loosen") : t("tuner", "listenReady", "Listening...")
    : state.selfTesting ? t("tuner", "testing", "Self-testing...") : state.micActive ? t("tuner", "listenReady", "Listening · Pluck a string") : t("tuner", "waitingMic", "Tap mic or self-test");
  const pitchCol = hasPitch ? pitchColorCss(state.cents, state.toleranceCents, calmInTune) : "var(--tonus-text-muted)";
  return {
    preset,
    hasPitch,
    isActive,
    hasLiveAudio,
    inTune: calmInTune,
    effectiveDir,
    MAX_ANGLE,
    needleAngle,
    targetStr,
    targetFreqHz,
    heroLabel,
    centsDisplay,
    freqDisplay,
    levelPct,
    status,
    pitchCol,
  };
}

function selectTunerString(idx: number): void {
  if (state.selfTesting || selfTestTimer !== null || selfTestCleanupTimer !== null) stopSelfTestState();
  state.selectedStringIdx = idx;
  state.autoMode = false;
  clearTunerReadings();
  const s = soundingPreset()?.strings[idx];
  if (s) {
    state.pegPulseId = s.id;
    state.pegPulseKey += 1;
    void playReferenceTone(s.midi);
  }
  pushWorkletConfig();
  render();
}

function stringReading(i: number) {
  const live = state.autoMode && state.signalState === 5 && state.frequencyHz > 0 && state.matchedStringIdx === i;
  const cents = live ? state.cents : state.stringCents[i];
  const tuned = live ? state.direction === 3 : cents !== null && Math.abs(cents) <= state.toleranceCents;
  return { live, cents, tuned };
}

function renderStringCents(): void {
  document.querySelectorAll<HTMLElement>("[data-string-cents]").forEach((el, i) => {
    const { live, cents, tuned } = stringReading(i);
    el.setAttribute("aria-current", String(live));
    const rounded = cents === null ? null : Math.round(cents);
    const text = rounded === null ? "—" : `${rounded > 0 ? "+" : ""}${rounded}¢`;
    if (el.textContent !== text) el.textContent = text;
    el.style.color = tuned ? "var(--tonus-accent-bright)" : "";
  });
}

function renderTunerFrameDom(): void {
  if (state.tab !== "tuner") return;
  const freqEl = document.getElementById("tonus-gauge-freq");
  if (!freqEl) {
    render();
    return;
  }
  const d = computeTunerDisplay();
  if (state.tunerCapo >= 0 && state.autoMode) renderStringCents();
  const statusEl = document.getElementById("tonus-gauge-status");
  if (statusEl) {
    statusEl.textContent = d.status;
    statusEl.style.color = d.pitchCol;
  }
  const glowEl = document.getElementById("tonus-gauge-glow");
  if (glowEl) {
    glowEl.style.opacity = String(d.hasPitch ? 1 : d.hasLiveAudio ? 0.5 : 0);
    glowEl.style.background = d.inTune
      ? "radial-gradient(circle at 50% 40%, var(--tonus-accent-soft), transparent 64%)"
      : "radial-gradient(circle at 50% 40%, var(--tonus-warn-glow), transparent 64%)";
  }
  const needleG = document.getElementById("tonus-gauge-needle-g");
  if (needleG) {
    needleG.style.transform = `rotate(${d.needleAngle.toFixed(2)}deg)`;
    needleG.style.transition = d.hasPitch ? "transform 45ms linear" : "transform 420ms cubic-bezier(0.22,1,0.36,1)";
    needleG.setAttribute("opacity", d.hasPitch ? "1" : "0.32");
  }
  document.getElementById("tonus-gauge-needle-poly")?.setAttribute("fill", d.pitchCol);
  const needleDot = document.getElementById("tonus-gauge-needle-dot");
  if (needleDot) {
    needleDot.setAttribute("fill", d.pitchCol);
    needleDot.setAttribute("r", d.inTune ? "4.5" : "3.2");
  }
  const heroCircle = document.getElementById("tonus-gauge-hero-circle");
  if (heroCircle) {
    heroCircle.setAttribute("stroke", d.inTune ? "var(--tonus-accent-bright)" : "var(--tonus-border-subtle)");
    heroCircle.setAttribute("stroke-width", d.inTune ? "1.8" : "1");
  }
  const noteRow = document.getElementById("tonus-gauge-note-row");
  if (noteRow) {
    noteRow.style.transform = `scale(${d.hasPitch ? (1 + Math.min(0.08, state.rms * 0.35)).toFixed(3) : "1"})`;
  }
  const chevFlat = document.getElementById("tonus-gauge-chev-flat");
  if (chevFlat) {
    chevFlat.style.color = d.pitchCol;
    chevFlat.style.opacity = d.hasPitch && d.effectiveDir === 1 ? "1" : "0";
    chevFlat.style.transform = d.hasPitch && d.effectiveDir === 1 ? "translateX(0)" : "translateX(4px)";
  }
  const chevSharp = document.getElementById("tonus-gauge-chev-sharp");
  if (chevSharp) {
    chevSharp.style.color = d.pitchCol;
    chevSharp.style.opacity = d.hasPitch && d.effectiveDir === 2 ? "1" : "0";
    chevSharp.style.transform = d.hasPitch && d.effectiveDir === 2 ? "translateX(0)" : "translateX(-4px)";
  }
  const noteEl = document.getElementById("tonus-gauge-note");
  if (noteEl) {
    noteEl.textContent = d.heroLabel;
    noteEl.style.color = d.inTune ? "var(--tonus-accent-bright)" : "var(--tonus-text)";
  }
  const centsEl = document.getElementById("tonus-gauge-cents");
  if (centsEl) {
    centsEl.textContent = `${d.centsDisplay} ¢`;
    centsEl.style.color = d.pitchCol;
  }
  freqEl.textContent = d.freqDisplay;
  const hintFlat = document.getElementById("tonus-gauge-hint-flat");
  if (hintFlat) hintFlat.style.color = d.hasPitch && d.effectiveDir === 1 ? d.pitchCol : "";
  const hintSharp = document.getElementById("tonus-gauge-hint-sharp");
  if (hintSharp) hintSharp.style.color = d.hasPitch && d.effectiveDir === 2 ? d.pitchCol : "";
  const dbEl = document.getElementById("tonus-gauge-db");
  if (dbEl) {
    dbEl.textContent = d.isActive ? (state.db <= -75 ? "—" : `${Math.round(state.db)} dB`) : t("tuner", "micOff", "Standby");
  }
  const ledsEl = document.getElementById("tonus-gauge-leds");
  if (ledsEl) {
    ledsEl.querySelectorAll<HTMLElement>(".tonus-led-seg").forEach((seg, idx) => {
      const lit = d.isActive && d.levelPct >= (idx + 1) * (100 / 12) - 4;
      seg.style.background = !lit ? "var(--tonus-border-subtle)" : idx >= 10 ? "var(--tonus-meter-clip)" : idx >= 8 ? "var(--tonus-flat)" : "var(--tonus-accent-bright)";
    });
  }
  const hsSig = `${state.presetId}:${state.selectedStringIdx}:${d.hasPitch ? state.matchedStringIdx : -1}:${d.inTune ? 1 : 0}:${state.tunedStrings.size}`;
  if (state.tunerCapo !== -1 && hsSig !== lastHeadstockSig) {
    lastHeadstockSig = hsSig;
    const hsSub = document.getElementById("tonus-hs-sub");
    if (hsSub) {
      hsSub.textContent = `${t("tuner", "tunedProgress", "Tuned")} ${state.tunedStrings.size}/${d.preset?.strings.length || 0} · ${t("tuner", "tapPegHint", "Tap peg to hear")}`;
    }
    if (d.preset) {
      document.querySelectorAll<HTMLElement>(".tonus-note-chip[data-peg]").forEach((el) => {
        const i = Number(el.dataset.peg);
        el.classList.toggle("tonus-note-chip-tuned", i !== state.selectedStringIdx && state.tunedStrings.has(d.preset!.strings[i].id));
      });
    }
    const hsWrap = document.getElementById("tonus-headstock-wrap");
    if (hsWrap && d.preset) {
      hsWrap.innerHTML = buildHeadstockStageHtml(d.preset);
      hsWrap.querySelectorAll<HTMLButtonElement>("[data-peg]").forEach((b) => b.addEventListener("click", () => selectTunerString(Number(b.dataset.peg))));
    }
  }
}

function renderMetroFrameDom(): void {
  if (state.tab !== "metronome") return;
  const beatsEl = document.getElementById("tonus-metro-beats");
  if (!beatsEl) {
    render();
    return;
  }
  const barEl = document.getElementById("tonus-metro-bar");
  if (barEl) {
    barEl.textContent = `${t("metronome", "bar", "Bar")} ${state.metroBarCount}`;
  }
  beatsEl.querySelectorAll<HTMLElement>("[data-metro-beat]").forEach((dot) => {
    const idx = Number(dot.dataset.metroBeat);
    dot.classList.toggle("tonus-beat-dot-active", state.metroRunning && state.metroBeatIndex === idx);
  });
}

function buildExtendedWoodSvg(
  preset: TuningPreset,
  isInline: boolean,
  isMaple: boolean,
  pegs: Array<{ idx: number; s: StringDef; point: PegPoint }>,
): string {
  const w = 336;
  const h = 450;
  const cx = w * 0.5;
  const hs = preset.headstock_type || "custom";
  const isBalalaika = hs === "2x1";
  const isScroll = ["violin", "viola", "cello", "double_bass"].includes(preset.instrument);
  const nutY = h * 0.84;
  const nutHalfW = isInline ? w * 0.145 : isBalalaika ? w * 0.13 : w * 0.165;
  const body = isBalalaika
    ? `M ${cx - nutHalfW} ${h} L ${cx - nutHalfW} ${nutY} L ${w * 0.22} ${h * 0.16} Q ${cx} ${h * 0.08} ${w * 0.78} ${h * 0.16} L ${cx + nutHalfW} ${nutY} L ${cx + nutHalfW} ${h} Z`
    : isScroll
      ? `M ${cx - nutHalfW} ${h} L ${cx - nutHalfW} ${nutY} Q ${w * 0.30} ${h * 0.74} ${w * 0.29} ${h * 0.58} L ${w * 0.31} ${h * 0.20} C ${w * 0.32} ${h * 0.06} ${w * 0.68} ${h * 0.06} ${w * 0.69} ${h * 0.20} L ${w * 0.71} ${h * 0.58} Q ${w * 0.70} ${h * 0.74} ${cx + nutHalfW} ${nutY} L ${cx + nutHalfW} ${h} Z`
      : isInline
        ? `M ${cx - nutHalfW} ${h} L ${cx - nutHalfW} ${nutY} Q ${w * 0.33} ${h * 0.78} ${w * 0.25} ${h * 0.72} L ${w * 0.44} ${h * 0.08} C ${w * 0.49} ${h * 0.02} ${w * 0.74} ${h * 0.04} ${w * 0.72} ${h * 0.14} C ${w * 0.62} ${h * 0.25} ${w * 0.73} ${h * 0.30} ${w * 0.71} ${h * 0.42} Q ${w * 0.67} ${h * 0.65} ${cx + nutHalfW} ${nutY} L ${cx + nutHalfW} ${h} Z`
        : `M ${cx - nutHalfW} ${h} L ${cx - nutHalfW} ${nutY} Q ${w * 0.32} ${h * 0.76} ${w * 0.28} ${h * 0.68} L ${w * 0.25} ${h * 0.12} Q ${cx} ${h * 0.09} ${w * 0.75} ${h * 0.12} L ${w * 0.72} ${h * 0.68} Q ${w * 0.68} ${h * 0.76} ${cx + nutHalfW} ${nutY} L ${cx + nutHalfW} ${h} Z`;
  const g1 = isMaple ? "var(--tonus-wood-maple-1)" : "var(--tonus-wood-rose-1)";
  const g2 = isMaple ? "var(--tonus-wood-maple-2)" : "var(--tonus-wood-rose-2)";
  const g3 = isMaple ? "var(--tonus-wood-maple-3)" : "var(--tonus-wood-rose-3)";
  const trim = isMaple ? "var(--tonus-wood-trim-maple)" : "var(--tonus-wood-trim-cream)";
  const count = Math.max(1, pegs.length);
  const postRadius = count >= 8 ? 9.5 : 12.5;
  const stringsSvg = [...pegs].sort((a, b) => a.idx - b.idx).map((peg, i) => {
    const rawX = w * peg.point.postX / 100;
    const px = state.leftHanded ? w - rawX : rawX;
    const py = h * peg.point.postY / 100;
    const frac = count <= 1 ? 0.5 : i / (count - 1);
    const xNut = (cx - nutHalfW + 8) + frac * (nutHalfW * 2 - 16);
    const xNutF = state.leftHanded ? w - xNut : xNut;
    const col = peg.s.gauge >= 3 ? "var(--tonus-string-bronze)" : "var(--tonus-string-steel)";
    const sw = Math.max(1.1, peg.s.gauge * 0.48);
    return `<circle cx="${px}" cy="${py}" r="${postRadius}" fill="url(#tonusChrome)"/><circle cx="${px}" cy="${py}" r="${postRadius * 0.56}" fill="var(--tonus-peg-backing)"/><circle cx="${px}" cy="${py}" r="${postRadius * 0.38}" fill="url(#tonusChrome)"/><path d="M ${xNutF} ${h} L ${xNutF} ${nutY} L ${px} ${py}" fill="none" stroke="${col}" stroke-width="${sw}" stroke-linecap="round"/>`;
  }).join("");

  let bracketsSvg = "";
  if (preset.paired_courses && pegs.length >= 6) {
    for (let i = 0; i + 1 < pegs.length; i += 2) {
      const a = pegs.find((p) => p.idx === i);
      const b = pegs.find((p) => p.idx === i + 1);
      if (a && b) {
        const ax = w * (state.leftHanded ? 100 - a.point.knobX : a.point.knobX) / 100;
        const ay = h * a.point.knobY / 100;
        const bx = w * (state.leftHanded ? 100 - b.point.knobX : b.point.knobX) / 100;
        const by = h * b.point.knobY / 100;
        bracketsSvg += `<line x1="${ax}" y1="${ay}" x2="${bx}" y2="${by}" stroke="var(--tonus-accent)" stroke-width="1.8" stroke-opacity="0.45"/>`;
      }
    }
  }
  const scrollVolute = isScroll
    ? `<circle cx="${cx}" cy="${h * 0.13}" r="${w * 0.085}" fill="url(#tonusWood)" stroke="${trim}" stroke-width="1.8"/><circle cx="${cx}" cy="${h * 0.13}" r="${w * 0.036}" fill="none" stroke="${trim}" stroke-width="1.2"/>`
    : "";
  return `<svg class="tonus-headstock-svg ${state.leftHanded ? "tonus-headstock-mirror" : ""}" viewBox="0 0 ${w} ${h}" aria-hidden="true"><defs><linearGradient id="tonusWood" x1="0.2" y1="0" x2="0.8" y2="1"><stop offset="0%" stop-color="${g1}"/><stop offset="55%" stop-color="${g2}"/><stop offset="100%" stop-color="${g3}"/></linearGradient><linearGradient id="tonusChrome" x1="0" y1="0" x2="1" y2="1"><stop offset="0%" stop-color="var(--tonus-chrome-1)"/><stop offset="100%" stop-color="var(--tonus-chrome-2)"/></linearGradient></defs><path d="${body}" fill="url(#tonusWood)" stroke="${trim}" stroke-width="2.2"/>${scrollVolute}<rect x="${cx - nutHalfW - 2}" y="${nutY - 5}" width="${(nutHalfW + 2) * 2}" height="10" rx="2" fill="var(--tonus-nut-bone)"/>${bracketsSvg}${stringsSvg}</svg>`;
}

function buildHeadstockStageHtml(preset: TuningPreset): string {
  const strings = preset.strings || [];
  const hs = preset.headstock_type || "3x3";
  if (hs === "none" || strings.length === 0) {
    return `<div style="min-height:320px;display:flex;flex-direction:column;align-items:center;justify-content:center;text-align:center;gap:10px;"><strong style="font-size:1.1rem;">${t("instruments", "chromatic", "Chromatic")}</strong><span class="tonus-muted">C – B</span><span class="tonus-mono tonus-muted">A4 = ${state.a4Hz} Hz</span></div>`;
  }
  const isGuitar = preset.instrument === "guitar";
  const is4Inline = preset.instrument === "bass" && hs === "4inline" && strings.length === 4;
  const is2x2Uke = preset.instrument === "ukulele" && hs === "2x2" && strings.length === 4;
  const is6Choice = isGuitar && strings.length === 6 && !preset.paired_courses && (hs === "3x3" || hs === "6inline");
  const photo = is4Inline ? HEADSTOCK_CONFIGS.bass : is2x2Uke ? HEADSTOCK_CONFIGS.ukulele : is6Choice ? HEADSTOCK_CONFIGS[state.headstock] : null;
  const hasPitch = state.signalState === 5 && state.frequencyHz > 0;
  const mirror = (pt: PegPoint): PegPoint => state.leftHanded ? { postX: 100 - pt.postX, postY: pt.postY, knobX: 100 - pt.knobX, knobY: pt.knobY } : pt;

  const indexed = strings.map((s, idx) => ({ s, idx }));
  let pegs: Array<{ s: StringDef; idx: number; point: PegPoint }> = [];
  let bg = "var(--tonus-studio-minimal)";
  let mediaHtml = "";

  if (photo) {
    bg = photo.bg;
    let leftStrs: Array<{ s: StringDef; idx: number }>;
    let rightStrs: Array<{ s: StringDef; idx: number }>;
    if (photo.layout === "6inline" || photo.layout === "4inline") {
      leftStrs = [...indexed].sort((a, b) => (a.s.string_number ?? a.idx) - (b.s.string_number ?? b.idx));
      rightStrs = [];
    } else {
      const bySideL = indexed.filter((x) => x.s.side === "left").sort((a, b) => b.s.position - a.s.position);
      const bySideR = indexed.filter((x) => x.s.side !== "left").sort((a, b) => b.s.position - a.s.position);
      if (bySideL.length === photo.left.length && bySideR.length === photo.right.length) {
        leftStrs = bySideL;
        rightStrs = bySideR;
      } else {
        const desc = [...indexed].sort((a, b) => (b.s.string_number ?? b.idx) - (a.s.string_number ?? a.idx));
        leftStrs = desc.slice(0, photo.left.length).reverse();
        rightStrs = desc.slice(photo.left.length);
      }
    }
    leftStrs.forEach((x, i) => { if (photo.left[i]) pegs.push({ ...x, point: mirror(photo.left[i]) }); });
    rightStrs.forEach((x, i) => { if (photo.right[i]) pegs.push({ ...x, point: mirror(photo.right[i]) }); });
    mediaHtml = `<img src="${photo.src}" alt="${esc(loc(preset.name, preset.short_name))}" class="tonus-headstock-photo ${state.leftHanded ? "tonus-headstock-mirror" : ""}" draggable="false" />`;
  } else {
    const isInline = hs === "5inline" || hs === "6inline" || hs === "4inline" || (strings.length === 5 && hs !== "4x1" && hs !== "3x2") || strings.every((s) => s.side === "left");
    const isMaple = preset.instrument === "bass" || preset.instrument === "double_bass" || ["violin", "viola", "cello"].includes(preset.instrument);
    bg = isMaple ? "var(--tonus-studio-bass)" : "var(--tonus-studio-minimal)";
    if (hs === "4x1" && strings.length === 5) {
      // 5-string banjo: drone peg (idx 0) offset lower left on neck + 2 left + 2 right
      const drone = indexed[0];
      const ls = indexed.slice(1).filter((x) => x.s.side === "left").sort((a, b) => b.s.position - a.s.position);
      const rs = indexed.slice(1).filter((x) => x.s.side !== "left").sort((a, b) => b.s.position - a.s.position);
      ls.forEach((x, i) => { const py = 24 + (ls.length <= 1 ? 0.5 : i / (ls.length - 1)) * 28; pegs.push({ ...x, point: mirror({ postX: 38.5, postY: py, knobX: 19.5, knobY: py }) }); });
      rs.forEach((x, i) => { const py = 24 + (rs.length <= 1 ? 0.5 : i / (rs.length - 1)) * 28; pegs.push({ ...x, point: mirror({ postX: 61.5, postY: py, knobX: 80.5, knobY: py }) }); });
      if (drone) pegs.push({ ...drone, point: mirror({ postX: 38.5, postY: 71, knobX: 18.0, knobY: 71 }) });
    } else if (hs === "2x1" && strings.length === 3) {
      const ls = indexed.filter((x) => x.s.side === "left").sort((a, b) => b.s.position - a.s.position);
      const rs = indexed.filter((x) => x.s.side !== "left").sort((a, b) => b.s.position - a.s.position);
      ls.forEach((x, i) => { const py = 25 + i * 26; pegs.push({ ...x, point: mirror({ postX: 38.5, postY: py, knobX: 19.0, knobY: py }) }); });
      rs.forEach((x) => pegs.push({ ...x, point: mirror({ postX: 61.5, postY: 38, knobX: 81.0, knobY: 38 }) }));
    } else if (isInline) {
      const sorted = [...indexed].sort((a, b) => (a.s.string_number ?? a.idx) - (b.s.string_number ?? b.idx));
      const n = Math.max(1, sorted.length);
      pegs = sorted.map((x, i) => {
        const frac = n <= 1 ? 0.5 : i / (n - 1);
        const postX = 56 - frac * 18;
        const postY = 14 + frac * 55;
        return { ...x, point: mirror({ postX, postY, knobX: Math.max(11, postX - 22), knobY: postY }) };
      });
    } else {
      const ls = indexed.filter((x) => x.s.side === "left").sort((a, b) => b.s.position - a.s.position);
      const rs = indexed.filter((x) => x.s.side !== "left").sort((a, b) => b.s.position - a.s.position);
      const topPad = strings.length >= 10 ? 12 : 20.5;
      const span = strings.length >= 10 ? 58 : 44.5;
      ls.forEach((x, i) => { const py = topPad + (ls.length <= 1 ? 0.5 : i / (ls.length - 1)) * span; pegs.push({ ...x, point: mirror({ postX: 38.5, postY: py, knobX: 18.5, knobY: py }) }); });
      rs.forEach((x, i) => { const py = topPad + (rs.length <= 1 ? 0.5 : i / (rs.length - 1)) * span; pegs.push({ ...x, point: mirror({ postX: 61.5, postY: py, knobX: 81.5, knobY: py }) }); });
    }
    mediaHtml = buildExtendedWoodSvg(preset, isInline, isMaple, pegs);
  }

  const showOctaveInDial = Boolean(preset.paired_courses || strings.length >= 7);
  const halos = pegs.map(({ s, idx, point }) => {
    const isSel = state.selectedStringIdx === idx;
    const isMatch = state.matchedStringIdx === idx && hasPitch;
    const inTune = isMatch && state.direction === 3;
    const isPulse = state.pegPulseId === s.id;
    const ringColor = inTune ? "var(--tonus-accent-bright)" : isMatch ? "var(--tonus-flat)" : isSel ? "var(--tonus-peg-selected-fill)" : "transparent";
    const glow = isMatch || inTune ? `0 0 18px ${ringColor}` : isSel ? "0 0 10px rgba(255,255,255,0.4)" : "none";
    const op = isMatch || isSel ? "0.95" : "0";
    const pulse = isMatch || isPulse ? `<span class="tonus-sound-ring" style="border-color:${ringColor === "transparent" ? "var(--tonus-accent-bright)" : ringColor};"></span>` : "";
    return `<button type="button" class="tonus-post-halo" data-peg="${idx}" style="left:${point.postX}%;top:${point.postY}%;" aria-label="${esc(displayNoteForString(s, isGuitar, true))}">${pulse}<span class="tonus-post-ring" style="border-color:${ringColor};box-shadow:${glow};opacity:${op};"></span></button>`;
  }).join("");

  const dials = pegs.map(({ s, idx, point }) => {
    const isSel = state.selectedStringIdx === idx;
    const isMatch = state.matchedStringIdx === idx && hasPitch;
    const isTuned = state.tunedStrings.has(s.id);
    const inTune = isMatch && state.direction === 3;
    const stName: "idle" | "selected" | "tuned" | "sounding" | "locked" = inTune ? "locked" : isMatch ? "sounding" : isSel ? "selected" : isTuned ? "tuned" : "idle";
    const filt = stName === "locked" ? "drop-shadow(0 0 16px var(--tonus-accent-soft))" : stName === "sounding" ? "drop-shadow(0 0 14px rgba(245,158,11,0.5))" : "";
    const smClass = photo?.smallDial || strings.length >= 7 ? (strings.length >= 10 ? "tonus-note-dial-xs" : "tonus-note-dial-sm") : "";
    const lbl = displayNoteForString(s, isGuitar, showOctaveInDial);
    return `<button type="button" class="tonus-note-dial ${smClass}" data-peg="${idx}" style="left:${point.knobX}%;top:${point.knobY}%;${filt ? `filter:${filt};` : ""}" aria-label="${esc(displayNoteForString(s, isGuitar, true))}">${notePegSvg(lbl, stName)}</button>`;
  }).join("");

  return `<div class="tonus-headstock-stage" style="background:${bg};">${mediaHtml}<div class="tonus-headstock-vignette" aria-hidden="true"></div>${halos}${dials}</div>`;
}

function buildChordSvg(ch: ChordDef): string {
  const sCount = Math.max(4, ch.frets.length);
  const w = 140;
  const h = 148;
  const left = 30;
  const top = 20;
  const gw = w - left - 10;
  const gh = h - top - 10;
  const sDx = gw / Math.max(1, sCount - 1);
  const fDy = gh / 4;
  const showNut = ch.base_fret <= 1;
  let out = `<svg class="tonus-chord-svg" viewBox="0 0 ${w} ${h}" role="img" aria-label="${esc(ch.name)} chord diagram">`;
  out += `<line x1="${left}" y1="${top}" x2="${left + gw}" y2="${top}" stroke="var(--tonus-text)" stroke-width="${showNut ? 4 : 1}"/>`;
  if (!showNut) out += `<text x="2" y="${top + fDy * 0.55}" font-size="10" fill="var(--tonus-text-muted)">${ch.base_fret}fr</text>`;
  for (let f = 1; f <= 4; f++) out += `<line x1="${left}" y1="${top + f * fDy}" x2="${left + gw}" y2="${top + f * fDy}" stroke="var(--tonus-border)"/>`;
  for (let s = 0; s < sCount; s++) out += `<line x1="${left + s * sDx}" y1="${top}" x2="${left + s * sDx}" y2="${top + gh}" stroke="var(--tonus-border)"/>`;
  if (ch.barre) {
    const rel = Math.max(1, Math.min(4, ch.barre.fret - ch.base_fret + 1));
    const bx = left + ch.barre.from_string * sDx - 4;
    const bw = (ch.barre.to_string - ch.barre.from_string) * sDx + 8;
    const by = top + (rel - 0.5) * fDy - 7;
    out += `<rect x="${bx}" y="${by}" width="${bw}" height="14" rx="7" fill="var(--tonus-accent)" opacity="0.45"/>`;
  }
  ch.frets.forEach((fret, s) => {
    const x = left + s * sDx;
    if (fret < 0) out += `<text x="${x}" y="12" text-anchor="middle" font-size="11" fill="var(--tonus-text-muted)">×</text>`;
    else if (fret === 0) out += `<circle cx="${x}" cy="9" r="4" fill="none" stroke="var(--tonus-accent-bright)" stroke-width="1.5"/>`;
    else {
      const rel = Math.max(1, Math.min(4, fret - ch.base_fret + 1));
      out += `<circle cx="${x}" cy="${top + (rel - 0.5) * fDy}" r="7.5" fill="var(--tonus-accent-bright)"/>`;
    }
  });
  out += `</svg>`;
  return out;
}

function transposeChordName(name: string, semitones: number): string {
  if (semitones === 0) return name;
  const slash = name.indexOf("/");
  if (slash > 0 && slash < name.length - 1) {
    return `${transposeSingleChord(name.slice(0, slash), semitones)}/${transposeSingleChord(name.slice(slash + 1), semitones)}`;
  }
  return transposeSingleChord(name, semitones);
}

function transposeSingleChord(symbol: string, semitones: number): string {
  const m = /^([A-G])([#b]?)(.*)$/.exec(symbol);
  if (!m) return symbol;
  const baseIdx = SHARPS.indexOf(m[1]);
  if (baseIdx < 0) return symbol;
  const acc = m[2] === "#" ? 1 : m[2] === "b" ? -1 : 0;
  const next = (baseIdx + acc + semitones + 24) % 12;
  const useFlat = m[2] === "b" || state.accidental === "flats";
  return `${(useFlat ? FLATS : SHARPS)[next]}${m[3]}`;
}

function selectTuningPreset(presetId: string): void {
  state.presetId = presetId;
  state.selectedStringIdx = 0;
  state.tunedStrings.clear();
  pickerState.open = false;
  pickerState.confirmDeleteId = null;
  configureTuner();
  render();
}

function openFamilyDetail(familyId: string): void {
  if (familyId === "chromatic") {
    const chr = presets.find((p) => p.instrument === "chromatic" || p.id === "chromatic");
    if (chr) {
      selectTuningPreset(chr.id);
      return;
    }
  }
  pickerState.level = "family";
  pickerState.selectedFamilyId = familyId;
  pickerState.confirmDeleteId = null;
  const active = currentPreset();
  const famPresets = presets.filter((p) => presetFamily(p) === familyId);
  const variants = variantsForFamily(famPresets, familyId);
  if (active && presetFamily(active) === familyId) {
    const v = presetVariant(active);
    pickerState.selectedVariant = variants.includes(v) ? v : (variants[0] || "");
    const activeCat = presetCategory(active);
    pickerState.expandedCategories = new Set<string>(activeCat === "standard" ? ["standard"] : ["standard", activeCat]);
  } else {
    pickerState.selectedVariant = variants[0] || "";
    pickerState.expandedCategories = new Set<string>(["standard"]);
  }
  render();
}

function wireTuningPickerEvents(main: HTMLElement, _activePreset: TuningPreset | undefined): void {
  if (!pickerState.open) return;
  const closePicker = () => {
    pickerState.open = false;
    pickerState.confirmDeleteId = null;
    render();
  };
  document.getElementById("picker-close-btn")?.addEventListener("click", closePicker);
  document.getElementById("tonus-picker-backdrop")?.addEventListener("click", (ev) => {
    if ((ev.target as HTMLElement)?.id === "tonus-picker-backdrop") closePicker();
  });
  document.getElementById("picker-back-btn")?.addEventListener("click", () => {
    pickerState.level = "families";
    pickerState.confirmDeleteId = null;
    render();
  });
  const searchEl = document.getElementById("picker-search-input") as HTMLInputElement | null;
  if (searchEl) {
    searchEl.placeholder = t("tuningPicker", "searchPlaceholder", "Search instruments, tunings, or notes…");
  }
  searchEl?.addEventListener("input", () => {
    pickerState.searchQuery = searchEl.value;
    const pos = searchEl.selectionStart ?? searchEl.value.length;
    render();
    const nextSearch = document.getElementById("picker-search-input") as HTMLInputElement | null;
    if (nextSearch) {
      nextSearch.focus();
      try { nextSearch.setSelectionRange(pos, pos); } catch {}
    }
  });
  document.getElementById("picker-clear-search")?.addEventListener("click", () => {
    pickerState.searchQuery = "";
    render();
  });
  main.querySelectorAll<HTMLButtonElement>("[data-picker-family]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const famId = btn.dataset.pickerFamily;
      if (famId) openFamilyDetail(famId);
    });
  });
  main.querySelectorAll<HTMLButtonElement>("[data-picker-variant]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const v = btn.dataset.pickerVariant;
      if (v) {
        pickerState.selectedVariant = v;
        const active = currentPreset();
        if (active && presetVariant(active) === v && presetCategory(active) !== "standard") {
          pickerState.expandedCategories = new Set(["standard", presetCategory(active)]);
        } else {
          pickerState.expandedCategories = new Set(["standard"]);
        }
        render();
      }
    });
  });
  main.querySelectorAll<HTMLButtonElement>("[data-picker-cat-toggle]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const cat = btn.dataset.pickerCatToggle;
      if (!cat) return;
      if (pickerState.expandedCategories.has(cat)) pickerState.expandedCategories.delete(cat);
      else pickerState.expandedCategories.add(cat);
      render();
    });
  });
  main.querySelectorAll<HTMLButtonElement>("[data-picker-select]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const pid = btn.dataset.pickerSelect;
      if (pid) selectTuningPreset(pid);
    });
  });
  main.querySelectorAll<HTMLButtonElement>("[data-picker-dup]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const pid = btn.dataset.pickerDup;
      const src = allPresets().find((p) => p.id === pid);
      if (!src) return;
      pickerState.selectedFamilyId = "custom";
      pickerState.level = "custom_editor";
      pickerState.editor = duplicatePresetIntoDraft(src, t, loc);
      pickerState.confirmDeleteId = null;
      render();
    });
  });
  main.querySelectorAll<HTMLButtonElement>("[data-picker-edit-custom]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const cid = btn.dataset.pickerEditCustom;
      const found = customPresets.find((c) => c.id === cid);
      if (!found) return;
      pickerState.selectedFamilyId = "custom";
      pickerState.level = "custom_editor";
      pickerState.editor = {
        id: found.id,
        name: found.name.en || found.short_name,
        instrument: found.instrument,
        pairedCourses: Boolean(found.paired_courses),
        strings: found.strings.map((s) => ({ midi: s.midi })),
      };
      pickerState.confirmDeleteId = null;
      render();
    });
  });
  document.getElementById("picker-new-custom")?.addEventListener("click", () => {
    pickerState.selectedFamilyId = "custom";
    pickerState.level = "custom_editor";
    pickerState.editor = createBlankCustomDraft("guitar");
    pickerState.confirmDeleteId = null;
    render();
  });
  const ed = pickerState.editor;
  if (pickerState.level === "custom_editor" && ed) {
    const nameInput = document.getElementById("custom-name-input") as HTMLInputElement | null;
    if (nameInput) {
      nameInput.placeholder = t("customTuning", "namePlaceholder", "e.g. Open Dsus4");
    }
    nameInput?.addEventListener("input", () => {
      ed.name = nameInput.value;
      ed.error = undefined;
    });
    const instSelect = document.getElementById("custom-inst-select") as HTMLSelectElement | null;
    instSelect?.addEventListener("change", () => {
      ed.instrument = instSelect.value;
    });
    document.getElementById("custom-str-dec")?.addEventListener("click", () => {
      if (ed.strings.length > 1) {
        ed.strings.pop();
        if (ed.strings.length !== 6 && ed.strings.length !== 8 && ed.strings.length !== 12) {
          ed.pairedCourses = false;
        }
        render();
      }
    });
    document.getElementById("custom-str-inc")?.addEventListener("click", () => {
      if (ed.strings.length < MAX_CUSTOM_STRINGS) {
        const lastMidi = ed.strings[ed.strings.length - 1]?.midi ?? 64;
        ed.strings.push({ midi: Math.min(108, lastMidi + 4) });
        render();
      }
    });
    const pairedToggle = document.getElementById("custom-paired-toggle") as HTMLInputElement | null;
    pairedToggle?.addEventListener("change", () => {
      ed.pairedCourses = pairedToggle.checked;
      render();
    });
    main.querySelectorAll<HTMLButtonElement>("[data-custom-midi-dec]").forEach((btn) => {
      btn.addEventListener("click", () => {
        const idx = Number(btn.dataset.customMidiDec);
        if (ed.strings[idx] && ed.strings[idx].midi > 12) {
          ed.strings[idx].midi -= 1;
          render();
        }
      });
    });
    main.querySelectorAll<HTMLButtonElement>("[data-custom-midi-inc]").forEach((btn) => {
      btn.addEventListener("click", () => {
        const idx = Number(btn.dataset.customMidiInc);
        if (ed.strings[idx] && ed.strings[idx].midi < 108) {
          ed.strings[idx].midi += 1;
          render();
        }
      });
    });
    main.querySelectorAll<HTMLButtonElement>("[data-custom-play]").forEach((btn) => {
      btn.addEventListener("click", () => {
        const midi = Number(btn.dataset.customPlay);
        if (Number.isFinite(midi)) void playReferenceTone(midi, true);
      });
    });
    document.getElementById("custom-save-tune")?.addEventListener("click", () => {
      if (nameInput) ed.name = nameInput.value;
      const latest = loadStoredCustomTunings(presets);
      const res = buildCustomTuningFromDraft(ed, presets, latest);
      if (!res.ok) {
        ed.error = res.error;
        render();
        return;
      }
      const merged = [...latest];
      const existingIdx = merged.findIndex((c) => c.id === res.tuning.id);
      if (existingIdx >= 0) merged[existingIdx] = res.tuning;
      else merged.push(res.tuning);
      if (!saveStoredCustomTunings(merged)) {
        ed.error = t("customTuning", "saveFailed", "Could not save custom tuning to browser storage.");
        render();
        return;
      }
      customPresets = merged;
      pickerState.editor = null;
      selectTuningPreset(res.tuning.id);
    });
    document.getElementById("custom-duplicate-btn")?.addEventListener("click", () => {
      if (nameInput) ed.name = nameInput.value;
      ed.id = null;
      ed.name = `${ed.name.trim() || "Custom"} (Copy)`.slice(0, 80);
      pickerState.confirmDeleteId = null;
      render();
    });
    document.getElementById("custom-delete-ask")?.addEventListener("click", () => {
      pickerState.confirmDeleteId = ed.id;
      render();
    });
    document.getElementById("custom-delete-confirm")?.addEventListener("click", () => {
      if (!ed.id) return;
      const latest = loadStoredCustomTunings(presets).filter((c) => c.id !== ed.id);
      if (!saveStoredCustomTunings(latest)) {
        ed.error = t("customTuning", "deleteFailed", "Could not delete custom tuning from browser storage.");
        render();
        return;
      }
      customPresets = latest;
      if (state.presetId === ed.id) {
        state.presetId = presets[0]?.id || "guitar-standard";
        state.selectedStringIdx = 0;
        state.tunedStrings.clear();
        configureTuner();
      }
      pickerState.editor = null;
      pickerState.confirmDeleteId = null;
      pickerState.level = "family";
      pickerState.selectedFamilyId = "custom";
      render();
    });
    document.getElementById("custom-cancel-btn")?.addEventListener("click", () => {
      pickerState.editor = null;
      pickerState.confirmDeleteId = null;
      pickerState.level = "family";
      pickerState.selectedFamilyId = "custom";
      render();
    });
  }
}

function render(): void {
  document.documentElement.dataset.theme = state.theme;
  document.documentElement.lang = state.lang;
  document.documentElement.dir = RTL_LANGS.has(state.lang) ? "rtl" : "ltr";
  const appTitle = document.getElementById("app-title");
  if (appTitle) appTitle.textContent = (i18n[state.lang] && i18n[state.lang]!.appName) || "Tonus";

  document.querySelectorAll<HTMLButtonElement>(".tonus-nav-btn").forEach((btn) => {
    const tab = btn.dataset.tab as TabId;
    btn.textContent = t("nav", tab, tab[0].toUpperCase() + tab.slice(1));
    if (tab === state.tab) btn.setAttribute("aria-current", "page");
    else btn.removeAttribute("aria-current");
  });

  const micBtn = document.getElementById("mic-toggle-btn");
  if (micBtn) {
    const startLbl = t("tuner", "listenLabel", "Listen");
    const stopLbl = t("tuner", "micOn", "Live");
    micBtn.textContent = state.micActive ? stopLbl : startLbl;
    micBtn.setAttribute("aria-pressed", String(state.micActive));
    micBtn.hidden = state.tab !== "tuner" && !state.micActive;
  }

  const main = document.getElementById("app-main");
  if (!main) return;
  if (theory === null && (state.tab === "chords" || state.tab === "rhythms")) {
    main.textContent = state.lang.startsWith("zh") ? "乐谱资源加载失败，请检查网络并刷新页面重试。" : "Music library unavailable. Check your connection and reload this page.";
    return;
  }

  if (state.tab === "tuner") {
    const d = computeTunerDisplay();
    const preset = d.preset;
    const isGuitar = preset?.instrument === "guitar";
    const is6Choice = Boolean(preset && preset.strings.length === 6 && !preset.paired_courses && (preset.headstock_type === "3x3" || preset.headstock_type === "6inline"));
    const { hasPitch, isActive, hasLiveAudio, inTune, effectiveDir, MAX_ANGLE, needleAngle, targetStr, targetFreqHz, heroLabel, centsDisplay, freqDisplay, levelPct, status, pitchCol } = d;
    const tolAngle = Math.max(3, needleAngleDeg(state.toleranceCents, true, MAX_ANGLE));
    const arcCX = 180;
    const arcCY = 196;
    const arcR = 152;
    lastHeadstockSig = `${state.presetId}:${state.selectedStringIdx}:${hasPitch ? state.matchedStringIdx : -1}:${inTune ? 1 : 0}:${state.tunedStrings.size}`;

    const tickCentsList = [-200, -100, ...Array.from({ length: 21 }, (_, idx) => -50 + idx * 5), 100, 200];
    const ticksSvg = tickCentsList.map((c) => {
      const ang = needleAngleDeg(c, true, MAX_ANGLE);
      const isOuterMajor = Math.abs(c) === 200;
      const isMajor = (c % 25 === 0 && Math.abs(c) <= 50) || isOuterMajor;
      const isMid = c % 10 === 0 && !isMajor;
      const outer = polarToCartesian(arcCX, arcCY, arcR - 11, ang);
      const inner = polarToCartesian(arcCX, arcCY, arcR - (isMajor ? 28 : isMid ? 21 : 17), ang);
      const lbl = polarToCartesian(arcCX, arcCY, arcR - 41, ang);
      const stroke = c === 0 ? "var(--tonus-accent-bright)" : isMajor ? "var(--tonus-text-muted)" : "var(--tonus-border-strong)";
      const lw = c === 0 ? "2.4" : isMajor ? "1.8" : "1.1";
      const txt = isMajor ? `<text x="${lbl.x.toFixed(1)}" y="${(lbl.y + 3).toFixed(1)}" text-anchor="middle" fill="${c === 0 ? "var(--tonus-accent-bright)" : "var(--tonus-text-muted)"}" font-size="${isOuterMajor ? "9" : "10"}" font-family="var(--tonus-font-mono)" font-weight="${c === 0 ? 700 : 500}">${c > 0 ? `+${c}` : c}</text>` : "";
      return `<line x1="${inner.x.toFixed(1)}" y1="${inner.y.toFixed(1)}" x2="${outer.x.toFixed(1)}" y2="${outer.y.toFixed(1)}" stroke="${stroke}" stroke-width="${lw}" stroke-linecap="round"/>${txt}`;
    }).join("");

    const needleCol = pitchCol;
    const ledBars = Array.from({ length: 12 }, (_, idx) => {
      const lit = isActive && levelPct >= (idx + 1) * (100 / 12) - 4;
      const bg = !lit ? "var(--tonus-border-subtle)" : idx >= 10 ? "var(--tonus-meter-clip)" : idx >= 8 ? "var(--tonus-flat)" : "var(--tonus-accent-bright)";
      return `<span class="tonus-led-seg" style="background:${bg};"></span>`;
    }).join("");

    const chipGroups = preset && preset.strings.length > 0
      ? buildPresetChipGroups(preset, (midi, tuningIsFlat) => {
          const pc = ((midi % 12) + 12) % 12;
          const useFlats = state.accidental === "flats" || (state.accidental === "auto" && tuningIsFlat);
          return (useFlats ? FLATS : SHARPS)[pc];
        })
      : [];
    const noteStrip = preset && preset.strings.length > 0
      ? `<div class="tonus-note-strip">${chipGroups.map((grp) => {
          if (grp.isPaired) {
            return `<div class="tonus-course-card">${grp.items.map((it) => {
              const act = state.selectedStringIdx === it.idx;
              const tun = state.tunedStrings.has(it.id);
              return `<button type="button" class="tonus-note-chip tonus-note-chip-half ${act ? "tonus-note-chip-active" : tun ? "tonus-note-chip-tuned" : ""}" data-peg="${it.idx}">${esc(it.text)}</button>`;
            }).join("")}</div>`;
          }
          const it = grp.items[0];
          const s = preset.strings[it.idx];
          const act = state.selectedStringIdx === it.idx;
          const tun = state.tunedStrings.has(s.id);
          const lbl = preset.strings.length >= 7 ? it.text : displayNoteForString(s, isGuitar, false);
          return `<button type="button" class="tonus-note-chip ${act ? "tonus-note-chip-active" : tun ? "tonus-note-chip-tuned" : ""}" data-peg="${it.idx}">${esc(lbl)}</button>`;
        }).join("")}</div>`
      : "";

    const styleBar = is6Choice
      ? `<div class="tonus-style-switcher" role="group" aria-label="Headstock style">${(["acoustic", "electric", "classical", "minimal"] as HeadstockStyle[]).map((hs) => `<button type="button" class="tonus-style-tab" data-hs-pick="${hs}" aria-pressed="${state.headstock === hs}">${esc(t("headstock", hs, hs))}</button>`).join("")}</div>`
      : "";

    const smart = state.tunerCapo !== -2;
    const scanning = state.tunerCapo === -1;
    const zh = state.lang.startsWith("zh");
    const scanStatus = scanning
      ? state.micActive ? (zh ? "识别中 · 请逐根拨空弦" : "Listening · Pluck each open string separately")
        : (zh ? "请开启麦克风" : "Turn on the microphone")
      : state.tunerCapo === 0 ? (zh ? "已识别 · 无变调夹" : "Detected · No capo")
        : (zh ? `已识别 · 第 ${state.tunerCapo} 品` : `Detected · Capo ${state.tunerCapo}`);
    const triggerLabel = preset ? localizedPresetName(preset, t, loc) : "Standard";
    const triggerBadge = preset ? compactPresetBadge(preset, t) : "";
    const pickerHtml = buildTuningPickerDialogHtml({
      picker: pickerState,
      families,
      builtins: presets,
      customs: customPresets,
      activePresetId: state.presetId,
      accidentalPref: state.accidental,
      t,
      loc,
      spellNote: (midi, tuningIsFlat) => {
        const pc = ((midi % 12) + 12) % 12;
        return (tuningIsFlat ? FLATS : SHARPS)[pc];
      },
    });

    main.innerHTML = `
      <div class="tonus-toolbar">
        <button type="button" class="tonus-picker-trigger" id="tuning-picker-trigger" aria-haspopup="dialog" aria-expanded="${pickerState.open}">
          <span class="tonus-picker-trigger-name">${esc(triggerLabel)}</span>
          ${triggerBadge ? `<span class="tonus-picker-trigger-badge">${esc(triggerBadge)}</span>` : ""}
          <span class="tonus-picker-trigger-chev" aria-hidden="true">▾</span>
        </button>
        ${preset?.instrument === "guitar" ? `<div class="tonus-chip-row">
          <button type="button" class="tonus-chip" data-mat="steel" aria-pressed="${state.material === "steel"}">${t("settings", "stringSteel", "Steel")}</button>
          <button type="button" class="tonus-chip" data-mat="nylon" aria-pressed="${state.material === "nylon"}">${t("settings", "stringNylon", "Nylon")}</button>
        </div>` : ""}
        ${supportsSmartTuning(preset) ? `<div class="tonus-chip-row" id="tuner-capo-controls">
          ${state.hasChorda ? `<button type="button" class="tonus-chip" id="tuner-capo-toggle" aria-pressed="${smart}">${smart
            ? (zh ? "退出智能调弦" : "Exit smart tuning")
            : (zh ? "智能调弦 · 自动跟随变调夹" : "Smart tuning · Follow capo")}</button>
          ${smart ? `<span id="tuner-capo-status" role="status">${scanStatus}</span>` : ""}
          ${state.tunerCapo >= 0 && state.autoMode ? `<span class="tonus-muted">${zh ? "高亮为实时，其余为上次稳定读数" : "Highlighted: live · Others: last stable reading"}</span>` : ""}
          ${smart && !state.autoMode ? `<span class="tonus-muted">${zh ? "已锁弦，切回自动即可跟随变调夹" : "String locked · Switch to Auto to follow the capo"}</span>` : ""}`
            : `<span class="tonus-muted">${zh ? "请刷新页面以使用智能调弦" : "Reload to enable smart tuning"}</span>`}
        </div>` : ""}
      </div>
      ${state.tunerCapo >= 0 && state.autoMode && preset ? `<div id="tuner-string-summary" role="group" aria-label="${zh ? "各弦偏差（音分）" : "String offsets in cents"}"
        style="--strings:${preset.strings.length};--compact:${preset.strings.length === 6 ? 3 : preset.strings.length > 6 ? 4 : preset.strings.length}">
        ${preset.strings.map((s, i) => `<div>${s.string_number ?? preset.strings.length - i} · ${esc(displayNoteForString(s, isGuitar, true))}<strong data-string-cents="${i}"></strong></div>`).join("")}
      </div>` : ""}
      <div class="tonus-tuner-grid">
        <section class="tonus-panel tonus-gauge-card">
          <div id="tonus-gauge-glow" class="tonus-gauge-glow" style="opacity:${hasPitch ? 1 : hasLiveAudio ? 0.5 : 0};background:${inTune ? "radial-gradient(circle at 50% 40%, var(--tonus-accent-soft), transparent 64%)" : "radial-gradient(circle at 50% 40%, var(--tonus-warn-glow), transparent 64%)"};" aria-hidden="true"></div>
          <div class="tonus-status-row tonus-gauge-layer">
            <span id="tonus-gauge-status" style="color:${pitchCol};font-weight:500;">${esc(status)}</span>
            <div class="tonus-chip-row" style="gap:6px;">
              <button type="button" class="tonus-icon-btn" id="gauge-mic-btn" aria-pressed="${state.micActive}" aria-label="${t("tuner", state.micActive ? "micOn" : "micOff", "Mic")}" title="${t("tuner", state.micActive ? "micOn" : "micOff", "Mic")}">
                <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 2a3 3 0 0 0-3 3v7a3 3 0 0 0 6 0V5a3 3 0 0 0-3-3Z"/><path d="M19 10v2a7 7 0 0 1-14 0v-2"/><line x1="12" y1="19" x2="12" y2="22"/></svg>
              </button>
              <button type="button" class="tonus-icon-btn" id="gauge-selftest-btn" ${smart ? "disabled" : ""} aria-pressed="${state.selfTesting}" aria-label="${t("tuner", "selfTest", "Test")}" title="${t("tuner", "selfTest", "Test")}">
                <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polyline points="22 12 18 12 15 21 9 3 6 12 2 12"/></svg>
              </button>
              <button type="button" class="tonus-icon-btn" id="gauge-tone-btn" ${targetFreqHz ? "" : "disabled"} aria-label="${t("tuner", "playRef", "Tone")}" title="${t("tuner", "playRef", "Tone")}">
                <svg viewBox="0 0 24 24" fill="none" stroke="var(--tonus-accent)" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polygon points="11 5 6 9 2 9 2 15 6 15 11 19 11 5"/><path d="M15.54 8.46a5 5 0 0 1 0 7.07"/><path d="M19.07 4.93a10 10 0 0 1 0 14.14"/></svg>
              </button>
            </div>
          </div>

          <div class="tonus-arc-wrap tonus-gauge-layer">
            <svg viewBox="0 0 360 212" class="tonus-arc-svg" aria-hidden="true">
              <defs><filter id="tonusNeedleGlow" x="-40%" y="-40%" width="180%" height="180%"><feGaussianBlur stdDeviation="3.5" result="blur"/><feMerge><feMergeNode in="blur"/><feMergeNode in="SourceGraphic"/></feMerge></filter></defs>
              <path d="${describeArc(arcCX, arcCY, arcR, -MAX_ANGLE - 3, MAX_ANGLE + 3)}" fill="none" stroke="var(--tonus-border-subtle)" stroke-width="12" stroke-linecap="round"/>
              <path d="${describeArc(arcCX, arcCY, arcR, -MAX_ANGLE, MAX_ANGLE)}" fill="none" stroke="var(--tonus-border-strong)" stroke-width="2" stroke-linecap="round"/>
              <path id="tonus-gauge-tol-arc" d="${describeArc(arcCX, arcCY, arcR, -tolAngle, tolAngle)}" fill="none" stroke="var(--tonus-accent-bright)" stroke-width="${inTune ? "6.5" : "4"}" stroke-linecap="round" opacity="${inTune ? "1" : "0.55"}" ${inTune ? 'filter="url(#tonusNeedleGlow)"' : ""}/>
              ${ticksSvg}
              <g id="tonus-gauge-needle-g" style="transform-origin:${arcCX}px ${arcCY}px;transform:rotate(${needleAngle.toFixed(2)}deg);transition:${hasPitch ? "transform 45ms linear" : "transform 420ms cubic-bezier(0.22,1,0.36,1)"};" opacity="${hasPitch ? "1" : "0.32"}">
                <polygon id="tonus-gauge-needle-poly" points="${arcCX - 2.8},${arcCY - 82} ${arcCX + 2.8},${arcCY - 82} ${arcCX + 0.7},${arcCY - arcR + 6} ${arcCX - 0.7},${arcCY - arcR + 6}" fill="${needleCol}" ${hasPitch ? 'filter="url(#tonusNeedleGlow)"' : ""}/>
                <circle id="tonus-gauge-needle-dot" cx="${arcCX}" cy="${arcCY - arcR + 2}" r="${inTune ? "4.5" : "3.2"}" fill="${needleCol}"/>
              </g>
              <circle id="tonus-gauge-hero-circle" cx="${arcCX}" cy="${arcCY - 44}" r="54" fill="var(--tonus-well-top)" stroke="${inTune ? "var(--tonus-accent-bright)" : "var(--tonus-border-subtle)"}" stroke-width="${inTune ? "1.8" : "1"}"/>
            </svg>
            <div class="tonus-hero-overlay">
              <div class="tonus-hero-ring-stage">
                ${hasLiveAudio || hasPitch ? `<span class="tonus-hero-sound-ring" style="border-color:${hasPitch ? pitchCol : "var(--tonus-flat)"};"></span>` : ""}
                ${state.lockBurstKey > 0 && inTune ? `<span class="tonus-lock-ring"></span>` : ""}
                <div id="tonus-gauge-note-row" class="tonus-hero-note-row" style="transform:scale(${hasPitch ? (1 + Math.min(0.08, state.rms * 0.35)).toFixed(3) : "1"});">
                  <svg id="tonus-gauge-chev-flat" class="tonus-hero-chevron" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round" style="color:${pitchCol};opacity:${hasPitch && effectiveDir === 1 ? "1" : "0"};transform:${hasPitch && effectiveDir === 1 ? "translateX(0)" : "translateX(4px)"};"><polyline points="15 18 9 12 15 6"/></svg>
                  <span id="tonus-gauge-note" class="tonus-hero-note-text" style="color:${inTune ? "var(--tonus-accent-bright)" : "var(--tonus-text)"};">${esc(heroLabel)}</span>
                  <svg id="tonus-gauge-chev-sharp" class="tonus-hero-chevron" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round" style="color:${pitchCol};opacity:${hasPitch && effectiveDir === 2 ? "1" : "0"};transform:${hasPitch && effectiveDir === 2 ? "translateX(0)" : "translateX(-4px)"};"><polyline points="9 18 15 12 9 6"/></svg>
                </div>
              </div>
            </div>
          </div>

          <div class="tonus-hero-sub tonus-gauge-layer">
            <span id="tonus-gauge-cents" style="color:${pitchCol};">${centsDisplay} ¢</span>
            <span aria-hidden="true">·</span>
            <span id="tonus-gauge-freq">${esc(freqDisplay)}</span>
          </div>

          <div class="tonus-well tonus-gauge-layer">
            <canvas id="tonus-trail-canvas" class="tonus-trail-canvas"></canvas>
            <div class="tonus-well-hints" ${scanning ? 'style="visibility:hidden"' : ""}>
              <span id="tonus-gauge-hint-flat" style="${hasPitch && effectiveDir === 1 ? `color:${pitchCol};` : ""}">← ${esc(t("tuner", "tighten", "Tighten"))}</span>
              <span id="tonus-gauge-hint-sharp" style="${hasPitch && effectiveDir === 2 ? `color:${pitchCol};` : ""}">${esc(t("tuner", "loosen", "Loosen"))} →</span>
            </div>
          </div>

          <div class="tonus-gauge-footer tonus-gauge-layer">
            <span class="tonus-mono tonus-muted" style="font-size:11px;">${isActive ? `${state.selfTesting ? esc(t("tuner", "selfTest", "Test")) : esc(t("tuner", "defaultMic", "Default Mic"))} · ` : ""}A4 ${state.a4Hz} Hz · ±${state.toleranceCents}¢</span>
            <div class="tonus-led-wrap" aria-label="dB">
              <span id="tonus-gauge-db" class="tonus-led-label">${isActive ? (state.db <= -75 ? "—" : `${Math.round(state.db)} dB`) : esc(t("tuner", "micOff", "Standby"))}</span>
              <div id="tonus-gauge-leds" class="tonus-led-row">${ledBars}</div>
            </div>
          </div>
        </section>

        <section class="tonus-panel tonus-headstock-card">
          <div class="tonus-status-row">
            <div class="tonus-hs-header-text">
              <div class="tonus-hs-title">${esc(preset ? localizedPresetName(preset, t, loc) : t("headstock", state.headstock, state.headstock))}</div>
              <div id="tonus-hs-sub" ${scanning || (smart && !state.autoMode) ? "hidden" : ""} class="tonus-hs-sub">${esc(t("tuner", "tunedProgress", "Tuned"))} ${state.tunedStrings.size}/${preset?.strings.length || 0} · ${esc(t("tuner", "tapPegHint", "Tap peg to hear"))}</div>
            </div>
            <button type="button" class="tonus-chip" id="auto-mode-btn" ${scanning ? "disabled" : ""} aria-pressed="${state.autoMode}">${state.autoMode ? t("tuner", "autoMode", "Auto") : t("tuner", "manualMode", "Lock")}</button>
          </div>
          ${styleBar}
          <div id="tonus-headstock-wrap">${preset ? buildHeadstockStageHtml(preset) : ""}</div>
          ${noteStrip}
        </section>
      </div>
      ${pickerHtml}`;
    if (state.tunerCapo >= 0) renderStringCents();
    renderGaugeOnly(false);
    document.getElementById("tuning-picker-trigger")?.addEventListener("click", () => {
      pickerState.open = true;
      pickerState.level = "families";
      pickerState.searchQuery = "";
      pickerState.confirmDeleteId = null;
      render();
    });
    wireTuningPickerEvents(main, currentPreset());
    document.getElementById("tuner-capo-toggle")?.addEventListener("click", () => {
      configureTuner(!smart);
      render();
      if (!smart && !state.micActive) void ensureMicCapture();
    });
    main.querySelectorAll<HTMLButtonElement>("[data-mat]").forEach((b) => b.addEventListener("click", () => {
      if (state.material === b.dataset.mat) return;
      state.material = b.dataset.mat as "steel" | "nylon";
      configureTuner();
      render();
    }));
    main.querySelectorAll<HTMLButtonElement>("[data-hs-pick]").forEach((b) => b.addEventListener("click", () => {
      state.headstock = b.dataset.hsPick as HeadstockStyle;
      render();
    }));
    if (scanning) main.querySelectorAll<HTMLButtonElement>("[data-peg]").forEach((b) => { b.disabled = true; });
    main.querySelectorAll<HTMLButtonElement>("[data-peg]").forEach((b) => b.addEventListener("click", () => selectTunerString(Number(b.dataset.peg))));
    document.getElementById("auto-mode-btn")?.addEventListener("click", () => {
      state.autoMode = !state.autoMode;
      clearTunerReadings();
      pushWorkletConfig();
      render();
    });
    document.getElementById("gauge-mic-btn")?.addEventListener("click", () => {
      toggleMic().catch((err) => console.error("AudioWorklet start failed", err));
    });
    document.getElementById("gauge-selftest-btn")?.addEventListener("click", () => {
      runSelfTest();
    });
    document.getElementById("gauge-tone-btn")?.addEventListener("click", () => {
      const liveTarget = resolveTargetString();
      if (liveTarget) {
        void playReferenceTone(liveTarget.midi);
      }
    });
  } else if (state.tab === "metronome") {
    const beats = state.sigNum === 6 && state.sigDen === 8 && state.compound68 ? 2 : state.sigNum;
    const isCompound68 = state.sigNum === 6 && state.sigDen === 8 && state.compound68;
    main.innerHTML = `
      <section class="tonus-panel">
        <div class="tonus-status-row">
          <span id="tonus-metro-bar" class="tonus-mono tonus-muted">${t("metronome", "bar", "Bar")} ${state.metroBarCount}</span>
          <span class="tonus-mono tonus-accent">${state.sigNum}/${state.sigDen}${state.compound68 && state.sigNum === 6 ? " [3+3]" : ""}</span>
        </div>
        <div class="tonus-metro-hero">
          <button type="button" class="tonus-btn" id="bpm-dec">−</button>
          <div class="tonus-metro-bpm tonus-mono" id="metro-bpm">${state.bpm}</div>
          <button type="button" class="tonus-btn" id="bpm-inc">+</button>
        </div>
        <input class="tonus-range" type="range" min="20" max="300" value="${state.bpm}" id="bpm-slider" aria-label="BPM" />
        <div class="tonus-beat-row">
          <button type="button" class="tonus-btn tonus-btn-accent" id="metro-toggle">${state.metroRunning ? t("metronome", "stop", "Stop") : t("metronome", "start", "Start")}</button>
          <button type="button" class="tonus-btn" id="metro-tap">${t("metronome", "tap", "Tap")}</button>
          <button type="button" class="tonus-btn" id="metro-reset">${t("metronome", "resetTimer", "Reset")}</button>
        </div>
      </section>
      <section class="tonus-panel">
        <div id="tonus-metro-beats" class="tonus-beat-row">
          ${Array.from({ length: beats }, (_, i) => `<button type="button" data-metro-beat="${i}" class="tonus-beat-dot tonus-mono ${state.metroRunning && state.metroBeatIndex === i ? "tonus-beat-dot-active" : ""}">${i + 1}</button>`).join("")}
        </div>
      </section>
      <section class="tonus-panel">
        <div class="tonus-setting-row">
          <strong>${t("metronome", "signature", "Signature")}</strong>
          <div class="tonus-chip-row">
            ${[[2, 4], [3, 4], [4, 4], [6, 8]].map(([n, d]) => `<button type="button" class="tonus-chip" data-sig="${n}/${d}" aria-pressed="${state.sigNum === n && state.sigDen === d}">${n}/${d}</button>`).join("")}
          </div>
        </div>
        <div class="tonus-setting-row">
          <strong>${t("metronome", "sound", "Click")}</strong>
          <div class="tonus-chip-row">
            ${([[0, t("metronome", "soundWood", "Wood")], [1, t("metronome", "soundDigital", "Beep")], [2, t("metronome", "soundRim", "Rim")]] as Array<[number, string]>).map(([v, lbl]) => `<button type="button" class="tonus-chip" data-mvoice="${v}" aria-pressed="${state.metroVoice === v}">${lbl}</button>`).join("")}
          </div>
        </div>
        <div class="tonus-setting-row">
          <label for="swing-slider"><strong>${t("metronome", "swing", "Swing")}</strong> <span id="swing-pct-label" class="tonus-mono tonus-muted">${isCompound68 ? "N/A (6/8)" : `${Math.round(state.swingBps / 100)}%`}</span></label>
          <input class="tonus-range" type="range" min="50" max="75" value="${Math.round(state.swingBps / 100)}" id="swing-slider" aria-label="Swing percentage" ${isCompound68 ? "disabled" : ""} />
        </div>
        <div class="tonus-setting-row">
          <strong class="tonus-tabular">${t("metronome", "trainer", "BPM Ramp")} (${state.trainerTargetBpm})</strong>
          <button type="button" role="switch" class="tonus-switch" id="trainer-toggle" aria-checked="${state.trainerEnabled}" aria-label="${t("metronome", "trainer", "BPM Ramp")}"><span class="tonus-switch-thumb"></span></button>
        </div>
      </section>`;
    document.getElementById("bpm-dec")?.addEventListener("click", () => { state.bpm = Math.max(20, state.bpm - 1); pushMetroConfig(); syncMetroVisualTimer(); render(); });
    document.getElementById("bpm-inc")?.addEventListener("click", () => { state.bpm = Math.min(300, state.bpm + 1); pushMetroConfig(); syncMetroVisualTimer(); render(); });
    document.getElementById("bpm-slider")?.addEventListener("input", (e) => {
      state.bpm = Number((e.target as HTMLInputElement).value);
      document.getElementById("metro-bpm")!.textContent = String(state.bpm);
      pushMetroConfig();
      syncMetroVisualTimer();
    });
    document.getElementById("metro-toggle")?.addEventListener("click", () => {
      const nextRunning = !state.metroRunning;
      state.metroRunning = nextRunning;
      prevMetroBeat = -1;
      syncMetroVisualTimer();
      render();
      if (nextRunning) {
        void ensureSynthWorklet().then((node) => {
          if (!node || !state.metroRunning) return;
          pushMetroConfig();
          node.port.postMessage({ type: "metroCmd", cmd: 0 });
        }).catch((err) => {
          console.error("Metronome worklet start failed", err);
          state.metroRunning = false;
          syncMetroVisualTimer();
          render();
        });
      } else {
        workletNode?.port.postMessage({ type: "metroCmd", cmd: 1 });
      }
    });
    document.getElementById("metro-reset")?.addEventListener("click", () => { state.metroBarCount = 1; state.metroBeatIndex = 0; workletNode?.port.postMessage({ type: "metroCmd", cmd: 2 }); render(); });
    document.getElementById("metro-tap")?.addEventListener("click", () => {
      const nowS = performance.now() / 1000;
      const last = state.tapTimestamps[state.tapTimestamps.length - 1];
      if (last !== undefined && (nowS - last >= 3 || nowS < last)) state.tapTimestamps = [];
      state.tapTimestamps.push(nowS);
      if (state.tapTimestamps.length > 8) state.tapTimestamps.shift();
      if (state.tapTimestamps.length >= 2) {
        let sum = 0;
        for (let i = 1; i < state.tapTimestamps.length; i++) sum += state.tapTimestamps[i] - state.tapTimestamps[i - 1];
        const avg = sum / (state.tapTimestamps.length - 1);
        if (avg > 0.16) { state.bpm = Math.max(20, Math.min(300, Math.round(60 / avg))); pushMetroConfig(); }
      }
      render();
    });
    document.getElementById("swing-slider")?.addEventListener("input", (e) => {
      if (isCompound68) return;
      const pct = Math.max(50, Math.min(75, Math.round(Number((e.target as HTMLInputElement).value))));
      state.swingBps = pct * 100;
      const lbl = document.getElementById("swing-pct-label");
      if (lbl) lbl.textContent = `${pct}%`;
      pushMetroConfig();
    });
    main.querySelectorAll<HTMLButtonElement>("[data-mvoice]").forEach((b) => b.addEventListener("click", () => {
      state.metroVoice = Number(b.dataset.mvoice);
      pushMetroConfig();
      render();
    }));
    document.getElementById("trainer-toggle")?.addEventListener("click", () => { state.trainerEnabled = !state.trainerEnabled; pushMetroConfig(); render(); });
    main.querySelectorAll<HTMLButtonElement>("[data-sig]").forEach((b) => b.addEventListener("click", () => {
      const [n, d] = (b.dataset.sig || "4/4").split("/").map(Number);
      state.sigNum = n;
      state.sigDen = d;
      state.compound68 = n === 6 && d === 8;
      state.metroBeatIndex = 0;
      pushMetroConfig();
      syncMetroVisualTimer();
      render();
    }));
  } else if (state.tab === "chords") {
    if (!theory) {
      main.innerHTML = `<section class="tonus-panel"><p class="tonus-muted">Loading chord library...</p></section>`;
      return;
    }
    const flats = state.accidental === "flats";
    const cats: Array<[ChordCatFilter, string, number[]]> = [
      ["all", t("chords", "all", "All"), [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12]],
      ["triads", t("chords", "triads", "Triads"), [0, 1, 8, 9, 10]],
      ["seventh", t("chords", "seventh", "7th"), [2, 3, 4]],
      ["susColor", t("chords", "susColor", "Sus & Color"), [5, 6, 7, 11, 12]],
      ["slash", t("chords", "slash", "Slash"), [0, 1]],
    ];
    const items: Array<{ r: number; q: number; bass: number; sym: string; v: LibChordVoicing }> = [];
    if (state.chordCat === "slash") {
      const r = state.chordRoot;
      const degs: Array<[number, number]> = [[0, (r + 4) % 12], [0, (r + 7) % 12], [1, (r + 3) % 12], [1, (r + 7) % 12], [1, (r + 10) % 12]];
      for (const [q, b] of degs) {
        const v = theory.queryChords(state.chordInst, r, q, b)[0];
        if (v) items.push({ r, q, bass: b, sym: chordSymbol(r, q, b, flats), v });
      }
    } else {
      const qs = cats.find((c) => c[0] === state.chordCat)?.[2] || cats[0][2];
      for (const q of qs) {
        const v = theory.queryChords(state.chordInst, state.chordRoot, q, -1)[0];
        if (v) items.push({ r: state.chordRoot, q, bass: -1, sym: chordSymbol(state.chordRoot, q, -1, flats), v });
      }
    }
    const activeVoicings = theory.queryChords(state.chordInst, state.chordRoot, state.chordQuality, state.chordBass);
    const activeV = activeVoicings[Math.min(state.chordVoicingIdx, Math.max(0, activeVoicings.length - 1))] || items[0]?.v;
    const shapeSym = activeV ? chordSymbol(activeV.root, activeV.q, activeV.bass, flats) : "";
    const soundingSym = activeV && state.capoFret > 0 ? chordSymbol((activeV.root + state.capoFret) % 12, activeV.q, activeV.bass >= 0 ? (activeV.bass + state.capoFret) % 12 : -1, flats) : shapeSym;
    const heroSym = state.capoFret > 0 && state.capoViewMode === "sounding" ? soundingSym : shapeSym;
    const heroHtml = activeV
      ? `<section class="tonus-panel tonus-chord-hero">
          ${renderFretboardSvg(activeV, { size: "hero", displayMode: state.chordDisplay, leftHanded: state.leftHanded, capoFret: state.capoFret, interactive: true })}
          <div class="tonus-hero-stack">
            <div class="tonus-status-row" style="flex-wrap:wrap;">
              <div>
                <span class="tonus-chord-symbol-lg">${escHtml(heroSym)}</span>
                <span class="tonus-muted"> ${QUALITY_NAMES[activeV.q] || ""}</span>
              </div>
              ${state.capoFret > 0 ? `<span class="tonus-reentrant-badge">${escHtml(state.capoViewMode === "sounding" ? `Sounds: ${soundingSym} (Shape: ${shapeSym})` : `${shapeSym} shape · Sounds as ${soundingSym}`)}</span>` : ""}
              ${state.chordInst === 1 && activeV.bass >= 0 && !activeV.exact ? `<span class="tonus-reentrant-badge">${t("chords", "reentrantHint", "Re-entrant (High-G)")}</span>` : ""}
            </div>
            ${state.capoFret > 0 ? `<div class="tonus-chip-row">
              <button type="button" class="tonus-chip" data-cview="shape" aria-pressed="${state.capoViewMode === "shape"}">${t("chords", "capoViewShape", "Shape")}</button>
              <button type="button" class="tonus-chip" data-cview="sounding" aria-pressed="${state.capoViewMode === "sounding"}">${t("chords", "capoViewSounding", "Sounding")}</button>
            </div>` : ""}
            <div class="tonus-chip-row">
              ${(["fingers", "intervals", "both"] as ChordDisplayMode[]).map((dm) => `<button type="button" class="tonus-chip" data-cdisp="${dm}" aria-pressed="${state.chordDisplay === dm}">${t("chords", dm, dm)}</button>`).join("")}
            </div>
            <div class="tonus-chip-row">
              ${activeVoicings.map((v, idx) => {
                const caged = CAGED_NAMES[v.caged] ? ` · ${CAGED_NAMES[v.caged]}` : "";
                return `<button type="button" class="tonus-chip" data-cvoice="${idx}" aria-pressed="${idx === state.chordVoicingIdx}">${STYLE_NAMES[v.style] || "Open"}${caged} (${v.base}fr)</button>`;
              }).join("")}
            </div>
            <div class="tonus-chip-row">
              <button type="button" class="tonus-btn tonus-btn-accent" id="hero-strum-btn">${t("chords", "hearStrum", "Strum")}</button>
              <button type="button" class="tonus-btn" id="hero-arp-btn">${t("chords", "hearArp", "Arpeggio")}</button>
              <button type="button" class="tonus-btn" id="hero-practice-btn">${t("chords", "practice", "Practice →")}</button>
            </div>
          </div>
        </section>`
      : "";
    main.innerHTML = `
      <div class="tonus-toolbar">
        <div class="tonus-chip-row">
          ${([[0, "Guitar"], [1, "Uke Hi-G"], [2, "Uke Lo-G"]] as Array<[ChordInstId, string]>).map(([id, lbl]) => `<button type="button" class="tonus-chip" data-cinst="${id}" aria-pressed="${state.chordInst === id}">${lbl}</button>`).join("")}
        </div>
        <div class="tonus-chip-row">
          <button type="button" class="tonus-btn" id="capo-dec">−</button>
          <span class="tonus-mono">${t("chords", "capo", "Capo")} ${state.capoFret}</span>
          <button type="button" class="tonus-btn" id="capo-inc">+</button>
        </div>
      </div>
      <div class="tonus-chip-row">
        ${cats.map(([k, lbl]) => `<button type="button" class="tonus-chip" data-ccat="${k}" aria-pressed="${state.chordCat === k}">${lbl}</button>`).join("")}
      </div>
      <div class="tonus-root-strip">
        ${Array.from({ length: 12 }, (_, pc) => `<button type="button" class="tonus-root-chip" data-croot="${pc}" aria-pressed="${state.chordRoot === pc}">${rootLabel(pc, flats)}</button>`).join("")}
      </div>
      ${heroHtml}
      <div class="tonus-chord-grid">
        ${items.map((it) => {
          const sel = it.r === state.chordRoot && it.q === state.chordQuality && it.bass === state.chordBass;
          return `<button type="button" class="tonus-panel ${sel ? "tonus-panel-active" : ""}" data-cpick="${it.r},${it.q},${it.bass}">
            <div class="tonus-status-row"><strong>${escHtml(it.sym)}</strong><span class="tonus-muted">${STYLE_NAMES[it.v.style] || ""}</span></div>
            ${renderFretboardSvg(it.v, { size: "compact", displayMode: state.chordDisplay, leftHanded: state.leftHanded })}
          </button>`;
        }).join("")}
      </div>`;
    main.querySelectorAll<HTMLButtonElement>("[data-cinst]").forEach((b) => b.addEventListener("click", () => {
      state.chordInst = Number(b.dataset.cinst) as ChordInstId;
      state.material = state.chordInst === 0 ? "steel" : "nylon";
      state.chordVoicingIdx = 0;
      render();
    }));
    main.querySelectorAll<HTMLButtonElement>("[data-ccat]").forEach((b) => b.addEventListener("click", () => {
      state.chordCat = (b.dataset.ccat as ChordCatFilter) || "all";
      if (state.chordCat !== "slash") state.chordBass = -1;
      render();
    }));
    main.querySelectorAll<HTMLButtonElement>("[data-croot]").forEach((b) => b.addEventListener("click", () => {
      state.chordRoot = Number(b.dataset.croot);
      state.chordBass = -1;
      state.chordVoicingIdx = 0;
      render();
    }));
    main.querySelectorAll<HTMLButtonElement>("[data-cview]").forEach((b) => b.addEventListener("click", () => {
      state.capoViewMode = b.dataset.cview === "sounding" ? "sounding" : "shape";
      render();
    }));
    main.querySelectorAll<HTMLButtonElement>("[data-cdisp]").forEach((b) => b.addEventListener("click", () => {
      state.chordDisplay = (b.dataset.cdisp as ChordDisplayMode) || "fingers";
      render();
    }));
    main.querySelectorAll<HTMLButtonElement>("[data-cvoice]").forEach((b) => b.addEventListener("click", () => {
      state.chordVoicingIdx = Number(b.dataset.cvoice);
      const v = activeVoicings[state.chordVoicingIdx];
      if (v) auditionLibVoicing(v, 0, 18, state.capoFret);
      render();
    }));
    main.querySelectorAll<HTMLButtonElement>("[data-cpick]").forEach((b) => b.addEventListener("click", () => {
      const [r, q, bass] = (b.dataset.cpick || "0,0,-1").split(",").map(Number);
      state.chordRoot = r; state.chordQuality = q; state.chordBass = bass; state.chordVoicingIdx = 0;
      const v = theory?.queryChords(state.chordInst, r, q, bass)[0];
      if (v) auditionLibVoicing(v, 0, 18, state.capoFret);
      render();
    }));
    main.querySelectorAll<SVGRectElement>("[data-pluck-str]").forEach((rect) => rect.addEventListener("click", () => {
      if (activeV) pluckLibString(activeV, Number(rect.dataset.pluckStr), state.capoFret);
    }));
    document.getElementById("hero-strum-btn")?.addEventListener("click", () => { if (activeV) auditionLibVoicing(activeV, 0, 18, state.capoFret); });
    document.getElementById("hero-arp-btn")?.addEventListener("click", () => { if (activeV) auditionLibVoicing(activeV, 2, 115, state.capoFret); });
    document.getElementById("hero-practice-btn")?.addEventListener("click", () => { state.useProgression = false; state.trainerMode = "demo"; state.tab = "rhythms"; render(); });
    document.getElementById("capo-dec")?.addEventListener("click", () => { state.capoFret = Math.max(0, state.capoFret - 1); render(); });
    document.getElementById("capo-inc")?.addEventListener("click", () => { state.capoFret = Math.min(7, state.capoFret + 1); render(); });
  } else if (state.tab === "rhythms") {
    if (!theory) {
      main.innerHTML = `<section class="tonus-panel"><p class="tonus-muted">Loading practice studio...</p></section>`;
      return;
    }
    const modeTabs = `<div class="tonus-chip-row">
      ${([["demo", t("practice", "modeDemo", "Demo")], ["chordDrill", t("practice", "modeChordDrill", "Chord Drill")], ["patternDrill", t("practice", "modePatternDrill", "Pattern Drill")], ["presets", t("practice", "modePresets", "Presets")]] as Array<[TrainerMode, string]>).map(([m, lbl]) => `<button type="button" class="tonus-chip" data-tmode="${m}" aria-pressed="${state.trainerMode === m}">${lbl}</button>`).join("")}
    </div>`;
    const slots = activeTrainerSlots();
    const aIdx = slots.length ? (state.trainerPlaying ? state.trainerFrame.activeChordSlot % slots.length : 0) : 0;
    const dispIdx = slots.length
      ? (state.inspectedChordSlot !== null && state.inspectedChordSlot >= 0 && state.inspectedChordSlot < slots.length
          ? state.inspectedChordSlot
          : aIdx)
      : 0;
    const showPausedBadge = state.trainerMode === "demo"
      && state.trainerPlaying
      && state.trainerPaused
      && state.inspectedChordSlot !== null
      && state.inspectedChordSlot >= 0
      && state.inspectedChordSlot < slots.length
      && state.inspectedChordSlot !== aIdx;
    const nIdx = slots.length ? (state.trainerPlaying ? state.trainerFrame.nextChordSlot % slots.length : (dispIdx + 1) % slots.length) : 0;
    const activeSlot = slots[state.trainerMode === "demo" ? dispIdx : aIdx];
    const nextSlot = slots[nIdx];
    const pat = theory.patterns[state.patternIndex] || theory.patterns[0];
    const isUke = state.chordInst !== 0;
    const pulses = state.trainerPaused ? [0, 0, 0, 0, 0, 0, 0, 0] : state.trainerFrame.stringPulseQ8;
    const primaryTrainerLabel = state.trainerPlaying
      ? (state.trainerMode === "demo"
          ? (state.trainerPaused ? t("practice", "resume", "Resume") : t("practice", "pause", "Pause"))
          : t("practice", "stop", "Stop"))
      : t("practice", "play", "Play");
    let bodyHtml = "";

    if (state.trainerMode === "demo") {
      const kindPats = theory.patterns.filter((p) =>
        state.trainerFilter === "strum" ? p.category === 0 :
        state.trainerFilter === "pick" ? p.category === 1 : true
      );
      const availGenres = PATTERN_GENRES.filter(([gid]) => gid === -1 || kindPats.some((p) => p.genre === gid));
      const effectiveGenre = availGenres.some(([gid]) => gid === state.trainerGenre) ? state.trainerGenre : -1;
      const filtPats = kindPats.filter((p) => effectiveGenre < 0 || p.genre === effectiveGenre);
      const strumTotal = theory.patterns.filter((p) => p.category === 0).length;
      const pickTotal = theory.patterns.filter((p) => p.category === 1).length;
      bodyHtml = `
        <section class="tonus-panel">
          <div class="tonus-toolbar">
            <div class="tonus-chip-row">
              ${([[0, "Guitar"], [1, "Uke Hi-G"], [2, "Uke Lo-G"]] as Array<[ChordInstId, string]>).map(([id, lbl]) => `<button type="button" class="tonus-chip" data-cinst="${id}" aria-pressed="${state.chordInst === id}">${lbl}</button>`).join("")}
            </div>
            <button type="button" class="tonus-chip" id="prog-toggle" aria-pressed="${state.useProgression}">${t("practice", "progression", "Progression")}</button>
          </div>
          ${state.useProgression ? `
            <div class="tonus-status-row" style="flex-wrap:wrap;">
              <strong>${escHtml((theory.progressions.find((p) => p.id === state.progressionId) || theory.progressions[0])?.name || "")}</strong>
              <button type="button" class="tonus-chip" id="prog-picker-toggle" aria-expanded="${state.progPickerOpen}">${state.progPickerOpen ? "Hide Progressions" : `All Progressions (${theory.progressions.length})`}</button>
            </div>
            ${state.progPickerOpen ? `<div class="tonus-chip-row">
              ${theory.progressions.map((pr) => `<button type="button" class="tonus-chip" data-prog="${pr.id}" aria-pressed="${state.progressionId === pr.id}">${escHtml(pr.name)}</button>`).join("")}
            </div>` : ""}
            <div class="tonus-root-strip">
              ${Array.from({ length: 12 }, (_, pc) => `<button type="button" class="tonus-root-chip" data-tkey="${pc}" aria-pressed="${state.trainerKey === pc}">${rootLabel(pc, state.accidental === "flats")}</button>`).join("")}
            </div>` : ""}
        </section>
        <section class="tonus-panel tonus-trainer-stage">
          <div class="tonus-stage-chords-row">
            ${activeSlot ? `<div><div class="tonus-status-row"><strong class="tonus-chord-symbol-lg">${escHtml(activeSlot.symbol)}</strong><span class="tonus-muted">${escHtml(activeSlot.roman)}</span></div>${showPausedBadge && slots[aIdx] ? `<div class="tonus-chip" role="status">${escHtml(t("practice", "previewingFormat", "Previewing %@ · Paused at %@").replace("%@", activeSlot.symbol).replace("%@", slots[aIdx].symbol))}</div>` : ""}${renderFretboardSvg(activeSlot.voicing, { size: "compact", displayMode: state.chordDisplay, leftHanded: state.leftHanded, pulses, interactive: true })}</div>` : ""}
            ${nextSlot && slots.length > 1 ? `<button type="button" class="tonus-next-chord-box" data-demo-slot="${nIdx}" style="background:transparent;border:${showPausedBadge && nIdx === aIdx ? "2px solid var(--tonus-accent-bright)" : "1px solid var(--tonus-border)"};border-radius:12px;padding:8px;cursor:pointer;text-align:center;" aria-label="${escHtml(`${t("practice", "nextChord", "Next")}: ${nIdx + 1} · ${nextSlot.symbol}`)}"><span class="tonus-muted">${t("practice", "nextChord", "Next")} · ${escHtml(nextSlot.symbol)}</span>${renderFretboardSvg(nextSlot.voicing, { size: "mini", displayMode: "fingers", leftHanded: state.leftHanded })}</button>` : ""}
          </div>
          <div class="tonus-hero-stack">
            <div class="tonus-chip-row">${slots.map((s, i) => `<button type="button" class="tonus-chip" data-demo-slot="${i}" aria-pressed="${i === dispIdx}"${showPausedBadge && i === aIdx ? ` data-paused-slot="true" style="outline:2px solid var(--tonus-accent-bright);outline-offset:1px;"` : ""}>${escHtml(s.symbol)}</button>`).join("")}</div>
            <div class="tonus-chip-row">
              <button type="button" class="tonus-btn tonus-btn-accent" id="trainer-play-btn">${primaryTrainerLabel}</button>
              ${state.trainerPlaying ? `<button type="button" class="tonus-btn" id="trainer-stop-btn">${t("practice", "stop", "Stop")}</button>` : ""}
              <button type="button" class="tonus-btn" id="tbpm-dec">−</button>
              <span class="tonus-mono">${Math.round(state.trainerBpm)} BPM</span>
              <button type="button" class="tonus-btn" id="tbpm-inc">+</button>
            </div>
            <div class="tonus-chip-row">
              ${([[0, t("practice", "clickOff", "Off")], [1, t("practice", "clickBeat", "Beat")], [2, t("practice", "clickFull", "Full")]] as Array<[number, string]>).map(([cm, lbl]) => `<button type="button" class="tonus-chip" data-cmix="${cm}" aria-pressed="${state.trainerClickMix === cm}">${lbl}</button>`).join("")}
            </div>
          </div>
        </section>
        ${pat ? `<section class="tonus-panel"><div class="tonus-status-row"><strong>${escHtml(patternDisplayTitle(pat))}</strong><span class="tonus-mono tonus-muted">${pat.time_sig_num}/${pat.time_sig_den} · ${escHtml(patternGenreLabel(pat.genre))} · ${t("practice", "bar", "Bar")} ${state.trainerFrame.practiceBar + 1}</span></div>${renderRightHandTimelineHtml(pat, state.trainerPlaying ? state.trainerFrame.activeStep : -1, isUke)}</section>` : ""}
        <section class="tonus-panel">
          <div class="tonus-chip-row">${[["all", `All (${theory.patterns.length})`], ["strum", `Strum (${strumTotal})`], ["pick", `Pick (${pickTotal})`]].map(([k, lbl]) => `<button type="button" class="tonus-chip" data-pfilt="${k}" aria-pressed="${state.trainerFilter === k}">${lbl}</button>`).join("")}</div>
          <div class="tonus-chip-row">${availGenres.map(([gid, lbl]) => `<button type="button" class="tonus-chip" data-pgenre="${gid}" aria-pressed="${effectiveGenre === gid}">${escHtml(lbl)}</button>`).join("")}</div>
          <div class="tonus-pattern-grid">
            ${filtPats.map((p) => `<button type="button" class="tonus-pattern-card" data-ppick="${p.index}" aria-pressed="${p.index === state.patternIndex}"><span><strong>${escHtml(patternDisplayTitle(p))}</strong><br/><small class="tonus-muted">${p.time_sig_num}/${p.time_sig_den} · ${p.default_bpm} BPM · ${escHtml(patternGenreLabel(p.genre))} · ${patternDifficultyLabel(p.difficulty)}</small></span></button>`).join("")}
          </div>
        </section>`;
    } else if (state.trainerMode === "chordDrill") {
      const pct = Math.round((state.trainerFrame.micMatchScoreQ8 / 255) * 100);
      const totalB = Math.max(1, state.trainerBeatsPerChord);
      const progFrac = state.trainerPlaying && !state.trainerFrame.inCountIn ? Math.max(0.02, (totalB - Math.min(totalB, state.trainerFrame.beatsUntilChange)) / totalB) : 0;
      const dashOffset = Math.round(283 * (1 - progFrac));
      bodyHtml = `
        <section class="tonus-panel tonus-trainer-stage">
          <div class="tonus-drill-ring">
            <svg viewBox="0 0 100 100"><circle cx="50" cy="50" r="45" fill="none" stroke="var(--tonus-border)" stroke-width="8"/><circle cx="50" cy="50" r="45" fill="none" stroke="var(--tonus-accent-bright)" stroke-width="8" stroke-linecap="round" stroke-dasharray="283" stroke-dashoffset="${dashOffset}"/></svg>
            <div class="tonus-drill-ring-center"><strong>${state.trainerFrame.inCountIn ? state.trainerFrame.countInBeatsLeft : Math.round(state.trainerFrame.currentBpmMilli / 1000)}</strong><br/><small class="tonus-muted">${state.trainerFrame.inCountIn ? t("practice", "countIn", "Count-In") : `BPM · ${state.trainerFrame.practiceBar + 1}`}</small></div>
          </div>
          <div class="tonus-hero-stack">
            <div class="tonus-chip-row">
              ${activeSlot ? `<div><strong class="tonus-chord-symbol-lg">${escHtml(activeSlot.symbol)}</strong>${renderFretboardSvg(activeSlot.voicing, { size: "compact", displayMode: "fingers", leftHanded: state.leftHanded, pulses })}</div>` : ""}
              ${nextSlot && slots.length > 1 ? `<div class="tonus-next-chord-box"><span class="tonus-muted">${t("practice", "nextChord", "Next")}: ${escHtml(nextSlot.symbol)}</span>${renderFretboardSvg(nextSlot.voicing, { size: "mini", displayMode: "fingers", leftHanded: state.leftHanded })}</div>` : ""}
            </div>
            <div class="tonus-chip-row">
              <button type="button" class="tonus-btn tonus-btn-accent" id="trainer-play-btn">${state.trainerPlaying ? t("practice", "stop", "Stop") : t("practice", "play", "Play")}</button>
              <button type="button" class="tonus-chip" id="ramp-toggle" aria-pressed="${state.trainerRamp}">${t("practice", "tempoRamp", "Tempo Ramp")} (${state.trainerRampTarget})</button>
              <button type="button" class="tonus-chip" id="mic-check-toggle" aria-pressed="${state.trainerMicCheck}">${t("practice", "micCheck", "Tone Match (Mic)")} ${state.trainerMicCheck && state.micActive ? `${pct}%` : (state.trainerMicNotice ? `(${t("practice", "micUnavailableShort", "Unavailable")})` : "")}</button>
            </div>
            ${state.trainerMicNotice ? `<p id="trainer-mic-notice" class="tonus-muted" role="status">${escHtml(state.trainerMicNotice)}</p>` : ""}
            <div class="tonus-chip-row">
              ${[0, 1, 2].map((b) => `<button type="button" class="tonus-chip" data-cin="${b}" aria-pressed="${state.trainerCountInBars === b}">${b} bar</button>`).join("")}
              ${[2, 4, 8].map((b) => `<button type="button" class="tonus-chip" data-bpc="${b}" aria-pressed="${state.trainerBeatsPerChord === b}">${b}b</button>`).join("")}
            </div>
          </div>
        </section>`;
    } else if (state.trainerMode === "patternDrill") {
      const effBpm = Math.round((state.trainerBpm * state.trainerSpeedPct) / 100);
      bodyHtml = `
        <section class="tonus-panel">
          <div class="tonus-status-row">
            <div><strong>${escHtml(patternDisplayTitle(pat))}</strong><div class="tonus-muted tonus-tabular">${pat?.time_sig_num}/${pat?.time_sig_den} · <span id="effective-bpm">${effBpm} BPM (${state.trainerSpeedPct}%)</span></div></div>
            <button type="button" class="tonus-btn tonus-btn-accent" id="trainer-play-btn">${state.trainerPlaying ? t("practice", "stop", "Stop") : t("practice", "play", "Play")}</button>
          </div>
          ${pat ? renderRightHandTimelineHtml(pat, state.trainerPlaying ? state.trainerFrame.activeStep : -1, isUke, true) : ""}
        </section>
        <section class="tonus-panel">
          <div class="tonus-status-row"><strong>${t("practice", "speed", "Speed")}</strong><span id="speed-pct" class="tonus-mono tonus-accent">${state.trainerSpeedPct}%</span></div>
          <input class="tonus-range" type="range" min="50" max="100" step="5" value="${state.trainerSpeedPct}" id="speed-slider" aria-label="Speed percentage" />
          <div class="tonus-chip-row">
            ${[50, 60, 70, 80, 90, 100].map((s) => `<button type="button" class="tonus-chip" data-spct="${s}" aria-pressed="${state.trainerSpeedPct === s}">${s}%</button>`).join("")}
          </div>
          <div class="tonus-chip-row">
            <button type="button" class="tonus-chip" id="sbar-toggle" aria-pressed="${state.trainerSingleBar}">${t("practice", "singleBarLoop", "1-Bar Loop")}</button>
            ${([[0, "Off"], [1, "Beat"], [2, "Full"]] as Array<[number, string]>).map(([cm, lbl]) => `<button type="button" class="tonus-chip" data-cmix="${cm}" aria-pressed="${state.trainerClickMix === cm}">${lbl}</button>`).join("")}
          </div>
        </section>`;
    } else {
      bodyHtml = `
        <section class="tonus-panel"><div class="tonus-status-row"><div><small class="tonus-muted">${t("practice", "streak", "Streak")}</small><br/><strong class="tonus-tabular">${state.trainerProgress.streak_days} d</strong></div><div><small class="tonus-muted">Practice</small><br/><strong class="tonus-tabular">${Math.floor(state.trainerProgress.total_practice_s / 60)} min</strong></div></div></section>
        ${theory.presets.map((pr) => {
          const rec = state.trainerProgress.preset_progress[pr.id];
          const m = rec?.mastery_pct || 0;
          return `<article class="tonus-panel">
            <div class="tonus-status-row"><div><strong>${escHtml(pr.name)}</strong><div class="tonus-muted tonus-tabular">${escHtml(pr.level)} · ${pr.min_bpm}→${pr.target_bpm} BPM</div></div><strong class="tonus-accent tonus-mono">${m}%</strong></div>
            <div class="tonus-progress-track"><div class="tonus-progress-fill" style="transform:scaleX(${(m / 100).toFixed(3)});"></div></div>
            ${pr.steps.map((st) => `<div class="tonus-preset-step"><span>${rec?.completed_steps.includes(st.id) ? "✓ " : "○ "}${escHtml(st.title)}</span><button type="button" class="tonus-chip" data-pstart="${escHtml(pr.id)}:${escHtml(st.id)}">${t("practice", "startSession", "Start")}</button></div>`).join("")}
          </article>`;
        }).join("")}`;
    }

    main.innerHTML = `${modeTabs}${bodyHtml}`;
    main.querySelectorAll<HTMLButtonElement>("[data-tmode]").forEach((b) => b.addEventListener("click", () => {
      void stopTrainerPlayback();
      state.inspectedChordSlot = null;
      state.trainerMode = (b.dataset.tmode as TrainerMode) || "demo"; render();
    }));
    main.querySelectorAll<HTMLButtonElement>("[data-cinst]").forEach((b) => b.addEventListener("click", () => {
      const nextInst = Number(b.dataset.cinst) as ChordInstId;
      if (nextInst !== state.chordInst) state.inspectedChordSlot = null;
      state.chordInst = nextInst;
      state.material = state.chordInst === 0 ? "steel" : "nylon";
      if (state.trainerPlaying) pushTrainerConfigToWorklet();
      render();
    }));
    document.getElementById("prog-toggle")?.addEventListener("click", () => { state.useProgression = !state.useProgression; state.inspectedChordSlot = null; if (state.trainerPlaying) pushTrainerConfigToWorklet(); render(); });
    document.getElementById("prog-picker-toggle")?.addEventListener("click", () => { state.progPickerOpen = !state.progPickerOpen; render(); });
    main.querySelectorAll<HTMLButtonElement>("[data-prog]").forEach((b) => b.addEventListener("click", () => {
      const pr = theory?.progressions.find((x) => x.id === b.dataset.prog);
      if (pr) {
        state.progressionId = pr.id; state.inspectedChordSlot = null; state.trainerBpm = pr.default_bpm;
        const pi = theory?.patterns.findIndex((p) => p.id === pr.suggested_pattern_id) ?? -1;
        if (pi >= 0) state.patternIndex = pi;
        if (state.trainerPlaying) pushTrainerConfigToWorklet();
      }
      render();
    }));
    main.querySelectorAll<HTMLButtonElement>("[data-tkey]").forEach((b) => b.addEventListener("click", () => { state.trainerKey = Number(b.dataset.tkey); if (state.trainerPlaying) pushTrainerConfigToWorklet(); render(); }));
    main.querySelectorAll<HTMLButtonElement>("[data-pfilt]").forEach((b) => b.addEventListener("click", () => { state.trainerFilter = b.dataset.pfilt || "all"; state.trainerGenre = -1; render(); }));
    main.querySelectorAll<HTMLButtonElement>("[data-pgenre]").forEach((b) => b.addEventListener("click", () => { state.trainerGenre = Number(b.dataset.pgenre ?? -1); render(); }));
    main.querySelectorAll<HTMLButtonElement>("[data-ppick]").forEach((b) => b.addEventListener("click", () => {
      state.patternIndex = Number(b.dataset.ppick);
      const p = theory?.patterns[state.patternIndex];
      if (p) {
        state.trainerBpm = p.default_bpm;
        if (p.instrument_hint === 2 && state.chordInst === 0) {
          state.chordInst = p.id === "pick-uke-lowg-travis" ? 2 : 1;
          state.material = "nylon";
        }
      }
      if (state.trainerPlaying) pushTrainerConfigToWorklet();
      render();
    }));
    main.querySelectorAll<SVGRectElement>("[data-pluck-str]").forEach((rect) => rect.addEventListener("click", () => {
      if (activeSlot) pluckLibString(activeSlot.voicing, Number(rect.dataset.pluckStr));
    }));
    main.querySelectorAll<HTMLButtonElement>("[data-demo-slot]").forEach((b) => b.addEventListener("click", () => {
      const idx = Number(b.dataset.demoSlot);
      if (!Number.isFinite(idx) || idx < 0 || idx >= slots.length) return;
      if (state.trainerPlaying && !state.trainerPaused) {
        void pauseTrainerPlayback();
      }
      state.inspectedChordSlot = idx;
      const target = slots[idx];
      if (target) auditionLibVoicing(target.voicing, 0, 18, state.useProgression ? 0 : state.capoFret);
      render();
    }));
    document.getElementById("trainer-play-btn")?.addEventListener("click", () => { void startOrStopTrainer(); });
    document.getElementById("trainer-stop-btn")?.addEventListener("click", () => { void stopTrainerPlayback(); });
    document.getElementById("tbpm-dec")?.addEventListener("click", () => { state.trainerBpm = Math.max(40, state.trainerBpm - 2); if (state.trainerPlaying) pushTrainerConfigToWorklet(); render(); });
    document.getElementById("tbpm-inc")?.addEventListener("click", () => { state.trainerBpm = Math.min(220, state.trainerBpm + 2); if (state.trainerPlaying) pushTrainerConfigToWorklet(); render(); });
    main.querySelectorAll<HTMLButtonElement>("[data-cmix]").forEach((b) => b.addEventListener("click", () => { state.trainerClickMix = Number(b.dataset.cmix); if (state.trainerPlaying) pushTrainerConfigToWorklet(); render(); }));
    document.getElementById("ramp-toggle")?.addEventListener("click", () => { state.trainerRamp = !state.trainerRamp; render(); });
    document.getElementById("mic-check-toggle")?.addEventListener("click", () => { void setTrainerMicCheck(!state.trainerMicCheck); });
    main.querySelectorAll<HTMLButtonElement>("[data-cin]").forEach((b) => b.addEventListener("click", () => { state.trainerCountInBars = Number(b.dataset.cin); render(); }));
    main.querySelectorAll<HTMLButtonElement>("[data-bpc]").forEach((b) => b.addEventListener("click", () => { state.trainerBeatsPerChord = Number(b.dataset.bpc); render(); }));
    document.getElementById("speed-slider")?.addEventListener("input", (e) => {
      state.trainerSpeedPct = Number((e.target as HTMLInputElement).value);
      document.getElementById("speed-pct")!.textContent = `${state.trainerSpeedPct}%`;
      document.getElementById("effective-bpm")!.textContent = `${Math.round(state.trainerBpm * state.trainerSpeedPct / 100)} BPM (${state.trainerSpeedPct}%)`;
      main.querySelectorAll<HTMLButtonElement>("[data-spct]").forEach(b => b.setAttribute("aria-pressed", String(Number(b.dataset.spct) === state.trainerSpeedPct)));
      if (state.trainerPlaying) pushTrainerConfigToWorklet();
    });
    main.querySelectorAll<HTMLButtonElement>("[data-spct]").forEach((b) => b.addEventListener("click", () => { state.trainerSpeedPct = Number(b.dataset.spct); if (state.trainerPlaying) pushTrainerConfigToWorklet(); render(); }));
    document.getElementById("sbar-toggle")?.addEventListener("click", () => { state.trainerSingleBar = !state.trainerSingleBar; if (state.trainerPlaying) pushTrainerConfigToWorklet(); render(); });
    main.querySelectorAll<HTMLButtonElement>("[data-pstart]").forEach((b) => b.addEventListener("click", () => {
      const [pid, sid] = (b.dataset.pstart || "").split(":");
      const pr = theory?.presets.find((x) => x.id === pid);
      const st = pr?.steps.find((x) => x.id === sid);
      if (pr && st) {
        state.chordInst = pr.instrument_preset_id === "ukulele-standard" ? 1 : pr.instrument_preset_id === "ukulele-low-g" ? 2 : 0;
        state.trainerCustomSlots = st.chords.map((c) => [c.root_pc, c.quality]);
        state.trainerBeatsPerChord = st.beats_per_chord;
        state.trainerBpm = st.start_bpm;
        state.trainerRamp = true;
        state.trainerRampTarget = st.target_bpm;
        state.trainerActivePresetId = pid;
        state.trainerActiveStepId = sid;
        const pi = theory?.patterns.findIndex((p) => p.id === st.pattern_id) ?? -1;
        if (pi >= 0) state.patternIndex = pi;
        const rec = state.trainerProgress.preset_progress[pid] || { completed_steps: [], best_bpm: 0, last_practiced_unix_s: 0, mastery_pct: 0 };
        saveTrainerProgress({ ...state.trainerProgress, preset_progress: { ...state.trainerProgress.preset_progress, [pid]: { ...rec, last_practiced_unix_s: Math.floor(Date.now() / 1000) } } });
        state.trainerMode = "chordDrill";
        void startOrStopTrainer();
      }
    }));
  } else {
    main.innerHTML = `
      <div class="tonus-settings-wrap">
        <section class="tonus-panel">
          <div class="tonus-setting-row">
            <label for="lang-select"><strong>${t("settings", "language", "Language")}</strong></label>
            <select class="tonus-select" id="lang-select" aria-label="${esc(t("settings", "language", "Language"))}">
              ${SUPPORTED_LANGS.map(([k, lbl]) => `<option value="${k}" ${state.lang === k ? "selected" : ""}>${esc(lbl)}</option>`).join("")}
            </select>
          </div>
          <strong>${t("settings", "theme", "Theme")}</strong>
          <div class="tonus-chip-row">
            ${(["emerald", "amber", "paper", "cobalt"] as ThemeId[]).map((th) => `<button type="button" class="tonus-chip" data-theme-set="${th}" aria-pressed="${state.theme === th}">${t("themes", th, th)}</button>`).join("")}
          </div>
        </section>
        <section class="tonus-panel">
          <strong>${t("settings", "headstockStyle", "Headstock Style")}</strong>
          <div class="tonus-chip-row">
            ${(["acoustic", "electric", "classical", "minimal"] as HeadstockStyle[]).map((hs) => `<button type="button" class="tonus-chip" data-hs="${hs}" aria-pressed="${state.headstock === hs}">${t("headstock", hs, hs)}</button>`).join("")}
          </div>
          <div class="tonus-setting-row">
            <span class="tonus-tabular">${t("settings", "a4Title", "A4 Reference")} (<span id="a4-hz">${state.a4Hz}</span> Hz)</span>
            <div class="tonus-chip-row">
              ${[432, 440, 442].map((hz) => `<button type="button" class="tonus-chip" data-a4="${hz}" aria-pressed="${state.a4Hz === hz}">${hz} Hz</button>`).join("")}
            </div>
            <input class="tonus-range" type="range" min="415" max="466" value="${state.a4Hz}" id="a4-slider" aria-label="A4 Reference Hz" />
          </div>
          <div class="tonus-setting-row">
            <span>${t("settings", "temperamentTitle", "Temperament")}</span>
            <select class="tonus-select" id="temperament-select" aria-label="Temperament">
              ${TEMPERAMENTS.map((tp) => `<option value="${tp}" ${state.temperament === tp ? "selected" : ""}>${tp[0].toUpperCase() + tp.slice(1)}</option>`).join("")}
            </select>
          </div>
          <div class="tonus-setting-row">
            <span>${t("settings", "leftHandedTitle", "Left-Handed Mirror")}</span>
            <button type="button" role="switch" class="tonus-switch" id="lh-toggle" aria-checked="${state.leftHanded}" aria-label="${t("settings", "leftHandedTitle", "Left-Handed Mirror")}"><span class="tonus-switch-thumb"></span></button>
          </div>
          <div class="tonus-setting-row">
            <span>${t("settings", "chimeTitle", "In-Tune Chime")}</span>
            <button type="button" role="switch" class="tonus-switch" id="chime-toggle" aria-checked="${state.soundEnabled}" aria-label="${t("settings", "chimeTitle", "In-Tune Chime")}"><span class="tonus-switch-thumb"></span></button>
          </div>
          <div class="tonus-setting-row">
            <span>${t("metronome", "trainer", "BPM Ramp")}</span>
            <button type="button" role="switch" class="tonus-switch" id="tr-toggle" aria-checked="${state.trainerEnabled}" aria-label="${t("metronome", "trainer", "BPM Ramp")}"><span class="tonus-switch-thumb"></span></button>
          </div>
        </section>
      </div>`;
    document.getElementById("lang-select")?.addEventListener("change", (e) => {
      const next = normalizeLangCode((e.target as HTMLSelectElement).value);
      if (next) { state.lang = next; render(); }
    });
    main.querySelectorAll<HTMLButtonElement>("[data-theme-set]").forEach((b) => b.addEventListener("click", () => { state.theme = b.dataset.themeSet as ThemeId; render(); }));
    main.querySelectorAll<HTMLButtonElement>("[data-hs]").forEach((b) => b.addEventListener("click", () => { state.headstock = b.dataset.hs as HeadstockStyle; render(); }));
    main.querySelectorAll<HTMLButtonElement>("[data-a4]").forEach((b) => b.addEventListener("click", () => { state.a4Hz = Number(b.dataset.a4); configureTuner(); render(); }));
    document.getElementById("a4-slider")?.addEventListener("input", (e) => {
      state.a4Hz = Number((e.target as HTMLInputElement).value);
      document.getElementById("a4-hz")!.textContent = String(state.a4Hz);
      main.querySelectorAll<HTMLButtonElement>("[data-a4]").forEach(b => b.setAttribute("aria-pressed", String(Number(b.dataset.a4) === state.a4Hz)));
      configureTuner();
    });
    document.getElementById("temperament-select")?.addEventListener("change", (e) => { state.temperament = (e.target as HTMLSelectElement).value; configureTuner(); render(); });
    document.getElementById("lh-toggle")?.addEventListener("click", () => { state.leftHanded = !state.leftHanded; render(); });
    document.getElementById("chime-toggle")?.addEventListener("click", () => { state.soundEnabled = !state.soundEnabled; pushWorkletConfig(); render(); });
    document.getElementById("tr-toggle")?.addEventListener("click", () => { state.trainerEnabled = !state.trainerEnabled; pushMetroConfig(); render(); });
  }
}

document.querySelectorAll<HTMLButtonElement>(".tonus-nav-btn").forEach((btn) => {
  btn.addEventListener("click", () => {
    state.tab = (btn.dataset.tab as TabId) || "tuner";
    if (state.tab !== "rhythms") void stopTrainerPlayback();
    if (state.tab !== "tuner" && !trainerOwnsMic && (state.micActive || micStartPromise)) void stopMicCapture();
    render();
  });
});
document.getElementById("mic-toggle-btn")?.addEventListener("click", () => {
  toggleMic().catch((err) => {
    console.error("AudioWorklet start failed", err);
  });
});

window.addEventListener("pagehide", () => {
  trainerEpoch++;
  if (state.micActive || micStartPromise) void stopMicCapture();
  stopVisualTimers();
  stopSelfTestState();
});

applyQueryParams();
loadData().then(() => render()).catch((err) => {
  const main = document.getElementById("app-main");
  if (main) main.textContent = `Failed to load Tonus assets: ${err}`;
});
