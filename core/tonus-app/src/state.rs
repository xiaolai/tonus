//! Unified control-plane `AppState` coordinating all 4 seams and effect queue.

use crate::capo_fsm::CapoFsm;
use crate::fixtures::apply_fixture;
use crate::trainer_chords::{parse_chord_key, TrainerChordsState};
use crate::transport_metro::{find_metro_preset, TransportMetroState};
use crate::tuner_lock::{accidental_pref_code, migrate_noise_gate_rms, target_frequency_hz, TunerLockState};
use crate::tuning_catalog::{
    build_custom_tuning_from_command, duplicate_preset_to_custom, load_custom_tunings,
    search_presets, serialize_custom_tuning, TUNING_CATALOG_VERSION,
};
use crate::types::{
    CapoEstimateSnapshot, ChordDisplayMode, ChordInstrumentKind, ChordLibraryCategory,
    DispatchResponse, FrameSnapshot, InstrumentDef, KernelEffect, KernelSnapshot,
    MenuBarPitchSummary, PersistedEnvelope, RuntimeParamsOut, TonusTab, TrainerFrameSnapshot,
    TrainerProgressState, TrainerStudioMode, TransportOwner, TuningFamilyDef, TuningPresetDef,
    TuningsSeedFile, DEFAULT_PRESET_ID, NOISE_GATE_SCHEMA_MAX_RMS, NOISE_GATE_SCHEMA_MIN_RMS,
    SPINA_KERNEL_ABI_VERSION,
};
use serde_json::{json, Map, Value};
use std::collections::{BTreeSet, VecDeque};
use tonus_store::schema::{migrate_json_str, normalize_language_code, CURRENT_SCHEMA_VERSION};
use tonus_theory::pattern_library::PATTERN_LIBRARY;
use tonus_theory::spelling::spell_note;

const TUNINGS_SEED_JSON: &str = include_str!("../../../contracts/tunings_seed.json");

#[derive(Clone, Debug)]
pub struct AppState {
    pub rev: u64,
    pub catalog_version: u32,
    pub families: Vec<TuningFamilyDef>,
    pub instruments: Vec<InstrumentDef>,
    pub presets: Vec<TuningPresetDef>,
    pub custom_tunings: Vec<TuningPresetDef>,
    pub quarantined_custom_tunings: Vec<Value>,
    pub custom_tuning_warnings: Vec<String>,
    pub custom_seq: usize,
    pub selected_tab: TonusTab,
    pub lang: String,
    pub theme: String,
    pub headstock_style: String,
    pub string_material: String,
    pub left_handed: bool,
    pub selected_preset_id: String,
    pub selected_input_id: String,
    pub mic_active: bool,
    pub is_self_testing: bool,
    pub is_auditioning_chord: bool,
    pub tuner_hint_dismissed: bool,
    pub fixture_locked: bool,
    pub fixture_badge: Option<String>,
    pub fixture_show_capo_popover: bool,
    pub appearance_override: Option<bool>,
    pub persisted_load_error: Option<String>,
    pub persisted_load_blocked: bool,
    pub capo: CapoFsm,
    pub tuner: TunerLockState,
    pub metro: TransportMetroState,
    pub trainer: TrainerChordsState,
    pub extra_persisted_root: Map<String, Value>,
    pub extra_persisted_tuner: Map<String, Value>,
    pub extra_persisted_metro: Map<String, Value>,
    pub effects: VecDeque<KernelEffect>,
}

impl Default for AppState {
    fn default() -> Self {
        Self::new()
    }
}

impl AppState {
    pub fn new() -> Self {
        let seed = serde_json::from_str::<TuningsSeedFile>(TUNINGS_SEED_JSON).ok();
        let (catalog_version, families, instruments, presets) = match seed {
            Some(f) => (
                if f.catalog_version == 0 {
                    TUNING_CATALOG_VERSION
                } else {
                    f.catalog_version
                },
                f.families,
                f.instruments,
                f.presets,
            ),
            None => (TUNING_CATALOG_VERSION, Vec::new(), Vec::new(), Vec::new()),
        };
        let selected_preset_id = Self::resolve_preset_id(Some(DEFAULT_PRESET_ID), &presets);
        Self {
            rev: 1,
            catalog_version,
            families,
            instruments,
            presets,
            custom_tunings: Vec::new(),
            quarantined_custom_tunings: Vec::new(),
            custom_tuning_warnings: Vec::new(),
            custom_seq: 1,
            selected_tab: TonusTab::Tuner,
            lang: "en".to_string(),
            theme: "emerald".to_string(),
            headstock_style: "acoustic".to_string(),
            string_material: "steel".to_string(),
            left_handed: false,
            selected_preset_id,
            selected_input_id: String::new(),
            mic_active: false,
            is_self_testing: false,
            is_auditioning_chord: false,
            tuner_hint_dismissed: false,
            fixture_locked: false,
            fixture_badge: None,
            fixture_show_capo_popover: false,
            appearance_override: None,
            persisted_load_error: None,
            persisted_load_blocked: false,
            capo: CapoFsm::default(),
            tuner: TunerLockState::default(),
            metro: TransportMetroState::default(),
            trainer: TrainerChordsState::default(),
            extra_persisted_root: Map::new(),
            extra_persisted_tuner: Map::new(),
            extra_persisted_metro: Map::new(),
            effects: VecDeque::new(),
        }
    }

    pub fn resolve_preset_id(candidate: Option<&str>, presets: &[TuningPresetDef]) -> String {
        Self::resolve_preset_id_any(candidate, presets, &[])
    }

    pub fn resolve_preset_id_any(
        candidate: Option<&str>,
        presets: &[TuningPresetDef],
        custom_tunings: &[TuningPresetDef],
    ) -> String {
        if let Some(c) = candidate {
            if presets.iter().any(|p| p.id == c) || custom_tunings.iter().any(|p| p.id == c) {
                return c.to_string();
            }
        }
        if presets.iter().any(|p| p.id == DEFAULT_PRESET_ID) {
            return DEFAULT_PRESET_ID.to_string();
        }
        presets
            .first()
            .or_else(|| custom_tunings.first())
            .map(|p| p.id.clone())
            .unwrap_or_else(|| DEFAULT_PRESET_ID.to_string())
    }

    pub fn find_preset_any(&self, id: &str) -> Option<&TuningPresetDef> {
        self.presets
            .iter()
            .chain(self.custom_tunings.iter())
            .find(|p| p.id == id)
    }

    pub fn builtin_preset_ids(&self) -> BTreeSet<String> {
        self.presets.iter().map(|p| p.id.clone()).collect()
    }

    pub fn current_preset(&self) -> Option<&TuningPresetDef> {
        self.find_preset_any(&self.selected_preset_id)
            .or_else(|| self.presets.iter().find(|p| p.id == DEFAULT_PRESET_ID))
            .or_else(|| self.presets.first())
    }

    fn should_sync_chord_instrument(preset: &TuningPresetDef) -> bool {
        preset.instrument == "ukulele"
            || (preset.instrument == "guitar" && preset.string_count == 6 && !preset.paired_courses)
    }

    fn apply_preset_selection(&mut self, next_preset: &TuningPresetDef) -> bool {
        let prev_inst = self.current_preset().map(|pr| pr.instrument.clone());
        self.selected_preset_id = next_preset.id.clone();
        self.tuner.selected_string_index = 0;
        self.tuner.auto_mode = true;
        let mut effs = Vec::new();
        self.capo.reset_for_preset_switch(&mut effs);
        self.effects.extend(effs);
        self.tuner.clear_pitch_state();
        self.tuner.clear_completion();
        if next_preset.instrument == "guitar" && prev_inst.as_deref() != Some("guitar") {
            self.string_material = "steel".to_string();
        }
        let mut inst_changed = false;
        if Self::should_sync_chord_instrument(next_preset) {
            match next_preset.instrument.as_str() {
                "ukulele" => {
                    let first_m = next_preset.strings.first().map(|s| s.midi).unwrap_or(67);
                    let target = if next_preset.id == "ukulele-low-g" || first_m < 60 {
                        ChordInstrumentKind::UkuleleLowG
                    } else {
                        ChordInstrumentKind::UkuleleHighG
                    };
                    self.string_material = "nylon".to_string();
                    if self.trainer.chord_instrument != target {
                        self.trainer.chord_instrument = target;
                        inst_changed = true;
                    }
                }
                "guitar" => {
                    if self.trainer.chord_instrument != ChordInstrumentKind::GuitarStandard {
                        self.trainer.chord_instrument = ChordInstrumentKind::GuitarStandard;
                        inst_changed = true;
                    }
                }
                _ => {}
            }
        }
        if inst_changed {
            self.trainer.chord_voicing_index = 0;
            self.trainer.selected_capo_voicing_id = None;
            self.trainer.clear_inspected_chord_slot();
        }
        self.emit_sync_engine();
        self.emit(KernelEffect::RecomputeChords);
        if inst_changed && self.trainer.trainer_playing {
            self.emit(KernelEffect::PushTrainerConfig);
        }
        inst_changed
    }

    fn emit(&mut self, eff: KernelEffect) {
        self.effects.push_back(eff);
    }

    fn emit_save(&mut self) {
        if self.fixture_locked || self.persisted_load_blocked {
            return;
        }
        let json = self.to_persisted_json();
        self.emit(KernelEffect::SaveState { json });
    }

    fn emit_sync_engine(&mut self) {
        let eff = KernelEffect::SyncEngine {
            runtime: self.runtime_params(),
            mix: self.metro.mix_params(),
            metro: self.metro.metro_params(),
            metro_advanced: self.metro.metro_advanced_params(),
        };
        self.emit(eff);
        self.emit_save();
    }

    pub fn runtime_params(&self) -> RuntimeParamsOut {
        let preset = self.current_preset();
        let midis: Vec<i32> = preset
            .map(|p| p.strings.iter().map(|s| self.capo.effective_midi(s.midi)).collect())
            .unwrap_or_else(|| {
                self.trainer
                    .chord_instrument
                    .open_midis()
                    .iter()
                    .map(|&m| self.capo.effective_midi(m))
                    .collect()
            });
        RuntimeParamsOut {
            a4_milli_hz: (self.tuner.a4_hz * 1000.0).round() as u32,
            tolerance_centi_cents: (self.tuner.tolerance_cents * 100.0).round() as u32,
            chime_blank_ms: self.tuner.chime_blank_ms,
            noise_gate_rms: self.tuner.noise_gate_rms as f32,
            manual_string_index: if self.tuner.auto_mode {
                -1
            } else {
                self.tuner.selected_string_index as i32
            },
            instrument: preset.map(|p| p.instrument_code()).unwrap_or(0),
            string_material: self.string_material.clone(),
            temperament: self.tuner.temperament.clone(),
            accidental_pref: self.tuner.accidental_pref.clone(),
            sound_enabled: self.tuner.sound_enabled,
            string_midis: midis,
        }
    }

    pub fn load_persisted_json(&mut self, raw: &str) -> Result<(), String> {
        let migrated = migrate_json_str(raw).map_err(|e| format!("{e:?}"))?;
        if let Ok(val) = serde_json::from_str::<Value>(raw) {
            if let Some(obj) = val.as_object() {
                let known_root = [
                    "schema_version", "language", "theme", "headstock_style", "string_material",
                    "left_handed", "preset_id", "input_device_label", "tuner", "metronome",
                    "tuned_strings", "starred_chords", "custom_tunings", "trainer_progress",
                ];
                self.extra_persisted_root = obj
                    .iter()
                    .filter(|(k, _)| !known_root.contains(&k.as_str()))
                    .map(|(k, v)| (k.clone(), v.clone()))
                    .collect();
                if let Some(t) = obj.get("tuner").and_then(Value::as_object) {
                    let known_t = [
                        "a4_hz", "temperament", "accidental_pref", "tolerance_cents",
                        "noise_gate_rms", "sound_enabled", "chime_blank_ms", "haptics_enabled",
                        "auto_mode", "capo_fret", "guitar_volume",
                    ];
                    self.extra_persisted_tuner = t
                        .iter()
                        .filter(|(k, _)| !known_t.contains(&k.as_str()))
                        .map(|(k, v)| (k.clone(), v.clone()))
                        .collect();
                }
                if let Some(m) = obj.get("metronome").and_then(Value::as_object) {
                    let known_m = [
                        "bpm", "time_sig_num", "time_sig_den", "compound_6_8", "bpm_reference",
                        "subdivision", "swing_bps", "voice", "accents", "trainer_enabled",
                        "trainer_target_bpm", "trainer_step_bpm", "trainer_bars_per_step",
                        "rhythm_preset_id", "beat_weights", "beat_subdivisions", "beat_sub_masks",
                        "sub_accent_level", "poly_enabled", "poly_pulses", "poly_span_beats",
                        "poly_voice", "gap_play_bars", "gap_mute_bars", "metro_volume",
                        "guitar_volume",
                    ];
                    self.extra_persisted_metro = m
                        .iter()
                        .filter(|(k, _)| !known_m.contains(&k.as_str()))
                        .map(|(k, v)| (k.clone(), v.clone()))
                        .collect();
                }
            }
        }
        self.lang = migrated.language;
        self.theme = migrated.theme;
        self.headstock_style = migrated.headstock_style;
        self.string_material = if migrated.string_material == "nylon" {
            "nylon".to_string()
        } else {
            "steel".to_string()
        };
        self.left_handed = migrated.left_handed;
        let builtin_ids = self.builtin_preset_ids();
        let custom_report = load_custom_tunings(&migrated.custom_tunings, &builtin_ids);
        self.custom_tunings = custom_report.valid;
        self.quarantined_custom_tunings = custom_report.quarantined_raw;
        self.custom_tuning_warnings = custom_report.warnings;
        self.custom_seq = self.custom_tunings.len() + 1;
        self.selected_preset_id = Self::resolve_preset_id_any(
            Some(&migrated.preset_id),
            &self.presets,
            &self.custom_tunings,
        );
        self.selected_input_id = migrated.input_device_label.unwrap_or_default();
        self.tuner.a4_hz = migrated.tuner.a4_hz;
        self.tuner.temperament = migrated.tuner.temperament;
        self.tuner.accidental_pref = migrated.tuner.accidental_pref;
        self.tuner.tolerance_cents = migrated.tuner.tolerance_cents;
        self.tuner.noise_gate_rms = migrate_noise_gate_rms(migrated.tuner.noise_gate_rms);
        self.tuner.sound_enabled = migrated.tuner.sound_enabled;
        self.tuner.chime_blank_ms = migrated.tuner.chime_blank_ms;
        self.tuner.haptics_enabled = migrated.tuner.haptics_enabled;
        self.tuner.auto_mode = migrated.tuner.auto_mode;
        self.capo.capo_fret = migrated.tuner.capo_fret.min(12);
        self.metro.bpm = migrated.metronome.bpm;
        self.metro.time_sig_num = migrated.metronome.time_sig_num;
        self.metro.time_sig_den = migrated.metronome.time_sig_den;
        self.metro.compound_6_8 = migrated.metronome.compound_6_8;
        self.metro.bpm_reference = migrated.metronome.bpm_reference;
        self.metro.subdivision = migrated.metronome.subdivision;
        self.metro.metro_voice = match migrated.metronome.voice.as_str() {
            "digital" => 1,
            "rim" => 2,
            _ => 0,
        };
        self.metro.swing_bps = migrated.metronome.swing_bps;
        self.metro.accents = migrated.metronome.accents;
        self.metro.trainer_enabled = migrated.metronome.trainer_enabled;
        self.metro.trainer_target_bpm = migrated.metronome.trainer_target_bpm;
        self.metro.trainer_step_bpm = migrated.metronome.trainer_step_bpm;
        self.metro.trainer_bars_per_step = migrated.metronome.trainer_bars_per_step;
        if let Some(pid) = migrated.metronome.rhythm_preset_id.filter(|s| !s.is_empty()) {
            self.metro.rhythm_preset_id = pid;
        }
        let n_beats = (self.metro.time_sig_num as usize).max(1);
        self.metro.beat_weights = migrated
            .metronome
            .beat_weights
            .clone()
            .filter(|v| !v.is_empty())
            .map(|v| v.into_iter().map(|x| x.clamp(1, 8)).collect())
            .unwrap_or_else(|| vec![1; n_beats]);
        self.metro.beat_subdivisions = migrated
            .metronome
            .beat_subdivisions
            .clone()
            .filter(|v| !v.is_empty())
            .map(|v| v.into_iter().map(|x| x.clamp(1, 6)).collect())
            .unwrap_or_else(|| vec![self.metro.subdivision.clamp(1, 6); n_beats]);
        self.metro.beat_sub_masks = migrated
            .metronome
            .beat_sub_masks
            .clone()
            .filter(|v| !v.is_empty())
            .map(|v| v.into_iter().map(|x| x & 0x3F).collect())
            .unwrap_or_else(|| vec![0x3F; n_beats]);
        self.metro.sub_accent_level = migrated.metronome.sub_accent_level.unwrap_or(0).min(1);
        self.metro.poly_enabled = migrated.metronome.poly_enabled.unwrap_or(false);
        self.metro.poly_pulses = migrated.metronome.poly_pulses.unwrap_or(3).clamp(1, 12);
        self.metro.poly_span_beats = migrated.metronome.poly_span_beats.unwrap_or(0).min(16);
        self.metro.poly_voice = migrated.metronome.poly_voice.unwrap_or(3).min(3);
        self.metro.gap_play_bars = migrated.metronome.gap_play_bars.unwrap_or(0).min(16);
        self.metro.gap_mute_bars = migrated.metronome.gap_mute_bars.unwrap_or(0).min(8);
        if let Some(mv) = migrated.metronome.metro_volume.filter(|v| v.is_finite()) {
            self.metro.set_metro_volume(mv as f64);
        }
        if let Some(gv) = migrated
            .metronome
            .guitar_volume
            .or(migrated.tuner.guitar_volume)
            .filter(|v| v.is_finite())
        {
            self.metro.set_practice_guitar_volume(gv as f64);
        }
        self.metro.metro_advanced_enabled = migrated.metronome.beat_weights.is_some()
            || migrated.metronome.beat_subdivisions.is_some()
            || migrated.metronome.beat_sub_masks.is_some()
            || self.metro.poly_enabled
            || (self.metro.gap_play_bars > 0 && self.metro.gap_mute_bars > 0)
            || self.metro.sub_accent_level > 0
            || find_metro_preset(&self.metro.rhythm_preset_id)
                .map(|p| p.uses_advanced_engine)
                .unwrap_or(false);
        self.tuner.clear_completion();
        self.trainer.starred_chords = migrated.starred_chords;
        if let Some(tp) = migrated.trainer_progress {
            self.trainer.trainer_progress = TrainerProgressState {
                preset_progress: tp
                    .preset_progress
                    .into_iter()
                    .map(|(k, v)| {
                        (
                            k,
                            crate::types::PresetProgressState {
                                completed_steps: v.completed_steps,
                                best_bpm: v.best_bpm,
                                last_practiced_unix_s: v.last_practiced_unix_s as i64,
                                mastery_pct: v.mastery_pct as i32,
                            },
                        )
                    })
                    .collect(),
                pattern_best_bpm: tp.pattern_best_bpm,
                streak_days: tp.streak_days as i32,
                last_session_day: tp.last_session_day,
                total_practice_s: tp.total_practice_s as i64,
            };
        }
        // Sync chord instrument with active preset on load (6-string non-paired guitar & ukulele only).
        if let Some(p) = self.current_preset() {
            if Self::should_sync_chord_instrument(p) {
                match p.instrument.as_str() {
                    "ukulele" => {
                        let first_midi = p.strings.first().map(|s| s.midi).unwrap_or(67);
                        self.trainer.chord_instrument = if p.id == "ukulele-low-g" || first_midi < 60 {
                            ChordInstrumentKind::UkuleleLowG
                        } else {
                            ChordInstrumentKind::UkuleleHighG
                        };
                    }
                    "guitar" => {
                        self.trainer.chord_instrument = ChordInstrumentKind::GuitarStandard;
                    }
                    _ => {}
                }
            }
        }
        Ok(())
    }

    pub fn to_persisted_json(&self) -> String {
        let mut tuner_map = self.extra_persisted_tuner.clone();
        tuner_map.insert("a4_hz".into(), json!(self.tuner.a4_hz));
        tuner_map.insert("temperament".into(), json!(self.tuner.temperament));
        tuner_map.insert("accidental_pref".into(), json!(self.tuner.accidental_pref));
        tuner_map.insert("tolerance_cents".into(), json!(self.tuner.tolerance_cents));
        tuner_map.insert("noise_gate_rms".into(), json!(self.tuner.noise_gate_rms));
        tuner_map.insert("sound_enabled".into(), json!(self.tuner.sound_enabled));
        tuner_map.insert("chime_blank_ms".into(), json!(self.tuner.chime_blank_ms));
        tuner_map.insert("haptics_enabled".into(), json!(self.tuner.haptics_enabled));
        tuner_map.insert("auto_mode".into(), json!(self.tuner.auto_mode));
        tuner_map.insert("capo_fret".into(), json!(self.capo.capo_fret));
        tuner_map.insert("guitar_volume".into(), json!(self.metro.practice_guitar_volume));

        let mut metro_map = self.extra_persisted_metro.clone();
        let voice_str = match self.metro.metro_voice {
            1 => "digital",
            2 => "rim",
            _ => "wood",
        };
        metro_map.insert("bpm".into(), json!(self.metro.bpm));
        metro_map.insert("time_sig_num".into(), json!(self.metro.time_sig_num));
        metro_map.insert("time_sig_den".into(), json!(self.metro.time_sig_den));
        metro_map.insert("compound_6_8".into(), json!(self.metro.compound_6_8));
        metro_map.insert("bpm_reference".into(), json!(self.metro.bpm_reference));
        metro_map.insert("subdivision".into(), json!(self.metro.subdivision));
        metro_map.insert("swing_bps".into(), json!(self.metro.swing_bps));
        metro_map.insert("voice".into(), json!(voice_str));
        metro_map.insert("accents".into(), json!(self.metro.accents));
        metro_map.insert("trainer_enabled".into(), json!(self.metro.trainer_enabled));
        metro_map.insert("trainer_target_bpm".into(), json!(self.metro.trainer_target_bpm));
        metro_map.insert("trainer_step_bpm".into(), json!(self.metro.trainer_step_bpm));
        metro_map.insert("trainer_bars_per_step".into(), json!(self.metro.trainer_bars_per_step));
        metro_map.insert("metro_volume".into(), json!(self.metro.metro_volume));
        metro_map.insert("guitar_volume".into(), json!(self.metro.practice_guitar_volume));
        if self.metro.metro_advanced_enabled || self.metro.rhythm_preset_id != "std-4-4" {
            metro_map.insert("rhythm_preset_id".into(), json!(self.metro.rhythm_preset_id));
            metro_map.insert("beat_weights".into(), json!(self.metro.beat_weights));
            metro_map.insert("beat_subdivisions".into(), json!(self.metro.beat_subdivisions));
            metro_map.insert("beat_sub_masks".into(), json!(self.metro.beat_sub_masks));
            metro_map.insert("sub_accent_level".into(), json!(self.metro.sub_accent_level));
            metro_map.insert("poly_enabled".into(), json!(self.metro.poly_enabled));
            metro_map.insert("poly_pulses".into(), json!(self.metro.poly_pulses));
            metro_map.insert("poly_span_beats".into(), json!(self.metro.poly_span_beats));
            metro_map.insert("poly_voice".into(), json!(self.metro.poly_voice));
            metro_map.insert("gap_play_bars".into(), json!(self.metro.gap_play_bars));
            metro_map.insert("gap_mute_bars".into(), json!(self.metro.gap_mute_bars));
        }
        let trimmed_input = self.selected_input_id.trim();
        let input_opt = (!trimmed_input.is_empty()).then(|| trimmed_input.chars().take(160).collect());
        let env = PersistedEnvelope {
            schema_version: CURRENT_SCHEMA_VERSION,
            language: self.lang.clone(),
            theme: self.theme.clone(),
            headstock_style: self.headstock_style.clone(),
            string_material: self.string_material.clone(),
            left_handed: self.left_handed,
            preset_id: self.selected_preset_id.clone(),
            input_device_label: input_opt,
            tuner: tuner_map,
            metronome: metro_map,
            tuned_strings: self.tuner.tuned_strings.iter().map(|k| (k.clone(), true)).collect(),
            starred_chords: (!self.trainer.starred_chords.is_empty())
                .then(|| self.trainer.starred_chords.clone()),
            custom_tunings: self
                .custom_tunings
                .iter()
                .map(serialize_custom_tuning)
                .chain(self.quarantined_custom_tunings.iter().cloned())
                .collect(),
            trainer_progress: Some(self.trainer.trainer_progress.clone()),
            extra: self.extra_persisted_root.clone(),
        };
        serde_json::to_string(&env).unwrap_or_else(|_| "{}".to_string())
    }

    pub fn snapshot(&self) -> KernelSnapshot {
        let preset = self.current_preset();
        let acc_code = accidental_pref_code(&self.tuner.accidental_pref);
        let is_all_tuned = self.tuner.is_all_tuned(preset);
        KernelSnapshot {
            abi_version: SPINA_KERNEL_ABI_VERSION,
            rev: self.rev,
            selected_tab: self.selected_tab,
            lang: self.lang.clone(),
            theme: self.theme.clone(),
            headstock_style: self.headstock_style.clone(),
            string_material: self.string_material.clone(),
            left_handed: self.left_handed,
            selected_preset_id: self.selected_preset_id.clone(),
            selected_input_id: self.selected_input_id.clone(),
            selected_string_index: self.tuner.selected_string_index,
            auto_mode: self.tuner.auto_mode,
            tuned_strings: self.tuner.tuned_strings.clone(),
            all_tuned_chime_played: self.tuner.all_tuned_chime_played,
            last_locked_string_id: self.tuner.last_locked_string_id.clone(),
            last_locked_midi: self.tuner.last_locked_midi,
            a4_hz: self.tuner.a4_hz,
            temperament: self.tuner.temperament.clone(),
            accidental_pref: self.tuner.accidental_pref.clone(),
            tolerance_cents: self.tuner.tolerance_cents,
            noise_gate_rms: self.tuner.noise_gate_rms,
            sound_enabled: self.tuner.sound_enabled,
            chime_blank_ms: self.tuner.chime_blank_ms,
            haptics_enabled: self.tuner.haptics_enabled,
            capo_fret: self.capo.capo_fret,
            tuner_capo_fret: self.capo.tuner_capo_fret,
            capo_detect_mode: self.capo.capo_detect_mode,
            capo_estimate: self.capo.capo_estimate,
            fixture_locked: self.fixture_locked,
            fixture_badge: self.fixture_badge.clone(),
            fixture_show_capo_popover: self.fixture_show_capo_popover,
            appearance_override: self.appearance_override,
            bpm: self.metro.bpm,
            time_sig_num: self.metro.time_sig_num,
            time_sig_den: self.metro.time_sig_den,
            compound_6_8: self.metro.compound_6_8,
            bpm_reference: self.metro.bpm_reference.clone(),
            subdivision: self.metro.subdivision,
            metro_voice: self.metro.metro_voice,
            swing_bps: self.metro.swing_bps,
            accents: self.metro.accents.clone(),
            trainer_enabled: self.metro.trainer_enabled,
            trainer_target_bpm: self.metro.trainer_target_bpm,
            trainer_step_bpm: self.metro.trainer_step_bpm,
            trainer_bars_per_step: self.metro.trainer_bars_per_step,
            rhythm_preset_id: self.metro.rhythm_preset_id.clone(),
            metro_advanced_enabled: self.metro.metro_advanced_enabled,
            beat_weights: self.metro.beat_weights.clone(),
            beat_subdivisions: self.metro.beat_subdivisions.clone(),
            beat_sub_masks: self.metro.beat_sub_masks.clone(),
            sub_accent_level: self.metro.sub_accent_level,
            poly_enabled: self.metro.poly_enabled,
            poly_pulses: self.metro.poly_pulses,
            poly_span_beats: self.metro.poly_span_beats,
            poly_voice: self.metro.poly_voice,
            gap_play_bars: self.metro.gap_play_bars,
            gap_mute_bars: self.metro.gap_mute_bars,
            metro_is_gap_bar: self.metro.metro_is_gap_bar,
            metro_running: self.metro.metro_running,
            metro_beat_index: self.metro.metro_beat_index,
            metro_sub_index: self.metro.metro_sub_index,
            metro_bar_count: self.metro.metro_bar_count,
            metro_phase_q16: self.metro.metro_phase_q16,
            metro_volume: self.metro.metro_volume,
            practice_guitar_volume: self.metro.practice_guitar_volume,
            last_non_zero_metro_volume: self.metro.last_non_zero_metro_volume,
            last_non_zero_guitar_volume: self.metro.last_non_zero_guitar_volume,
            transport_owner: self.metro.transport_owner,
            mic_active: self.mic_active,
            is_self_testing: self.is_self_testing,
            is_auditioning_chord: self.is_auditioning_chord,
            lock_burst_key: self.tuner.lock_burst_key,
            peg_pulse_string_id: self.tuner.peg_pulse_string_id.clone(),
            peg_pulse_key: self.tuner.peg_pulse_key,
            frame: self.tuner.frame.clone(),
            trail: self.tuner.trail.clone(),
            chord_lib_category: self.trainer.chord_lib_category,
            chord_search_query: self.trainer.chord_search_query.clone(),
            starred_chords: self.trainer.starred_chords.clone(),
            chord_instrument: self.trainer.chord_instrument,
            chord_root_pc: self.trainer.chord_root_pc,
            chord_quality: self.trainer.chord_quality,
            chord_slash_bass_pc: self.trainer.chord_slash_bass_pc,
            chord_voicing_index: self.trainer.chord_voicing_index,
            selected_capo_voicing_id: self.trainer.selected_capo_voicing_id.clone(),
            chord_display_mode: self.trainer.chord_display_mode,
            selected_chord_id: self.trainer.selected_chord_id.clone(),
            trainer_mode: self.trainer.trainer_mode,
            selected_pattern_index: self.trainer.selected_pattern_index,
            selected_progression_id: self.trainer.selected_progression_id.clone(),
            use_progression_loop: self.trainer.use_progression_loop,
            trainer_key_pc: self.trainer.trainer_key_pc,
            trainer_bpm: self.trainer.trainer_bpm,
            trainer_speed_pct: self.trainer.trainer_speed_pct,
            trainer_beats_per_chord: self.trainer.trainer_beats_per_chord,
            trainer_count_in_bars: self.trainer.trainer_count_in_bars,
            trainer_click_mix: self.trainer.trainer_click_mix,
            trainer_single_bar_loop: self.trainer.trainer_single_bar_loop,
            trainer_ramp_enabled: self.trainer.trainer_ramp_enabled,
            trainer_ramp_target_bpm: self.trainer.trainer_ramp_target_bpm,
            trainer_ramp_step_bpm: self.trainer.trainer_ramp_step_bpm,
            trainer_ramp_bars_per_step: self.trainer.trainer_ramp_bars_per_step,
            trainer_mic_check_enabled: self.trainer.trainer_mic_check_enabled,
            trainer_custom_slots: self.trainer.trainer_custom_slots.clone(),
            trainer_playing: self.trainer.trainer_playing,
            trainer_paused: self.trainer.trainer_paused,
            inspected_chord_slot: self.trainer.inspected_chord_slot,
            trainer_frame: self.trainer.trainer_frame,
            trainer_progress: self.trainer.trainer_progress.clone(),
            pending_trainer_eligible_seconds: self.trainer.pending_eligible_seconds(),
            metro_pattern_badge_text: self.metro.metro_pattern_badge_text(),
            active_tuning_summary_text: self.capo.active_tuning_summary_text(preset, acc_code),
            is_all_tuned,
            tuner_hint_dismissed: self.tuner_hint_dismissed,
            custom_tunings: self.custom_tunings.clone(),
            tuning_catalog_version: self.catalog_version,
            persisted_load_error: self.persisted_load_error.clone(),
            extra: Map::new(),
        }
    }

    pub fn poll_effects(&mut self, max_items: usize) -> (Vec<KernelEffect>, usize) {
        let take = if max_items == 0 {
            self.effects.len()
        } else {
            max_items.min(self.effects.len())
        };
        let drained: Vec<KernelEffect> = self.effects.drain(0..take).collect();
        (drained, self.effects.len())
    }

    pub fn menu_bar_pitch_summary(&self) -> MenuBarPitchSummary {
        self.tuner.menu_bar_pitch_summary(
            self.current_preset(),
            self.capo.effective_capo_fret(),
            self.mic_active,
            self.is_self_testing,
            self.fixture_locked,
        )
    }

    pub fn target_frequency_hz(&self, midi: i32) -> f64 {
        target_frequency_hz(midi, self.tuner.a4_hz, &self.tuner.temperament)
    }

    fn current_count_in_duration_s(&self) -> f64 {
        if self.trainer.trainer_mode != TrainerStudioMode::ChordDrill {
            return 0.0;
        }
        let bars = self.trainer.trainer_count_in_bars.clamp(0, 2);
        if bars <= 0 {
            return 0.0;
        }
        let beats_per_bar = PATTERN_LIBRARY
            .get(self.trainer.selected_pattern_index)
            .map(|pat| {
                if pat.compound_6_8 && pat.bpm_ref == 1 {
                    if pat.time_sig_num == 12 { 4 } else { 2 }
                } else {
                    (pat.time_sig_num as i32).clamp(1, 16)
                }
            })
            .unwrap_or(4);
        let total_beats = bars * beats_per_bar;
        let eff_bpm = self.trainer.trainer_bpm.clamp(20.0, 300.0);
        (total_beats as f64) * (60.0 / eff_bpm)
    }

    fn active_pattern_id(&self) -> Option<&'static str> {
        if PATTERN_LIBRARY.is_empty() {
            return None;
        }
        let idx = self.trainer.selected_pattern_index.min(PATTERN_LIBRARY.len() - 1);
        Some(PATTERN_LIBRARY[idx].id)
    }

    fn ok(&mut self, value: Option<Value>) -> DispatchResponse {
        self.rev += 1;
        DispatchResponse {
            ok: true,
            rev: self.rev,
            value,
            error: None,
        }
    }

    fn err(&self, msg: impl Into<String>) -> DispatchResponse {
        DispatchResponse {
            ok: false,
            rev: self.rev,
            value: None,
            error: Some(msg.into()),
        }
    }

    pub fn dispatch(&mut self, cmd: &str, p: &Map<String, Value>) -> DispatchResponse {
        let get_f64 = |k: &str| p.get(k).and_then(Value::as_f64);
        let get_u64 = |k: &str| p.get(k).and_then(Value::as_u64);
        let get_i64 = |k: &str| p.get(k).and_then(Value::as_i64);
        let get_bool = |k: &str| p.get(k).and_then(Value::as_bool);
        let get_str = |k: &str| p.get(k).and_then(Value::as_str);

        match cmd {
            // --- Seam 1: Capo FSM ---
            "set_capo_fret" => {
                let Some(fret) = get_u64("fret") else {
                    return self.err("missing fret");
                };
                let mut effs = Vec::new();
                if self.capo.set_capo_fret(fret as u8, &mut effs) {
                    self.effects.extend(effs);
                    self.emit_save();
                }
                self.ok(Some(json!({ "capo_fret": self.capo.capo_fret })))
            }
            "apply_tuner_capo" => {
                let Some(k) = get_u64("fret") else {
                    return self.err("missing fret");
                };
                let sync_chords = get_bool("sync_chords").unwrap_or(true);
                let headstock = self
                    .current_preset()
                    .map(|pr| pr.headstock_type.clone())
                    .unwrap_or_default();
                let mut effs = Vec::new();
                if let Err(msg) = self.capo.prepare_apply_tuner_capo(k as u8, &headstock, sync_chords, &mut effs) {
                    return self.err(msg);
                }
                self.tuner.clear_completion();
                self.tuner.clear_pitch_state();
                self.effects.extend(effs);
                self.emit_sync_engine();
                self.ok(Some(json!({
                    "tuner_capo_fret": self.capo.tuner_capo_fret,
                    "capo_fret": self.capo.capo_fret,
                })))
            }
            "set_capo_detect_mode" => {
                let enabled = get_bool("enabled").unwrap_or(false);
                if enabled {
                    let headstock = self
                        .current_preset()
                        .map(|pr| pr.headstock_type.as_str())
                        .unwrap_or("");
                    if headstock == "none" {
                        return self.err("capo detect unsupported on chromatic preset");
                    }
                    let needs_sync = !self.tuner.auto_mode || self.capo.tuner_capo_fret > 0;
                    if !self.tuner.auto_mode {
                        self.tuner.auto_mode = true;
                    }
                    if self.capo.tuner_capo_fret > 0 {
                        self.capo.tuner_capo_fret = 0;
                        self.tuner.clear_completion();
                        self.tuner.clear_pitch_state();
                    }
                    if needs_sync {
                        self.emit_sync_engine();
                    }
                    self.capo.capo_detect_mode = true;
                    self.capo.capo_estimate = CapoEstimateSnapshot {
                        state: 1,
                        active_mode: true,
                        ..Default::default()
                    };
                    self.emit(KernelEffect::CapoSetDetectMode { enabled: true });
                    if !self.mic_active && !self.fixture_locked {
                        self.emit(KernelEffect::StartMic);
                    }
                } else {
                    let mut effs = Vec::new();
                    self.capo.clear_detect_state(&mut effs);
                    self.effects.extend(effs);
                }
                self.ok(Some(json!({ "capo_detect_mode": self.capo.capo_detect_mode })))
            }
            "apply_polled_capo_estimate" => {
                if let Some(est_val) = p.get("estimate") {
                    if let Ok(est) = serde_json::from_value::<CapoEstimateSnapshot>(est_val.clone()) {
                        self.capo.apply_polled_estimate(est, self.tuner.auto_mode);
                        return self.ok(None);
                    }
                }
                self.err("invalid estimate")
            }
            "capo_mask_string_names" => {
                let mask = get_u64("mask").unwrap_or(0) as u16;
                let acc = accidental_pref_code(&self.tuner.accidental_pref);
                let text = CapoFsm::capo_mask_string_names(self.current_preset(), mask, acc);
                self.ok(Some(json!({ "text": text })))
            }

            // --- Seam 2: Tuner Lock & Presets ---
            "set_auto_mode" => {
                let next = get_bool("auto_mode").unwrap_or(true);
                let prev = self.tuner.auto_mode;
                self.tuner.auto_mode = next;
                if !next && prev && self.capo.capo_detect_mode {
                    let mut effs = Vec::new();
                    self.capo.clear_detect_state(&mut effs);
                    self.effects.extend(effs);
                }
                self.ok(Some(json!({ "auto_mode": next })))
            }
            "set_noise_gate_rms" => {
                let Some(val) = get_f64("rms") else {
                    return self.err("missing rms");
                };
                self.tuner.noise_gate_rms = val.clamp(NOISE_GATE_SCHEMA_MIN_RMS, NOISE_GATE_SCHEMA_MAX_RMS);
                self.emit_sync_engine();
                self.ok(Some(json!({ "noise_gate_rms": self.tuner.noise_gate_rms })))
            }
            "reset_tuned_strings" => {
                self.tuner.clear_completion();
                self.emit_save();
                self.ok(None)
            }
            "select_preset" => {
                let Some(pid) = get_str("preset_id") else {
                    return self.err("missing preset_id");
                };
                let Some(next_preset) = self.find_preset_any(pid).cloned() else {
                    return self.err("unknown preset_id");
                };
                let inst_changed = self.apply_preset_selection(&next_preset);
                self.ok(Some(json!({ "preset_id": self.selected_preset_id, "instrument_changed": inst_changed })))
            }
            "save_custom_tuning" => {
                if self.persisted_load_error.is_some() {
                    return self.err("persistence blocked until state load error is resolved");
                }
                let src_map = p
                    .get("tuning")
                    .and_then(Value::as_object)
                    .unwrap_or(p);
                let builtin_ids = self.builtin_preset_ids();
                let (saved, is_update) = match build_custom_tuning_from_command(
                    src_map,
                    &builtin_ids,
                    &self.custom_tunings,
                    self.custom_seq,
                ) {
                    Ok(res) => res,
                    Err(msg) => return self.err(msg),
                };
                let prev_inst = self.current_preset().map(|pr| pr.instrument.clone());
                if let Some(pos) = self.custom_tunings.iter().position(|c| c.id == saved.id) {
                    self.custom_tunings[pos] = saved.clone();
                } else {
                    self.custom_seq = self.custom_seq.saturating_add(1);
                    self.custom_tunings.push(saved.clone());
                }
                let select_now = get_bool("select")
                    .or_else(|| src_map.get("select").and_then(Value::as_bool))
                    .unwrap_or(false);
                if select_now || self.selected_preset_id == saved.id {
                    self.apply_preset_selection(&saved);
                    if saved.instrument == "guitar" && prev_inst.as_deref() != Some("guitar") {
                        self.string_material = "steel".to_string();
                    }
                } else {
                    self.emit_save();
                }
                self.ok(Some(json!({
                    "tuning": saved,
                    "updated": is_update,
                    "selected": self.selected_preset_id == saved.id,
                    "custom_count": self.custom_tunings.len(),
                })))
            }
            "delete_custom_tuning" => {
                if self.persisted_load_error.is_some() {
                    return self.err("persistence blocked until state load error is resolved");
                }
                let Some(cid) = get_str("id").or_else(|| get_str("preset_id")) else {
                    return self.err("missing id");
                };
                let Some(pos) = self.custom_tunings.iter().position(|c| c.id == cid) else {
                    return self.err("unknown custom tuning id");
                };
                let prev_inst = self.current_preset().map(|pr| pr.instrument.clone());
                self.custom_tunings.remove(pos);
                let was_active = self.selected_preset_id == cid;
                if was_active {
                    if let Some(fallback) = self.presets.iter().find(|pr| pr.id == DEFAULT_PRESET_ID).cloned() {
                        self.apply_preset_selection(&fallback);
                        if fallback.instrument == "guitar" && prev_inst.as_deref() != Some("guitar") {
                            self.string_material = "steel".to_string();
                        }
                    } else {
                        self.selected_preset_id = DEFAULT_PRESET_ID.to_string();
                        self.tuner.clear_pitch_state();
                        self.tuner.clear_completion();
                        self.emit_sync_engine();
                    }
                } else {
                    self.emit_save();
                }
                self.ok(Some(json!({
                    "deleted": true,
                    "was_active": was_active,
                    "preset_id": self.selected_preset_id,
                    "custom_count": self.custom_tunings.len(),
                })))
            }
            "duplicate_preset_to_custom" => {
                if self.persisted_load_error.is_some() {
                    return self.err("persistence blocked until state load error is resolved");
                }
                let Some(src_id) = get_str("preset_id").or_else(|| get_str("id")) else {
                    return self.err("missing preset_id");
                };
                let Some(source) = self.find_preset_any(src_id).cloned() else {
                    return self.err("unknown preset_id");
                };
                let custom_name = get_str("name");
                let now_unix_s = get_i64("now_unix_s").filter(|&t| t >= 0);
                let builtin_ids = self.builtin_preset_ids();
                let created = match duplicate_preset_to_custom(
                    &source,
                    &builtin_ids,
                    &self.custom_tunings,
                    custom_name,
                    self.custom_seq,
                    now_unix_s,
                ) {
                    Ok(c) => c,
                    Err(msg) => return self.err(msg),
                };
                self.custom_seq = self.custom_seq.saturating_add(1);
                self.custom_tunings.push(created.clone());
                let select_now = get_bool("select").unwrap_or(false);
                if select_now {
                    self.apply_preset_selection(&created);
                } else {
                    self.emit_save();
                }
                self.ok(Some(json!({
                    "tuning": created,
                    "selected": self.selected_preset_id == created.id,
                    "custom_count": self.custom_tunings.len(),
                })))
            }
            "query_tuning_catalog" => {
                let query = get_str("query").unwrap_or("");
                let family = get_str("family");
                let variant = get_str("variant");
                let matched = search_presets(&self.presets, &self.custom_tunings, query, family, variant);
                self.ok(Some(json!({
                    "catalog_version": self.catalog_version,
                    "families": self.families,
                    "instruments": self.instruments,
                    "presets": matched,
                    "custom_tunings": self.custom_tunings,
                    "warnings": self.custom_tuning_warnings,
                })))
            }
            "observe_frame" => {
                let Some(frame_val) = p.get("frame") else {
                    return self.err("missing frame");
                };
                let Ok(snap) = serde_json::from_value::<FrameSnapshot>(frame_val.clone()) else {
                    return self.err("invalid frame");
                };
                let now_s = get_f64("now_s").unwrap_or(0.0);
                self.metro.metro_beat_index = snap.metro_beat_index as usize;
                self.metro.metro_sub_index = snap.metro_sub_index as usize;
                self.metro.metro_bar_count = snap.metro_bar_count + 1;
                self.metro.metro_phase_q16 = snap.metro_phase_q16;
                self.metro.metro_is_gap_bar = (snap.metro_event_flags & 0x10) != 0;
                self.metro.apply_polled_bpm(snap.metro_bpm_milli, self.trainer.trainer_playing);

                let preset = self.current_preset().cloned();
                let mut effs = Vec::new();
                self.tuner.observe_polled_frame(
                    snap,
                    now_s,
                    preset.as_ref(),
                    self.capo.effective_capo_fret(),
                    &self.string_material,
                    self.fixture_locked,
                    &mut effs,
                );
                self.effects.extend(effs);
                self.ok(None)
            }
            "target_frequency_hz" => {
                let midi = get_i64("midi").unwrap_or(69) as i32;
                let hz = self.target_frequency_hz(midi);
                self.ok(Some(json!({ "hz": hz })))
            }
            "menu_bar_pitch_summary" => {
                let sum = self.menu_bar_pitch_summary();
                self.ok(serde_json::to_value(sum).ok())
            }
            "spell_note" => {
                let midi = get_i64("midi").unwrap_or(69) as i32;
                let acc = accidental_pref_code(&self.tuner.accidental_pref);
                let is_flat = self.current_preset().map(|pr| pr.is_flat_tuning()).unwrap_or(false);
                let note = spell_note(midi, acc, 0, is_flat);
                self.ok(Some(json!({ "note": note })))
            }

            // --- Seam 3: Transport & Metronome ---
            "set_bpm" => {
                let Some(bpm) = get_f64("bpm") else {
                    return self.err("missing bpm");
                };
                self.metro.bpm = bpm.clamp(20.0, 300.0);
                self.ok(Some(json!({ "bpm": self.metro.bpm })))
            }
            "tap_tempo" => {
                let now_s = get_f64("now_s").unwrap_or(0.0);
                if let Some(next) = self.metro.tap_tempo(now_s) {
                    self.emit_sync_engine();
                    self.ok(Some(json!({ "bpm": next, "updated": true })))
                } else {
                    self.ok(Some(json!({ "bpm": self.metro.bpm, "updated": false })))
                }
            }
            "cycle_accent" => {
                let idx = get_u64("beat_index").unwrap_or(0) as usize;
                if self.metro.cycle_accent(idx) {
                    self.emit_sync_engine();
                }
                self.ok(Some(json!({ "accents": self.metro.accents })))
            }
            "apply_metro_preset" => {
                let Some(id) = get_str("preset_id") else {
                    return self.err("missing preset_id");
                };
                if !self.metro.apply_metro_preset_id(id) {
                    return self.err("unknown metro preset_id");
                }
                self.emit_sync_engine();
                self.ok(Some(json!({ "badge": self.metro.metro_pattern_badge_text() })))
            }
            "set_metro_standard_signature" => {
                let num = get_u64("num").unwrap_or(4) as u8;
                let den = get_u64("den").unwrap_or(4) as u8;
                self.metro.set_standard_signature(num, den);
                self.emit_sync_engine();
                self.ok(Some(json!({ "badge": self.metro.metro_pattern_badge_text() })))
            }
            "set_beat_subdivision" => {
                let idx = get_u64("index").unwrap_or(0) as usize;
                let val = get_u64("value").unwrap_or(1) as u8;
                if self.metro.set_beat_subdivision(idx, val) {
                    self.emit_sync_engine();
                }
                self.ok(None)
            }
            "toggle_beat_sub_slot" => {
                let bi = get_u64("beat_index").unwrap_or(0) as usize;
                let si = get_u64("slot_index").unwrap_or(0) as usize;
                if self.metro.toggle_beat_sub_slot(bi, si) {
                    self.emit_sync_engine();
                }
                self.ok(None)
            }
            "set_metro_volume" => {
                let val = get_f64("value").unwrap_or(self.metro.metro_volume);
                let persist = get_bool("persist").unwrap_or(true);
                self.metro.set_metro_volume(val);
                let mix = self.metro.mix_params();
                self.emit(KernelEffect::UpdateMix { mix });
                if persist {
                    self.emit_save();
                }
                self.ok(Some(json!({ "metro_volume": self.metro.metro_volume })))
            }
            "set_practice_guitar_volume" => {
                let val = get_f64("value").unwrap_or(self.metro.practice_guitar_volume);
                let persist = get_bool("persist").unwrap_or(true);
                self.metro.set_practice_guitar_volume(val);
                let mix = self.metro.mix_params();
                self.emit(KernelEffect::UpdateMix { mix });
                if persist {
                    self.emit_save();
                }
                self.ok(Some(json!({ "practice_guitar_volume": self.metro.practice_guitar_volume })))
            }
            "toggle_metro_mute" => {
                self.metro.toggle_metro_mute();
                let mix = self.metro.mix_params();
                self.emit(KernelEffect::UpdateMix { mix });
                self.emit_save();
                self.ok(Some(json!({ "metro_volume": self.metro.metro_volume })))
            }
            "toggle_guitar_mute" => {
                self.metro.toggle_guitar_mute();
                let mix = self.metro.mix_params();
                self.emit(KernelEffect::UpdateMix { mix });
                self.emit_save();
                self.ok(Some(json!({ "practice_guitar_volume": self.metro.practice_guitar_volume })))
            }
            "apply_polled_metro_bpm" => {
                let milli = get_u64("milli").unwrap_or(0) as u32;
                self.metro.apply_polled_bpm(milli, self.trainer.trainer_playing);
                self.ok(Some(json!({ "bpm": self.metro.bpm })))
            }
            "set_transport_owner" => {
                if let Some(o_val) = p.get("owner") {
                    if let Ok(owner) = serde_json::from_value::<TransportOwner>(o_val.clone()) {
                        self.metro.transport_owner = owner;
                        return self.ok(None);
                    }
                }
                self.err("invalid transport owner")
            }

            // --- Seam 4: Chords & Trainer ---
            "toggle_starred_chord" => {
                let r = get_u64("root_pc").unwrap_or(0) as u8;
                let q = get_u64("quality").unwrap_or(0) as u8;
                let b = get_i64("bass_pc").unwrap_or(-1) as i8;
                self.trainer.toggle_starred(r, q, b);
                self.emit_save();
                self.ok(Some(json!({ "starred_chords": self.trainer.starred_chords })))
            }
            "begin_trainer_segment" => {
                let now_s = get_f64("now_s").unwrap_or(0.0);
                let include_count_in = get_bool("include_count_in").unwrap_or(true);
                let count_in = if include_count_in {
                    self.current_count_in_duration_s()
                } else {
                    0.0
                };
                if let Some(pat_id) = self.active_pattern_id() {
                    self.trainer.begin_segment(pat_id, now_s, count_in);
                }
                self.ok(None)
            }
            "observe_trainer_frame" => {
                let Some(tf_val) = p.get("trainer_frame") else {
                    return self.err("missing trainer_frame");
                };
                let Ok(tf) = serde_json::from_value::<TrainerFrameSnapshot>(tf_val.clone()) else {
                    return self.err("invalid trainer_frame");
                };
                let now_s = get_f64("now_s").unwrap_or(0.0);
                self.trainer.observe_live_frame(tf, now_s);
                self.ok(None)
            }
            "flush_trainer_segment" => {
                let now_s = get_f64("now_s").unwrap_or(0.0);
                self.trainer.flush_segment(now_s);
                self.ok(Some(json!({ "pending_seconds": self.trainer.pending_eligible_seconds() })))
            }
            "clear_pending_credit" => {
                self.trainer.clear_pending_credit();
                self.ok(Some(json!({ "pending_seconds": 0 })))
            }
            "pause_trainer" => {
                let now_s = get_f64("now_s").unwrap_or(0.0);
                if self.trainer.pause(now_s) {
                    self.emit(KernelEffect::TrainerTransport { cmd: 3 });
                }
                self.ok(Some(json!({
                    "trainer_playing": self.trainer.trainer_playing,
                    "trainer_paused": self.trainer.trainer_paused,
                })))
            }
            "resume_trainer" => {
                let now_s = get_f64("now_s").unwrap_or(0.0);
                let pat_id = self.active_pattern_id();
                if self.trainer.resume(now_s, pat_id) {
                    self.emit(KernelEffect::TrainerTransport { cmd: 4 });
                }
                self.ok(Some(json!({
                    "trainer_playing": self.trainer.trainer_playing,
                    "trainer_paused": self.trainer.trainer_paused,
                    "inspected_chord_slot": self.trainer.inspected_chord_slot,
                })))
            }
            "set_inspected_chord_slot" => {
                let slot = match p.get("slot") {
                    None | Some(Value::Null) => None,
                    Some(v) => v.as_u64().map(|n| n as usize),
                };
                self.trainer.set_inspected_chord_slot(slot);
                self.ok(Some(json!({ "inspected_chord_slot": self.trainer.inspected_chord_slot })))
            }
            "flush_and_record_trainer_session" => {
                let now_s = get_f64("now_s").unwrap_or(0.0);
                let today_day = get_str("today_day").unwrap_or("1970-01-01");
                self.trainer.flush_segment(now_s);
                let earned = self.trainer.record_session_if_earned(today_day);
                if earned {
                    self.emit_save();
                }
                self.ok(Some(json!({ "earned": earned, "progress": self.trainer.trainer_progress })))
            }
            "load_starred_into_custom_slots" => {
                let parsed: Vec<[u8; 2]> = self
                    .trainer
                    .starred_chords
                    .iter()
                    .filter_map(|k| parse_chord_key(k))
                    .take(4)
                    .map(|(r, q, _)| [r, q])
                    .collect();
                if parsed.len() >= 2 {
                    self.trainer.trainer_custom_slots = parsed;
                    if self.trainer.trainer_playing {
                        self.emit(KernelEffect::PushTrainerConfig);
                    }
                }
                self.ok(Some(json!({ "slots": self.trainer.trainer_custom_slots })))
            }
            "set_trainer_beats_per_chord" => {
                self.trainer.set_beats_per_chord(get_i64("beats").unwrap_or(4) as i32);
                if self.trainer.trainer_playing {
                    self.emit(KernelEffect::PushTrainerConfig);
                }
                self.ok(None)
            }
            "set_trainer_ramp_step_bpm" => {
                let v = ((get_f64("bpm").unwrap_or(2.0) * 2.0).round() / 2.0).clamp(0.5, 20.0);
                self.metro.trainer_step_bpm = v;
                self.trainer.set_ramp_step_bpm(v);
                self.emit_sync_engine();
                self.ok(Some(json!({ "trainer_step_bpm": v })))
            }
            "set_trainer_ramp_bars_per_step" => {
                let v = get_i64("bars").unwrap_or(4).clamp(1, 64);
                self.metro.trainer_bars_per_step = v as u8;
                self.trainer.set_ramp_bars_per_step(v as i32);
                self.emit_sync_engine();
                self.ok(Some(json!({ "trainer_bars_per_step": v })))
            }
            "update_trainer_custom_slot" => {
                let idx = get_u64("index").unwrap_or(0) as usize;
                let r = get_u64("root_pc").unwrap_or(0) as u8;
                let q = get_u64("quality").unwrap_or(0) as u8;
                if self.trainer.update_custom_slot(idx, r, q) && self.trainer.trainer_playing {
                    self.emit(KernelEffect::PushTrainerConfig);
                }
                self.ok(None)
            }
            "add_trainer_custom_slot" => {
                let r = get_u64("root_pc").unwrap_or(0) as u8;
                let q = get_u64("quality").unwrap_or(0) as u8;
                if self.trainer.add_custom_slot(r, q) && self.trainer.trainer_playing {
                    self.emit(KernelEffect::PushTrainerConfig);
                }
                self.ok(None)
            }
            "remove_trainer_custom_slot" => {
                let idx = get_u64("index").unwrap_or(0) as usize;
                if self.trainer.remove_custom_slot(idx) && self.trainer.trainer_playing {
                    self.emit(KernelEffect::PushTrainerConfig);
                }
                self.ok(None)
            }

            // --- General / Persistence / Fixtures ---
            "set_tab" => {
                if let Some(t_val) = p.get("tab") {
                    if let Ok(tab) = serde_json::from_value::<TonusTab>(t_val.clone()) {
                        self.selected_tab = tab;
                        return self.ok(None);
                    }
                }
                self.err("invalid tab")
            }
            "set_theme" => {
                if let Some(th) = get_str("theme") {
                    self.theme = th.to_string();
                    self.emit(KernelEffect::SyncMacAppearance);
                    self.emit_save();
                    return self.ok(None);
                }
                self.err("missing theme")
            }
            "set_lang" => {
                if let Some(l) = get_str("lang") {
                    self.lang = normalize_language_code(Some(l));
                    self.emit_save();
                    return self.ok(None);
                }
                self.err("missing lang")
            }
            "dismiss_tuner_hint" => {
                self.tuner_hint_dismissed = true;
                self.ok(None)
            }
            "load_persisted_json" => {
                let Some(raw) = get_str("json") else {
                    return self.err("missing json");
                };
                match self.load_persisted_json(raw) {
                    Ok(()) => {
                        self.persisted_load_error = None;
                        self.persisted_load_blocked = false;
                        self.ok(None)
                    }
                    Err(e) => self.err(e),
                }
            }
            "acknowledge_persisted_load_error" => {
                self.persisted_load_error = None;
                self.persisted_load_blocked = false;
                self.ok(None)
            }
            "export_persisted_json" => {
                if self.persisted_load_blocked {
                    let msg = self
                        .persisted_load_error
                        .clone()
                        .unwrap_or_else(|| "persisted state load failed; export blocked".to_string());
                    return self.err(msg);
                }
                let json = self.to_persisted_json();
                self.ok(Some(json!({ "json": json })))
            }
            "apply_fixture" => {
                let Some(name) = get_str("name") else {
                    return self.err("missing name");
                };
                let now_s = get_f64("now_s").unwrap_or(0.0);
                let found = apply_fixture(self, name, now_s);
                self.ok(Some(json!({ "found": found, "fixture": name })))
            }
            "set_launch_overrides" => {
                if let Some(tab_s) = get_str("tab") {
                    if let Ok(tab) = serde_json::from_value::<TonusTab>(json!(tab_s)) {
                        self.selected_tab = tab;
                    }
                }
                if let Some(th) = get_str("theme") {
                    self.theme = th.to_string();
                }
                if let Some(app_s) = get_str("appearance") {
                    if app_s == "light" {
                        self.appearance_override = Some(false);
                    } else if app_s == "dark" {
                        self.appearance_override = Some(true);
                    }
                }
                if let Some(lg) = get_str("lang") {
                    self.lang = normalize_language_code(Some(lg));
                }
                if let Some(hs) = get_str("headstock") {
                    self.headstock_style = hs.to_string();
                }
                if let Some(capo) = get_u64("capo") {
                    self.capo.capo_fret = (capo as u8).min(12);
                    self.emit(KernelEffect::RecomputeChords);
                }
                if let Some(pid) = get_str("preset") {
                    if self.find_preset_any(pid).is_some() {
                        self.selected_preset_id = pid.to_string();
                        self.emit(KernelEffect::RecomputeChords);
                    }
                }
                if let Some(lh) = get_bool("left_handed") {
                    self.left_handed = lh;
                }
                self.ok(None)
            }
            "sync_snapshot_fields" => {
                // Allows thin shell to mirror UI-bound fields into kernel before queries/exports.
                if let Some(v) = p.get("selected_tab") {
                    if let Ok(tab) = serde_json::from_value::<TonusTab>(v.clone()) { self.selected_tab = tab; }
                }
                if let Some(v) = get_str("lang") { self.lang = normalize_language_code(Some(v)); }
                if let Some(v) = get_str("theme") { self.theme = v.to_string(); }
                if let Some(v) = get_str("selected_preset_id") {
                    if self.find_preset_any(v).is_some() { self.selected_preset_id = v.to_string(); }
                }
                if let Some(v) = get_bool("auto_mode") { self.tuner.auto_mode = v; }
                if let Some(v) = get_f64("noise_gate_rms") {
                    self.tuner.noise_gate_rms = v.clamp(NOISE_GATE_SCHEMA_MIN_RMS, NOISE_GATE_SCHEMA_MAX_RMS);
                }
                if let Some(v) = get_u64("capo_fret") { self.capo.capo_fret = (v as u8).min(12); }
                if let Some(v) = get_u64("tuner_capo_fret") { self.capo.tuner_capo_fret = (v as u8).min(12); }
                if let Some(v) = get_bool("capo_detect_mode") { self.capo.capo_detect_mode = v; }
                if let Some(v) = get_bool("fixture_locked") { self.fixture_locked = v; }
                if let Some(v) = get_bool("mic_active") { self.mic_active = v; }
                if let Some(v) = get_bool("is_self_testing") { self.is_self_testing = v; }
                if let Some(v) = get_bool("is_auditioning_chord") { self.is_auditioning_chord = v; }
                if let Some(v) = get_bool("metro_running") { self.metro.metro_running = v; }
                let prev_inst = self.trainer.chord_instrument;
                let prev_mode = self.trainer.trainer_mode;
                let prev_prog = self.trainer.selected_progression_id.clone();
                let prev_loop = self.trainer.use_progression_loop;
                if let Some(v) = p.get("inspected_chord_slot") {
                    let slot = if v.is_null() { None } else { v.as_u64().map(|n| n as usize) };
                    self.trainer.set_inspected_chord_slot(slot);
                }
                let prev_playing = self.trainer.trainer_playing;
                if let Some(v) = get_bool("trainer_playing") {
                    self.trainer.trainer_playing = v;
                    if !v {
                        self.trainer.trainer_paused = false;
                        if prev_playing {
                            self.trainer.clear_inspected_chord_slot();
                        }
                    }
                }
                if let Some(v) = get_bool("trainer_paused") {
                    self.trainer.trainer_paused = self.trainer.trainer_playing && v;
                }
                if let Some(v) = get_bool("is_editing_bpm") { self.metro.is_editing_bpm = v; }
                if let Some(v) = get_f64("bpm") { self.metro.bpm = v.clamp(20.0, 300.0); }
                if let Some(v) = get_u64("time_sig_num") { self.metro.time_sig_num = v as u8; }
                if let Some(v) = get_u64("time_sig_den") { self.metro.time_sig_den = v as u8; }
                if let Some(v) = get_bool("compound_6_8") { self.metro.compound_6_8 = v; }
                if let Some(v) = get_str("bpm_reference") { self.metro.bpm_reference = v.to_string(); }
                if let Some(v) = get_u64("subdivision") { self.metro.subdivision = v as u8; }
                if let Some(v) = get_u64("metro_voice") { self.metro.metro_voice = v as u8; }
                if let Some(v) = get_u64("swing_bps") { self.metro.swing_bps = v as u16; }
                if let Some(v) = p.get("accents") {
                    if let Ok(a) = serde_json::from_value::<Vec<u8>>(v.clone()) { self.metro.accents = a; }
                }
                if let Some(v) = get_bool("trainer_enabled") { self.metro.trainer_enabled = v; }
                if let Some(v) = get_f64("trainer_target_bpm") { self.metro.trainer_target_bpm = v; }
                if let Some(v) = get_f64("trainer_step_bpm") { self.metro.trainer_step_bpm = v; }
                if let Some(v) = get_u64("trainer_bars_per_step") { self.metro.trainer_bars_per_step = v as u8; }
                if let Some(v) = get_str("rhythm_preset_id") { self.metro.rhythm_preset_id = v.to_string(); }
                if let Some(v) = get_bool("metro_advanced_enabled") { self.metro.metro_advanced_enabled = v; }
                if let Some(v) = p.get("beat_weights") {
                    if let Ok(a) = serde_json::from_value::<Vec<u8>>(v.clone()) { self.metro.beat_weights = a; }
                }
                if let Some(v) = p.get("beat_subdivisions") {
                    if let Ok(a) = serde_json::from_value::<Vec<u8>>(v.clone()) { self.metro.beat_subdivisions = a; }
                }
                if let Some(v) = p.get("beat_sub_masks") {
                    if let Ok(a) = serde_json::from_value::<Vec<u8>>(v.clone()) { self.metro.beat_sub_masks = a; }
                }
                if let Some(v) = get_u64("sub_accent_level") { self.metro.sub_accent_level = (v as u8).min(1); }
                if let Some(v) = get_bool("poly_enabled") { self.metro.poly_enabled = v; }
                if let Some(v) = get_u64("poly_pulses") { self.metro.poly_pulses = (v as u8).clamp(1, 12); }
                if let Some(v) = get_u64("poly_span_beats") { self.metro.poly_span_beats = (v as u8).min(16); }
                if let Some(v) = get_u64("poly_voice") { self.metro.poly_voice = (v as u8).min(3); }
                if let Some(v) = get_u64("gap_play_bars") { self.metro.gap_play_bars = (v as u8).min(16); }
                if let Some(v) = get_u64("gap_mute_bars") { self.metro.gap_mute_bars = (v as u8).min(8); }
                if let Some(v) = get_f64("metro_volume") { self.metro.set_metro_volume(v); }
                if let Some(v) = get_f64("practice_guitar_volume") { self.metro.set_practice_guitar_volume(v); }
                if let Some(v) = get_u64("selected_string_index") { self.tuner.selected_string_index = v as usize; }
                if let Some(v) = get_str("selected_input_id") { self.selected_input_id = v.to_string(); }
                if let Some(v) = get_str("string_material") { self.string_material = v.to_string(); }
                if let Some(v) = get_str("headstock_style") { self.headstock_style = v.to_string(); }
                if let Some(v) = get_bool("left_handed") { self.left_handed = v; }
                if let Some(v) = get_f64("a4_hz") { self.tuner.a4_hz = v; }
                if let Some(v) = get_str("temperament") { self.tuner.temperament = v.to_string(); }
                if let Some(v) = get_str("accidental_pref") { self.tuner.accidental_pref = v.to_string(); }
                if let Some(v) = get_f64("tolerance_cents") { self.tuner.tolerance_cents = v; }
                if let Some(v) = get_bool("sound_enabled") { self.tuner.sound_enabled = v; }
                if let Some(v) = get_u64("chime_blank_ms") { self.tuner.chime_blank_ms = v as u32; }
                if let Some(v) = get_bool("haptics_enabled") { self.tuner.haptics_enabled = v; }
                if let Some(v) = p.get("tuned_strings") {
                    if let Ok(ts) = serde_json::from_value::<std::collections::BTreeSet<String>>(v.clone()) {
                        self.tuner.tuned_strings = ts;
                    }
                }
                if let Some(v) = p.get("frame") {
                    if let Ok(fr) = serde_json::from_value::<FrameSnapshot>(v.clone()) {
                        self.tuner.frame = fr;
                    }
                }
                if let Some(v) = p.get("starred_chords") {
                    if let Ok(sc) = serde_json::from_value::<Vec<String>>(v.clone()) {
                        self.trainer.starred_chords = sc;
                    }
                }
                if let Some(v) = get_str("chord_search_query") { self.trainer.chord_search_query = v.to_string(); }
                if let Some(v) = p.get("chord_lib_category") {
                    if let Ok(c) = serde_json::from_value::<ChordLibraryCategory>(v.clone()) {
                        self.trainer.chord_lib_category = c;
                    }
                }
                if let Some(v) = p.get("chord_display_mode") {
                    if let Ok(c) = serde_json::from_value::<ChordDisplayMode>(v.clone()) {
                        self.trainer.chord_display_mode = c;
                    }
                }
                if let Some(v) = p.get("chord_instrument") {
                    if let Ok(c) = serde_json::from_value::<ChordInstrumentKind>(v.clone()) {
                        self.trainer.chord_instrument = c;
                    }
                }
                if let Some(v) = p.get("trainer_mode") {
                    if let Ok(c) = serde_json::from_value::<TrainerStudioMode>(v.clone()) {
                        self.trainer.trainer_mode = c;
                    }
                }
                if let Some(v) = get_u64("selected_pattern_index") { self.trainer.selected_pattern_index = v as usize; }
                if let Some(v) = get_str("selected_progression_id") { self.trainer.selected_progression_id = v.to_string(); }
                if let Some(v) = get_bool("use_progression_loop") { self.trainer.use_progression_loop = v; }
                if self.trainer.chord_instrument != prev_inst
                    || self.trainer.trainer_mode != prev_mode
                    || self.trainer.selected_progression_id != prev_prog
                    || self.trainer.use_progression_loop != prev_loop
                {
                    self.trainer.clear_inspected_chord_slot();
                }
                if let Some(v) = get_f64("trainer_bpm") { self.trainer.trainer_bpm = v; }
                if let Some(v) = get_i64("trainer_speed_pct") { self.trainer.trainer_speed_pct = v as i32; }
                if let Some(v) = get_i64("trainer_count_in_bars") { self.trainer.trainer_count_in_bars = v as i32; }
                if let Some(v) = get_bool("trainer_ramp_enabled") { self.trainer.trainer_ramp_enabled = v; }
                if let Some(v) = p.get("trainer_custom_slots") {
                    if let Ok(slots) = serde_json::from_value::<Vec<[u8; 2]>>(v.clone()) {
                        self.trainer.trainer_custom_slots = slots;
                    }
                }
                if let Some(v) = p.get("trainer_progress") {
                    if let Ok(tp) = serde_json::from_value::<TrainerProgressState>(v.clone()) {
                        self.trainer.trainer_progress = tp;
                    }
                }
                if let Some(v) = p.get("trainer_frame") {
                    if let Ok(tf) = serde_json::from_value::<TrainerFrameSnapshot>(v.clone()) {
                        self.trainer.trainer_frame = tf;
                    }
                }
                if let Some(v) = p.get("capo_estimate") {
                    if let Ok(ce) = serde_json::from_value::<CapoEstimateSnapshot>(v.clone()) {
                        self.capo.capo_estimate = ce;
                    }
                }
                if let Some(v) = get_u64("lock_burst_key") { self.tuner.lock_burst_key = v; }
                if let Some(v) = get_u64("peg_pulse_key") { self.tuner.peg_pulse_key = v; }
                if let Some(v) = get_str("peg_pulse_string_id") { self.tuner.peg_pulse_string_id = Some(v.to_string()); }
                self.ok(None)
            }
            _ => self.err(format!("unknown command: {cmd}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inspected_chord_slot_resets_and_ephemeral_fields_are_not_persisted() {
        let mut st = AppState::new();
        st.trainer.trainer_playing = true;
        st.trainer.trainer_paused = true;

        // Set inspected slot via command
        let mut p = Map::new();
        p.insert("slot".into(), json!(3));
        assert!(st.dispatch("set_inspected_chord_slot", &p).ok);
        assert_eq!(st.snapshot().inspected_chord_slot, Some(3));

        // Ephemeral fields must never appear in persisted state_v1.json
        let persisted = st.to_persisted_json();
        assert!(!persisted.contains("trainer_paused"));
        assert!(!persisted.contains("inspected_chord_slot"));

        // Progression change clears inspected slot
        let mut sync = Map::new();
        sync.insert("selected_progression_id".into(), json!("blues-12bar"));
        assert!(st.dispatch("sync_snapshot_fields", &sync).ok);
        assert_eq!(st.trainer.inspected_chord_slot, None);

        // Mode switch clears inspected slot
        assert!(st.dispatch("set_inspected_chord_slot", &p).ok);
        let mut sync_mode = Map::new();
        sync_mode.insert("trainer_mode".into(), json!("chord_drill"));
        assert!(st.dispatch("sync_snapshot_fields", &sync_mode).ok);
        assert_eq!(st.trainer.inspected_chord_slot, None);

        // use_progression_loop toggle clears inspected slot
        assert!(st.dispatch("set_inspected_chord_slot", &p).ok);
        let mut sync_loop = Map::new();
        sync_loop.insert("use_progression_loop".into(), json!(false));
        assert!(st.dispatch("sync_snapshot_fields", &sync_loop).ok);
        assert_eq!(st.trainer.inspected_chord_slot, None);

        // select_preset with instrument change clears inspected slot
        assert!(st.dispatch("set_inspected_chord_slot", &p).ok);
        let mut sel = Map::new();
        sel.insert("preset_id".into(), json!("ukulele-standard"));
        assert!(st.dispatch("select_preset", &sel).ok);
        assert_eq!(st.trainer.inspected_chord_slot, None);

        // Stopped preview persists across repeated trainer_playing=false polls.
        st.trainer.trainer_playing = false;
        assert!(st.dispatch("set_inspected_chord_slot", &p).ok);
        let mut poll_stopped = Map::new();
        poll_stopped.insert("trainer_playing".into(), json!(false));
        assert!(st.dispatch("sync_snapshot_fields", &poll_stopped).ok);
        assert_eq!(st.trainer.inspected_chord_slot, Some(3));

        // Transition true -> false (STOP) clears both trainer_paused and inspected_chord_slot.
        st.trainer.trainer_playing = true;
        st.trainer.trainer_paused = true;
        assert!(st.dispatch("sync_snapshot_fields", &poll_stopped).ok);
        assert!(!st.trainer.trainer_paused);
        assert_eq!(st.trainer.inspected_chord_slot, None);
    }
}
