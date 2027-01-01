import CTonusCore
import Foundation

public struct TonusKernelFrameJSON: Codable, Sendable, Equatable {
    public var frameIndex: UInt64
    public var frequencyHz: Float
    public var targetFrequencyHz: Float
    public var cents: Float
    public var confidence: Float
    public var rms: Float
    public var db: Float
    public var detectedMidi: Int32
    public var matchedStringIndex: Int32
    public var signalState: UInt8
    public var direction: UInt8
    public var inTune: Bool
    public var chimeTriggered: Bool
    public var micBlankActive: Bool
    public var decayFrozen: Bool
    public var metroBeatIndex: UInt8
    public var metroSubIndex: UInt8
    public var metroBarCount: UInt64
    public var metroBpmMilli: UInt32
    public var metroEventFlags: UInt8
    public var metroPhaseQ16: UInt16

    enum CodingKeys: String, CodingKey {
        case frameIndex = "frame_index"
        case frequencyHz = "frequency_hz"
        case targetFrequencyHz = "target_frequency_hz"
        case cents, confidence, rms, db
        case detectedMidi = "detected_midi"
        case matchedStringIndex = "matched_string_index"
        case signalState = "signal_state"
        case direction
        case inTune = "in_tune"
        case chimeTriggered = "chime_triggered"
        case micBlankActive = "mic_blank_active"
        case decayFrozen = "decay_frozen"
        case metroBeatIndex = "metro_beat_index"
        case metroSubIndex = "metro_sub_index"
        case metroBarCount = "metro_bar_count"
        case metroBpmMilli = "metro_bpm_milli"
        case metroEventFlags = "metro_event_flags"
        case metroPhaseQ16 = "metro_phase_q16"
    }

    public init(from snap: TonusFrameSnapshot) {
        self.frameIndex = snap.frameIndex
        self.frequencyHz = snap.frequencyHz
        self.targetFrequencyHz = snap.targetFrequencyHz
        self.cents = snap.cents
        self.confidence = snap.confidence
        self.rms = snap.rms
        self.db = snap.db
        self.detectedMidi = snap.detectedMidi
        self.matchedStringIndex = snap.matchedStringIndex
        self.signalState = snap.signalState.rawValue
        self.direction = snap.direction.rawValue
        self.inTune = snap.inTune
        self.chimeTriggered = snap.chimeTriggered
        self.micBlankActive = snap.micBlankActive
        self.decayFrozen = snap.decayFrozen
        self.metroBeatIndex = snap.metroBeatIndex
        self.metroSubIndex = snap.metroSubIndex
        self.metroBarCount = snap.metroBarCount
        self.metroBpmMilli = snap.metroBpmMilli
        self.metroEventFlags = snap.metroEventFlags
        self.metroPhaseQ16 = snap.metroPhaseQ16
    }

    public func toSnapshot() -> TonusFrameSnapshot {
        TonusFrameSnapshot(
            frameIndex: frameIndex,
            frequencyHz: frequencyHz,
            targetFrequencyHz: targetFrequencyHz,
            cents: cents,
            confidence: confidence,
            rms: rms,
            db: db,
            detectedMidi: detectedMidi,
            matchedStringIndex: matchedStringIndex,
            signalState: TonusSignalKind(rawValue: signalState) ?? .silent,
            direction: TonusDirectionKind(rawValue: direction) ?? .none,
            inTune: inTune,
            chimeTriggered: chimeTriggered,
            micBlankActive: micBlankActive,
            decayFrozen: decayFrozen,
            metroBeatIndex: metroBeatIndex,
            metroSubIndex: metroSubIndex,
            metroBarCount: metroBarCount,
            metroBpmMilli: metroBpmMilli,
            metroEventFlags: metroEventFlags,
            metroPhaseQ16: metroPhaseQ16
        )
    }
}

public struct TonusKernelCapoJSON: Codable, Sendable, Equatable {
    public var state: UInt8
    public var estimatedCapo: UInt8
    public var runnerUpCapo: UInt8
    public var matchedCount: UInt8
    public var unmatchedCount: UInt8
    public var observationCount: UInt8
    public var activeMode: Bool
    public var huberMeanCc: UInt32
    public var margin: UInt8
    public var matchedStringMask: UInt16
    public var distinguishingStringMask: UInt16

    enum CodingKeys: String, CodingKey {
        case state
        case estimatedCapo = "estimated_capo"
        case runnerUpCapo = "runner_up_capo"
        case matchedCount = "matched_count"
        case unmatchedCount = "unmatched_count"
        case observationCount = "observation_count"
        case activeMode = "active_mode"
        case huberMeanCc = "huber_mean_cc"
        case margin
        case matchedStringMask = "matched_string_mask"
        case distinguishingStringMask = "distinguishing_string_mask"
    }

    public init(from est: TonusCapoEstimateSnapshot) {
        self.state = est.state.rawValue
        self.estimatedCapo = est.estimatedCapo
        self.runnerUpCapo = est.runnerUpCapo
        self.matchedCount = est.matchedCount
        self.unmatchedCount = est.unmatchedCount
        self.observationCount = est.observationCount
        self.activeMode = est.activeMode
        self.huberMeanCc = est.huberMeanCc
        self.margin = UInt8(max(0, min(255, est.margin)))
        self.matchedStringMask = est.matchedStringMask
        self.distinguishingStringMask = est.distinguishingStringMask
    }

    public func toSnapshot() -> TonusCapoEstimateSnapshot {
        TonusCapoEstimateSnapshot(
            state: TonusCapoStateKind(rawValue: state) ?? .idle,
            estimatedCapo: estimatedCapo,
            runnerUpCapo: runnerUpCapo,
            matchedCount: matchedCount,
            unmatchedCount: unmatchedCount,
            observationCount: observationCount,
            activeMode: activeMode,
            huberMeanCc: huberMeanCc,
            margin: Int32(margin),
            matchedStringMask: matchedStringMask,
            distinguishingStringMask: distinguishingStringMask
        )
    }
}

public struct TonusKernelTrainerFrameJSON: Codable, Sendable, Equatable {
    public var playing: Bool
    public var inCountIn: Bool
    public var countInBeatsLeft: UInt8
    public var activeChordSlot: UInt8
    public var nextChordSlot: UInt8
    public var beatsUntilChange: UInt8
    public var activeFingerMask: UInt8
    public var activeAction: UInt8
    public var activeStep: Int16
    public var pluckedStringMask: UInt8
    public var micMatchScoreQ8: UInt8
    public var practiceBar: UInt32
    public var currentBpmMilli: UInt32
    public var lastOnsetErrMs: Int16
    public var paused: Bool
    public var stringPulseQ8: [UInt8]

    enum CodingKeys: String, CodingKey {
        case playing
        case inCountIn = "in_count_in"
        case countInBeatsLeft = "count_in_beats_left"
        case activeChordSlot = "active_chord_slot"
        case nextChordSlot = "next_chord_slot"
        case beatsUntilChange = "beats_until_change"
        case activeFingerMask = "active_finger_mask"
        case activeAction = "active_action"
        case activeStep = "active_step"
        case pluckedStringMask = "plucked_string_mask"
        case micMatchScoreQ8 = "mic_match_score_q8"
        case practiceBar = "practice_bar"
        case currentBpmMilli = "current_bpm_milli"
        case lastOnsetErrMs = "last_onset_err_ms"
        case paused
        case stringPulseQ8 = "string_pulse_q8"
    }

    public init(from tf: TonusTrainerFrameSnapshot) {
        self.playing = tf.playing
        self.inCountIn = tf.inCountIn
        self.countInBeatsLeft = tf.countInBeatsLeft
        self.activeChordSlot = UInt8(max(0, min(255, tf.activeChordSlot)))
        self.nextChordSlot = UInt8(max(0, min(255, tf.nextChordSlot)))
        self.beatsUntilChange = tf.beatsUntilChange
        self.activeFingerMask = tf.activeFingerMask
        self.activeAction = tf.activeAction
        self.activeStep = Int16(max(Int(Int16.min), min(Int(Int16.max), tf.activeStep)))
        self.pluckedStringMask = tf.pluckedStringMask
        self.micMatchScoreQ8 = tf.micMatchScoreQ8
        self.practiceBar = tf.practiceBar
        self.currentBpmMilli = tf.currentBpmMilli
        self.lastOnsetErrMs = tf.lastOnsetErrMs
        self.paused = tf.paused
        let p = tf.stringPulseQ8
        self.stringPulseQ8 = [p.0, p.1, p.2, p.3, p.4, p.5, p.6, p.7]
    }

    public func toSnapshot() -> TonusTrainerFrameSnapshot {
        func at(_ i: Int) -> UInt8 { i < stringPulseQ8.count ? stringPulseQ8[i] : 0 }
        return TonusTrainerFrameSnapshot(
            playing: playing,
            inCountIn: inCountIn,
            countInBeatsLeft: countInBeatsLeft,
            activeChordSlot: Int(activeChordSlot),
            nextChordSlot: Int(nextChordSlot),
            beatsUntilChange: beatsUntilChange,
            activeFingerMask: activeFingerMask,
            activeAction: activeAction,
            activeStep: Int(activeStep),
            pluckedStringMask: pluckedStringMask,
            micMatchScoreQ8: micMatchScoreQ8,
            practiceBar: practiceBar,
            currentBpmMilli: currentBpmMilli,
            lastOnsetErrMs: lastOnsetErrMs,
            paused: paused,
            stringPulseQ8: (at(0), at(1), at(2), at(3), at(4), at(5), at(6), at(7))
        )
    }
}

public struct TonusKernelTrailJSON: Codable, Sendable, Equatable {
    public var id: UInt64
    public var cents: Double
    public var inTune: Bool
    public var timestamp: Double

    enum CodingKeys: String, CodingKey {
        case id, cents, timestamp
        case inTune = "in_tune"
    }
}

public struct TonusKernelPresetProgressJSON: Codable, Sendable, Equatable {
    public var completedSteps: [String]
    public var bestBpm: Double
    public var lastPracticedUnixS: Int64
    public var masteryPct: Int

    public init(completedSteps: [String], bestBpm: Double, lastPracticedUnixS: Int64, masteryPct: Int) {
        self.completedSteps = completedSteps
        self.bestBpm = bestBpm
        self.lastPracticedUnixS = lastPracticedUnixS
        self.masteryPct = masteryPct
    }

    enum CodingKeys: String, CodingKey {
        case completedSteps = "completed_steps"
        case bestBpm = "best_bpm"
        case lastPracticedUnixS = "last_practiced_unix_s"
        case masteryPct = "mastery_pct"
    }
}

public struct TonusKernelTrainerProgressJSON: Codable, Sendable, Equatable {
    public var presetProgress: [String: TonusKernelPresetProgressJSON]
    public var patternBestBpm: [String: Double]
    public var streakDays: Int
    public var lastSessionDay: String
    public var totalPracticeS: Int64

    public init(presetProgress: [String: TonusKernelPresetProgressJSON], patternBestBpm: [String: Double], streakDays: Int, lastSessionDay: String, totalPracticeS: Int64) {
        self.presetProgress = presetProgress
        self.patternBestBpm = patternBestBpm
        self.streakDays = streakDays
        self.lastSessionDay = lastSessionDay
        self.totalPracticeS = totalPracticeS
    }

    enum CodingKeys: String, CodingKey {
        case presetProgress = "preset_progress"
        case patternBestBpm = "pattern_best_bpm"
        case streakDays = "streak_days"
        case lastSessionDay = "last_session_day"
        case totalPracticeS = "total_practice_s"
    }
}

public struct TonusKernelSnapshot: Codable, Sendable, Equatable {
    public var abiVersion: UInt32
    public var rev: UInt64
    public var selectedTab: String
    public var lang: String
    public var theme: String
    public var headstockStyle: String
    public var stringMaterial: String
    public var leftHanded: Bool
    public var selectedPresetId: String
    public var selectedInputId: String
    public var selectedStringIndex: Int
    public var autoMode: Bool
    public var tunedStrings: [String]
    public var allTunedChimePlayed: Bool
    public var lastLockedStringId: String?
    public var lastLockedMidi: Int32?
    public var a4Hz: Double
    public var temperament: String
    public var accidentalPref: String
    public var toleranceCents: Double
    public var noiseGateRms: Double
    public var soundEnabled: Bool
    public var chimeBlankMs: UInt32
    public var hapticsEnabled: Bool
    public var capoFret: UInt8
    public var tunerCapoFret: UInt8
    public var capoDetectMode: Bool
    public var capoEstimate: TonusKernelCapoJSON
    public var fixtureLocked: Bool
    public var fixtureBadge: String?
    public var fixtureShowCapoPopover: Bool
    public var appearanceOverride: Bool?
    public var bpm: Double
    public var timeSigNum: UInt8
    public var timeSigDen: UInt8
    public var compound68: Bool
    public var bpmReference: String
    public var subdivision: UInt8
    public var metroVoice: UInt8
    public var swingBps: UInt16
    public var accents: [UInt8]
    public var trainerEnabled: Bool
    public var trainerTargetBpm: Double
    public var trainerStepBpm: Double
    public var trainerBarsPerStep: UInt8
    public var rhythmPresetId: String
    public var metroAdvancedEnabled: Bool
    public var beatWeights: [UInt8]
    public var beatSubdivisions: [UInt8]
    public var beatSubMasks: [UInt8]
    public var subAccentLevel: UInt8
    public var polyEnabled: Bool
    public var polyPulses: UInt8
    public var polySpanBeats: UInt8
    public var polyVoice: UInt8
    public var gapPlayBars: UInt8
    public var gapMuteBars: UInt8
    public var metroIsGapBar: Bool
    public var metroRunning: Bool
    public var metroBeatIndex: Int
    public var metroSubIndex: Int
    public var metroBarCount: UInt64
    public var metroPhaseQ16: UInt16
    public var metroVolume: Double
    public var practiceGuitarVolume: Double
    public var lastNonZeroMetroVolume: Double
    public var lastNonZeroGuitarVolume: Double
    public var transportOwner: String
    public var micActive: Bool
    public var isSelfTesting: Bool
    public var isAuditioningChord: Bool
    public var lockBurstKey: UInt64
    public var pegPulseStringId: String?
    public var pegPulseKey: UInt64
    public var frame: TonusKernelFrameJSON
    public var trail: [TonusKernelTrailJSON]
    public var chordLibCategory: String
    public var chordSearchQuery: String
    public var starredChords: [String]
    public var chordInstrument: String
    public var chordRootPc: UInt8
    public var chordQuality: UInt8
    public var chordSlashBassPc: Int8
    public var chordVoicingIndex: Int
    public var selectedCapoVoicingId: String?
    public var chordDisplayMode: String
    public var selectedChordId: String
    public var trainerMode: String
    public var selectedPatternIndex: Int
    public var selectedProgressionId: String
    public var useProgressionLoop: Bool
    public var trainerKeyPc: UInt8
    public var trainerBpm: Double
    public var trainerSpeedPct: Int
    public var trainerBeatsPerChord: Int
    public var trainerCountInBars: Int
    public var trainerClickMix: Int
    public var trainerSingleBarLoop: Bool
    public var trainerRampEnabled: Bool
    public var trainerRampTargetBpm: Double
    public var trainerRampStepBpm: Double
    public var trainerRampBarsPerStep: Int
    public var trainerMicCheckEnabled: Bool
    public var trainerCustomSlots: [[UInt8]]
    public var trainerPlaying: Bool
    public var trainerPaused: Bool
    public var inspectedChordSlot: Int?
    public var trainerFrame: TonusKernelTrainerFrameJSON
    public var trainerProgress: TonusKernelTrainerProgressJSON
    public var pendingTrainerEligibleSeconds: Int
    public var metroPatternBadgeText: String
    public var activeTuningSummaryText: String
    public var isAllTuned: Bool
    public var tunerHintDismissed: Bool
    public var persistedLoadError: String?

    enum CodingKeys: String, CodingKey {
        case abiVersion = "abi_version"
        case rev
        case selectedTab = "selected_tab"
        case lang, theme
        case headstockStyle = "headstock_style"
        case stringMaterial = "string_material"
        case leftHanded = "left_handed"
        case selectedPresetId = "selected_preset_id"
        case selectedInputId = "selected_input_id"
        case selectedStringIndex = "selected_string_index"
        case autoMode = "auto_mode"
        case tunedStrings = "tuned_strings"
        case allTunedChimePlayed = "all_tuned_chime_played"
        case lastLockedStringId = "last_locked_string_id"
        case lastLockedMidi = "last_locked_midi"
        case a4Hz = "a4_hz"
        case temperament
        case accidentalPref = "accidental_pref"
        case toleranceCents = "tolerance_cents"
        case noiseGateRms = "noise_gate_rms"
        case soundEnabled = "sound_enabled"
        case chimeBlankMs = "chime_blank_ms"
        case hapticsEnabled = "haptics_enabled"
        case capoFret = "capo_fret"
        case tunerCapoFret = "tuner_capo_fret"
        case capoDetectMode = "capo_detect_mode"
        case capoEstimate = "capo_estimate"
        case fixtureLocked = "fixture_locked"
        case fixtureBadge = "fixture_badge"
        case fixtureShowCapoPopover = "fixture_show_capo_popover"
        case appearanceOverride = "appearance_override"
        case bpm
        case timeSigNum = "time_sig_num"
        case timeSigDen = "time_sig_den"
        case compound68 = "compound_6_8"
        case bpmReference = "bpm_reference"
        case subdivision
        case metroVoice = "metro_voice"
        case swingBps = "swing_bps"
        case accents
        case trainerEnabled = "trainer_enabled"
        case trainerTargetBpm = "trainer_target_bpm"
        case trainerStepBpm = "trainer_step_bpm"
        case trainerBarsPerStep = "trainer_bars_per_step"
        case rhythmPresetId = "rhythm_preset_id"
        case metroAdvancedEnabled = "metro_advanced_enabled"
        case beatWeights = "beat_weights"
        case beatSubdivisions = "beat_subdivisions"
        case beatSubMasks = "beat_sub_masks"
        case subAccentLevel = "sub_accent_level"
        case polyEnabled = "poly_enabled"
        case polyPulses = "poly_pulses"
        case polySpanBeats = "poly_span_beats"
        case polyVoice = "poly_voice"
        case gapPlayBars = "gap_play_bars"
        case gapMuteBars = "gap_mute_bars"
        case metroIsGapBar = "metro_is_gap_bar"
        case metroRunning = "metro_running"
        case metroBeatIndex = "metro_beat_index"
        case metroSubIndex = "metro_sub_index"
        case metroBarCount = "metro_bar_count"
        case metroPhaseQ16 = "metro_phase_q16"
        case metroVolume = "metro_volume"
        case practiceGuitarVolume = "practice_guitar_volume"
        case lastNonZeroMetroVolume = "last_non_zero_metro_volume"
        case lastNonZeroGuitarVolume = "last_non_zero_guitar_volume"
        case transportOwner = "transport_owner"
        case micActive = "mic_active"
        case isSelfTesting = "is_self_testing"
        case isAuditioningChord = "is_auditioning_chord"
        case lockBurstKey = "lock_burst_key"
        case pegPulseStringId = "peg_pulse_string_id"
        case pegPulseKey = "peg_pulse_key"
        case frame, trail
        case chordLibCategory = "chord_lib_category"
        case chordSearchQuery = "chord_search_query"
        case starredChords = "starred_chords"
        case chordInstrument = "chord_instrument"
        case chordRootPc = "chord_root_pc"
        case chordQuality = "chord_quality"
        case chordSlashBassPc = "chord_slash_bass_pc"
        case chordVoicingIndex = "chord_voicing_index"
        case selectedCapoVoicingId = "selected_capo_voicing_id"
        case chordDisplayMode = "chord_display_mode"
        case selectedChordId = "selected_chord_id"
        case trainerMode = "trainer_mode"
        case selectedPatternIndex = "selected_pattern_index"
        case selectedProgressionId = "selected_progression_id"
        case useProgressionLoop = "use_progression_loop"
        case trainerKeyPc = "trainer_key_pc"
        case trainerBpm = "trainer_bpm"
        case trainerSpeedPct = "trainer_speed_pct"
        case trainerBeatsPerChord = "trainer_beats_per_chord"
        case trainerCountInBars = "trainer_count_in_bars"
        case trainerClickMix = "trainer_click_mix"
        case trainerSingleBarLoop = "trainer_single_bar_loop"
        case trainerRampEnabled = "trainer_ramp_enabled"
        case trainerRampTargetBpm = "trainer_ramp_target_bpm"
        case trainerRampStepBpm = "trainer_ramp_step_bpm"
        case trainerRampBarsPerStep = "trainer_ramp_bars_per_step"
        case trainerMicCheckEnabled = "trainer_mic_check_enabled"
        case trainerCustomSlots = "trainer_custom_slots"
        case trainerPlaying = "trainer_playing"
        case trainerPaused = "trainer_paused"
        case inspectedChordSlot = "inspected_chord_slot"
        case trainerFrame = "trainer_frame"
        case trainerProgress = "trainer_progress"
        case pendingTrainerEligibleSeconds = "pending_trainer_eligible_seconds"
        case metroPatternBadgeText = "metro_pattern_badge_text"
        case activeTuningSummaryText = "active_tuning_summary_text"
        case isAllTuned = "is_all_tuned"
        case tunerHintDismissed = "tuner_hint_dismissed"
        case persistedLoadError = "persisted_load_error"
    }

    public func isCompoundDottedQuarter() -> Bool {
        (timeSigNum == 6 || timeSigNum == 12) && timeSigDen == 8 && compound68 && bpmReference == "dotted_quarter"
    }

    public func activeMetroBeatCount() -> Int {
        if metroAdvancedEnabled {
            return max(1, min(16, max(beatSubdivisions.count, beatWeights.count)))
        }
        return isCompoundDottedQuarter() ? 2 : max(1, min(16, Int(timeSigNum)))
    }

    public func runtimeParams(stringMidis: [Int32], instrument: TonusInstrumentKind, routeIsSpeaker: Bool) -> TonusRuntimeParams {
        let temp: TonusTemperamentKind = switch temperament {
        case "just": .just; case "pythagorean": .pythagorean; case "meantone": .meantone; case "sweetened": .sweetened; default: .equal
        }
        let acc: TonusAccidentalKind = switch accidentalPref {
        case "sharps": .sharps; case "flats": .flats; default: .auto
        }
        return TonusRuntimeParams(
            a4MilliHz: UInt32((a4Hz * 1000).rounded()),
            toleranceCentiCents: UInt32((toleranceCents * 100).rounded()),
            chimeBlankMs: chimeBlankMs,
            noiseGateRms: Float(noiseGateRms),
            manualStringIndex: autoMode ? -1 : Int32(selectedStringIndex),
            instrument: instrument,
            stringMaterial: stringMaterial == "nylon" ? .nylon : .steel,
            temperament: temp,
            accidentalPref: acc,
            soundEnabled: soundEnabled,
            routeIsSpeaker: routeIsSpeaker,
            stringMidis: stringMidis,
            tunerCapoFret: tunerCapoFret
        )
    }

    public func metroParams() -> TonusMetronomeParams {
        let ref: TonusBpmRef = switch bpmReference {
        case "dotted_quarter": .dottedQuarter; case "eighth": .eighth; default: .quarter
        }
        return TonusMetronomeParams(
            bpmMilli: UInt32((bpm * 1000).rounded()),
            timeSigNum: timeSigNum,
            timeSigDen: timeSigDen,
            compound68: compound68,
            bpmReference: ref,
            subdivision: subdivision,
            voice: metroVoice,
            swingBps: swingBps,
            accents: accents,
            trainerEnabled: trainerEnabled,
            trainerBarsPerStep: trainerBarsPerStep,
            trainerTargetBpmMilli: UInt32((trainerTargetBpm * 1000).rounded()),
            trainerStepBpmMilli: UInt32((trainerStepBpm * 1000).rounded())
        )
    }

    public func metroAdvancedParams() -> TonusMetronomeAdvancedParams {
        let count = activeMetroBeatCount()
        var w = [UInt8](repeating: 1, count: 16), s = w, m = [UInt8](repeating: 0x3F, count: 16), a = w
        for i in 0..<16 {
            w[i] = i < beatWeights.count ? max(1, min(8, beatWeights[i])) : 1
            s[i] = i < beatSubdivisions.count ? max(1, min(6, beatSubdivisions[i])) : max(1, min(6, subdivision))
            m[i] = i < beatSubMasks.count ? (beatSubMasks[i] & 0x3F) : 0x3F
            a[i] = i < accents.count ? min(3, accents[i]) : (i == 0 ? 2 : 1)
        }
        return TonusMetronomeAdvancedParams(
            enabled: metroAdvancedEnabled,
            beatCount: UInt8(count),
            subAccentLevel: min(1, subAccentLevel),
            polyEnabled: polyEnabled,
            polyPulses: max(1, min(12, polyPulses)),
            polySpanBeats: min(16, polySpanBeats),
            polyVoice: min(3, polyVoice),
            gapPlayBars: min(16, gapPlayBars),
            gapMuteBars: min(8, gapMuteBars),
            beatWeights: w,
            beatSubdivisions: s,
            beatSubMasks: m,
            beatAccents: a
        )
    }

    public func mixParams() -> TonusMixParams {
        TonusMixParams(
            guitarGain: Float(max(0, min(1, practiceGuitarVolume))),
            metroGain: Float(max(0, min(1, metroVolume))),
            chimeGain: 1.0
        )
    }

    public func ensureAdvancedBeatArrays(count: Int? = nil) -> (weights: [UInt8], subs: [UInt8], masks: [UInt8], accents: [UInt8]) {
        let t = max(1, min(16, count ?? activeMetroBeatCount()))
        var w = beatWeights, s = beatSubdivisions, m = beatSubMasks, a = accents
        while w.count < t { w.append(1) }; if w.count > t { w = Array(w.prefix(t)) }
        while s.count < t { s.append(max(1, min(6, subdivision))) }; if s.count > t { s = Array(s.prefix(t)) }
        while m.count < t { m.append(0x3F) }; if m.count > t { m = Array(m.prefix(t)) }
        while a.count < t { a.append(a.isEmpty ? 2 : 1) }; if a.count > t && metroAdvancedEnabled { a = Array(a.prefix(t)) }
        return (w, s, m, a)
    }

    public static func solveChordsFiltered(
        rootPC: UInt8,
        quality: UInt8,
        capoFret: UInt8,
        bassPC: Int8,
        openMidis: [Int32]
    ) -> [TonusChordResult] {
        let raw = (try? TonusTheoryAPI.solveChords(
            rootPC: rootPC,
            quality: quality,
            capoFret: capoFret,
            maxStretch: 4,
            openMidis: openMidis,
            maxOut: bassPC >= 0 ? 24 : 6
        )) ?? []
        guard bassPC >= 0 else { return raw }
        let targetBass = Int(bassPC) % 12
        return Array(raw.filter { r in
            var lowest = Int32.max
            for s in 0..<min(r.frets.count, openMidis.count) where r.frets[s] >= 0 {
                lowest = min(lowest, openMidis[s] + Int32(r.frets[s]))
            }
            return lowest != Int32.max && Int(lowest % 12) == targetBass
        }.prefix(6))
    }

    public static func defaultTrainerSlot(for instrument: TonusChordInstrumentKind) -> TonusTrainerSlotParams {
        TonusTrainerSlotParams(
            openMidis: instrument.openMidis,
            frets: instrument.isUkulele ? [0, 0, 0, 3] : [-1, 3, 2, 0, 1, 0],
            numStrings: instrument.isUkulele ? 4 : 6,
            rootPC: 0,
            bassPC: -1,
            primaryBassString: UInt8(instrument == .ukuleleLowG ? 0 : 1),
            altBassString: 0,
            lowestBassString: UInt8(instrument == .ukuleleLowG ? 0 : 1)
        )
    }

    public func buildTrainerParams(
        slots: [TonusTrainerSlotParams],
        instrument: TonusChordInstrumentKind,
        patternSwingBps: UInt16?
    ) -> TonusTrainerParams {
        let mode: UInt8 = trainerMode == "chord_drill" ? 3 : (trainerMode == "pattern_drill" && trainerSingleBarLoop ? 2 : 1)
        return TonusTrainerParams(
            mode: mode,
            patternIndex: UInt16(max(0, selectedPatternIndex)),
            beatsPerChord: UInt8(max(1, min(16, trainerBeatsPerChord))),
            countInBars: UInt8(max(0, min(2, trainerMode == "chord_drill" ? trainerCountInBars : 0))),
            speedPct: UInt8(max(50, min(100, trainerMode == "pattern_drill" ? trainerSpeedPct : 100))),
            clickMix: UInt8(max(0, min(2, trainerClickMix))),
            material: stringMaterial == "nylon" ? .nylon : .steel,
            micCheckEnabled: trainerMicCheckEnabled,
            baseBpmMilli: UInt32((max(20, min(300, trainerBpm)) * 1000).rounded()),
            rampEnabled: trainerMode == "chord_drill" && trainerRampEnabled,
            rampBarsPerStep: UInt8(max(1, min(64, trainerRampBarsPerStep))),
            rampTargetBpmMilli: UInt32((max(20, min(300, trainerRampTargetBpm)) * 1000).rounded()),
            rampStepBpmMilli: UInt32((max(0.5, min(20, trainerRampStepBpm)) * 1000).rounded()),
            swingBps: patternSwingBps ?? swingBps,
            slots: slots.isEmpty ? [Self.defaultTrainerSlot(for: instrument)] : slots
        )
    }

    public func trainerProgressValue<T>(_ map: ([String: TonusKernelPresetProgressJSON]) -> [String: T]) -> [String: T] {
        map(trainerProgress.presetProgress)
    }
}

public struct TonusKernelEffect: Sendable {
    public let kind: String
    public let json: String
    public let enabled: Bool?
    public let fadeMs: Float?
    public let midis: [Int32]?
    public let material: String?
    public let guitarGain: Float?
    public let metroGain: Float?
    public let chimeGain: Float?
}

public struct TonusKernelDispatchResult: Sendable {
    public let ok: Bool
    public let rev: UInt64
    public let error: String?
    public let rawJSON: Data
}

/// Thread-safe Swift wrapper around the fixed 7-symbol `cabi-bytes` v1 kernel.
public final class TonusKernelClient: @unchecked Sendable {
    private let lock = NSLock()
    private var handle: OpaquePointer?
    public let persistedLoadError: String?

    public static var abiVersion: UInt32 {
        spina_kernel_abi_version()
    }

    public init(persistedJSON: String? = nil, tunerHintDismissed: Bool? = nil) {
        var cfg: [String: Any] = [:]
        if let persistedJSON { cfg["persisted_json"] = persistedJSON }
        if let tunerHintDismissed { cfg["tuner_hint_dismissed"] = tunerHintDismissed }
        let cfgData = (try? JSONSerialization.data(withJSONObject: cfg)) ?? Data("{}".utf8)
        var outHandle: OpaquePointer?
        var outBuf = SpinaBuf(ptr: nil, len: 0, cap: 0)
        _ = cfgData.withUnsafeBytes { raw in
            let ptr = raw.bindMemory(to: UInt8.self).baseAddress
            return spina_kernel_open(ptr, raw.count, &outHandle, &outBuf)
        }
        var loadErr: String?
        if let ptr = outBuf.ptr, outBuf.len > 0 {
            let data = Data(bytes: ptr, count: outBuf.len)
            if let obj = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any],
               let msg = obj["persisted_load_error"] as? String {
                loadErr = msg
            }
        }
        spina_buf_free(outBuf)
        self.handle = outHandle
        self.persistedLoadError = loadErr
    }

    deinit {
        lock.lock()
        let h = handle
        handle = nil
        lock.unlock()
        if let h {
            spina_kernel_close(h)
        }
    }

    @discardableResult
    public func dispatch(_ cmd: String, _ payload: [String: Any] = [:]) -> TonusKernelDispatchResult {
        var body = payload
        body["cmd"] = cmd
        guard let data = try? JSONSerialization.data(withJSONObject: body) else {
            return TonusKernelDispatchResult(ok: false, rev: 0, error: "encode error", rawJSON: Data())
        }
        lock.lock()
        defer { lock.unlock() }
        guard let h = handle else {
            return TonusKernelDispatchResult(ok: false, rev: 0, error: "kernel closed", rawJSON: Data())
        }
        var outBuf = SpinaBuf(ptr: nil, len: 0, cap: 0)
        let rc = data.withUnsafeBytes { raw in
            let ptr = raw.bindMemory(to: UInt8.self).baseAddress
            return spina_kernel_dispatch(h, ptr, raw.count, &outBuf)
        }
        let respData = outBuf.ptr.map { Data(bytes: $0, count: outBuf.len) } ?? Data()
        spina_buf_free(outBuf)
        if let obj = try? JSONSerialization.jsonObject(with: respData) as? [String: Any] {
            let ok = (obj["ok"] as? Bool) ?? (rc == 0)
            let rev = (obj["rev"] as? UInt64) ?? UInt64((obj["rev"] as? Int) ?? 0)
            let err = obj["error"] as? String
            return TonusKernelDispatchResult(ok: ok, rev: rev, error: err, rawJSON: respData)
        }
        return TonusKernelDispatchResult(ok: rc == 0, rev: 0, error: rc == 0 ? nil : "rc=\(rc)", rawJSON: respData)
    }

    public func dispatchStringValue(_ cmd: String, _ payload: [String: Any] = [:], key: String) -> String? {
        let res = dispatch(cmd, payload)
        guard res.ok,
              let obj = try? JSONSerialization.jsonObject(with: res.rawJSON) as? [String: Any],
              let val = obj["value"] as? [String: Any] else {
            return nil
        }
        return val[key] as? String
    }

    public func snapshot() -> TonusKernelSnapshot? {
        lock.lock()
        defer { lock.unlock() }
        guard let h = handle else { return nil }
        var outBuf = SpinaBuf(ptr: nil, len: 0, cap: 0)
        guard spina_kernel_snapshot(h, &outBuf) == 0, let ptr = outBuf.ptr else {
            spina_buf_free(outBuf)
            return nil
        }
        let data = Data(bytes: ptr, count: outBuf.len)
        spina_buf_free(outBuf)
        return try? JSONDecoder().decode(TonusKernelSnapshot.self, from: data)
    }

    public func syncSnapshot(_ snap: TonusKernelSnapshot, isEditingBpm: Bool = false) {
        guard let data = try? JSONEncoder().encode(snap),
              var dict = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else {
            return
        }
        dict["inspected_chord_slot"] = snap.inspectedChordSlot ?? NSNull()
        dict["is_editing_bpm"] = isEditingBpm
        _ = dispatch("sync_snapshot_fields", dict)
    }

    public func dispatchValue<T: Decodable>(_ cmd: String, _ payload: [String: Any] = [:], key: String) -> T? {
        let res = dispatch(cmd, payload)
        guard res.ok,
              let obj = try? JSONSerialization.jsonObject(with: res.rawJSON) as? [String: Any],
              let val = obj["value"] as? [String: Any] else {
            return nil
        }
        return val[key] as? T
    }

    public func dispatchFrame(_ cmd: String, frame: TonusFrameSnapshot, nowS: Double) -> TonusKernelDispatchResult {
        guard let data = try? JSONEncoder().encode(TonusKernelFrameJSON(from: frame)),
              let obj = try? JSONSerialization.jsonObject(with: data) else {
            return TonusKernelDispatchResult(ok: false, rev: 0, error: "frame encode", rawJSON: Data())
        }
        return dispatch(cmd, ["frame": obj, "now_s": nowS])
    }

    public func dispatchCapoEstimate(_ est: TonusCapoEstimateSnapshot) {
        guard let data = try? JSONEncoder().encode(TonusKernelCapoJSON(from: est)),
              let obj = try? JSONSerialization.jsonObject(with: data) else {
            return
        }
        _ = dispatch("apply_polled_capo_estimate", ["estimate": obj])
    }

    public func dispatchTrainerFrame(_ tf: TonusTrainerFrameSnapshot, nowS: Double) {
        guard let data = try? JSONEncoder().encode(TonusKernelTrainerFrameJSON(from: tf)),
              let obj = try? JSONSerialization.jsonObject(with: data) else {
            return
        }
        _ = dispatch("observe_trainer_frame", ["now_s": nowS, "trainer_frame": obj])
    }

    public static func dayKey(_ d: Date) -> String {
        let c = Calendar.current.dateComponents([.year, .month, .day], from: d)
        return String(format: "%04d-%02d-%02d", c.year ?? 1970, c.month ?? 1, c.day ?? 1)
    }

    public static func auditionDuration(noteCount: Int, direction: UInt8, spreadMs: Float) -> Double {
        let stepMs = spreadMs > 0 ? Double(spreadMs) : (direction >= 2 ? 120.0 : 20.0)
        return Double(max(0, noteCount - 1)) * stepMs * 0.001 + 3.0
    }

    public static func selfTestFrame(step: Int, targetHz: Float, toleranceCents: Double, bpm: Double, midi: Int32, stringIndex: Int32) -> TonusFrameSnapshot {
        let u = Double(step) / 90.0
        let c = u < 0.72 ? -24 * pow(1 - u / 0.72, 1.8) + sin(u / 0.72 * .pi * 5) * 1.4 * (1 - u / 0.72) : sin(u * .pi * 8) * 0.6
        let it = abs(c) <= toleranceCents
        let rms = Float(0.24 * (u < 0.08 ? u / 0.08 : max(0.08, 1 - (u - 0.08) * 0.62)))
        return TonusFrameSnapshot(
            frameIndex: UInt64(step), frequencyHz: Float(Double(targetHz) * pow(2, c / 1200)),
            targetFrequencyHz: targetHz, cents: Float(c), confidence: 0.99, rms: rms,
            db: Float(20 * log10(max(Double(rms), 1e-4))), detectedMidi: midi,
            matchedStringIndex: stringIndex, signalState: .pitch,
            direction: it ? .perfect : (c < 0 ? .low : .high), inTune: it,
            chimeTriggered: false, micBlankActive: false, decayFrozen: false,
            metroBeatIndex: 0, metroSubIndex: 0, metroBarCount: 1,
            metroBpmMilli: UInt32((bpm * 1000).rounded()), metroEventFlags: 0
        )
    }

    public static func saveStateJSON(_ json: String, to url: URL) {
        guard !json.isEmpty else { return }
        try? FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
        try? json.write(to: url, atomically: true, encoding: .utf8)
    }

    public static func findSlashChord(
        instrument: TonusChordInstrumentKind,
        newRoot: UInt8,
        prevRoot: UInt8,
        quality: UInt8,
        prevBass: Int8,
        slashDegrees: [(quality: UInt8, bassOffset: UInt8)]
    ) -> (quality: UInt8, bass: Int8)? {
        var cands: [(UInt8, Int8)] = prevBass >= 0 ? [(quality, Int8((Int(newRoot) + (Int(prevBass) - Int(prevRoot) + 12) % 12) % 12))] : []
        for d in slashDegrees {
            let b = Int8((newRoot + d.bassOffset) % 12)
            if !cands.contains(where: { $0.0 == d.quality && $0.1 == b }) { cands.append((d.quality, b)) }
        }
        return cands.first { !TonusTheoryAPI.queryChords(instrument: instrument, rootPC: newRoot, quality: $0.0, bassPC: $0.1, maxOut: 1).isEmpty }
    }

    public func dispatchMenuBarPitchSummary() -> (note: String, cents: Double, centsLabel: String, centsNorm: Double, hzLabel: String, hasSignal: Bool, inTune: Bool) {
        let res = dispatch("menu_bar_pitch_summary")
        if let v = (try? JSONSerialization.jsonObject(with: res.rawJSON) as? [String: Any])?["value"] as? [String: Any] {
            return (
                v["note_label"] as? String ?? "—",
                v["cents"] as? Double ?? 0,
                v["cents_label"] as? String ?? "— ¢",
                v["cents_norm"] as? Double ?? 0,
                v["hz_label"] as? String ?? "—",
                v["has_signal"] as? Bool ?? false,
                v["in_tune"] as? Bool ?? false
            )
        }
        return ("—", 0, "— ¢", 0, "—", false, false)
    }

    public static func parseLaunchOverrides(_ args: [String]) -> (overrides: [String: Any], fixture: String?, debug: Bool, unlockDev: Bool) {
        func val(after flag: String) -> String? {
            guard let i = args.firstIndex(of: flag), i + 1 < args.count else { return nil }
            return args[i + 1]
        }
        var ov: [String: Any] = [:]
        if let v = val(after: "--tab") { ov["tab"] = v }
        if let v = val(after: "--theme") { ov["theme"] = v }
        if let v = val(after: "--appearance") { ov["appearance"] = v }
        if let v = val(after: "--lang") { ov["lang"] = v }
        if let v = val(after: "--headstock") { ov["headstock"] = v }
        if let v = val(after: "--capo").flatMap(Int.init) { ov["capo"] = v }
        if let v = val(after: "--preset") { ov["preset"] = v }
        if args.contains("--left-handed") { ov["left_handed"] = true }
        return (ov, val(after: "--fixture"), args.contains("--debug"), args.contains("--unlock-developer"))
    }

    public func pollEffects(maxItems: UInt32 = 64) -> [TonusKernelEffect] {
        lock.lock()
        defer { lock.unlock() }
        guard let h = handle else { return [] }
        var outBuf = SpinaBuf(ptr: nil, len: 0, cap: 0)
        guard spina_kernel_poll_effects(h, maxItems, &outBuf) == 0, let ptr = outBuf.ptr else {
            spina_buf_free(outBuf)
            return []
        }
        let data = Data(bytes: ptr, count: outBuf.len)
        spina_buf_free(outBuf)
        guard let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
              let arr = obj["effects"] as? [[String: Any]] else {
            return []
        }
        return arr.compactMap { item in
            guard let kind = item["kind"] as? String else { return nil }
            let mixObj = item["mix"] as? [String: Any]
            let midisArr = (item["midis"] as? [NSNumber])?.map { $0.int32Value }
            return TonusKernelEffect(
                kind: kind,
                json: (item["json"] as? String) ?? "",
                enabled: item["enabled"] as? Bool,
                fadeMs: (item["fade_ms"] as? NSNumber)?.floatValue,
                midis: midisArr,
                material: item["material"] as? String,
                guitarGain: (mixObj?["guitar_gain"] as? NSNumber)?.floatValue,
                metroGain: (mixObj?["metro_gain"] as? NSNumber)?.floatValue,
                chimeGain: (mixObj?["chime_gain"] as? NSNumber)?.floatValue
            )
        }
    }
}
