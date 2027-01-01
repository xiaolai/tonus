import CTonusCore
import Foundation

public enum TonusCoreError: Error, Sendable, Equatable {
    case nullPointer
    case invalidArgument
    case unsupportedSampleRate
    case bufferTooSmall
    case schemaInvalid
    case schemaUnsupported
    case queueFull
    case internalPanic
    case unknown(UInt32)

    init(status: TonusStatus) {
        switch status {
        case TONUS_ERR_NULL_PTR: self = .nullPointer
        case TONUS_ERR_INVALID_ARG: self = .invalidArgument
        case TONUS_ERR_UNSUPPORTED_SAMPLE_RATE: self = .unsupportedSampleRate
        case TONUS_ERR_BUFFER_TOO_SMALL: self = .bufferTooSmall
        case TONUS_ERR_SCHEMA_INVALID: self = .schemaInvalid
        case TONUS_ERR_SCHEMA_UNSUPPORTED: self = .schemaUnsupported
        case TONUS_ERR_QUEUE_FULL: self = .queueFull
        case TONUS_ERR_INTERNAL_PANIC: self = .internalPanic
        default: self = .unknown(status.rawValue)
        }
    }
}

public enum TonusInstrumentKind: UInt8, Sendable, CaseIterable, Identifiable {
    case guitar = 0
    case bass = 1
    case ukulele = 2
    case chromatic = 3
    public var id: UInt8 { rawValue }
}

public enum TonusMaterialKind: UInt8, Sendable, CaseIterable, Identifiable {
    case steel = 0
    case nylon = 1
    public var id: UInt8 { rawValue }
}

public enum TonusTemperamentKind: UInt8, Sendable, CaseIterable, Identifiable {
    case equal = 0
    case just = 1
    case pythagorean = 2
    case meantone = 3
    case sweetened = 4
    public var id: UInt8 { rawValue }
}

public enum TonusAccidentalKind: UInt8, Sendable, CaseIterable, Identifiable {
    case auto = 0
    case sharps = 1
    case flats = 2
    public var id: UInt8 { rawValue }
}

public enum TonusSignalKind: UInt8, Sendable, Equatable {
    case idle = 0
    case silent = 1
    case muted = 2
    case weak = 3
    case noise = 4
    case pitch = 5
    case identifying = 6
    case wrongString = 7
}

public enum TonusDirectionKind: UInt8, Sendable, Equatable {
    case none = 0
    case low = 1
    case high = 2
    case perfect = 3
}

public enum TonusMetroCommand: UInt32, Sendable {
    case start = 0
    case stop = 1
    case reset = 2
    case tap = 3
}

public enum TonusBpmRef: UInt8, Sendable, CaseIterable {
    case quarter = 0
    case dottedQuarter = 1
    case eighth = 2
}

public struct TonusFrameSnapshot: Sendable, Equatable {
    public let frameIndex: UInt64
    public let frequencyHz: Float
    public let targetFrequencyHz: Float
    public let cents: Float
    public let confidence: Float
    public let rms: Float
    public let db: Float
    public let detectedMidi: Int32
    public let matchedStringIndex: Int32
    public let signalState: TonusSignalKind
    public let direction: TonusDirectionKind
    public let inTune: Bool
    public let chimeTriggered: Bool
    public let micBlankActive: Bool
    public let decayFrozen: Bool
    public let metroBeatIndex: UInt8
    public let metroSubIndex: UInt8
    public let metroBarCount: UInt64
    public let metroBpmMilli: UInt32
    public let metroEventFlags: UInt8
    public let metroPhaseQ16: UInt16

    public static let empty = TonusFrameSnapshot(
        frameIndex: 0, frequencyHz: 0, targetFrequencyHz: 0, cents: 0, confidence: 0,
        rms: 0, db: -80, detectedMidi: 0, matchedStringIndex: -1,
        signalState: .idle, direction: .none, inTune: false, chimeTriggered: false,
        micBlankActive: false, decayFrozen: false, metroBeatIndex: 0, metroSubIndex: 0,
        metroBarCount: 0, metroBpmMilli: 100_000, metroEventFlags: 0, metroPhaseQ16: 0
    )

    public init(
        frameIndex: UInt64,
        frequencyHz: Float,
        targetFrequencyHz: Float,
        cents: Float,
        confidence: Float,
        rms: Float,
        db: Float,
        detectedMidi: Int32,
        matchedStringIndex: Int32,
        signalState: TonusSignalKind,
        direction: TonusDirectionKind,
        inTune: Bool,
        chimeTriggered: Bool,
        micBlankActive: Bool,
        decayFrozen: Bool,
        metroBeatIndex: UInt8,
        metroSubIndex: UInt8,
        metroBarCount: UInt64,
        metroBpmMilli: UInt32,
        metroEventFlags: UInt8,
        metroPhaseQ16: UInt16 = 0
    ) {
        self.frameIndex = frameIndex
        self.frequencyHz = frequencyHz
        self.targetFrequencyHz = targetFrequencyHz
        self.cents = cents
        self.confidence = confidence
        self.rms = rms
        self.db = db
        self.detectedMidi = detectedMidi
        self.matchedStringIndex = matchedStringIndex
        self.signalState = signalState
        self.direction = direction
        self.inTune = inTune
        self.chimeTriggered = chimeTriggered
        self.micBlankActive = micBlankActive
        self.decayFrozen = decayFrozen
        self.metroBeatIndex = metroBeatIndex
        self.metroSubIndex = metroSubIndex
        self.metroBarCount = metroBarCount
        self.metroBpmMilli = metroBpmMilli
        self.metroEventFlags = metroEventFlags
        self.metroPhaseQ16 = metroPhaseQ16
    }

    @inlinable
    init(raw: TonusTunerFrame) {
        self.frameIndex = raw.frame_index
        self.frequencyHz = raw.frequency_hz
        self.targetFrequencyHz = raw.target_frequency_hz
        self.cents = raw.cents
        self.confidence = raw.confidence
        self.rms = raw.rms
        self.db = raw.db
        self.detectedMidi = raw.detected_midi
        self.matchedStringIndex = raw.matched_string_index
        self.signalState = TonusSignalKind(rawValue: raw.signal_state) ?? .idle
        self.direction = TonusDirectionKind(rawValue: raw.direction) ?? .none
        self.inTune = raw.in_tune != 0
        self.chimeTriggered = raw.chime_triggered != 0
        self.micBlankActive = raw.mic_blank_active != 0
        self.decayFrozen = raw.decay_frozen != 0
        self.metroBeatIndex = raw.metro_beat_index
        self.metroSubIndex = raw.metro_sub_index
        self.metroBarCount = raw.metro_bar_count
        self.metroBpmMilli = raw.metro_bpm_milli
        self.metroEventFlags = raw.metro_event_flags
        self.metroPhaseQ16 = raw.metro_phase_q16
    }
}

public enum TonusCapoStateKind: UInt8, Sendable, Equatable {
    case idle = 0
    case needMore = 1
    case detected = 2
    case ambiguous = 3
    case noCapo = 4
}

public struct TonusCapoEstimateSnapshot: Sendable, Equatable {
    public let state: TonusCapoStateKind
    public let estimatedCapo: UInt8
    public let runnerUpCapo: UInt8
    public let matchedCount: UInt8
    public let unmatchedCount: UInt8
    public let observationCount: UInt8
    public let activeMode: Bool
    public let huberMeanCc: UInt32
    public let margin: Int32
    public let matchedStringMask: UInt16
    public let distinguishingStringMask: UInt16

    public static let empty = TonusCapoEstimateSnapshot(
        state: .idle, estimatedCapo: 0, runnerUpCapo: 0,
        matchedCount: 0, unmatchedCount: 0, observationCount: 0,
        activeMode: false, huberMeanCc: 0, margin: 0,
        matchedStringMask: 0, distinguishingStringMask: 0
    )

    public init(
        state: TonusCapoStateKind,
        estimatedCapo: UInt8,
        runnerUpCapo: UInt8,
        matchedCount: UInt8,
        unmatchedCount: UInt8,
        observationCount: UInt8,
        activeMode: Bool,
        huberMeanCc: UInt32,
        margin: Int32,
        matchedStringMask: UInt16,
        distinguishingStringMask: UInt16
    ) {
        self.state = state
        self.estimatedCapo = estimatedCapo
        self.runnerUpCapo = runnerUpCapo
        self.matchedCount = matchedCount
        self.unmatchedCount = unmatchedCount
        self.observationCount = observationCount
        self.activeMode = activeMode
        self.huberMeanCc = huberMeanCc
        self.margin = margin
        self.matchedStringMask = matchedStringMask
        self.distinguishingStringMask = distinguishingStringMask
    }

    init(raw: TonusCapoEstimate) {
        self.state = TonusCapoStateKind(rawValue: raw.state) ?? .idle
        self.estimatedCapo = raw.estimated_capo
        self.runnerUpCapo = raw.runner_up_capo
        self.matchedCount = raw.matched_count
        self.unmatchedCount = raw.unmatched_count
        self.observationCount = raw.observation_count
        self.activeMode = raw.active_mode != 0
        self.huberMeanCc = raw.huber_mean_cc
        self.margin = raw.margin
        self.matchedStringMask = raw.matched_string_mask
        self.distinguishingStringMask = raw.distinguishing_string_mask
    }
}

public struct TonusDebugSnapshot: Sendable, Equatable {
    public let rawHz: Float
    public let smoothedHz: Float
    public let rawConfidence: Float
    public let envFastRms: Float
    public let envSlowRms: Float
    public let noiseFloorRms: Float
    public let inharmonicityB: Float
    public let gateState: UInt8
    public let rejectReason: UInt8
    public let hopRan: Bool

    public static let empty = TonusDebugSnapshot(
        rawHz: 0, smoothedHz: 0, rawConfidence: 0, envFastRms: 0, envSlowRms: 0,
        noiseFloorRms: 0, inharmonicityB: 0, gateState: 0, rejectReason: 0, hopRan: false
    )

    public init(
        rawHz: Float,
        smoothedHz: Float,
        rawConfidence: Float,
        envFastRms: Float,
        envSlowRms: Float,
        noiseFloorRms: Float,
        inharmonicityB: Float,
        gateState: UInt8,
        rejectReason: UInt8,
        hopRan: Bool
    ) {
        self.rawHz = rawHz
        self.smoothedHz = smoothedHz
        self.rawConfidence = rawConfidence
        self.envFastRms = envFastRms
        self.envSlowRms = envSlowRms
        self.noiseFloorRms = noiseFloorRms
        self.inharmonicityB = inharmonicityB
        self.gateState = gateState
        self.rejectReason = rejectReason
        self.hopRan = hopRan
    }

    @inlinable
    init(raw: TonusDebugInfo) {
        self.rawHz = raw.raw_hz
        self.smoothedHz = raw.smoothed_hz
        self.rawConfidence = raw.raw_confidence
        self.envFastRms = raw.env_fast_rms
        self.envSlowRms = raw.env_slow_rms
        self.noiseFloorRms = raw.noise_floor_rms
        self.inharmonicityB = raw.inharmonicity_b
        self.gateState = raw.gate_state
        self.rejectReason = raw.reject_reason
        self.hopRan = raw.hop_ran != 0
    }

    public var gateStateLabel: String {
        Self.gateStateName(gateState)
    }

    public var rejectReasonLabel: String {
        Self.rejectReasonName(rejectReason)
    }

    public static func gateStateName(_ code: UInt8) -> String {
        switch code {
        case 0: "idle"
        case 1: "silent"
        case 2: "chime_blank"
        case 3: "attack_skip"
        case 4: "tail_rearm"
        case 5: "below_snr_acquire"
        case 6: "below_snr_update"
        case 7: "window_warming"
        case 8: "nsdf_no_pitch"
        case 9: "harmonic_rejected"
        case 10: "smoother_warmup"
        case 11: "decay_hold"
        case 12: "locked_pitch"
        default: "unknown(\(code))"
        }
    }

    public static func rejectReasonName(_ code: UInt8) -> String {
        switch code {
        case 0: "none"
        case 1: "below_noise_gate"
        case 2: "chime_blank"
        case 3: "attack_skip"
        case 4: "tail_rearm_latched"
        case 5: "below_snr_acquire"
        case 6: "below_snr_update"
        case 7: "window_warming"
        case 8: "nsdf_no_pitch"
        case 9: "harmonic_comb_or_hum"
        case 10: "smoother_warmup"
        case 11: "decay_frozen"
        case 12: "decay_expired"
        default: "unknown(\(code))"
        }
    }
}

public struct TonusChordResult: Sendable, Equatable, Identifiable {
    public let id: String
    public let frets: [Int8]
    public let fingers: [UInt8]
    public let baseFret: UInt8
    public let barreFret: UInt8
    public let barreFromString: UInt8
    public let barreToString: UInt8
    public let rankScore: UInt32
}

public enum TonusChordInstrumentKind: UInt8, Sendable, CaseIterable, Identifiable {
    case guitarStandard = 0
    case ukuleleHighG = 1
    case ukuleleLowG = 2
    public var id: UInt8 { rawValue }

    public var presetId: String {
        switch self {
        case .guitarStandard: "guitar-standard"
        case .ukuleleHighG: "ukulele-standard"
        case .ukuleleLowG: "ukulele-low-g"
        }
    }

    public var openMidis: [Int32] {
        switch self {
        case .guitarStandard: [40, 45, 50, 55, 59, 64]
        case .ukuleleHighG: [67, 60, 64, 69]
        case .ukuleleLowG: [55, 60, 64, 69]
        }
    }

    public var defaultMaterial: TonusMaterialKind {
        switch self {
        case .guitarStandard: .steel
        case .ukuleleHighG, .ukuleleLowG: .nylon
        }
    }

    public var isUkulele: Bool {
        self != .guitarStandard
    }

    public static func from(presetId: String) -> TonusChordInstrumentKind {
        switch presetId {
        case "ukulele-standard": .ukuleleHighG
        case "ukulele-low-g": .ukuleleLowG
        default: .guitarStandard
        }
    }
}

public enum TonusVoicingStyleKind: UInt8, Sendable, Equatable {
    case open = 0
    case barre = 1
    case easy = 2
    case slash = 3
    case high = 4

    public var label: String {
        switch self {
        case .open: "Open"
        case .barre: "Barre"
        case .easy: "Easy"
        case .slash: "Slash"
        case .high: "High"
        }
    }
}

public enum TonusCagedShapeKind: UInt8, Sendable, Equatable {
    case none = 0
    case c = 1
    case a = 2
    case g = 3
    case e = 4
    case d = 5

    public var label: String {
        switch self {
        case .none: ""
        case .c: "C"
        case .a: "A"
        case .g: "G"
        case .e: "E"
        case .d: "D"
        }
    }
}

public enum TonusIntervalKind: UInt8, Sendable, Equatable {
    case muted = 0
    case r = 1
    case b2 = 2
    case maj2 = 3
    case b3 = 4
    case maj3 = 5
    case p4 = 6
    case b5 = 7
    case p5 = 8
    case aug5 = 9
    case maj6 = 10
    case b7 = 11
    case maj7 = 12
    case maj9 = 13

    public var label: String {
        switch self {
        case .muted: ""
        case .r: "R"
        case .b2: "b2"
        case .maj2: "2"
        case .b3: "b3"
        case .maj3: "3"
        case .p4: "4"
        case .b5: "b5"
        case .p5: "5"
        case .aug5: "#5"
        case .maj6: "6"
        case .b7: "b7"
        case .maj7: "7"
        case .maj9: "9"
        }
    }
}

public struct TonusLibraryChordInfo: Sendable, Equatable, Identifiable {
    public let id: String
    public let instrument: TonusChordInstrumentKind
    public let rootPC: UInt8
    public let quality: UInt8
    public let bassPC: Int8
    public let style: TonusVoicingStyleKind
    public let caged: TonusCagedShapeKind
    public let numStrings: Int
    public let baseFret: UInt8
    public let barreFret: UInt8
    public let barreFromString: Int
    public let barreToString: Int
    public let rootStringMask: UInt8
    public let lowestBassString: Int
    public let primaryBassString: Int
    public let altBassString: Int
    public let difficulty: UInt8
    public let reentrantBassExact: Bool
    public let frets: [Int8]
    public let fingers: [UInt8]
    public let intervals: [TonusIntervalKind]

    public init(
        id: String,
        instrument: TonusChordInstrumentKind,
        rootPC: UInt8,
        quality: UInt8,
        bassPC: Int8,
        style: TonusVoicingStyleKind,
        caged: TonusCagedShapeKind,
        numStrings: Int,
        baseFret: UInt8,
        barreFret: UInt8,
        barreFromString: Int,
        barreToString: Int,
        rootStringMask: UInt8,
        lowestBassString: Int,
        primaryBassString: Int,
        altBassString: Int,
        difficulty: UInt8,
        reentrantBassExact: Bool,
        frets: [Int8],
        fingers: [UInt8],
        intervals: [TonusIntervalKind]
    ) {
        self.id = id
        self.instrument = instrument
        self.rootPC = rootPC
        self.quality = quality
        self.bassPC = bassPC
        self.style = style
        self.caged = caged
        self.numStrings = numStrings
        self.baseFret = baseFret
        self.barreFret = barreFret
        self.barreFromString = barreFromString
        self.barreToString = barreToString
        self.rootStringMask = rootStringMask
        self.lowestBassString = lowestBassString
        self.primaryBassString = primaryBassString
        self.altBassString = altBassString
        self.difficulty = difficulty
        self.reentrantBassExact = reentrantBassExact
        self.frets = frets
        self.fingers = fingers
        self.intervals = intervals
    }

    public var soundingMidis: [Int32] {
        let open = instrument.openMidis
        return (0..<min(numStrings, open.count)).compactMap { idx in
            let f = frets[idx]
            return f >= 0 ? open[idx] + Int32(f) : nil
        }
    }

    public var perStringMidis: [Int32] {
        let open = instrument.openMidis
        return (0..<min(numStrings, open.count)).map { idx in
            let f = frets[idx]
            return f >= 0 ? open[idx] + Int32(f) : -1
        }
    }
}

public struct TonusPatternStepDef: Sendable, Equatable {
    public let action: UInt8       // 0=rest, 1=tie, 2=D, 3=U, 4=X, 5=pluck
    public let accent: UInt8       // 0=soft, 1=normal, 2=accent, 3=macro_secondary
    public let fingerMask: UInt8   // 1=p/T, 2=i/I, 4=m/M, 8=a/A
    public let targetMode: UInt8   // 0=all, 1=bass, 2=treble, 3=explicit
    public let roles: [UInt8]
}

public struct TonusPatternDef: Sendable, Equatable, Identifiable {
    public let index: UInt16
    public let id: String
    public let title: String
    public let category: UInt8       // 0=strum, 1=fingerpick
    public let genre: UInt8          // 0=Essential, 1=Pop, 2=Rock, 3=Folk, 4=Groove, 5=LatinJazz, 6=Classical, 7=Ukulele
    public let difficulty: UInt8     // 1=Beginner, 2=Intermediate, 3=Advanced
    public let instrumentHint: UInt8 // 0=all, 1=guitar, 2=ukulele
    public let timeSigNum: UInt8
    public let timeSigDen: UInt8
    public let compound68: Bool
    public let bpmRef: UInt8
    public let subdivision: UInt8
    public let defaultBpm: UInt16
    public let swingBps: UInt16
    public let steps: [TonusPatternStepDef]
}

public struct TonusTrainerSlotParams: Sendable, Equatable {
    public var openMidis: [Int32]
    public var frets: [Int8]
    public var numStrings: UInt8
    public var rootPC: UInt8
    public var bassPC: Int8
    public var primaryBassString: UInt8
    public var altBassString: UInt8
    public var lowestBassString: UInt8
    public var beats: UInt8

    public init(
        voicing: TonusLibraryChordInfo,
        openMidisOverride: [Int32]? = nil,
        capoOffset: Int32 = 0,
        beats: UInt8 = 0
    ) {
        let baseOpen = openMidisOverride ?? voicing.instrument.openMidis
        self.openMidis = capoOffset == 0 ? baseOpen : baseOpen.map { $0 + capoOffset }
        self.frets = voicing.frets
        self.numStrings = UInt8(voicing.numStrings)
        self.rootPC = voicing.rootPC
        self.bassPC = voicing.bassPC
        self.primaryBassString = UInt8(voicing.primaryBassString)
        self.altBassString = UInt8(voicing.altBassString)
        self.lowestBassString = UInt8(voicing.lowestBassString)
        self.beats = beats
    }

    public init(
        openMidis: [Int32] = [40, 45, 50, 55, 59, 64],
        frets: [Int8] = [-1, 3, 2, 0, 1, 0],
        numStrings: UInt8 = 6,
        rootPC: UInt8 = 0,
        bassPC: Int8 = -1,
        primaryBassString: UInt8 = 1,
        altBassString: UInt8 = 0,
        lowestBassString: UInt8 = 1,
        beats: UInt8 = 0
    ) {
        self.openMidis = openMidis
        self.frets = frets
        self.numStrings = numStrings
        self.rootPC = rootPC
        self.bassPC = bassPC
        self.primaryBassString = primaryBassString
        self.altBassString = altBassString
        self.lowestBassString = lowestBassString
        self.beats = beats
    }
}

public struct TonusTrainerParams: Sendable, Equatable {
    public var mode: UInt8 // 0=off, 1=demo, 2=pattern_drill, 3=chord_drill
    public var patternIndex: UInt16
    public var beatsPerChord: UInt8
    public var countInBars: UInt8
    public var speedPct: UInt8
    public var clickMix: UInt8
    public var material: TonusMaterialKind
    public var micCheckEnabled: Bool
    public var baseBpmMilli: UInt32
    public var rampEnabled: Bool
    public var rampBarsPerStep: UInt8
    public var rampTargetBpmMilli: UInt32
    public var rampStepBpmMilli: UInt32
    public var swingBps: UInt16
    public var slots: [TonusTrainerSlotParams]

    public init(
        mode: UInt8 = 1,
        patternIndex: UInt16 = 1,
        beatsPerChord: UInt8 = 4,
        countInBars: UInt8 = 0,
        speedPct: UInt8 = 100,
        clickMix: UInt8 = 1,
        material: TonusMaterialKind = .steel,
        micCheckEnabled: Bool = false,
        baseBpmMilli: UInt32 = 96_000,
        rampEnabled: Bool = false,
        rampBarsPerStep: UInt8 = 4,
        rampTargetBpmMilli: UInt32 = 120_000,
        rampStepBpmMilli: UInt32 = 4_000,
        swingBps: UInt16 = 5000,
        slots: [TonusTrainerSlotParams] = [TonusTrainerSlotParams()]
    ) {
        self.mode = mode
        self.patternIndex = patternIndex
        self.beatsPerChord = beatsPerChord
        self.countInBars = countInBars
        self.speedPct = speedPct
        self.clickMix = clickMix
        self.material = material
        self.micCheckEnabled = micCheckEnabled
        self.baseBpmMilli = baseBpmMilli
        self.rampEnabled = rampEnabled
        self.rampBarsPerStep = rampBarsPerStep
        self.rampTargetBpmMilli = rampTargetBpmMilli
        self.rampStepBpmMilli = rampStepBpmMilli
        self.swingBps = swingBps
        self.slots = slots
    }
}

public struct TonusTrainerFrameSnapshot: Sendable, Equatable {
    public let playing: Bool
    public let inCountIn: Bool
    public let countInBeatsLeft: UInt8
    public let activeChordSlot: Int
    public let nextChordSlot: Int
    public let beatsUntilChange: UInt8
    public let activeFingerMask: UInt8
    public let activeAction: UInt8
    public let activeStep: Int
    public let pluckedStringMask: UInt8
    public let micMatchScoreQ8: UInt8
    public let practiceBar: UInt32
    public let currentBpmMilli: UInt32
    public let lastOnsetErrMs: Int16
    public let paused: Bool
    public let stringPulseQ8: (UInt8, UInt8, UInt8, UInt8, UInt8, UInt8, UInt8, UInt8)

    public init(
        playing: Bool,
        inCountIn: Bool,
        countInBeatsLeft: UInt8,
        activeChordSlot: Int,
        nextChordSlot: Int,
        beatsUntilChange: UInt8,
        activeFingerMask: UInt8,
        activeAction: UInt8,
        activeStep: Int,
        pluckedStringMask: UInt8,
        micMatchScoreQ8: UInt8,
        practiceBar: UInt32,
        currentBpmMilli: UInt32,
        lastOnsetErrMs: Int16,
        paused: Bool = false,
        stringPulseQ8: (UInt8, UInt8, UInt8, UInt8, UInt8, UInt8, UInt8, UInt8)
    ) {
        self.playing = playing
        self.inCountIn = inCountIn
        self.countInBeatsLeft = countInBeatsLeft
        self.activeChordSlot = activeChordSlot
        self.nextChordSlot = nextChordSlot
        self.beatsUntilChange = beatsUntilChange
        self.activeFingerMask = activeFingerMask
        self.activeAction = activeAction
        self.activeStep = activeStep
        self.pluckedStringMask = pluckedStringMask
        self.micMatchScoreQ8 = micMatchScoreQ8
        self.practiceBar = practiceBar
        self.currentBpmMilli = currentBpmMilli
        self.lastOnsetErrMs = lastOnsetErrMs
        self.paused = paused
        self.stringPulseQ8 = stringPulseQ8
    }

    public static func == (lhs: TonusTrainerFrameSnapshot, rhs: TonusTrainerFrameSnapshot) -> Bool {
        lhs.playing == rhs.playing
            && lhs.inCountIn == rhs.inCountIn
            && lhs.countInBeatsLeft == rhs.countInBeatsLeft
            && lhs.activeChordSlot == rhs.activeChordSlot
            && lhs.nextChordSlot == rhs.nextChordSlot
            && lhs.beatsUntilChange == rhs.beatsUntilChange
            && lhs.activeFingerMask == rhs.activeFingerMask
            && lhs.activeAction == rhs.activeAction
            && lhs.activeStep == rhs.activeStep
            && lhs.pluckedStringMask == rhs.pluckedStringMask
            && lhs.micMatchScoreQ8 == rhs.micMatchScoreQ8
            && lhs.practiceBar == rhs.practiceBar
            && lhs.currentBpmMilli == rhs.currentBpmMilli
            && lhs.lastOnsetErrMs == rhs.lastOnsetErrMs
            && lhs.paused == rhs.paused
            && lhs.stringPulseQ8.0 == rhs.stringPulseQ8.0
            && lhs.stringPulseQ8.1 == rhs.stringPulseQ8.1
            && lhs.stringPulseQ8.2 == rhs.stringPulseQ8.2
            && lhs.stringPulseQ8.3 == rhs.stringPulseQ8.3
            && lhs.stringPulseQ8.4 == rhs.stringPulseQ8.4
            && lhs.stringPulseQ8.5 == rhs.stringPulseQ8.5
            && lhs.stringPulseQ8.6 == rhs.stringPulseQ8.6
            && lhs.stringPulseQ8.7 == rhs.stringPulseQ8.7
    }

    public static let empty = TonusTrainerFrameSnapshot(
        playing: false, inCountIn: false, countInBeatsLeft: 0, activeChordSlot: 0,
        nextChordSlot: 0, beatsUntilChange: 0, activeFingerMask: 0, activeAction: 0,
        activeStep: -1, pluckedStringMask: 0, micMatchScoreQ8: 0, practiceBar: 0,
        currentBpmMilli: 96_000, lastOnsetErrMs: 0, paused: false, stringPulseQ8: (0, 0, 0, 0, 0, 0, 0, 0)
    )

    public func pulse(for stringIndex: Int) -> Float {
        let q: UInt8
        switch stringIndex {
        case 0: q = stringPulseQ8.0
        case 1: q = stringPulseQ8.1
        case 2: q = stringPulseQ8.2
        case 3: q = stringPulseQ8.3
        case 4: q = stringPulseQ8.4
        case 5: q = stringPulseQ8.5
        case 6: q = stringPulseQ8.6
        case 7: q = stringPulseQ8.7
        default: q = 0
        }
        return Float(q) / 255.0
    }

    @inlinable
    init(raw: TonusTrainerFrame) {
        self.playing = raw.playing != 0
        self.inCountIn = raw.in_count_in != 0
        self.countInBeatsLeft = raw.count_in_beats_left
        self.activeChordSlot = Int(raw.active_chord_slot)
        self.nextChordSlot = Int(raw.next_chord_slot)
        self.beatsUntilChange = raw.beats_until_change
        self.activeFingerMask = raw.active_finger_mask
        self.activeAction = raw.active_action
        self.activeStep = Int(raw.active_step)
        self.pluckedStringMask = raw.plucked_string_mask
        self.micMatchScoreQ8 = raw.mic_match_score_q8
        self.practiceBar = raw.practice_bar
        self.currentBpmMilli = raw.current_bpm_milli
        self.lastOnsetErrMs = raw.last_onset_err_ms
        self.paused = raw.paused != 0
        self.stringPulseQ8 = raw.string_pulse_q8
    }
}

public struct TonusMixParams: Sendable, Equatable {
    public var guitarGain: Float
    public var metroGain: Float
    public var chimeGain: Float

    public init(
        guitarGain: Float = 1.0,
        metroGain: Float = 0.65,
        chimeGain: Float = 1.0
    ) {
        self.guitarGain = guitarGain
        self.metroGain = metroGain
        self.chimeGain = chimeGain
    }
}

public struct TonusRuntimeParams: Sendable, Equatable {
    public var a4MilliHz: UInt32
    public var toleranceCentiCents: UInt32
    public var chimeBlankMs: UInt32
    public var noiseGateRms: Float
    public var manualStringIndex: Int32
    public var instrument: TonusInstrumentKind
    public var stringMaterial: TonusMaterialKind
    public var temperament: TonusTemperamentKind
    public var accidentalPref: TonusAccidentalKind
    public var soundEnabled: Bool
    public var routeIsSpeaker: Bool
    public var stringMidis: [Int32]
    public var tunerCapoFret: UInt8

    public init(
        a4MilliHz: UInt32 = 440_000,
        toleranceCentiCents: UInt32 = 400,
        chimeBlankMs: UInt32 = 900,
        noiseGateRms: Float = 0.0040,
        manualStringIndex: Int32 = -1,
        instrument: TonusInstrumentKind = .guitar,
        stringMaterial: TonusMaterialKind = .steel,
        temperament: TonusTemperamentKind = .equal,
        accidentalPref: TonusAccidentalKind = .auto,
        soundEnabled: Bool = true,
        routeIsSpeaker: Bool = true,
        stringMidis: [Int32] = [40, 45, 50, 55, 59, 64],
        tunerCapoFret: UInt8 = 0
    ) {
        self.a4MilliHz = a4MilliHz
        self.toleranceCentiCents = toleranceCentiCents
        self.chimeBlankMs = chimeBlankMs
        self.noiseGateRms = noiseGateRms
        self.manualStringIndex = manualStringIndex
        self.instrument = instrument
        self.stringMaterial = stringMaterial
        self.temperament = temperament
        self.accidentalPref = accidentalPref
        self.soundEnabled = soundEnabled
        self.routeIsSpeaker = routeIsSpeaker
        self.stringMidis = stringMidis
        self.tunerCapoFret = min(12, tunerCapoFret)
    }
}

public struct TonusMetronomeParams: Sendable, Equatable {
    public var bpmMilli: UInt32
    public var timeSigNum: UInt8
    public var timeSigDen: UInt8
    public var compound68: Bool
    public var bpmReference: TonusBpmRef
    public var subdivision: UInt8
    public var voice: UInt8
    public var swingBps: UInt16
    public var accents: [UInt8]
    public var trainerEnabled: Bool
    public var trainerBarsPerStep: UInt8
    public var trainerTargetBpmMilli: UInt32
    public var trainerStepBpmMilli: UInt32

    public init(
        bpmMilli: UInt32 = 100_000,
        timeSigNum: UInt8 = 4,
        timeSigDen: UInt8 = 4,
        compound68: Bool = false,
        bpmReference: TonusBpmRef = .quarter,
        subdivision: UInt8 = 1,
        voice: UInt8 = 0,
        swingBps: UInt16 = 5000,
        accents: [UInt8] = [2, 1, 1, 1],
        trainerEnabled: Bool = false,
        trainerBarsPerStep: UInt8 = 4,
        trainerTargetBpmMilli: UInt32 = 140_000,
        trainerStepBpmMilli: UInt32 = 2_000
    ) {
        self.bpmMilli = bpmMilli
        self.timeSigNum = timeSigNum
        self.timeSigDen = timeSigDen
        self.compound68 = compound68
        self.bpmReference = bpmReference
        self.subdivision = subdivision
        self.voice = voice
        self.swingBps = swingBps
        self.accents = accents
        self.trainerEnabled = trainerEnabled
        self.trainerBarsPerStep = trainerBarsPerStep
        self.trainerTargetBpmMilli = trainerTargetBpmMilli
        self.trainerStepBpmMilli = trainerStepBpmMilli
    }
}

public struct TonusMetronomeAdvancedParams: Sendable, Equatable {
    public var enabled: Bool
    public var beatCount: UInt8
    public var subAccentLevel: UInt8
    public var polyEnabled: Bool
    public var polyPulses: UInt8
    public var polySpanBeats: UInt8
    public var polyVoice: UInt8
    public var gapPlayBars: UInt8
    public var gapMuteBars: UInt8
    public var beatWeights: [UInt8]
    public var beatSubdivisions: [UInt8]
    public var beatSubMasks: [UInt8]
    public var beatAccents: [UInt8]

    public init(
        enabled: Bool = false,
        beatCount: UInt8 = 4,
        subAccentLevel: UInt8 = 0,
        polyEnabled: Bool = false,
        polyPulses: UInt8 = 3,
        polySpanBeats: UInt8 = 0,
        polyVoice: UInt8 = 3,
        gapPlayBars: UInt8 = 0,
        gapMuteBars: UInt8 = 0,
        beatWeights: [UInt8] = Array(repeating: 1, count: 16),
        beatSubdivisions: [UInt8] = Array(repeating: 1, count: 16),
        beatSubMasks: [UInt8] = Array(repeating: 0x3F, count: 16),
        beatAccents: [UInt8] = [2, 1, 1, 1] + Array(repeating: 1, count: 12)
    ) {
        self.enabled = enabled
        self.beatCount = beatCount
        self.subAccentLevel = subAccentLevel
        self.polyEnabled = polyEnabled
        self.polyPulses = polyPulses
        self.polySpanBeats = polySpanBeats
        self.polyVoice = polyVoice
        self.gapPlayBars = gapPlayBars
        self.gapMuteBars = gapMuteBars
        self.beatWeights = beatWeights
        self.beatSubdivisions = beatSubdivisions
        self.beatSubMasks = beatSubMasks
        self.beatAccents = beatAccents
    }
}

/// Real-time-safe owner of an opaque `TonusEngine*` handle.
/// Zero locks or ARC allocations occur inside `processBlockRT(...)`.
public final class TonusEngineHandle: @unchecked Sendable {
    public let rawHandle: OpaquePointer
    public let sampleRateHz: UInt32
    public let maxBlockFrames: UInt32

    public static var abiVersion: UInt32 {
        tonus_abi_version()
    }

    public init(
        sampleRateHz: UInt32 = 48_000,
        maxBlockFrames: UInt32 = 4096,
        a4MilliHz: UInt32 = 440_000,
        instrument: TonusInstrumentKind = .guitar,
        stringMaterial: TonusMaterialKind = .steel,
        temperament: TonusTemperamentKind = .equal,
        routeIsSpeaker: Bool = true
    ) throws {
        var cfg = TonusEngineConfig(
            sample_rate_hz: sampleRateHz,
            max_block_frames: maxBlockFrames,
            a4_milli_hz: a4MilliHz,
            instrument: instrument.rawValue,
            string_material: stringMaterial.rawValue,
            temperament: temperament.rawValue,
            route_is_speaker: routeIsSpeaker ? 1 : 0
        )
        var out: OpaquePointer?
        let status = tonus_engine_new(&cfg, &out)
        guard status == TONUS_OK, let ptr = out else {
            throw TonusCoreError(status: status)
        }
        self.rawHandle = ptr
        self.sampleRateHz = sampleRateHz
        self.maxBlockFrames = maxBlockFrames
    }

    deinit {
        tonus_engine_free(rawHandle)
    }

    public func setConfig(_ params: TonusRuntimeParams) throws {
        var midis: (Int32, Int32, Int32, Int32, Int32, Int32, Int32, Int32, Int32, Int32, Int32, Int32) =
            (0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0)
        let count = min(params.stringMidis.count, 12)
        withUnsafeMutableBytes(of: &midis) { raw in
            let dst = raw.bindMemory(to: Int32.self)
            for i in 0..<count {
                dst[i] = params.stringMidis[i]
            }
        }
        var c = TonusRuntimeConfig(
            a4_milli_hz: params.a4MilliHz,
            tolerance_centi_cents: params.toleranceCentiCents,
            chime_blank_ms: params.chimeBlankMs,
            noise_gate_rms: params.noiseGateRms,
            manual_string_index: params.manualStringIndex,
            instrument: params.instrument.rawValue,
            string_material: params.stringMaterial.rawValue,
            temperament: params.temperament.rawValue,
            accidental_pref: params.accidentalPref.rawValue,
            sound_enabled: params.soundEnabled ? 1 : 0,
            route_is_speaker: params.routeIsSpeaker ? 1 : 0,
            num_strings: UInt8(count),
            _pad0: min(12, params.tunerCapoFret),
            string_midis: midis
        )
        let status = tonus_engine_set_config(rawHandle, &c)
        guard status == TONUS_OK else { throw TonusCoreError(status: status) }
    }

    public func setMix(_ params: TonusMixParams) throws {
        var c = TonusMixConfig(
            guitar_gain: params.guitarGain,
            metro_gain: params.metroGain,
            chime_gain: params.chimeGain
        )
        let status = tonus_engine_set_mix(rawHandle, &c)
        guard status == TONUS_OK else { throw TonusCoreError(status: status) }
    }

    public func configureMetronome(_ params: TonusMetronomeParams) throws {
        var accents: (UInt8, UInt8, UInt8, UInt8, UInt8, UInt8, UInt8, UInt8,
                      UInt8, UInt8, UInt8, UInt8, UInt8, UInt8, UInt8, UInt8) =
            (0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0)
        let count = min(params.accents.count, 16)
        withUnsafeMutableBytes(of: &accents) { raw in
            for i in 0..<count { raw[i] = params.accents[i] }
        }
        var c = TonusMetroConfig(
            bpm_milli: params.bpmMilli,
            time_sig_num: params.timeSigNum,
            time_sig_den: params.timeSigDen,
            compound_6_8: params.compound68 ? 1 : 0,
            bpm_reference: params.bpmReference.rawValue,
            subdivision: params.subdivision,
            voice: params.voice,
            swing_bps: params.swingBps,
            accents: accents,
            trainer_enabled: params.trainerEnabled ? 1 : 0,
            trainer_bars_per_step: params.trainerBarsPerStep,
            _pad0: 0,
            trainer_target_bpm_milli: params.trainerTargetBpmMilli,
            trainer_step_bpm_milli: params.trainerStepBpmMilli
        )
        let status = tonus_metro_configure(rawHandle, &c)
        guard status == TONUS_OK else { throw TonusCoreError(status: status) }
    }

    public func configureMetronomeAdvanced(_ params: TonusMetronomeAdvancedParams) throws {
        var weights: (UInt8, UInt8, UInt8, UInt8, UInt8, UInt8, UInt8, UInt8,
                      UInt8, UInt8, UInt8, UInt8, UInt8, UInt8, UInt8, UInt8) =
            (1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1)
        var subs: (UInt8, UInt8, UInt8, UInt8, UInt8, UInt8, UInt8, UInt8,
                   UInt8, UInt8, UInt8, UInt8, UInt8, UInt8, UInt8, UInt8) =
            (1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1)
        var masks: (UInt8, UInt8, UInt8, UInt8, UInt8, UInt8, UInt8, UInt8,
                    UInt8, UInt8, UInt8, UInt8, UInt8, UInt8, UInt8, UInt8) =
            (0x3F, 0x3F, 0x3F, 0x3F, 0x3F, 0x3F, 0x3F, 0x3F,
             0x3F, 0x3F, 0x3F, 0x3F, 0x3F, 0x3F, 0x3F, 0x3F)
        var accents: (UInt8, UInt8, UInt8, UInt8, UInt8, UInt8, UInt8, UInt8,
                      UInt8, UInt8, UInt8, UInt8, UInt8, UInt8, UInt8, UInt8) =
            (2, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1)
        withUnsafeMutableBytes(of: &weights) { raw in
            for i in 0..<min(params.beatWeights.count, 16) { raw[i] = params.beatWeights[i] }
        }
        withUnsafeMutableBytes(of: &subs) { raw in
            for i in 0..<min(params.beatSubdivisions.count, 16) { raw[i] = params.beatSubdivisions[i] }
        }
        withUnsafeMutableBytes(of: &masks) { raw in
            for i in 0..<min(params.beatSubMasks.count, 16) { raw[i] = params.beatSubMasks[i] }
        }
        withUnsafeMutableBytes(of: &accents) { raw in
            for i in 0..<min(params.beatAccents.count, 16) { raw[i] = params.beatAccents[i] }
        }
        var c = TonusMetroAdvancedConfig(
            enabled: params.enabled ? 1 : 0,
            beat_count: params.beatCount,
            sub_accent_level: params.subAccentLevel,
            poly_enabled: params.polyEnabled ? 1 : 0,
            poly_pulses: params.polyPulses,
            poly_span_beats: params.polySpanBeats,
            poly_voice: params.polyVoice,
            gap_play_bars: params.gapPlayBars,
            gap_mute_bars: params.gapMuteBars,
            _pad0: (0, 0, 0),
            beat_weights: weights,
            beat_subdivisions: subs,
            beat_sub_masks: masks,
            beat_accents: accents
        )
        let status = tonus_metro_configure_advanced(rawHandle, &c)
        guard status == TONUS_OK else { throw TonusCoreError(status: status) }
    }

    public func metronomeTransport(_ cmd: TonusMetroCommand) throws {
        let status = tonus_metro_transport(rawHandle, TonusMetroCmd(rawValue: cmd.rawValue))
        guard status == TONUS_OK else { throw TonusCoreError(status: status) }
    }

    public func triggerPluck(midiOrFreqMilliHz: UInt32, material: TonusMaterialKind = .steel) throws {
        let status = tonus_engine_trigger_pluck(rawHandle, midiOrFreqMilliHz, material.rawValue)
        guard status == TONUS_OK else { throw TonusCoreError(status: status) }
    }

    public func triggerChuck() throws {
        let status = tonus_engine_trigger_chuck(rawHandle)
        guard status == TONUS_OK else { throw TonusCoreError(status: status) }
    }

    /// Off-RT only: decode and install a `.tnbank` acoustic guitar sample bank.
    public func loadSampleBank(data: Data, material: TonusMaterialKind) throws {
        let status = data.withUnsafeBytes { rawBuf -> TonusStatus in
            guard let ptr = rawBuf.bindMemory(to: UInt8.self).baseAddress else {
                return TONUS_ERR_INVALID_ARG
            }
            return tonus_engine_load_sample_bank(rawHandle, ptr, rawBuf.count, material.rawValue)
        }
        guard status == TONUS_OK else { throw TonusCoreError(status: status) }
    }

    public func hasSampleBank(material: TonusMaterialKind) -> Bool {
        tonus_engine_has_sample_bank(rawHandle, material.rawValue) != 0
    }

    /// Sample-accurate chord strum/arpeggio (`direction`: 0=down, 1=up, 2=arpUp, 3=arpDown, 4=pinch).
    public func triggerChord(
        midis: [Int32],
        direction: UInt8 = 0,
        velocity: Float = 0.85,
        spreadMs: Float = 0.0,
        material: TonusMaterialKind = .steel,
        dampPrev: Bool = true
    ) throws {
        guard !midis.isEmpty else { return }
        let status = midis.withUnsafeBufferPointer { buf in
            tonus_engine_trigger_chord(
                rawHandle,
                buf.baseAddress,
                buf.count,
                direction,
                velocity,
                spreadMs,
                material.rawValue,
                dampPrev ? 1 : 0
            )
        }
        guard status == TONUS_OK else { throw TonusCoreError(status: status) }
    }

    public func stopStrings(fadeMs: Float = 22.0) throws {
        let status = tonus_engine_stop_strings(rawHandle, fadeMs)
        guard status == TONUS_OK else { throw TonusCoreError(status: status) }
    }

    public func triggerStringPluck(
        midi: Int32,
        stringIndex: Int8,
        velocity: Float = 0.85,
        material: TonusMaterialKind = .steel
    ) throws {
        let status = tonus_engine_trigger_string_pluck(rawHandle, midi, stringIndex, velocity, material.rawValue)
        guard status == TONUS_OK else { throw TonusCoreError(status: status) }
    }

    public func configureTrainer(_ params: TonusTrainerParams) throws {
        var rawSlots = [TonusTrainerChordSlot](repeating: TonusTrainerChordSlot(), count: 8)
        let count = min(max(params.slots.count, 1), 8)
        for i in 0..<min(params.slots.count, 8) {
            let s = params.slots[i]
            var om: (Int32, Int32, Int32, Int32, Int32, Int32, Int32, Int32) = (0, 0, 0, 0, 0, 0, 0, 0)
            withUnsafeMutableBytes(of: &om) { raw in
                let dst = raw.bindMemory(to: Int32.self)
                for j in 0..<min(s.openMidis.count, 8) { dst[j] = s.openMidis[j] }
            }
            var fr: (Int8, Int8, Int8, Int8, Int8, Int8, Int8, Int8) = (-1, -1, -1, -1, -1, -1, -1, -1)
            withUnsafeMutableBytes(of: &fr) { raw in
                let dst = raw.bindMemory(to: Int8.self)
                for j in 0..<min(s.frets.count, 8) { dst[j] = s.frets[j] }
            }
            rawSlots[i] = TonusTrainerChordSlot(
                open_midis: om,
                frets: fr,
                num_strings: s.numStrings,
                root_pc: s.rootPC,
                bass_pc: s.bassPC,
                primary_bass_string: s.primaryBassString,
                alt_bass_string: s.altBassString,
                lowest_bass_string: s.lowestBassString,
                beats: s.beats,
                _pad0: 0
            )
        }
        var cfg = TonusTrainerConfig(
            mode: params.mode,
            pattern_index: params.patternIndex,
            chord_count: UInt8(count),
            beats_per_chord: params.beatsPerChord,
            count_in_bars: params.countInBars,
            speed_pct: params.speedPct,
            click_mix: params.clickMix,
            material: params.material.rawValue,
            mic_check_enabled: params.micCheckEnabled ? 1 : 0,
            _pad0: (0, 0),
            base_bpm_milli: params.baseBpmMilli,
            ramp_enabled: params.rampEnabled ? 1 : 0,
            ramp_bars_per_step: params.rampBarsPerStep,
            _pad1: (0, 0),
            ramp_target_bpm_milli: params.rampTargetBpmMilli,
            ramp_step_bpm_milli: params.rampStepBpmMilli,
            swing_bps: params.swingBps,
            _pad2: (0, 0),
            slots: (
                rawSlots[0], rawSlots[1], rawSlots[2], rawSlots[3],
                rawSlots[4], rawSlots[5], rawSlots[6], rawSlots[7]
            )
        )
        let status = tonus_trainer_configure(rawHandle, &cfg)
        guard status == TONUS_OK else { throw TonusCoreError(status: status) }
    }

    public func trainerTransport(_ cmd: UInt32) throws {
        let status = tonus_trainer_transport(rawHandle, cmd)
        guard status == TONUS_OK else { throw TonusCoreError(status: status) }
    }

    @discardableResult
    public static func readTrainerFrameRaw(
        handlePtr: OpaquePointer,
        outFrame: inout TonusTrainerFrameSnapshot
    ) -> Bool {
        var raw = TonusTrainerFrame()
        let status = tonus_trainer_get_frame(handlePtr, &raw)
        if status == TONUS_OK {
            outFrame = TonusTrainerFrameSnapshot(raw: raw)
            return true
        }
        return false
    }

    public func readTrainerFrame() -> TonusTrainerFrameSnapshot {
        var snap = TonusTrainerFrameSnapshot.empty
        _ = Self.readTrainerFrameRaw(handlePtr: rawHandle, outFrame: &snap)
        return snap
    }

    /// Zero-lock, zero-ARC real-time entrypoint safe for CoreAudio render callbacks.
    @discardableResult
    public func processBlockRT(
        micIn: UnsafePointer<Float>,
        frameCount: Int,
        synthOut: UnsafeMutablePointer<Float>?,
        outFrame: UnsafeMutablePointer<TonusTunerFrame>
    ) -> TonusStatus {
        tonus_engine_process_block(rawHandle, micIn, frameCount, synthOut, outFrame)
    }

    /// Zero-lock, zero-ARC real-time entrypoint returning a pure value-type snapshot
    /// so app targets never need to import `CTonusCore`.
    @discardableResult
    public func processBlockRTSnapshot(
        micIn: UnsafePointer<Float>,
        frameCount: Int,
        synthOut: UnsafeMutablePointer<Float>?,
        outSnapshot: inout TonusFrameSnapshot
    ) -> Bool {
        Self.processBlockRTSnapshotRaw(
            handlePtr: rawHandle,
            micIn: micIn,
            frameCount: frameCount,
            synthOut: synthOut,
            outSnapshot: &outSnapshot
        )
    }

    /// Static pointer entrypoint allowing CoreAudio render callbacks to avoid capturing
    /// any Swift class reference (zero ARC retain/release, zero retain cycles).
    @discardableResult
    public static func processBlockRTSnapshotRaw(
        handlePtr: OpaquePointer,
        micIn: UnsafePointer<Float>,
        frameCount: Int,
        synthOut: UnsafeMutablePointer<Float>?,
        outSnapshot: inout TonusFrameSnapshot
    ) -> Bool {
        var raw = TonusTunerFrame()
        let status = tonus_engine_process_block(handlePtr, micIn, frameCount, synthOut, &raw)
        if status == TONUS_OK {
            outSnapshot = TonusFrameSnapshot(raw: raw)
            return true
        }
        return false
    }

    /// Zero-lock, zero-ARC render-only entrypoint for capture underruns:
    /// advances metronome/synth and returns last locked snapshot without corrupting mic DSP.
    @discardableResult
    public static func processSynthOnlyRTSnapshotRaw(
        handlePtr: OpaquePointer,
        frameCount: Int,
        synthOut: UnsafeMutablePointer<Float>?,
        outSnapshot: inout TonusFrameSnapshot
    ) -> Bool {
        var raw = TonusTunerFrame()
        let status = tonus_engine_process_synth_only(handlePtr, synthOut, frameCount, &raw)
        if status == TONUS_OK {
            outSnapshot = TonusFrameSnapshot(raw: raw)
            return true
        }
        return false
    }

    /// Zero-lock, zero-ARC stereo render entrypoint writing `frameCount * 2` interleaved `[L, R]` floats.
    @discardableResult
    public static func processBlockStereoRTSnapshotRaw(
        handlePtr: OpaquePointer,
        micIn: UnsafePointer<Float>,
        frameCount: Int,
        synthOutStereo: UnsafeMutablePointer<Float>?,
        outSnapshot: inout TonusFrameSnapshot
    ) -> Bool {
        var raw = TonusTunerFrame()
        let status = tonus_engine_process_block_stereo(handlePtr, micIn, frameCount, synthOutStereo, &raw)
        if status == TONUS_OK {
            outSnapshot = TonusFrameSnapshot(raw: raw)
            return true
        }
        return false
    }

    /// Zero-lock, zero-ARC stereo render-only entrypoint writing `frameCount * 2` interleaved `[L, R]` floats.
    @discardableResult
    public static func processSynthOnlyStereoRTSnapshotRaw(
        handlePtr: OpaquePointer,
        frameCount: Int,
        synthOutStereo: UnsafeMutablePointer<Float>?,
        outSnapshot: inout TonusFrameSnapshot
    ) -> Bool {
        var raw = TonusTunerFrame()
        let status = tonus_engine_process_synth_only_stereo(handlePtr, synthOutStereo, frameCount, &raw)
        if status == TONUS_OK {
            outSnapshot = TonusFrameSnapshot(raw: raw)
            return true
        }
        return false
    }

    /// Zero-lock, zero-ARC debug diagnostics read safe for CoreAudio render callbacks.
    @discardableResult
    public static func readDebugSnapshotRaw(
        handlePtr: OpaquePointer,
        outDebug: inout TonusDebugSnapshot
    ) -> Bool {
        var raw = TonusDebugInfo()
        let status = tonus_engine_get_debug_info(handlePtr, &raw)
        if status == TONUS_OK {
            outDebug = TonusDebugSnapshot(raw: raw)
            return true
        }
        return false
    }

    public func readDebugSnapshot() -> TonusDebugSnapshot {
        var snap = TonusDebugSnapshot.empty
        _ = Self.readDebugSnapshotRaw(handlePtr: rawHandle, outDebug: &snap)
        return snap
    }

    public func setCapoDetectMode(_ enabled: Bool) throws {
        let status = tonus_capo_set_detect_mode(rawHandle, enabled ? 1 : 0)
        guard status == TONUS_OK else { throw TonusCoreError(status: status) }
    }

    public func resetCapoDetector() throws {
        let status = tonus_capo_reset(rawHandle)
        guard status == TONUS_OK else { throw TonusCoreError(status: status) }
    }

    @discardableResult
    public static func readCapoEstimateRaw(
        handlePtr: OpaquePointer,
        outEstimate: inout TonusCapoEstimateSnapshot
    ) -> Bool {
        var raw = TonusCapoEstimate()
        let status = tonus_capo_get_estimate(handlePtr, &raw)
        if status == TONUS_OK {
            outEstimate = TonusCapoEstimateSnapshot(raw: raw)
            return true
        }
        return false
    }

    public func readCapoEstimate() -> TonusCapoEstimateSnapshot {
        var snap = TonusCapoEstimateSnapshot.empty
        _ = Self.readCapoEstimateRaw(handlePtr: rawHandle, outEstimate: &snap)
        return snap
    }

    public func processSynthOnly(synthOut: inout [Float]) throws -> TonusFrameSnapshot {
        var raw = TonusTunerFrame()
        let status = synthOut.withUnsafeMutableBufferPointer { outBuf in
            tonus_engine_process_synth_only(rawHandle, outBuf.baseAddress, outBuf.count, &raw)
        }
        guard status == TONUS_OK else { throw TonusCoreError(status: status) }
        return TonusFrameSnapshot(raw: raw)
    }

    public func processBlock(mic: [Float], synthOut: inout [Float]) throws -> TonusFrameSnapshot {
        var raw = TonusTunerFrame()
        let status = mic.withUnsafeBufferPointer { micBuf in
            synthOut.withUnsafeMutableBufferPointer { outBuf in
                tonus_engine_process_block(
                    rawHandle,
                    micBuf.baseAddress,
                    micBuf.count,
                    outBuf.baseAddress,
                    &raw
                )
            }
        }
        guard status == TONUS_OK else { throw TonusCoreError(status: status) }
        return TonusFrameSnapshot(raw: raw)
    }
}

public enum TonusTheoryAPI {
    public static func spellNote(
        midi: Int32,
        keySignatureFifths: Int32 = 0,
        accidentalPref: TonusAccidentalKind = .auto,
        tuningIsFlat: Bool = false
    ) -> String {
        var ctx = TonusSpellContext(
            key_signature_fifths: keySignatureFifths,
            accidental_pref: accidentalPref.rawValue,
            tuning_is_flat: tuningIsFlat ? 1 : 0,
            _pad0: (0, 0)
        )
        var buf = [CChar](repeating: 0, count: 16)
        let status = buf.withUnsafeMutableBufferPointer { ptr in
            tonus_theory_spell_note(midi, &ctx, ptr.baseAddress, ptr.count)
        }
        guard status == TONUS_OK else { return "?" }
        let bytes = buf.prefix { $0 != 0 }.map { UInt8(bitPattern: $0) }
        return String(decoding: bytes, as: UTF8.self)
    }

    public static func solveChords(
        rootPC: UInt8,
        quality: UInt8,
        capoFret: UInt8 = 0,
        maxStretch: UInt8 = 4,
        openMidis: [Int32],
        maxOut: Int = 8
    ) throws -> [TonusChordResult] {
        var midis: (Int32, Int32, Int32, Int32, Int32, Int32, Int32, Int32) = (0, 0, 0, 0, 0, 0, 0, 0)
        let n = min(openMidis.count, 8)
        withUnsafeMutableBytes(of: &midis) { raw in
            let dst = raw.bindMemory(to: Int32.self)
            for i in 0..<n { dst[i] = openMidis[i] }
        }
        var q = TonusChordQuery(
            root_pc: rootPC,
            quality: quality,
            capo_fret: capoFret,
            max_stretch: maxStretch,
            num_strings: UInt8(n),
            _pad0: (0, 0, 0),
            open_midis: midis
        )
        var outArr = [TonusChordVoicing](repeating: TonusChordVoicing(), count: maxOut)
        var outCount = 0
        let status = outArr.withUnsafeMutableBufferPointer { buf in
            tonus_theory_solve_chords(&q, buf.baseAddress, maxOut, &outCount)
        }
        guard status == TONUS_OK else { throw TonusCoreError(status: status) }
        return outArr.prefix(outCount).enumerated().map { idx, v in
            var frets = [Int8]()
            var fingers = [UInt8]()
            let ns = Int(v.num_strings)
            withUnsafeBytes(of: v.frets) { raw in
                for i in 0..<ns { frets.append(Int8(bitPattern: raw[i])) }
            }
            withUnsafeBytes(of: v.fingers) { raw in
                for i in 0..<ns { fingers.append(raw[i]) }
            }
            let key = "\(idx)-\(v.base_fret)-\(frets.map(String.init).joined(separator: ","))"
            return TonusChordResult(
                id: key,
                frets: frets,
                fingers: fingers,
                baseFret: v.base_fret,
                barreFret: v.barre_fret,
                barreFromString: v.barre_from_string,
                barreToString: v.barre_to_string,
                rankScore: v.rank_score
            )
        }
    }

    public static func migrateStoreJSON(_ input: String) throws -> String {
        var outPtr: UnsafeMutablePointer<CChar>?
        var outLen = 0
        let status = input.withCString { cstr in
            tonus_store_migrate_json(cstr, &outPtr, &outLen)
        }
        guard status == TONUS_OK, let ptr = outPtr else {
            throw TonusCoreError(status: status)
        }
        defer { tonus_string_free(ptr, outLen) }
        return String(cString: ptr)
    }

    public static func queryChords(
        instrument: TonusChordInstrumentKind,
        rootPC: UInt8,
        quality: UInt8,
        bassPC: Int8 = -1,
        maxOut: Int = 12
    ) -> [TonusLibraryChordInfo] {
        var buf = [TonusLibraryChord](repeating: TonusLibraryChord(), count: maxOut)
        var count = 0
        let status = buf.withUnsafeMutableBufferPointer { ptr in
            tonus_theory_query_chords(instrument.rawValue, rootPC, quality, bassPC, ptr.baseAddress, maxOut, &count)
        }
        guard status == TONUS_OK else { return [] }
        return buf.prefix(count).enumerated().map { idx, raw in
            let ns = Int(raw.num_strings)
            var frets = [Int8]()
            var fingers = [UInt8]()
            var intervals = [TonusIntervalKind]()
            withUnsafeBytes(of: raw.frets) { bytes in
                for i in 0..<ns { frets.append(Int8(bitPattern: bytes[i])) }
            }
            withUnsafeBytes(of: raw.fingers) { bytes in
                for i in 0..<ns { fingers.append(bytes[i]) }
            }
            withUnsafeBytes(of: raw.intervals) { bytes in
                for i in 0..<ns { intervals.append(TonusIntervalKind(rawValue: bytes[i]) ?? .muted) }
            }
            let key = "\(instrument.rawValue)-\(rootPC)-\(quality)-\(raw.bass_pc)-\(idx)-\(frets.map(String.init).joined(separator: ","))"
            return TonusLibraryChordInfo(
                id: key,
                instrument: TonusChordInstrumentKind(rawValue: raw.instrument) ?? instrument,
                rootPC: raw.root_pc,
                quality: raw.quality,
                bassPC: raw.bass_pc,
                style: TonusVoicingStyleKind(rawValue: raw.style) ?? .open,
                caged: TonusCagedShapeKind(rawValue: raw.caged) ?? .none,
                numStrings: ns,
                baseFret: raw.base_fret,
                barreFret: raw.barre_fret,
                barreFromString: Int(raw.barre_from_string),
                barreToString: Int(raw.barre_to_string),
                rootStringMask: raw.root_string_mask,
                lowestBassString: Int(raw.lowest_bass_string),
                primaryBassString: Int(raw.primary_bass_string),
                altBassString: Int(raw.alt_bass_string),
                difficulty: raw.difficulty,
                reentrantBassExact: raw.reentrant_bass_exact != 0,
                frets: frets,
                fingers: fingers,
                intervals: intervals
            )
        }
    }

    public static func allPatterns() -> [TonusPatternDef] {
        let count = tonus_theory_pattern_count()
        var out: [TonusPatternDef] = []
        out.reserveCapacity(count)
        for i in 0..<count {
            var info = TonusPatternInfo()
            guard tonus_theory_get_pattern(i, &info) == TONUS_OK else { continue }
            let idStr = withUnsafeBytes(of: info.id) { raw in
                let bytes = raw.prefix { $0 != 0 }
                return String(decoding: bytes, as: UTF8.self)
            }
            let titleStr = withUnsafeBytes(of: info.title) { raw in
                let bytes = raw.prefix { $0 != 0 }
                return String(decoding: bytes, as: UTF8.self)
            }
            let sc = Int(info.step_count)
            var actions = [UInt8](repeating: 0, count: 32)
            var accents = [UInt8](repeating: 0, count: 32)
            var fmasks = [UInt8](repeating: 0, count: 32)
            var targets = [UInt8](repeating: 0, count: 32)
            var roles = [UInt8](repeating: 0, count: 128)
            withUnsafeBytes(of: info.step_actions) { b in for j in 0..<32 { actions[j] = b[j] } }
            withUnsafeBytes(of: info.step_accents) { b in for j in 0..<32 { accents[j] = b[j] } }
            withUnsafeBytes(of: info.step_finger_masks) { b in for j in 0..<32 { fmasks[j] = b[j] } }
            withUnsafeBytes(of: info.step_targets) { b in for j in 0..<32 { targets[j] = b[j] } }
            withUnsafeBytes(of: info.step_roles) { b in for j in 0..<128 { roles[j] = b[j] } }
            let steps = (0..<min(sc, 32)).map { si in
                TonusPatternStepDef(
                    action: actions[si],
                    accent: accents[si],
                    fingerMask: fmasks[si],
                    targetMode: targets[si],
                    roles: Array(roles[si * 4 ..< si * 4 + 4])
                )
            }
            out.append(TonusPatternDef(
                index: info.index,
                id: idStr,
                title: titleStr.isEmpty ? idStr : titleStr,
                category: info.category,
                genre: info.genre,
                difficulty: info.difficulty,
                instrumentHint: info.instrument_hint,
                timeSigNum: info.time_sig_num,
                timeSigDen: info.time_sig_den,
                compound68: info.compound_6_8 != 0,
                bpmRef: info.bpm_ref,
                subdivision: info.subdivision,
                defaultBpm: info.default_bpm,
                swingBps: info.swing_bps,
                steps: steps
            ))
        }
        return out
    }

    public static func progressionsJSON() -> String {
        var outPtr: UnsafeMutablePointer<CChar>?
        var outLen = 0
        guard tonus_theory_progression_json(&outPtr, &outLen) == TONUS_OK, let ptr = outPtr else {
            return "{}"
        }
        defer { tonus_string_free(ptr, outLen) }
        return String(cString: ptr)
    }
}
