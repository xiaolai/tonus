export interface LocalizedText {
  zh?: string;
  en?: string;
  ja?: string;
  es?: string;
  [code: string]: string | undefined;
}

export interface TuningFamilyDef {
  id: string;
  name_key: string;
  icon: string;
  sort_order: number;
}

export interface InstrumentDef {
  id: string;
  family?: string;
  dsp_profile?: string;
  key: string;
  bowed?: boolean;
}

export interface TuningStringDef {
  id: string;
  label: string;
  octave: number;
  midi: number;
  side: string;
  position: number;
  gauge: number;
  string_number?: number;
  course_id?: number;
  course_role?: string;
}

export interface TuningPreset {
  id: string;
  instrument: string;
  family?: string;
  variant?: string;
  category?: string;
  dsp_profile?: string;
  string_count?: number;
  paired_courses?: boolean;
  headstock_type?: string;
  accidental_context: string;
  name_key?: string;
  name: LocalizedText;
  short_name: string;
  strings: TuningStringDef[];
  is_custom?: boolean;
  created_at_unix_s?: number;
  updated_at_unix_s?: number;
}

export interface CustomTuningDraft {
  id: string | null;
  name: string;
  instrument: string;
  pairedCourses: boolean;
  strings: Array<{ midi: number }>;
  error?: string;
}

export interface TuningPickerState {
  open: boolean;
  level: "families" | "family" | "custom_editor";
  searchQuery: string;
  selectedFamilyId: string;
  selectedVariant: string;
  expandedCategories: Set<string>;
  editor: CustomTuningDraft | null;
  confirmDeleteId: string | null;
}

export const CUSTOM_TUNINGS_STORAGE_KEY = "tonus_custom_tunings_v1";
export const MAX_CUSTOM_TUNINGS = 64;
export const MAX_CUSTOM_STRINGS = 12;
export const MAX_CUSTOM_NAME_LEN = 80;
export const MIN_CUSTOM_MIDI = 12;
export const MAX_CUSTOM_MIDI = 108;

export const CUSTOM_INSTRUMENT_IDS = [
  "guitar",
  "bass",
  "ukulele",
  "violin",
  "viola",
  "cello",
  "double_bass",
  "banjo",
  "mandolin",
  "cavaquinho",
  "balalaika",
] as const;

export const DEFAULT_FAMILIES: TuningFamilyDef[] = [
  { id: "guitar", name_key: "instruments.guitar", icon: "guitar", sort_order: 0 },
  { id: "bass", name_key: "instruments.bass", icon: "bass", sort_order: 1 },
  { id: "ukulele", name_key: "instruments.ukulele", icon: "ukulele", sort_order: 2 },
  { id: "violin-family", name_key: "instruments.violinFamily", icon: "violin", sort_order: 3 },
  { id: "banjo", name_key: "instruments.banjo", icon: "banjo", sort_order: 4 },
  { id: "mandolin", name_key: "instruments.mandolin", icon: "mandolin", sort_order: 5 },
  { id: "cavaquinho", name_key: "instruments.cavaquinho", icon: "cavaquinho", sort_order: 6 },
  { id: "balalaika", name_key: "instruments.balalaika", icon: "balalaika", sort_order: 7 },
  { id: "custom", name_key: "instruments.custom", icon: "sliders", sort_order: 8 },
  { id: "chromatic", name_key: "instruments.chromatic", icon: "chromatic", sort_order: 9 },
];

export const CATEGORY_ORDER = ["standard", "power", "open", "extras", "custom"] as const;

const SHARPS = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
const FLATS = ["C", "Db", "D", "Eb", "E", "F", "Gb", "G", "Ab", "A", "Bb", "B"];

export function createDefaultPickerState(): TuningPickerState {
  return {
    open: false,
    level: "families",
    searchQuery: "",
    selectedFamilyId: "guitar",
    selectedVariant: "6-string",
    expandedCategories: new Set<string>(["standard"]),
    editor: null,
    confirmDeleteId: null,
  };
}

export function escHtml(s: string): string {
  return String(s).replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", "\"": "&quot;", "'": "&#39;" }[c]!));
}

export function defaultDspProfileForInstrument(instrument: string): "guitar" | "bass" | "ukulele" | "chromatic" {
  switch (instrument) {
    case "guitar":
    case "viola":
    case "cello":
      return "guitar";
    case "bass":
    case "double_bass":
      return "bass";
    case "chromatic":
      return "chromatic";
    default:
      return "ukulele";
  }
}

export function resolveDspInstrumentCode(preset: TuningPreset | undefined | null): number {
  if (!preset) return 0;
  const key = preset.dsp_profile && preset.dsp_profile.length > 0 ? preset.dsp_profile : preset.instrument;
  switch (key) {
    case "guitar":
    case "viola":
    case "cello":
      return 0;
    case "bass":
    case "double_bass":
      return 1;
    case "ukulele":
    case "violin":
    case "banjo":
    case "mandolin":
    case "cavaquinho":
    case "balalaika":
      return 2;
    case "chromatic":
      return 3;
    default:
      return 0;
  }
}

export function presetFamily(preset: TuningPreset): string {
  if (preset.is_custom) return "custom";
  if (preset.family && preset.family.length > 0) return preset.family;
  switch (preset.instrument) {
    case "violin":
    case "viola":
    case "cello":
    case "double_bass":
      return "violin-family";
    default:
      return preset.instrument || "guitar";
  }
}

export function presetVariant(preset: TuningPreset): string {
  if (preset.variant && preset.variant.length > 0) return preset.variant;
  if (preset.instrument === "chromatic") return "chromatic";
  return `${preset.strings.length || preset.string_count || 6}-string`;
}

export function presetCategory(preset: TuningPreset): string {
  if (preset.is_custom) return "custom";
  return preset.category && preset.category.length > 0 ? preset.category : "standard";
}

export function defaultHeadstockFor(instrument: string, stringCount: number, pairedCourses: boolean): string {
  if (pairedCourses && stringCount === 12) return "6x6";
  if (pairedCourses && stringCount === 8) return "4x4";
  if (instrument === "guitar" && stringCount === 6 && !pairedCourses) return "3x3";
  if (instrument === "guitar" && (stringCount === 7 || stringCount === 8) && !pairedCourses) return "6inline";
  if (instrument === "bass" && stringCount === 4 && !pairedCourses) return "4inline";
  if (instrument === "bass" && stringCount === 5 && !pairedCourses) return "5inline";
  if (instrument === "bass" && stringCount === 6 && !pairedCourses) return "3x3";
  if (instrument === "double_bass" && stringCount === 5 && !pairedCourses) return "3x2";
  if (instrument === "banjo" && stringCount === 5 && !pairedCourses) return "4x1";
  if (instrument === "balalaika" && stringCount === 3) return "2x1";
  if (
    ["ukulele", "violin", "viola", "cello", "double_bass", "banjo", "mandolin", "cavaquinho"].includes(instrument) &&
    stringCount === 4 &&
    !pairedCourses
  ) {
    return "2x2";
  }
  return "custom";
}

export type TranslateFn = (section: string, key: string, fallback: string) => string;
export type LocalizeFn = (obj: LocalizedText | undefined, fallback: string) => string;
export type SpellNoteFn = (midi: number, useFlats: boolean) => string;

export function resolveNameKey(
  nameKey: string | undefined,
  t: TranslateFn,
  fallback: string,
): string {
  if (!nameKey) return fallback;
  const dot = nameKey.indexOf(".");
  if (dot > 0 && dot < nameKey.length - 1) {
    return t(nameKey.slice(0, dot), nameKey.slice(dot + 1), fallback);
  }
  return fallback;
}

export function localizedPresetName(preset: TuningPreset, t: TranslateFn, loc: LocalizeFn): string {
  const fb = loc(preset.name, preset.short_name || preset.id);
  if (preset.is_custom) return preset.name.en || fb;
  const key = preset.name_key || `tuningPresets.${preset.id}`;
  return resolveNameKey(key, t, fb);
}

export function localizedFamilyName(fam: TuningFamilyDef, t: TranslateFn): string {
  return resolveNameKey(fam.name_key, t, fam.id);
}

export function localizedInstrumentName(instId: string, t: TranslateFn): string {
  const keyMap: Record<string, string> = {
    guitar: "guitar",
    bass: "bass",
    ukulele: "ukulele",
    violin: "violin",
    viola: "viola",
    cello: "cello",
    double_bass: "doubleBass",
    banjo: "banjo",
    mandolin: "mandolin",
    cavaquinho: "cavaquinho",
    balalaika: "balalaika",
    chromatic: "chromatic",
    custom: "custom",
  };
  return t("instruments", keyMap[instId] || instId, instId);
}

export function localizedVariantName(variant: string, t: TranslateFn): string {
  return t("tuningVariants", variant, variant);
}

export function localizedCategoryName(category: string, t: TranslateFn): string {
  return t("tuningCategories", category, category);
}

export function compactPresetBadge(preset: TuningPreset, t: TranslateFn): string {
  if (preset.is_custom) return t("tuningCategories", "custom", "Custom");
  if (preset.instrument === "chromatic") return t("instruments", "chromatic", "Chromatic");
  if (preset.paired_courses && preset.strings.length === 12) return t("tuningVariants", "12-string", "12-String");
  if (preset.paired_courses && preset.strings.length === 8) return t("tuningPicker", "pairedBadge", "Paired");
  const v = presetVariant(preset);
  if (preset.instrument === "ukulele" && preset.id === "ukulele-low-g") return t("instruments", "ukeLowG", "Low G");
  if (preset.instrument === "ukulele" && preset.id === "ukulele-standard") return t("instruments", "ukeHighG", "High G");
  return localizedVariantName(v, t);
}

export interface NoteChipGroup {
  isPaired: boolean;
  courseId?: number;
  items: Array<{ idx: number; id: string; text: string; midi: number }>;
}

export function buildPresetChipGroups(
  preset: TuningPreset,
  spellNote: SpellNoteFn,
): NoteChipGroup[] {
  const useFlats = preset.accidental_context === "flats";
  const formatItem = (s: TuningStringDef, idx: number) => ({
    idx,
    id: s.id,
    text: `${spellNote(s.midi, useFlats)}${Math.floor(s.midi / 12) - 1}`,
    midi: s.midi,
  });
  if (preset.paired_courses && preset.strings.length >= 6 && preset.strings.length % 2 === 0) {
    const groups: NoteChipGroup[] = [];
    for (let i = 0; i < preset.strings.length; i += 2) {
      const a = preset.strings[i];
      const b = preset.strings[i + 1];
      groups.push({
        isPaired: true,
        courseId: a.course_id ?? ((preset.strings.length / 2) - Math.floor(i / 2)),
        items: [formatItem(a, i), formatItem(b, i + 1)],
      });
    }
    return groups;
  }
  return preset.strings.map((s, idx) => ({
    isPaired: false,
    items: [formatItem(s, idx)],
  }));
}

export function searchCatalogPresets(
  builtins: TuningPreset[],
  customs: TuningPreset[],
  query: string,
  t: TranslateFn,
  loc: LocalizeFn,
): TuningPreset[] {
  const q = query.trim().toLowerCase();
  const all = [...customs, ...builtins];
  if (!q) return all;
  return all.filter((p) => {
    const disp = localizedPresetName(p, t, loc).toLowerCase();
    const fam = presetFamily(p).toLowerCase();
    const vr = presetVariant(p).toLowerCase();
    const cat = presetCategory(p).toLowerCase();
    if (
      p.id.toLowerCase().includes(q) ||
      p.short_name.toLowerCase().includes(q) ||
      disp.includes(q) ||
      (p.name.en || "").toLowerCase().includes(q) ||
      (p.name.zh || "").toLowerCase().includes(q) ||
      p.instrument.toLowerCase().includes(q) ||
      fam.includes(q) ||
      vr.includes(q) ||
      cat.includes(q)
    ) {
      return true;
    }
    return p.strings.some((s) => `${s.label}${s.octave}`.toLowerCase().includes(q));
  });
}

export function variantsForFamily(presets: TuningPreset[], familyId: string): string[] {
  const seen = new Set<string>();
  const out: string[] = [];
  for (const p of presets) {
    if (presetFamily(p) === familyId) {
      const v = presetVariant(p);
      if (!seen.has(v)) {
        seen.add(v);
        out.push(v);
      }
    }
  }
  return out;
}

function defaultSideAndPos(idx: number, total: number, headstock: string): { side: string; position: number } {
  if (headstock === "4inline" || headstock === "5inline") {
    return { side: "left", position: idx };
  }
  if (headstock === "2x1" && total === 3) {
    return idx < 2 ? { side: "left", position: idx } : { side: "right", position: 0 };
  }
  if (headstock === "4x1" && total === 5) {
    if (idx === 0) return { side: "left", position: 2 };
    if (idx === 1) return { side: "left", position: 0 };
    if (idx === 2) return { side: "left", position: 1 };
    if (idx === 3) return { side: "right", position: 1 };
    return { side: "right", position: 0 };
  }
  const leftN = Math.ceil(total / 2);
  if (idx < leftN) return { side: "left", position: idx };
  const rightN = total - leftN;
  return { side: "right", position: Math.max(0, rightN - 1 - (idx - leftN)) };
}

function slugify(raw: string): string {
  const cleaned = raw.trim().toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-+|-+$/g, "");
  return (cleaned || "tuning").slice(0, 36);
}

function nextCustomId(name: string, builtins: TuningPreset[], customs: TuningPreset[]): string {
  const taken = new Set([...builtins.map((p) => p.id), ...customs.map((c) => c.id)]);
  const nonce = () => `${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 6)}`;
  const slug = slugify(name).slice(0, 42);
  let candidate = `custom-${slug}-${nonce()}`;
  while (taken.has(candidate)) {
    candidate = `custom-${slug}-${nonce()}`;
  }
  return candidate;
}

export function buildCustomTuningFromDraft(
  draft: CustomTuningDraft,
  builtins: TuningPreset[],
  existingCustoms: TuningPreset[],
  nowUnixS = Math.floor(Date.now() / 1000),
): { ok: true; tuning: TuningPreset } | { ok: false; error: string } {
  const name = draft.name.trim();
  if (!name || name.length > MAX_CUSTOM_NAME_LEN) {
    return { ok: false, error: "Name must be 1–80 characters." };
  }
  if (!CUSTOM_INSTRUMENT_IDS.includes(draft.instrument as (typeof CUSTOM_INSTRUMENT_IDS)[number])) {
    return { ok: false, error: `Unsupported instrument '${draft.instrument}'.` };
  }
  const count = draft.strings.length;
  if (count < 1 || count > MAX_CUSTOM_STRINGS) {
    return { ok: false, error: "String count must be 1–12." };
  }
  const isUpdate = Boolean(draft.id && existingCustoms.some((c) => c.id === draft.id));
  if (!isUpdate && existingCustoms.length >= MAX_CUSTOM_TUNINGS) {
    return { ok: false, error: `Maximum of ${MAX_CUSTOM_TUNINGS} custom tunings reached.` };
  }
  const id = draft.id && isUpdate ? draft.id : nextCustomId(name, builtins, existingCustoms);
  const pairedCourses = draft.pairedCourses && (count === 6 || count === 8 || count === 12);
  const headstock = defaultHeadstockFor(draft.instrument, count, pairedCourses);
  const dspProfile = defaultDspProfileForInstrument(draft.instrument);

  const strings: TuningStringDef[] = [];
  for (let i = 0; i < count; i += 1) {
    const midi = Math.round(draft.strings[i].midi);
    if (!Number.isFinite(midi) || midi < MIN_CUSTOM_MIDI || midi > MAX_CUSTOM_MIDI) {
      return { ok: false, error: `String ${i + 1} MIDI out of 12..108 range.` };
    }
    const label = SHARPS[((midi % 12) + 12) % 12];
    const octave = Math.floor(midi / 12) - 1;
    const { side, position } = defaultSideAndPos(i, count, headstock);
    let course_id: number | undefined;
    let course_role: string | undefined;
    if (pairedCourses) {
      course_id = Math.floor(count / 2) - Math.floor(i / 2);
      const partnerMidi = i % 2 === 0 ? draft.strings[i + 1]?.midi : draft.strings[i - 1]?.midi;
      if (partnerMidi === midi) course_role = "unison";
      else if (partnerMidi !== undefined && midi - partnerMidi === 12) course_role = "octave";
      else course_role = "primary";
    }
    strings.push({
      id: `s${i + 1}-${label}${octave}`,
      label,
      octave,
      midi,
      side,
      position,
      gauge: Math.max(1, Math.min(8, count - i)),
      string_number: count - i,
      ...(course_id !== undefined ? { course_id, course_role } : {}),
    });
  }

  const prev = existingCustoms.find((c) => c.id === id);
  return {
    ok: true,
    tuning: {
      id,
      instrument: draft.instrument,
      family: "custom",
      variant: `${count}-string`,
      category: "custom",
      dsp_profile: dspProfile,
      string_count: count,
      paired_courses: pairedCourses,
      accidental_context: "sharps",
      headstock_type: headstock,
      name: { en: name, zh: name, ja: name, es: name },
      short_name: name.slice(0, 16),
      strings,
      is_custom: true,
      created_at_unix_s: prev?.created_at_unix_s ?? nowUnixS,
      updated_at_unix_s: nowUnixS,
    },
  };
}

export function duplicatePresetIntoDraft(
  source: TuningPreset,
  t: TranslateFn,
  loc: LocalizeFn,
): CustomTuningDraft {
  const baseName = localizedPresetName(source, t, loc);
  const inst = CUSTOM_INSTRUMENT_IDS.includes(source.instrument as (typeof CUSTOM_INSTRUMENT_IDS)[number])
    ? source.instrument
    : "guitar";
  const strings = source.strings.length > 0
    ? source.strings.map((s) => ({ midi: s.midi }))
    : [{ midi: 40 }, { midi: 45 }, { midi: 50 }, { midi: 55 }, { midi: 59 }, { midi: 64 }];
  return {
    id: null,
    name: `${baseName} (Custom)`.slice(0, MAX_CUSTOM_NAME_LEN),
    instrument: inst,
    pairedCourses: Boolean(source.paired_courses && (strings.length === 6 || strings.length === 8 || strings.length === 12)),
    strings,
  };
}

export function createBlankCustomDraft(instrument = "guitar"): CustomTuningDraft {
  const defaults: Record<string, number[]> = {
    guitar: [40, 45, 50, 55, 59, 64],
    bass: [28, 33, 38, 43],
    ukulele: [67, 60, 64, 69],
    violin: [55, 62, 69, 76],
    viola: [48, 55, 62, 69],
    cello: [36, 43, 50, 57],
    double_bass: [28, 33, 38, 43],
    banjo: [67, 50, 55, 59, 62],
    mandolin: [55, 62, 69, 76],
    cavaquinho: [62, 67, 71, 74],
    balalaika: [64, 64, 69],
  };
  const midis = defaults[instrument] || defaults.guitar;
  return {
    id: null,
    name: "",
    instrument,
    pairedCourses: false,
    strings: midis.map((midi) => ({ midi })),
  };
}

export function validatePersistedCustomTuning(raw: unknown, builtinIds: Set<string>): TuningPreset | null {
  if (!raw || typeof raw !== "object") return null;
  const obj = raw as Record<string, unknown>;
  const id = typeof obj.id === "string" ? obj.id.trim() : "";
  if (!id || id.length > 64 || builtinIds.has(id) || !/^[A-Za-z0-9_-]+$/.test(id)) return null;
  const name = typeof obj.name === "string"
    ? obj.name.trim()
    : (obj.name && typeof obj.name === "object" && typeof (obj.name as Record<string, unknown>).en === "string")
      ? ((obj.name as Record<string, unknown>).en as string).trim()
      : "";
  if (!name || name.length > MAX_CUSTOM_NAME_LEN) return null;
  const inst = typeof obj.instrument === "string" ? obj.instrument : "";
  if (!CUSTOM_INSTRUMENT_IDS.includes(inst as (typeof CUSTOM_INSTRUMENT_IDS)[number])) return null;
  if (!Array.isArray(obj.strings) || obj.strings.length < 1 || obj.strings.length > MAX_CUSTOM_STRINGS) return null;

  const seenIds = new Set<string>();
  const strings: TuningStringDef[] = [];
  for (let i = 0; i < obj.strings.length; i += 1) {
    const s = obj.strings[i] as Record<string, unknown> | null;
    if (!s || typeof s !== "object") return null;
    const midi = Number(s.midi);
    if (!Number.isInteger(midi) || midi < MIN_CUSTOM_MIDI || midi > MAX_CUSTOM_MIDI) return null;
    const sid = typeof s.id === "string" && s.id.trim() ? s.id.trim() : `s${i + 1}`;
    if (seenIds.has(sid)) return null;
    seenIds.add(sid);
    const label = typeof s.label === "string" && s.label.trim() ? s.label.trim() : SHARPS[((midi % 12) + 12) % 12];
    const octave = Number.isInteger(Number(s.octave)) ? Number(s.octave) : Math.floor(midi / 12) - 1;
    const side = s.side === "right" ? "right" : "left";
    const position = Number.isInteger(Number(s.position)) ? Number(s.position) : i;
    const gauge = Number.isInteger(Number(s.gauge)) ? Math.max(1, Math.min(8, Number(s.gauge))) : Math.max(1, obj.strings.length - i);
    const string_number = Number.isInteger(Number(s.string_number)) ? Number(s.string_number) : obj.strings.length - i;
    const course_id = typeof s.course_id === "number" ? s.course_id : undefined;
    const course_role = typeof s.course_role === "string" ? s.course_role : undefined;
    strings.push({
      id: sid,
      label,
      octave,
      midi,
      side,
      position,
      gauge,
      string_number,
      ...(course_id !== undefined ? { course_id } : {}),
      ...(course_role !== undefined ? { course_role } : {}),
    });
  }
  const paired = Boolean(obj.paired_courses) || strings.some((s) => s.course_id !== undefined);
  const hs = typeof obj.headstock_type === "string" && obj.headstock_type !== "none"
    ? obj.headstock_type
    : defaultHeadstockFor(inst, strings.length, paired);
  const dsp = typeof obj.dsp_profile === "string" ? obj.dsp_profile : defaultDspProfileForInstrument(inst);
  return {
    id,
    instrument: inst,
    family: "custom",
    variant: `${strings.length}-string`,
    category: "custom",
    dsp_profile: dsp,
    string_count: strings.length,
    paired_courses: paired,
    accidental_context: typeof obj.accidental_context === "string" ? obj.accidental_context : "sharps",
    headstock_type: hs,
    name: { en: name, zh: name, ja: name, es: name },
    short_name: name.slice(0, 16),
    strings,
    is_custom: true,
    created_at_unix_s: typeof obj.created_at_unix_s === "number" ? obj.created_at_unix_s : undefined,
    updated_at_unix_s: typeof obj.updated_at_unix_s === "number" ? obj.updated_at_unix_s : undefined,
  };
}

export function loadStoredCustomTunings(builtins: TuningPreset[]): TuningPreset[] {
  try {
    if (typeof window === "undefined" || !window.localStorage) return [];
    const raw = window.localStorage.getItem(CUSTOM_TUNINGS_STORAGE_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    const builtinIds = new Set(builtins.map((p) => p.id));
    const seen = new Set<string>();
    const out: TuningPreset[] = [];
    for (const item of parsed) {
      if (out.length >= MAX_CUSTOM_TUNINGS) break;
      const valid = validatePersistedCustomTuning(item, builtinIds);
      if (valid && !seen.has(valid.id)) {
        seen.add(valid.id);
        out.push(valid);
      }
    }
    return out;
  } catch {
    return [];
  }
}

export function saveStoredCustomTunings(customs: TuningPreset[]): boolean {
  try {
    if (typeof window === "undefined" || !window.localStorage) return false;
    const serialized = customs.map((c) => ({
      id: c.id,
      name: c.name.en || c.short_name,
      instrument: c.instrument,
      dsp_profile: c.dsp_profile || defaultDspProfileForInstrument(c.instrument),
      family: "custom",
      variant: `${c.strings.length}-string`,
      category: "custom",
      headstock_type: c.headstock_type || "custom",
      accidental_context: c.accidental_context || "sharps",
      paired_courses: Boolean(c.paired_courses),
      ...(c.created_at_unix_s !== undefined ? { created_at_unix_s: c.created_at_unix_s } : {}),
      ...(c.updated_at_unix_s !== undefined ? { updated_at_unix_s: c.updated_at_unix_s } : {}),
      strings: c.strings,
    }));
    window.localStorage.setItem(CUSTOM_TUNINGS_STORAGE_KEY, JSON.stringify(serialized));
    return true;
  } catch {
    return false;
  }
}

function renderPresetRowHtml(
  p: TuningPreset,
  activePresetId: string,
  t: TranslateFn,
  loc: LocalizeFn,
  spellNote: SpellNoteFn,
  showCustomActions: boolean,
): string {
  const isActive = p.id === activePresetId;
  const chips = buildPresetChipGroups(p, spellNote);
  const chipsHtml = chips.length > 0
    ? `<div class="tonus-picker-chips ${p.paired_courses ? "tonus-picker-chips-paired" : ""}">${chips.map((grp) => {
        if (grp.isPaired) {
          return `<span class="tonus-picker-course-pill">${grp.items.map((it) => `<span>${escHtml(it.text)}</span>`).join(`<span class="tonus-course-sep">|</span>`)}</span>`;
        }
        return `<span class="tonus-picker-note-chip">${escHtml(grp.items[0].text)}</span>`;
      }).join("")}</div>`
    : `<div class="tonus-picker-chips"><span class="tonus-picker-note-chip">C – B</span></div>`;

  const actionBtn = showCustomActions && p.is_custom
    ? `<div class="tonus-picker-row-actions">
         <button type="button" class="tonus-picker-mini-btn" data-picker-edit-custom="${escHtml(p.id)}">${escHtml(t("customTuning", "editTitle", "Edit"))}</button>
         <button type="button" class="tonus-picker-mini-btn" data-picker-dup="${escHtml(p.id)}">${escHtml(t("customTuning", "duplicate", "Duplicate"))}</button>
       </div>`
    : p.instrument !== "chromatic"
      ? `<button type="button" class="tonus-picker-mini-btn" data-picker-dup="${escHtml(p.id)}" title="${escHtml(t("tuningPicker", "customize", "Customize…"))}">${escHtml(t("tuningPicker", "customize", "Customize…"))}</button>`
      : "";

  return `
    <div class="tonus-picker-preset-row ${isActive ? "tonus-picker-preset-active" : ""}">
      <button type="button" class="tonus-picker-preset-select" data-picker-select="${escHtml(p.id)}" aria-pressed="${isActive}">
        <div class="tonus-picker-preset-top">
          <span class="tonus-picker-preset-name">${escHtml(localizedPresetName(p, t, loc))}</span>
          ${isActive ? `<span class="tonus-picker-check" aria-hidden="true">✓</span>` : ""}
        </div>
        ${chipsHtml}
      </button>
      ${actionBtn}
    </div>`;
}

export function buildTuningPickerDialogHtml(params: {
  picker: TuningPickerState;
  families: TuningFamilyDef[];
  builtins: TuningPreset[];
  customs: TuningPreset[];
  activePresetId: string;
  accidentalPref: "auto" | "sharps" | "flats";
  t: TranslateFn;
  loc: LocalizeFn;
  spellNote: SpellNoteFn;
}): string {
  const { picker, families, builtins, customs, activePresetId, accidentalPref, t, loc, spellNote } = params;
  if (!picker.open) return "";

  const effectiveSpell: SpellNoteFn = (midi, tuningIsFlat) => {
    const useFlats = accidentalPref === "flats" || (accidentalPref === "auto" && tuningIsFlat);
    return spellNote(midi, useFlats);
  };

  let bodyHtml = "";
  let headerTitle = t("tuningPicker", "allInstruments", "All Instruments");
  let showBack = false;

  if (picker.level === "custom_editor" && picker.editor) {
    showBack = true;
    const ed = picker.editor;
    headerTitle = ed.id
      ? t("customTuning", "editTitle", "Edit Custom Tuning")
      : t("customTuning", "newTitle", "New Custom Tuning");
    const evenCount = ed.strings.length === 6 || ed.strings.length === 8 || ed.strings.length === 12;
    const delConfirm = ed.id && picker.confirmDeleteId === ed.id;

    bodyHtml = `
      <form class="tonus-custom-form" id="tonus-custom-form" onsubmit="return false;">
        ${ed.error ? `<div class="tonus-custom-error" role="alert">${escHtml(ed.error)}</div>` : ""}
        <label class="tonus-custom-field">
          <span>${escHtml(t("customTuning", "nameLabel", "Name"))}</span>
          <input type="text" class="tonus-input" id="custom-name-input" maxlength="${MAX_CUSTOM_NAME_LEN}" value="${escHtml(ed.name)}" />
        </label>
        <div class="tonus-custom-meta-grid">
          <label class="tonus-custom-field">
            <span>${escHtml(t("customTuning", "instrumentLabel", "Instrument"))}</span>
            <select class="tonus-select" id="custom-inst-select">
              ${CUSTOM_INSTRUMENT_IDS.map((id) => `<option value="${id}" ${ed.instrument === id ? "selected" : ""}>${escHtml(localizedInstrumentName(id, t))}</option>`).join("")}
            </select>
          </label>
          <div class="tonus-custom-field">
            <span>${escHtml(t("customTuning", "stringsLabel", "Strings"))}</span>
            <div class="tonus-stepper">
              <button type="button" class="tonus-picker-mini-btn" id="custom-str-dec" ${ed.strings.length <= 1 ? "disabled" : ""}>−</button>
              <span class="tonus-mono">${ed.strings.length}</span>
              <button type="button" class="tonus-picker-mini-btn" id="custom-str-inc" ${ed.strings.length >= MAX_CUSTOM_STRINGS ? "disabled" : ""}>+</button>
            </div>
          </div>
        </div>
        ${evenCount ? `
          <label class="tonus-custom-toggle-row">
            <span>
              <strong>${escHtml(t("customTuning", "pairedCourses", "Paired Courses"))}</strong>
              <small class="tonus-muted">${escHtml(t("customTuning", "pairedCoursesDesc", "Group adjacent strings into 2-string courses"))}</small>
            </span>
            <input type="checkbox" id="custom-paired-toggle" ${ed.pairedCourses ? "checked" : ""} />
          </label>
        ` : ""}
        <div class="tonus-custom-strings-list">
          ${ed.strings.map((st, idx) => {
            const label = SHARPS[((st.midi % 12) + 12) % 12];
            const oct = Math.floor(st.midi / 12) - 1;
            const courseTag = ed.pairedCourses && evenCount
              ? `<span class="tonus-picker-mini-badge">${t("tuningPicker", "courseLabel", "Course %d").replace("%d", String(Math.floor(ed.strings.length / 2) - Math.floor(idx / 2)))}</span>`
              : "";
            return `
              <div class="tonus-custom-str-row">
                <span class="tonus-mono tonus-muted">#${ed.strings.length - idx}</span>
                ${courseTag}
                <strong class="tonus-mono tonus-custom-note">${escHtml(`${label}${oct}`)}</strong>
                <div class="tonus-custom-str-btns">
                  <button type="button" class="tonus-picker-mini-btn" data-custom-midi-dec="${idx}" aria-label="${escHtml(t("customTuning", "noteDown", "Lower semitone"))}">−</button>
                  <button type="button" class="tonus-picker-mini-btn" data-custom-midi-inc="${idx}" aria-label="${escHtml(t("customTuning", "noteUp", "Raise semitone"))}">+</button>
                  <button type="button" class="tonus-picker-mini-btn" data-custom-play="${st.midi}" title="${escHtml(t("customTuning", "playTone", "Play Reference Tone"))}">▶</button>
                </div>
              </div>`;
          }).join("")}
        </div>
        <div class="tonus-custom-actions">
          <button type="button" class="tonus-chip tonus-btn-primary" id="custom-save-tune">${escHtml(t("customTuning", "saveAndTune", "Save & Tune"))}</button>
          ${ed.id ? `<button type="button" class="tonus-chip" id="custom-duplicate-btn">${escHtml(t("customTuning", "duplicate", "Duplicate"))}</button>` : ""}
          ${ed.id && !delConfirm ? `<button type="button" class="tonus-chip tonus-btn-danger" id="custom-delete-ask">${escHtml(t("customTuning", "delete", "Delete"))}</button>` : ""}
          ${delConfirm ? `<button type="button" class="tonus-chip tonus-btn-danger" id="custom-delete-confirm">${escHtml(t("customTuning", "deleteConfirmTitle", "Delete Custom Tuning?"))}</button>` : ""}
          <button type="button" class="tonus-chip" id="custom-cancel-btn">${escHtml(t("customTuning", "cancel", "Cancel"))}</button>
        </div>
      </form>`;
  } else if (picker.level === "family") {
    showBack = true;
    const fam = families.find((f) => f.id === picker.selectedFamilyId) || DEFAULT_FAMILIES[0];
    headerTitle = localizedFamilyName(fam, t);

    if (picker.selectedFamilyId === "custom") {
      bodyHtml = `
        <div class="tonus-picker-toolbar-row">
          <button type="button" class="tonus-chip tonus-btn-primary" id="picker-new-custom">+ ${escHtml(t("customTuning", "newButton", "New Custom Tuning"))}</button>
        </div>
        ${customs.length === 0
          ? `<div class="tonus-picker-empty">
               <strong>${escHtml(t("customTuning", "emptyTitle", "No Custom Tunings Yet"))}</strong>
               <p class="tonus-muted">${escHtml(t("customTuning", "emptyDesc", "Create a custom tuning with 1–12 strings, or customize any built-in preset."))}</p>
             </div>`
          : `<div class="tonus-picker-list">${customs.map((c) => renderPresetRowHtml(c, activePresetId, t, loc, effectiveSpell, true)).join("")}</div>`}`;
    } else {
      const famPresets = builtins.filter((p) => presetFamily(p) === picker.selectedFamilyId);
      const variants = variantsForFamily(famPresets, picker.selectedFamilyId);
      const activeVar = variants.includes(picker.selectedVariant) ? picker.selectedVariant : (variants[0] || "");
      const varPresets = activeVar ? famPresets.filter((p) => presetVariant(p) === activeVar) : famPresets;

      const variantBar = variants.length > 1
        ? `<div class="tonus-chip-row tonus-picker-variants" role="tablist">${variants.map((v) =>
            `<button type="button" class="tonus-chip" data-picker-variant="${escHtml(v)}" aria-pressed="${v === activeVar}">${escHtml(localizedVariantName(v, t))}</button>`
          ).join("")}</div>`
        : "";

      const sectionsHtml = CATEGORY_ORDER.map((cat) => {
        const rows = varPresets.filter((p) => presetCategory(p) === cat);
        if (rows.length === 0) return "";
        if (cat === "standard") {
          return `
            <div class="tonus-picker-section">
              <div class="tonus-picker-sec-head">${escHtml(localizedCategoryName(cat, t))}</div>
              <div class="tonus-picker-list">${rows.map((p) => renderPresetRowHtml(p, activePresetId, t, loc, effectiveSpell, false)).join("")}</div>
            </div>`;
        }
        const isExpanded = picker.expandedCategories.has(cat);
        return `
          <div class="tonus-picker-section">
            <button type="button" class="tonus-picker-collapse-btn" data-picker-cat-toggle="${cat}" aria-expanded="${isExpanded}">
              <span>${escHtml(localizedCategoryName(cat, t))} · ${rows.length}</span>
              <span aria-hidden="true">${isExpanded ? "▾" : "▸"}</span>
            </button>
            ${isExpanded ? `<div class="tonus-picker-list">${rows.map((p) => renderPresetRowHtml(p, activePresetId, t, loc, effectiveSpell, false)).join("")}</div>` : ""}
          </div>`;
      }).join("");

      bodyHtml = `${variantBar}${sectionsHtml}`;
    }
  } else {
    const q = picker.searchQuery.trim();
    if (q.length > 0) {
      const matched = searchCatalogPresets(builtins, customs, q, t, loc);
      bodyHtml = matched.length === 0
        ? `<div class="tonus-picker-empty">
             <strong>${escHtml(t("tuningPicker", "noResults", "No matching tunings"))}</strong>
             <button type="button" class="tonus-chip" id="picker-clear-search">${escHtml(t("tuningPicker", "clearSearch", "Clear Search"))}</button>
           </div>`
        : `<div class="tonus-picker-list">${matched.map((p) => renderPresetRowHtml(p, activePresetId, t, loc, effectiveSpell, Boolean(p.is_custom))).join("")}</div>`;
    } else {
      const activePreset = [...customs, ...builtins].find((p) => p.id === activePresetId);
      const activeFam = activePreset ? presetFamily(activePreset) : "guitar";
      const rowsHtml = [...families].sort((a, b) => a.sort_order - b.sort_order).map((fam) => {
        const count = fam.id === "custom"
          ? customs.length
          : builtins.filter((p) => presetFamily(p) === fam.id).length;
        const countText = fam.id === "chromatic"
          ? ""
          : fam.id === "custom" && count === 0
            ? t("tuningPicker", "customCountEmpty", "Create your own")
            : t("tuningPicker", "presetsCount", "%d tunings").replace("%d", String(count));
        const isCurrent = activeFam === fam.id;
        return `
          <button type="button" class="tonus-picker-family-row ${isCurrent ? "tonus-picker-family-active" : ""}" data-picker-family="${escHtml(fam.id)}">
            <span class="tonus-picker-family-title">${escHtml(localizedFamilyName(fam, t))}</span>
            <span class="tonus-picker-family-meta">${countText ? `${escHtml(countText)} ›` : "›"}</span>
          </button>`;
      }).join("");
      bodyHtml = `
        <div class="tonus-picker-family-list">${rowsHtml}</div>
        <div class="tonus-picker-footer-note">${escHtml(t("tuningPicker", "allIncludedFooter", "All instruments & tunings included"))}</div>`;
    }
  }

  return `
    <div class="tonus-picker-backdrop" id="tonus-picker-backdrop">
      <div class="tonus-picker-dialog" role="dialog" aria-modal="true" aria-label="${escHtml(headerTitle)}">
        <div class="tonus-picker-header">
          ${showBack ? `<button type="button" class="tonus-picker-mini-btn" id="picker-back-btn">‹ ${escHtml(t("tuningPicker", "allInstruments", "All Instruments"))}</button>` : `<span></span>`}
          <h2 class="tonus-picker-title">${escHtml(headerTitle)}</h2>
          <button type="button" class="tonus-picker-mini-btn" id="picker-close-btn" aria-label="${escHtml(t("customTuning", "cancel", "Close"))}">✕</button>
        </div>
        ${picker.level === "families" ? `
          <div class="tonus-picker-search-wrap">
            <input type="search" class="tonus-input" id="picker-search-input" value="${escHtml(picker.searchQuery)}" />
          </div>
        ` : ""}
        <div class="tonus-picker-body">${bodyHtml}</div>
      </div>
    </div>`;
}
