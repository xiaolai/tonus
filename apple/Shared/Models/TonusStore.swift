import Foundation
import Observation
import SwiftUI
import TonusCore
#if os(macOS)
import AppKit
#else
import UIKit
#endif

/// Thin `@Observable` shell adapter whose single backing store is `TonusKernelSnapshot`
/// owned by Rust `core/tonus-app` over the fixed 7-symbol `cabi-bytes` v1 ABI.
@MainActor
@Observable
public final class TonusStore {
    public static let defaultPresetId = "guitar-standard"; public static let tunerHintDismissedDefaultsKey = "tonus.tunerHintDismissed.v1"
    public static let micDeniedErrorMessage = "Microphone access denied — enable Tonus in System Settings > Privacy & Security > Microphone"
    public let kernel: TonusKernelClient; public let catalog = TonusCatalog(); public let audioEngine = TonusAudioEngine()
    private var snap: TonusKernelSnapshot

    // MARK: - Kernel-Backed Properties (1:1 over `TonusKernelSnapshot`)
    public var selectedTab: TonusTab {
        get { TonusTab(rawValue: snap.selectedTab) ?? .tuner }
        set { let old = selectedTab; snap.selectedTab = newValue.rawValue; guard old != newValue else { return }; if isSelfTesting { stopSelfTest() }; stopChordAudition(); if newValue != .rhythms { if trainerPlaying { stopTrainerPlayback() }; inspectedChordSlot = nil } }
    }
    public var lang: TonusLang { get { TonusLang.resolve(snap.lang) } set { snap.lang = newValue.rawValue } }
    public var theme: TonusThemeID { get { TonusThemeID(rawValue: snap.theme) ?? .emerald } set { snap.theme = newValue.rawValue } }
    public var headstockStyle: TonusHeadstockStyle { get { TonusHeadstockStyle(rawValue: snap.headstockStyle) ?? .acoustic } set { snap.headstockStyle = newValue.rawValue } }
    public var stringMaterial: TonusMaterialKind { get { snap.stringMaterial == "nylon" ? .nylon : .steel } set { snap.stringMaterial = newValue == .nylon ? "nylon" : "steel" } }
    public var leftHanded: Bool { get { snap.leftHanded } set { snap.leftHanded = newValue } }
    public var selectedPresetId: String { get { snap.selectedPresetId } set { snap.selectedPresetId = newValue } }
    public var selectedStringIndex: Int { get { snap.selectedStringIndex } set { snap.selectedStringIndex = newValue } }
    public var autoMode: Bool {
        get { snap.autoMode }
        set { let old = snap.autoMode; snap.autoMode = newValue; if old != newValue && !newValue && (capoDetectMode || capoEstimate != .empty) { clearCapoDetectState() } }
    }
    public var tunedStrings: Set<String> { get { Set(snap.tunedStrings) } set { snap.tunedStrings = Array(newValue) } }
    public var a4Hz: Double { get { snap.a4Hz } set { snap.a4Hz = newValue } }
    public var temperament: TonusTemperamentKind { get { TonusTemperamentKind(persistedValue: snap.temperament) ?? .equal } set { snap.temperament = newValue.persistedValue } }
    public var accidentalPref: TonusAccidentalKind { get { TonusAccidentalKind(persistedValue: snap.accidentalPref) ?? .auto } set { snap.accidentalPref = newValue.persistedValue } }
    public var toleranceCents: Double { get { snap.toleranceCents } set { snap.toleranceCents = newValue } }
    public var noiseGateRms: Double { get { snap.noiseGateRms } set { snap.noiseGateRms = newValue } }
    public var soundEnabled: Bool { get { snap.soundEnabled } set { snap.soundEnabled = newValue } }
    public var chimeBlankMs: UInt32 { get { snap.chimeBlankMs } set { snap.chimeBlankMs = newValue } }
    public var hapticsEnabled: Bool { get { snap.hapticsEnabled } set { snap.hapticsEnabled = newValue } }
    public var capoFret: UInt8 { get { snap.capoFret } set { snap.capoFret = newValue } }
    public var tunerCapoFret: UInt8 { get { snap.tunerCapoFret } set { snap.tunerCapoFret = newValue } }
    public var capoDetectMode: Bool { get { snap.capoDetectMode } set { snap.capoDetectMode = newValue } }
    public var capoEstimate: TonusCapoEstimateSnapshot { get { snap.capoEstimate.toSnapshot() } set { snap.capoEstimate = TonusKernelCapoJSON(from: newValue) } }
    public var fixtureShowCapoPopover: Bool { get { snap.fixtureShowCapoPopover } set { snap.fixtureShowCapoPopover = newValue } }
    public var fixtureBadge: String? { get { snap.fixtureBadge } set { snap.fixtureBadge = newValue } }
    public var bpm: Double { get { snap.bpm } set { snap.bpm = newValue } }
    public var timeSigNum: UInt8 { get { snap.timeSigNum } set { snap.timeSigNum = newValue } }
    public var timeSigDen: UInt8 { get { snap.timeSigDen } set { snap.timeSigDen = newValue } }
    public var compound68: Bool { get { snap.compound68 } set { snap.compound68 = newValue } }
    public var bpmReference: TonusBpmRef { get { TonusBpmRef(persistedValue: snap.bpmReference) ?? .quarter } set { snap.bpmReference = newValue.persistedValue } }
    public var subdivision: UInt8 { get { snap.subdivision } set { snap.subdivision = newValue } }
    public var metroVoice: TonusMetroVoice { get { TonusMetroVoice(rawValue: snap.metroVoice) ?? .wood } set { snap.metroVoice = newValue.rawValue } }
    public var swingBps: UInt16 { get { snap.swingBps } set { snap.swingBps = newValue } }
    public var accents: [UInt8] { get { snap.accents } set { snap.accents = newValue } }
    public var trainerEnabled: Bool { get { snap.trainerEnabled } set { snap.trainerEnabled = newValue } }
    public var trainerTargetBpm: Double { get { snap.trainerTargetBpm } set { snap.trainerTargetBpm = newValue } }
    public var trainerStepBpm: Double { get { snap.trainerStepBpm } set { snap.trainerStepBpm = newValue } }
    public var trainerBarsPerStep: UInt8 { get { snap.trainerBarsPerStep } set { snap.trainerBarsPerStep = newValue } }
    public var rhythmPresetId: String { get { snap.rhythmPresetId } set { snap.rhythmPresetId = newValue } }
    public var metroAdvancedEnabled: Bool { get { snap.metroAdvancedEnabled } set { snap.metroAdvancedEnabled = newValue } }
    public var beatWeights: [UInt8] { get { snap.beatWeights } set { snap.beatWeights = newValue } }
    public var beatSubdivisions: [UInt8] { get { snap.beatSubdivisions } set { snap.beatSubdivisions = newValue } }
    public var beatSubMasks: [UInt8] { get { snap.beatSubMasks } set { snap.beatSubMasks = newValue } }
    public var subAccentLevel: UInt8 { get { snap.subAccentLevel } set { snap.subAccentLevel = newValue } }
    public var polyEnabled: Bool { get { snap.polyEnabled } set { snap.polyEnabled = newValue } }
    public var polyPulses: UInt8 { get { snap.polyPulses } set { snap.polyPulses = newValue } }
    public var polySpanBeats: UInt8 { get { snap.polySpanBeats } set { snap.polySpanBeats = newValue } }
    public var polyVoice: UInt8 { get { snap.polyVoice } set { snap.polyVoice = newValue } }
    public var gapPlayBars: UInt8 { get { snap.gapPlayBars } set { snap.gapPlayBars = newValue } }
    public var gapMuteBars: UInt8 { get { snap.gapMuteBars } set { snap.gapMuteBars = newValue } }
    public var metroIsGapBar: Bool { get { snap.metroIsGapBar } set { snap.metroIsGapBar = newValue } }
    public var metroRunning: Bool { get { snap.metroRunning } set { snap.metroRunning = newValue } }
    public var metroBeatIndex: Int { get { snap.metroBeatIndex } set { snap.metroBeatIndex = newValue } }
    public var metroSubIndex: Int { get { snap.metroSubIndex } set { snap.metroSubIndex = newValue } }
    public var metroBarCount: UInt64 { get { snap.metroBarCount } set { snap.metroBarCount = newValue } }
    public var metroPhaseQ16: UInt16 { get { snap.metroPhaseQ16 } set { snap.metroPhaseQ16 = newValue } }
    public var metroVolume: Double { get { snap.metroVolume } set { snap.metroVolume = newValue } }
    public var practiceGuitarVolume: Double { get { snap.practiceGuitarVolume } set { snap.practiceGuitarVolume = newValue } }
    public private(set) var transportOwner: TonusTransportOwner { get { .init(kernelKey: snap.transportOwner) } set { snap.transportOwner = newValue.kernelKey } }
    public var micActive: Bool { get { snap.micActive } set { snap.micActive = newValue } }
    public var isSelfTesting: Bool { get { snap.isSelfTesting } set { snap.isSelfTesting = newValue } }
    public var isAuditioningChord: Bool { get { snap.isAuditioningChord } set { snap.isAuditioningChord = newValue } }
    public var lockBurstKey: Int { get { Int(snap.lockBurstKey) } set { snap.lockBurstKey = UInt64(max(0, newValue)) } }
    public var pegPulseStringId: String? { get { snap.pegPulseStringId } set { snap.pegPulseStringId = newValue } }
    public var pegPulseKey: Int { get { Int(snap.pegPulseKey) } set { snap.pegPulseKey = UInt64(max(0, newValue)) } }
    public var selectedInputId: String { get { snap.selectedInputId } set { snap.selectedInputId = newValue } }
    public var tunerHintDismissed: Bool { get { snap.tunerHintDismissed } set { snap.tunerHintDismissed = newValue } }
    public var chordLibCategory: ChordLibraryCategory { get { .init(kernelKey: snap.chordLibCategory) } set { snap.chordLibCategory = newValue.kernelKey } }
    public var chordSearchQuery: String { get { snap.chordSearchQuery } set { snap.chordSearchQuery = newValue } }
    public var starredChords: [String] { get { snap.starredChords } set { snap.starredChords = newValue } }
    public var chordInstrument: TonusChordInstrumentKind {
        get { switch snap.chordInstrument { case "ukulele_high_g": .ukuleleHighG; case "ukulele_low_g": .ukuleleLowG; default: .guitarStandard } }
        set { snap.chordInstrument = switch newValue { case .ukuleleHighG: "ukulele_high_g"; case .ukuleleLowG: "ukulele_low_g"; case .guitarStandard: "guitar_standard" } }
    }
    public var chordRootPC: UInt8 { get { snap.chordRootPc } set { snap.chordRootPc = newValue } }
    public var chordQuality: UInt8 { get { snap.chordQuality } set { snap.chordQuality = newValue } }
    public var chordSlashBassPC: Int8 { get { snap.chordSlashBassPc } set { snap.chordSlashBassPc = newValue } }
    public var chordVoicingIndex: Int { get { snap.chordVoicingIndex } set { snap.chordVoicingIndex = newValue } }
    public var selectedCapoVoicingId: String? { get { snap.selectedCapoVoicingId } set { snap.selectedCapoVoicingId = newValue } }
    public var chordDisplayMode: ChordDiagramDisplayMode { get { .init(kernelKey: snap.chordDisplayMode) } set { snap.chordDisplayMode = newValue.kernelKey } }
    public var selectedChordId: String { get { snap.selectedChordId } set { snap.selectedChordId = newValue } }
    public var trainerMode: TrainerStudioMode { get { .init(kernelKey: snap.trainerMode) } set { snap.trainerMode = newValue.kernelKey } }
    public var selectedPatternIndex: Int { get { snap.selectedPatternIndex } set { snap.selectedPatternIndex = newValue } }
    public var selectedProgressionId: String { get { snap.selectedProgressionId } set { snap.selectedProgressionId = newValue } }
    public var useProgressionLoop: Bool { get { snap.useProgressionLoop } set { snap.useProgressionLoop = newValue } }
    public var trainerKeyPC: UInt8 { get { snap.trainerKeyPc } set { snap.trainerKeyPc = newValue } }
    public var trainerBpm: Double { get { snap.trainerBpm } set { snap.trainerBpm = newValue } }
    public var trainerSpeedPct: Int { get { snap.trainerSpeedPct } set { snap.trainerSpeedPct = newValue } }
    public var trainerBeatsPerChord: Int { get { snap.trainerBeatsPerChord } set { snap.trainerBeatsPerChord = newValue } }
    public var trainerCountInBars: Int { get { snap.trainerCountInBars } set { snap.trainerCountInBars = newValue } }
    public var trainerClickMix: Int { get { snap.trainerClickMix } set { snap.trainerClickMix = newValue } }
    public var trainerSingleBarLoop: Bool { get { snap.trainerSingleBarLoop } set { snap.trainerSingleBarLoop = newValue } }
    public var trainerRampEnabled: Bool { get { snap.trainerRampEnabled } set { snap.trainerRampEnabled = newValue } }
    public var trainerRampTargetBpm: Double { get { snap.trainerRampTargetBpm } set { snap.trainerRampTargetBpm = newValue } }
    public var trainerRampStepBpm: Double { get { snap.trainerRampStepBpm } set { snap.trainerRampStepBpm = newValue } }
    public var trainerRampBarsPerStep: Int { get { snap.trainerRampBarsPerStep } set { snap.trainerRampBarsPerStep = newValue } }
    public var trainerMicCheckEnabled: Bool { get { snap.trainerMicCheckEnabled } set { snap.trainerMicCheckEnabled = newValue } }
    public var trainerCustomSlots: [(UInt8, UInt8)] { get { snap.trainerCustomSlots.map { ($0[0], $0[1]) } } set { snap.trainerCustomSlots = newValue.map { [$0.0, $0.1] } } }
    public var trainerPlaying: Bool { get { snap.trainerPlaying } set { snap.trainerPlaying = newValue } }; public var trainerPaused: Bool { get { snap.trainerPaused } set { snap.trainerPaused = newValue } }; public var inspectedChordSlot: Int? { get { snap.inspectedChordSlot } set { snap.inspectedChordSlot = newValue } }
    public var trainerFrame: TonusTrainerFrameSnapshot { get { snap.trainerFrame.toSnapshot() } set { snap.trainerFrame = TonusKernelTrainerFrameJSON(from: newValue) } }

    // MARK: - Shell-Local UI & Hardware Properties
    public var systemIsDark: Bool = TonusStore.detectSystemIsDark()
    public var presets: [TuningPresetModel] = []
    public var isEditingBpm = false; public var isChordSearchFocused = false; public var isSettingsWindowFocused = false
    public var metroPhaseUpdatedAt: TimeInterval = 0
    public var capoViewMode: CapoChordViewMode = .shape
    public var trainerPatternFilter = "all"
    public var trainerGenreFilter = -1
    public var activeChordVoicings: [TonusLibraryChordInfo] = []
    public var solvedVoicings: [TonusChordResult] = []
    public var libPatterns: [TonusPatternDef] = []; public var progressions: [ProgressionDefModel] = []; public var practicePresets: [PracticePresetModel] = []
    public var trainerProgress = TrainerProgressState(); public var selectedPracticeCapoVoicing: TonusLibraryChordInfo?; public var selectedPracticeCapoOpenMidis: [Int32]?
    public var trainerMicNotice: String?; public private(set) var trainerSessionStartedAt: Date?; public private(set) var lastLockedString: TuningStringDef?; public private(set) var lastLockedMidi: Int32?
    public private(set) var isDirectionPillSuppressed = false
    public var frame: TonusFrameSnapshot = .empty {
        didSet {
            let hp = !frame.micBlankActive && frame.signalState == .pitch && frame.frequencyHz > 0
            isDirectionPillSuppressed = directionPillState.update(hasSignal: hp, inTune: frame.inTune, cents: Double(frame.cents), toleranceCents: toleranceCents, matchedStringIndex: frame.matchedStringIndex)
            if hp && frame.inTune {
                if let p = currentPreset, frame.matchedStringIndex >= 0, Int(frame.matchedStringIndex) < p.strings.count, (autoMode || frame.matchedStringIndex == Int32(selectedStringIndex)) {
                    let s = p.strings[Int(frame.matchedStringIndex)]; lastLockedString = s; lastLockedMidi = effectiveMidi(for: s)
                } else if !autoMode, let s = resolvedTargetString() { lastLockedString = s; lastLockedMidi = effectiveMidi(for: s) }
                else if frame.detectedMidi > 0 { lastLockedString = nil; lastLockedMidi = frame.detectedMidi }
            } else if !frame.micBlankActive { lastLockedString = nil; lastLockedMidi = nil }
        }
    }
    public var trail: [PitchTrailSample] = []
    public var availableInputs: [AudioInputDeviceOption] = []
    public var audioErrorMessage: String?
    public var audioErrorNeedsMicSettings = false
    public var developerModeUnlocked = false
    public var debugModeEnabled = false
    public var debugInfo: TonusDebugSnapshot = .empty
    public var audioStreamInfo: TonusAudioStreamInfo = .empty
    public var debugSessionStatus: DebugSessionStatus = .idle
    public var sampleBankStatus: (steel: Bool, nylon: Bool) = (false, false)
    var pendingTrainerEligibleSeconds: Int { kernel.snapshot()?.pendingTrainerEligibleSeconds ?? 0 }

    private let stateFileURL: URL
    private let userDefaults: UserDefaults
    private let micAuthorizer: any TonusMicAuthorizing
    private let startAudioEngine: @Sendable (TonusRuntimeParams, TonusMetronomeParams, String?) throws -> Void
    private let startOutputAudioEngine: @Sendable (TonusRuntimeParams, TonusMetronomeParams) throws -> Void
    private let isAudioEngineRunning: @Sendable () -> Bool
    private let triggerPluckAction: @Sendable (Int32, TonusMaterialKind) -> Void
    private let triggerChordAction: @Sendable ([Int32], UInt8, Float, Float, TonusMaterialKind, Bool) -> Void
    private let pushTrainerConfigAction: @Sendable (TonusTrainerParams) -> Void
    private let updateMixAction: @Sendable (TonusMixParams) -> Void
    private let updateMetronomeAction: @Sendable (TonusMetronomeParams) -> Void
    private let metronomeTransportAction: @Sendable (TonusMetroCommand) -> Bool
    private let trainerTransportAction: @Sendable (UInt32) -> Bool
    private let capoSetDetectModeAction: @Sendable (Bool) -> Void
    private let capoResetAction: @Sendable () -> Void
    private let readCapoEstimateProvider: @Sendable () -> TonusCapoEstimateSnapshot
    private let stopAudioEngine: @Sendable () -> Void
    private let tapClock: @Sendable () -> Double
    private let nowProvider: @Sendable () -> Date
    @ObservationIgnored private var pollTask: Task<Void, Never>?; @ObservationIgnored private var micStartTask: Task<Void, Never>?; @ObservationIgnored private var selfTestTask: Task<Void, Never>?; @ObservationIgnored private var auditionTimerTask: Task<Void, Never>?
    private var micStartToken: UInt64 = 0
    private var capoTriggeredMicStart = false
    private var directionPillState = TunerDirectionPillState()

    public static func defaultStateFileURL() -> URL { (FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask).first ?? FileManager.default.temporaryDirectory).appendingPathComponent("Tonus", isDirectory: true).appendingPathComponent("state_v1.json") }
    public static func detectSystemIsDark() -> Bool {
        #if os(macOS)
        return NSApp?.effectiveAppearance.bestMatch(from: [.darkAqua, .aqua]) == .darkAqua
        #else
        return UITraitCollection.current.userInterfaceStyle != .light
        #endif
    }

    public init(
        micAuthorizer: any TonusMicAuthorizing = SystemMicAuthorizer(),
        inputDevicesProvider: (() -> [AudioInputDeviceOption])? = nil,
        startEngineHandler: (@Sendable (TonusRuntimeParams, TonusMetronomeParams, String?) throws -> Void)? = nil,
        startOutputEngineHandler: (@Sendable (TonusRuntimeParams, TonusMetronomeParams) throws -> Void)? = nil,
        isEngineRunningProvider: (@Sendable () -> Bool)? = nil,
        triggerPluckHandler: (@Sendable (Int32, TonusMaterialKind) -> Void)? = nil,
        triggerChordHandler: (@Sendable ([Int32], UInt8, Float, Float, TonusMaterialKind, Bool) -> Void)? = nil,
        pushTrainerConfigHandler: (@Sendable (TonusTrainerParams) -> Void)? = nil,
        updateMixHandler: (@Sendable (TonusMixParams) -> Void)? = nil,
        updateMetronomeHandler: (@Sendable (TonusMetronomeParams) -> Void)? = nil,
        metronomeTransportHandler: (@Sendable (TonusMetroCommand) -> Void)? = nil,
        metronomeTransportResultHandler: (@Sendable (TonusMetroCommand) -> Bool)? = nil,
        trainerTransportHandler: (@Sendable (UInt32) -> Void)? = nil,
        trainerTransportResultHandler: (@Sendable (UInt32) -> Bool)? = nil,
        capoSetDetectModeHandler: (@Sendable (Bool) -> Void)? = nil,
        capoResetHandler: (@Sendable () -> Void)? = nil,
        readCapoEstimateProvider: (@Sendable () -> TonusCapoEstimateSnapshot)? = nil,
        stopEngineHandler: (@Sendable () -> Void)? = nil,
        tapClock: (@Sendable () -> Double)? = nil,
        nowProvider: (@Sendable () -> Date)? = nil,
        stateFileURL: URL? = nil,
        userDefaults: UserDefaults = .standard
    ) {
        let url = stateFileURL ?? Self.defaultStateFileURL()
        self.stateFileURL = url; self.userDefaults = userDefaults; self.micAuthorizer = micAuthorizer
        let k = TonusKernelClient(persistedJSON: try? String(contentsOf: url, encoding: .utf8), tunerHintDismissed: userDefaults.bool(forKey: Self.tunerHintDismissedDefaultsKey))
        self.kernel = k; self.snap = k.snapshot()!; if let e = k.persistedLoadError { self.audioErrorMessage = e }
        self.tapClock = tapClock ?? { ProcessInfo.processInfo.systemUptime }
        self.nowProvider = nowProvider ?? { Date() }
        let e = self.audioEngine
        self.startAudioEngine = startEngineHandler ?? { try e.start(initialRuntime: $0, initialMetro: $1, inputDeviceId: $2) }
        self.startOutputAudioEngine = startOutputEngineHandler ?? { try e.startOutputOnly(initialRuntime: $0, initialMetro: $1) }
        self.isAudioEngineRunning = isEngineRunningProvider ?? { e.isRunning }
        self.triggerPluckAction = triggerPluckHandler ?? { e.triggerPluck(midi: $0, material: $1) }
        self.triggerChordAction = triggerChordHandler ?? { e.triggerChord(midis: $0, direction: $1, velocity: $2, spreadMs: $3, material: $4, dampPrev: $5) }
        self.pushTrainerConfigAction = pushTrainerConfigHandler ?? { e.configureTrainer($0) }
        self.updateMixAction = updateMixHandler ?? { e.updateMix($0) }
        self.updateMetronomeAction = updateMetronomeHandler ?? { e.updateMetronome($0) }
        if let h = metronomeTransportResultHandler { self.metronomeTransportAction = h } else if let l = metronomeTransportHandler { self.metronomeTransportAction = { l($0); return true } } else { self.metronomeTransportAction = { e.metronomeTransport($0) } }
        if let h = trainerTransportResultHandler { self.trainerTransportAction = h } else if let l = trainerTransportHandler { self.trainerTransportAction = { l($0); return true } } else { self.trainerTransportAction = { e.trainerTransport($0) } }
        self.capoSetDetectModeAction = capoSetDetectModeHandler ?? { e.setCapoDetectMode($0) }
        self.capoResetAction = capoResetHandler ?? { e.resetCapoDetector() }
        self.readCapoEstimateProvider = readCapoEstimateProvider ?? { e.readCapoEstimate() }
        self.stopAudioEngine = stopEngineHandler ?? { e.stop() }
        presets = TuningsSeedFile.loadBundled() + Self.loadCustomTunings(from: k)
        loadTrainerLibraries(); pullSnap(self.snap, syncFrame: false)
        updateMixAction(mixParams()); refreshAvailableInputs(inputDevicesProvider?()); recomputeChords()
        audioEngine.onConfigurationChange = { [weak self] in
            Task { @MainActor [weak self] in
                guard let self else { return }
                if !self.isAudioEngineRunning() { self.micActive = false; self.clearCapoDetectState(); if self.trainerPlaying { self.stopTrainerPlayback() }; self.metroRunning = false; self.transportOwner = .none; self.updatePollingState() }
                self.refreshAvailableInputs()
            }
        }
        applyLaunchArguments()
    }

    // MARK: - Kernel Sync & Effect Drain
    private func pushSnap() {
        var copy = snap; copy.frame = TonusKernelFrameJSON(from: frame); copy.trainerProgress = trainerProgress.kernelJSON
        kernel.syncSnapshot(copy, isEditingBpm: isEditingBpm)
    }
    private func pullSnap(_ s: TonusKernelSnapshot, syncFrame: Bool = true) {
        snap = s; if let ov = s.appearanceOverride { systemIsDark = ov }
        trainerProgress = TrainerProgressState(kernel: s.trainerProgress)
        if syncFrame {
            frame = s.frame.toSnapshot()
            if let lid = s.lastLockedStringId { lastLockedString = currentPreset?.strings.first { $0.id == lid } }
            if let lm = s.lastLockedMidi { lastLockedMidi = lm }
            trail = s.trail.map { PitchTrailSample(id: $0.id, cents: $0.cents, inTune: $0.inTune, timestamp: $0.timestamp) }
        }
    }
    internal func drainEffects() {
        for e in kernel.pollEffects() {
            switch e.kind {
            case "save_state": if !snap.fixtureLocked && kernel.persistedLoadError == nil && snap.persistedLoadError == nil { TonusKernelClient.saveStateJSON(e.json, to: stateFileURL) }
            case "sync_engine": audioEngine.updateRuntime(runtimeParams()); updateMixAction(mixParams()); audioEngine.updateMetronome(metroParams()); audioEngine.updateMetronomeAdvanced(metroAdvancedParams()); audioEngine.debugRecorder.updateContext(currentDebugContext())
            case "update_mix": if let g = e.guitarGain, let m = e.metroGain { updateMixAction(TonusMixParams(guitarGain: g, metroGain: m, chimeGain: e.chimeGain ?? 1.0)) }
            case "capo_set_detect_mode": capoSetDetectModeAction(e.enabled ?? false)
            case "capo_reset": capoResetAction()
            case "recompute_chords": recomputeChords()
            case "push_trainer_config": pushTrainerConfig()
            case "trigger_haptic": TonusAudioEngine.triggerInTuneHaptic()
            case "play_all_tuned_chime": if let m = e.midis, !m.isEmpty, ensureOutputAudioRunning() { triggerChordAction(m, 2, 0.42, 85.0, e.material == "nylon" ? .nylon : .steel, false) }
            case "stop_chord_audition": stopChordAudition(fadeMs: e.fadeMs ?? 22.0)
            case "start_mic": startMicForCapoIfNeeded()
            case "sync_mac_appearance":
                #if os(macOS)
                syncMacAppearance()
                #endif
            default: break
            }
        }
    }
    @discardableResult private func runKernel(_ cmd: String, _ payload: [String: Any] = [:], syncFrame: Bool = true) -> TonusKernelDispatchResult {
        pushSnap(); let res = kernel.dispatch(cmd, payload)
        if let s = kernel.snapshot() { pullSnap(s, syncFrame: syncFrame) }
        drainEffects(); return res
    }

    // MARK: - Presentation & Localization Helpers
    public var currentPreset: TuningPresetModel? { presets.first { $0.id == selectedPresetId } ?? presets.first { $0.id == Self.defaultPresetId } ?? presets.first }
    public var resolvedTheme: TonusThemeID { TonusThemeID.resolve(theme, systemIsDark: systemIsDark) }
    public var effectivePreferredColorScheme: ColorScheme? { snap.appearanceOverride.map { $0 ? .dark : .light } ?? theme.preferredColorScheme }
    public var palette: TonusPalette { resolvedTheme.palette }
    public var usesSystemAccent: Bool { theme == .auto }
    public var uiTint: Color? { usesSystemAccent ? nil : palette.accentBright }
    public var isAllTuned: Bool { guard let p = currentPreset, !p.strings.isEmpty else { return false }; return p.strings.allSatisfy { tunedStrings.contains($0.id) } }
    public var isPollingActive: Bool { pollTask != nil && !(pollTask?.isCancelled ?? true) }
    private var hasLivePitchSignal: Bool { (micActive || isSelfTesting || snap.fixtureLocked) && !frame.micBlankActive && frame.signalState == .pitch && frame.frequencyHz > 0 }
    public var shouldShowTunerHint: Bool { !tunerHintDismissed && !micActive && !isSelfTesting && !hasLivePitchSignal }
    public var appName: String { catalog.appName(lang) }
    public func t(_ s: String, _ k: String, fallback: String) -> String { catalog.t(lang, s, k, fallback: fallback) }
    public func updateSystemColorScheme(isDark: Bool) { if let ov = snap.appearanceOverride { systemIsDark = ov } else if effectivePreferredColorScheme == nil { systemIsDark = isDark } }
    #if os(macOS)
    public func syncMacAppearance() {
        guard let app = NSApp else { return }
        let desired = effectivePreferredColorScheme.map { NSAppearance(named: $0 == .dark ? .darkAqua : .aqua) } ?? nil
        if app.appearance?.name != desired?.name { app.appearance = desired }
    }
    #endif
    public func dismissAudioError() { audioErrorMessage = nil; audioErrorNeedsMicSettings = false }
    public func dismissTunerHint() { tunerHintDismissed = true; kernel.dispatch("dismiss_tuner_hint"); if !snap.fixtureLocked { userDefaults.set(true, forKey: Self.tunerHintDismissedDefaultsKey) } }
    public func chordQualityTitle(_ q: UInt8) -> String { catalog.chordQualityTitle(lang, q) }
    public func genreTitle(_ g: UInt8) -> String { catalog.genreTitle(lang, g) }
    public func genreFilterTitle(_ c: Int) -> String { catalog.genreFilterTitle(lang, c) }
    public func difficultyLabel(_ d: UInt8) -> String { catalog.difficultyLabel(lang, d) }
    public func presetStepTitle(_ step: PracticePresetStepModel) -> String { t("presetSteps", step.id, fallback: step.title) }
    public func presetStepTitle(id: String, fallback: String) -> String { t("presetSteps", id, fallback: fallback) }
    public func patternDisplayTitle(_ p: TonusPatternDef) -> String { t("patterns", p.id, fallback: TonusChordText.patternDisplayTitle(p)) }
    public func progressionDisplayName(_ prog: ProgressionDefModel) -> String { t("progressions", prog.id, fallback: prog.name) }
    public func presetDisplayName(_ preset: PracticePresetModel) -> String { t("presets", preset.id, fallback: preset.name) }
    public func voicingStyleLabel(_ s: TonusVoicingStyleKind) -> String { catalog.voicingStyleLabel(lang, s) }
    public func capoBadgeTexts(for results: [TonusChordResult]) -> [String] {
        TonusChordText.localizedCapoBadges(for: results, capoFret: capoFret) { self.t($0, $1, fallback: $2) }
    }
    public func loadTrainerLibraries() { let b = TonusChordText.loadBundled(); libPatterns = b.patterns; progressions = b.progressions; practicePresets = b.presets }
    public func saveState() {
        guard !snap.fixtureLocked && kernel.persistedLoadError == nil && snap.persistedLoadError == nil else { return }; pushSnap()
        if let json = kernel.dispatchStringValue("export_persisted_json", key: "json") { TonusKernelClient.saveStateJSON(json, to: stateFileURL) }
    }
    public func syncEngine() { audioEngine.updateRuntime(runtimeParams()); updateMixAction(mixParams()); audioEngine.updateMetronome(metroParams()); audioEngine.updateMetronomeAdvanced(metroAdvancedParams()); audioEngine.debugRecorder.updateContext(currentDebugContext()); saveState() }

    // MARK: - Seam 1: Capo FSM
    public func effectiveMidi(for str: TuningStringDef) -> Int32 { str.midi + Int32(tunerCapoFret > 0 ? tunerCapoFret : ((capoDetectMode && capoEstimate.state == .detected) ? capoEstimate.estimatedCapo : 0)) }
    public func setCapoFret(_ fret: UInt8) { selectedPracticeCapoVoicing = nil; selectedPracticeCapoOpenMidis = nil; runKernel("set_capo_fret", ["fret": Int(fret)]) }
    public func applyTunerCapo(_ k: UInt8, syncChords: Bool = true) { if syncChords { selectedPracticeCapoVoicing = nil; selectedPracticeCapoOpenMidis = nil }; runKernel("apply_tuner_capo", ["fret": Int(k), "sync_chords": syncChords]) }
    private func clearCapoDetectState() {
        capoDetectMode = false
        if capoTriggeredMicStart { micStartToken &+= 1; micStartTask?.cancel(); micStartTask = nil; capoTriggeredMicStart = false }
        capoEstimate = .empty; capoSetDetectModeAction(false); kernel.dispatch("set_capo_detect_mode", ["enabled": false])
    }
    private func rearmCapoDetectorAfterEngineStart() { if capoDetectMode && autoMode && tunerCapoFret == 0 { capoSetDetectModeAction(true) } else { capoResetAction() } }
    private func startMicForCapoIfNeeded() {
        guard !micActive && !snap.fixtureLocked && micStartTask == nil else { return }
        micStartToken &+= 1; let token = micStartToken; capoTriggeredMicStart = true
        micStartTask = Task { @MainActor [weak self] in
            guard let self else { return }
            defer { if self.micStartToken == token { self.micStartTask = nil; self.capoTriggeredMicStart = false } }
            guard !Task.isCancelled && self.capoDetectMode else { return }
            let ok = await self.startMic(); guard !Task.isCancelled else { return }
            if !ok && !self.snap.fixtureLocked { self.capoDetectMode = false; self.capoEstimate = .empty; self.capoSetDetectModeAction(false) }
            else if ok && self.capoDetectMode && self.autoMode && self.tunerCapoFret == 0 { self.capoSetDetectModeAction(true) }
        }
    }
    public func setCapoDetectMode(_ enabled: Bool) { if enabled { runKernel("set_capo_detect_mode", ["enabled": true]) } else { clearCapoDetectState() } }
    public func applyPolledCapoEstimate(_ est: TonusCapoEstimateSnapshot) { pushSnap(); kernel.dispatchCapoEstimate(est); if let s = kernel.snapshot() { snap.capoEstimate = s.capoEstimate } }
    public func capoMaskStringNames(_ mask: UInt16) -> String { pushSnap(); return kernel.dispatchStringValue("capo_mask_string_names", ["mask": Int(mask)], key: "text") ?? "" }
    public func activeTuningSummaryText() -> String { pushSnap(); return kernel.snapshot()?.activeTuningSummaryText ?? "" }

    // MARK: - Seam 2: Tuner Lock & Reference
    public func resetTunedStrings() { runKernel("reset_tuned_strings") }
    public func setNoiseGateRms(_ value: Double) { runKernel("set_noise_gate_rms", ["rms": value]) }
    public func targetFrequencyHz(midi: Int32) -> Double { pushSnap(); return kernel.dispatchValue("target_frequency_hz", ["midi": Int(midi)], key: "hz") ?? 440.0 }
    public func resolvedTargetString() -> TuningStringDef? {
        guard let p = currentPreset, !p.strings.isEmpty else { return nil }
        if autoMode && hasLivePitchSignal && frame.matchedStringIndex >= 0 && Int(frame.matchedStringIndex) < p.strings.count { return p.strings[Int(frame.matchedStringIndex)] }
        return p.strings[min(max(0, selectedStringIndex), p.strings.count - 1)]
    }
    public func menuBarPitchSummary() -> MenuBarPitchSummary {
        pushSnap(); let v = kernel.dispatchMenuBarPitchSummary()
        return MenuBarPitchSummary(noteLabel: v.note, cents: v.cents, centsLabel: v.centsLabel, centsNorm: v.centsNorm, hzLabel: v.hzLabel, hasSignal: v.hasSignal, inTune: v.inTune)
    }
    public func runtimeParams() -> TonusRuntimeParams {
        let midis = currentPreset?.strings.map { $0.midi + Int32(tunerCapoFret) } ?? chordInstrument.openMidis.map { $0 + Int32(tunerCapoFret) }
        return snap.runtimeParams(stringMidis: midis, instrument: currentPreset?.instrumentKind ?? .guitar, routeIsSpeaker: TonusAudioEngine.currentRouteIsSpeaker())
    }
    public func selectPreset(_ preset: TuningPresetModel) { let prev = chordInstrument; runKernel("select_preset", ["preset_id": preset.id]); if chordInstrument != prev { selectedPracticeCapoVoicing = nil; selectedPracticeCapoOpenMidis = nil } }
    public func playReferenceTone(midi: Int32? = nil) { guard let t = midi ?? resolvedTargetString().map({ effectiveMidi(for: $0) }), ensureOutputAudioRunning() else { return }; sampleBankStatus = audioEngine.sampleBankStatus; triggerPluckAction(t, stringMaterial) }
    public func pluckString(_ str: TuningStringDef, index: Int) { if isSelfTesting { stopSelfTest() }; selectedStringIndex = index; autoMode = false; pegPulseStringId = str.id; pegPulseKey += 1; syncEngine(); playReferenceTone(midi: effectiveMidi(for: str)) }
    public func spelledNoteName(for midi: Int32) -> String { TonusTheoryAPI.spellNote(midi: midi, keySignatureFifths: 0, accidentalPref: accidentalPref, tuningIsFlat: currentPreset?.isFlatTuning ?? false) }
    public func playAllTunedChime() { guard let p = currentPreset, !p.strings.isEmpty, ensureOutputAudioRunning() else { return }; let m = Array(p.strings.map { effectiveMidi(for: $0) }.sorted().prefix(12)); if !m.isEmpty { triggerChordAction(m, 2, 0.42, 85.0, stringMaterial, false) } }

    // MARK: - Seam 3: Transport, Metronome & Mix
    public var isCompoundDottedQuarter: Bool { snap.isCompoundDottedQuarter() }
    public var effectiveSubdivision: UInt8 { isCompoundDottedQuarter ? 3 : min(4, max(1, subdivision)) }
    public var isSwingEnabled: Bool { !isCompoundDottedQuarter && (effectiveSubdivision == 2 || effectiveSubdivision == 4) }
    public var activeMetroBeatCount: Int { snap.activeMetroBeatCount() }
    public func accentSlot(forBeatIndex idx: Int) -> Int { isCompoundDottedQuarter ? idx * 3 : idx }
    public var metroPatternBadgeText: String { pushSnap(); return kernel.snapshot()?.metroPatternBadgeText ?? "\(timeSigNum)/\(timeSigDen)" }
    public func metroParams() -> TonusMetronomeParams { snap.metroParams() }
    public func metroAdvancedParams() -> TonusMetronomeAdvancedParams { snap.metroAdvancedParams() }
    public func mixParams() -> TonusMixParams { snap.mixParams() }
    public func ensureAdvancedBeatArrays(count: Int? = nil) {
        let r = snap.ensureAdvancedBeatArrays(count: count)
        beatWeights = r.weights; beatSubdivisions = r.subs; beatSubMasks = r.masks; accents = r.accents
    }
    public func applyMetroPreset(_ preset: TonusMetroPreset) { runKernel("apply_metro_preset", ["preset_id": preset.id]) }
    public func setBeatSubdivision(at index: Int, value: UInt8) { runKernel("set_beat_subdivision", ["index": index, "value": Int(value)]) }
    public func toggleBeatSubSlot(beatIndex: Int, slotIndex: Int) { runKernel("toggle_beat_sub_slot", ["beat_index": beatIndex, "slot_index": slotIndex]) }
    public func setMetroStandardSignature(num: UInt8, den: UInt8) { runKernel("set_metro_standard_signature", ["num": Int(num), "den": Int(den)]) }
    public func cycleAccent(atBeatIndex idx: Int) { runKernel("cycle_accent", ["beat_index": idx]) }
    public func tapTempo() { runKernel("tap_tempo", ["now_s": tapClock()]) }
    public func setMetroVolume(_ value: Double, persist: Bool = true) { runKernel("set_metro_volume", ["value": value, "persist": persist]) }
    public func setPracticeGuitarVolume(_ value: Double, persist: Bool = true) { runKernel("set_practice_guitar_volume", ["value": value, "persist": persist]) }
    public func toggleMetroMute() { runKernel("toggle_metro_mute") }
    public func toggleGuitarMute() { runKernel("toggle_guitar_mute") }
    public func applyPolledMetronomeBpm(milli: UInt32) { pushSnap(); kernel.dispatch("apply_polled_metro_bpm", ["milli": Int(milli)]); if let s = kernel.snapshot() { snap.bpm = s.bpm } }
    public func startMetronome() {
        if trainerPlaying && !stopTrainerPlayback() { return }; if isAuditioningChord { stopChordAudition() }
        guard ensureOutputAudioRunning() else { metroRunning = false; if transportOwner == .metronome { transportOwner = .none }; updatePollingState(); return }
        dismissAudioError(); metroRunning = true; transportOwner = .metronome; updateMetronomeAction(metroParams()); audioEngine.updateMetronomeAdvanced(metroAdvancedParams())
        if !metronomeTransportAction(.start) { metroRunning = false; if transportOwner == .metronome { transportOwner = .none }; audioErrorNeedsMicSettings = false; audioErrorMessage = audioEngine.lastError ?? "Failed to start metronome" }
        updatePollingState()
    }
    @discardableResult public func stopMetronome() -> Bool {
        guard metronomeTransportAction(.stop) || !isAudioEngineRunning() else { audioErrorNeedsMicSettings = false; audioErrorMessage = audioEngine.lastError ?? "Failed to stop metronome"; return false }
        metroRunning = false; if transportOwner == .metronome { transportOwner = .none }; updatePollingState(); return true
    }
    public func toggleMetronome() { if metroRunning { stopMetronome() } else { startMetronome() } }
    @discardableResult public func resetMetronome() -> Bool {
        guard metronomeTransportAction(.reset) || !isAudioEngineRunning() else { audioErrorNeedsMicSettings = false; audioErrorMessage = audioEngine.lastError ?? "Failed to reset metronome"; return false }
        metroRunning = false; metroBeatIndex = 0; metroSubIndex = 0; metroBarCount = 1; metroPhaseQ16 = 0; metroIsGapBar = false; metroPhaseUpdatedAt = tapClock()
        if transportOwner == .metronome { transportOwner = .none }; updatePollingState(); return true
    }
    public var canHandleTapTempoShortcut: Bool { selectedTab == .metronome && !isEditingBpm }
    public var canHandleSpaceShortcut: Bool {
        if isSettingsWindowFocused { return false }
        #if os(macOS)
        if NSApp?.keyWindow?.isSheet == true { return false }
        #endif
        return switch selectedTab { case .metronome, .rhythms: true; case .chords: !isChordSearchFocused && (isAuditioningChord || activeHeroVoicing != nil); case .tuner, .settings: false }
    }
    public var spaceShortcutTitle: String {
        switch selectedTab {
        case .metronome: t("nav", metroRunning ? "stopMetronome" : "startMetronome", fallback: metroRunning ? "Stop Metronome" : "Start Metronome")
        case .rhythms: trainerMode == .demo ? (trainerPlaying ? (trainerPaused ? t("practice", "resume", fallback: "Resume") : t("practice", "pause", fallback: "Pause")) : t("nav", "startPractice", fallback: "Start Practice")) : t("nav", trainerPlaying ? "stopPractice" : "startPractice", fallback: trainerPlaying ? "Stop Practice" : "Start Practice")
        case .chords: t("nav", isAuditioningChord ? "stopChord" : "playChord", fallback: isAuditioningChord ? "Stop Chord" : "Play Chord")
        case .tuner, .settings: t("nav", "playStop", fallback: "Play / Stop")
        }
    }
    @discardableResult public func handleSpaceShortcut() -> Bool {
        if selectedTab == .metronome { toggleMetronome(); return true }; if selectedTab == .rhythms { toggleTrainerPlayback(); return true }
        guard selectedTab == .chords else { return false }
        if isAuditioningChord { stopChordAudition(); return true }
        guard let v = activeHeroVoicing else { return false }
        auditionVoicing(v, direction: 0, spreadMs: 18, capoOffset: Int32(capoFret), openMidisOverride: selectedCapoHeroVoicing != nil ? activeCapoSolverOpenMidis : nil); return true
    }

    // MARK: - Seam 4: Chords & Trainer
    public var useFlatsForDisplay: Bool { accidentalPref == .flats || (accidentalPref == .auto && (currentPreset?.isFlatTuning ?? false)) }
    public var selectedLibraryVoicing: TonusLibraryChordInfo? { activeChordVoicings.isEmpty ? nil : activeChordVoicings[min(max(0, chordVoicingIndex), activeChordVoicings.count - 1)] }
    public var selectedCapoHeroVoicing: TonusLibraryChordInfo? {
        guard capoFret > 0, let id = selectedCapoVoicingId, let r = solvedVoicings.first(where: { $0.id == id }) else { return nil }
        return TonusChordText.capoSynthVoicing(from: r, instrument: chordInstrument, rootPC: chordRootPC, quality: chordQuality, capoFret: capoFret, openMidis: activeCapoSolverOpenMidis)
    }
    public var activeHeroVoicing: TonusLibraryChordInfo? { selectedCapoHeroVoicing ?? selectedLibraryVoicing }
    public var activeLibPattern: TonusPatternDef? { libPatterns.isEmpty ? nil : libPatterns[min(max(0, selectedPatternIndex), libPatterns.count - 1)] }
    public var activeCapoSolverOpenMidis: [Int32] {
        guard let p = currentPreset, (chordInstrument.isUkulele ? p.id == chordInstrument.presetId : (p.instrument == "guitar" && !p.pairedCourses)), p.stringCount == chordInstrument.openMidis.count else { return chordInstrument.openMidis }
        let m = p.strings.map(\.midi).filter { $0 > 0 }; return m.count == chordInstrument.openMidis.count ? m : chordInstrument.openMidis
    }
    public var capoSolverTuningLabel: String? {
        guard let p = currentPreset, (chordInstrument.isUkulele ? p.id == chordInstrument.presetId : (p.instrument == "guitar" && !p.pairedCourses)), p.stringCount == chordInstrument.openMidis.count, p.id != chordInstrument.presetId else { return nil }; return p.shortName
    }
    public func practiceChordDisplayLabel(rootPC: UInt8, quality: UInt8, bassPC: Int8, capoFret: UInt8, flats: Bool) -> String {
        TonusChordText.practiceChordLabel(rootPC: rootPC, quality: quality, bassPC: bassPC, capoFret: capoFret, flats: flats, format: t("practice", "capoSoundingFormat", fallback: "%@ · Capo %d (%@)"))
    }
    public func recomputeChords() {
        activeChordVoicings = TonusTheoryAPI.queryChords(instrument: chordInstrument, rootPC: chordRootPC, quality: chordQuality, bassPC: chordSlashBassPC, maxOut: 12)
        if chordVoicingIndex >= activeChordVoicings.count { chordVoicingIndex = 0 }
        solvedVoicings = TonusKernelSnapshot.solveChordsFiltered(rootPC: chordRootPC, quality: chordQuality, capoFret: capoFret, bassPC: chordSlashBassPC, openMidis: activeCapoSolverOpenMidis)
        if let id = selectedCapoVoicingId, !solvedVoicings.contains(where: { $0.id == id }) { selectedCapoVoicingId = nil }
    }
    public func selectChordInstrument(_ inst: TonusChordInstrumentKind) {
        let changed = inst != chordInstrument; stopChordAudition(); if changed && trainerPaused { stopTrainerPlayback() }; chordInstrument = inst; chordVoicingIndex = 0; selectedCapoVoicingId = nil; selectedPracticeCapoVoicing = nil; selectedPracticeCapoOpenMidis = nil; if changed { inspectedChordSlot = nil }; stringMaterial = inst.defaultMaterial
        let tid: String? = switch inst { case .ukuleleHighG: "ukulele-standard"; case .ukuleleLowG: "ukulele-low-g"; case .guitarStandard: (currentPreset?.shouldSyncChordInstrument == true && currentPreset?.instrument == "guitar") ? nil : "guitar-standard" }
        if let tid, tid != selectedPresetId, presets.contains(where: { $0.id == tid }) { selectedPresetId = tid; selectedStringIndex = 0; autoMode = true; tunerCapoFret = 0; capoDetectMode = false; capoEstimate = .empty; capoSetDetectModeAction(false); capoResetAction(); tunedStrings.removeAll() }
        audioEngine.updateRuntime(runtimeParams()); recomputeChords(); if chordLibCategory == .slash && activeChordVoicings.isEmpty { selectChordRoot(chordRootPC) }; if trainerPlaying { pushTrainerConfig() }; saveState()
    }
    public func selectPattern(_ pattern: TonusPatternDef) {
        let wp = trainerPlaying && !trainerPaused, now = nowProvider(); if wp { pushSnap(); kernel.dispatch("flush_trainer_segment", ["now_s": now.timeIntervalSince1970]) }
        selectedPatternIndex = Int(pattern.index); trainerBpm = Double(pattern.defaultBpm)
        defer { if wp && trainerPlaying && !trainerPaused { beginTrainerSegment(now: now, includeCountIn: false) } }
        if pattern.instrumentHint == 2 { if pattern.id == "pick-uke-lowg-travis" && chordInstrument != .ukuleleLowG { selectChordInstrument(.ukuleleLowG); return } else if !chordInstrument.isUkulele { selectChordInstrument(.ukuleleHighG); return } }
        if trainerPlaying { pushTrainerConfig() }
    }
    public func selectChordRoot(_ rootPC: UInt8) {
        let r = rootPC % 12
        if chordLibCategory == .slash, let hit = TonusKernelClient.findSlashChord(instrument: chordInstrument, newRoot: r, prevRoot: chordRootPC, quality: chordQuality, prevBass: chordSlashBassPC, slashDegrees: TonusChordText.slashDegrees) {
            selectLibraryChord(rootPC: r, quality: hit.quality, bassPC: hit.bass); return
        }
        selectLibraryChord(rootPC: r, quality: chordQuality, bassPC: -1)
    }
    public func isChordStarred(rootPC: UInt8, quality: UInt8, bassPC: Int8 = -1) -> Bool { starredChords.contains(TonusChordText.chordKey(rootPC: rootPC, quality: quality, bassPC: bassPC)) }
    public func toggleStarredChord(rootPC: UInt8, quality: UInt8, bassPC: Int8 = -1) { runKernel("toggle_starred_chord", ["root_pc": Int(rootPC), "quality": Int(quality), "bass_pc": Int(bassPC)]) }
    public func starredChordItems() -> [(key: String, rootPC: UInt8, quality: UInt8, bassPC: Int8, symbol: String, voicing: TonusLibraryChordInfo)] {
        TonusChordText.starredItems(keys: starredChords, instrument: chordInstrument, flats: useFlatsForDisplay)
    }
    public func selectLibraryChord(rootPC: UInt8, quality: UInt8, bassPC: Int8 = -1) {
        stopChordAudition(); chordRootPC = rootPC % 12; chordQuality = quality; chordSlashBassPC = bassPC; chordVoicingIndex = 0; selectedCapoVoicingId = nil; selectedPracticeCapoVoicing = nil; selectedPracticeCapoOpenMidis = nil
        selectedChordId = TonusChordText.chordSymbol(rootPC: chordRootPC, quality: chordQuality, bassPC: bassPC, flats: useFlatsForDisplay); recomputeChords()
    }
    public func trainerSlotDisplays() -> [TrainerSlotDisplay] {
        TonusChordText.buildTrainerSlots(mode: trainerMode, useProgressionLoop: useProgressionLoop, practiceCapoVoicing: selectedPracticeCapoVoicing, selectedLibraryVoicing: selectedLibraryVoicing, instrument: chordInstrument, rootPC: chordRootPC, quality: chordQuality, customSlots: trainerCustomSlots, progressions: progressions, selectedProgressionId: selectedProgressionId, trainerKeyPC: trainerKeyPC, flats: useFlatsForDisplay)
    }
    public func buildTrainerParams() -> TonusTrainerParams {
        let sg = trainerMode == .patternDrill || (!useProgressionLoop && trainerMode == .demo)
        let slots = trainerSlotDisplays().map { TonusTrainerSlotParams(voicing: $0.voicing, openMidisOverride: sg ? selectedPracticeCapoOpenMidis : nil, capoOffset: sg ? Int32(capoFret) : 0, beats: (trainerMode == .demo && useProgressionLoop) ? $0.beats : 0) }
        return snap.buildTrainerParams(slots: slots, instrument: chordInstrument, patternSwingBps: activeLibPattern?.swingBps)
    }
    public func pushTrainerConfig() { pushTrainerConfigAction(buildTrainerParams()) }
    public func setTrainerBeatsPerChord(_ beats: Int) { runKernel("set_trainer_beats_per_chord", ["beats": beats]) }
    public func setTrainerRampEnabled(_ enabled: Bool) { trainerRampEnabled = enabled; if trainerPlaying { pushTrainerConfig() } }
    public func setTrainerRampTargetBpm(_ bpm: Double) { trainerRampTargetBpm = max(40, min(220, bpm)); if trainerPlaying { pushTrainerConfig() } }
    public func setTrainerStepBpm(_ value: Double) { runKernel("set_trainer_ramp_step_bpm", ["bpm": value]) }
    public func setTrainerBarsPerStep(_ value: Int) { runKernel("set_trainer_ramp_bars_per_step", ["bars": value]) }
    public func updateTrainerCustomSlot(at i: Int, rootPC r: UInt8, quality q: UInt8) { runKernel("update_trainer_custom_slot", ["index": i, "root_pc": Int(r), "quality": Int(q)]) }
    public func addTrainerCustomSlot(rootPC r: UInt8 = 0, quality q: UInt8 = 0) { runKernel("add_trainer_custom_slot", ["root_pc": Int(r), "quality": Int(q)]) }
    public func removeTrainerCustomSlot(at i: Int) { runKernel("remove_trainer_custom_slot", ["index": i]) }
    public func loadProgressionIntoTrainerCustomSlots(_ p: ProgressionDefModel) { let m = p.chords.prefix(4).map { ((trainerKeyPC + $0.semiOffset) % 12, $0.quality) }; if m.count >= 2 { trainerCustomSlots = Array(m); if trainerPlaying { pushTrainerConfig() } } }
    public func loadStarredChordsIntoTrainerCustomSlots() { runKernel("load_starred_into_custom_slots") }
    public func setTrainerMicCheckEnabled(_ enabled: Bool) {
        trainerMicNotice = nil
        if enabled && trainerPlaying && !micActive {
            Task { @MainActor [weak self] in guard let self else { return }; let ok = await self.startMic(); guard self.trainerPlaying else { return }; self.trainerMicCheckEnabled = ok; if !ok { self.trainerMicNotice = self.t("practice", "micUnavailable", fallback: "Microphone unavailable — audio demo still works") }; self.pushTrainerConfig() }; return
        }
        trainerMicCheckEnabled = enabled; if trainerPlaying { pushTrainerConfig() }
    }
    public func openChordInPractice(_ v: TonusLibraryChordInfo, capoFret explicitCapo: UInt8? = nil, openMidisOverride: [Int32]? = nil) {
        chordRootPC = v.rootPC; chordQuality = v.quality; chordSlashBassPC = v.bassPC; capoFret = min(12, explicitCapo ?? capoFret)
        selectedChordId = TonusChordText.chordSymbol(rootPC: chordRootPC, quality: chordQuality, bassPC: chordSlashBassPC, flats: useFlatsForDisplay); recomputeChords()
        if let idx = activeChordVoicings.firstIndex(where: { $0.id == v.id }) { chordVoicingIndex = idx; selectedPracticeCapoVoicing = nil; selectedPracticeCapoOpenMidis = nil } else { selectedPracticeCapoVoicing = v; selectedPracticeCapoOpenMidis = openMidisOverride ?? activeCapoSolverOpenMidis }
        useProgressionLoop = false; trainerMode = .demo; selectedTab = .rhythms
    }
    public func loadStarterDrillStep(preset: PracticePresetModel, step: PracticePresetStepModel) {
        if trainerPlaying { stopTrainerPlayback() }; selectChordInstrument(TonusChordInstrumentKind.from(presetId: preset.instrumentPresetId))
        trainerCustomSlots = step.chords.map { ($0.rootPC, $0.quality) }; trainerBeatsPerChord = step.beatsPerChord; trainerBpm = Double(step.startBpm); trainerRampEnabled = true; trainerRampTargetBpm = Double(step.targetBpm)
        if let idx = libPatterns.firstIndex(where: { $0.id == step.patternId }) { selectedPatternIndex = idx }; trainerMode = .chordDrill; selectedTab = .rhythms
    }
    private func beginTrainerSegment(now: Date, includeCountIn: Bool) { trainerSessionStartedAt = now; pushSnap(); kernel.dispatch("begin_trainer_segment", ["now_s": now.timeIntervalSince1970, "include_count_in": includeCountIn]) }
    func observeLiveTrainerFrame(_ tf: TonusTrainerFrameSnapshot, now: Date) { guard trainerPlaying, !trainerPaused, tf.playing, !tf.paused else { return }; trainerFrame = tf; pushSnap(); kernel.dispatchTrainerFrame(tf, nowS: now.timeIntervalSince1970) } // Keep live slot so same-tick polls cannot push back the previous chord.
    public func setInspectedChordSlot(_ slot: Int?) { runKernel("set_inspected_chord_slot", slot.map { ["slot": $0] } ?? [:]) }
    @discardableResult public func pauseTrainerPlayback() -> Bool { guard trainerPlaying && !trainerPaused else { return true }; guard trainerTransportAction(3) || !isAudioEngineRunning() else { audioErrorNeedsMicSettings = false; audioErrorMessage = audioEngine.lastError ?? t("practice", "playbackError", fallback: "Playback failed. Please try again."); return false }; runKernel("pause_trainer", ["now_s": nowProvider().timeIntervalSince1970]); updatePollingState(); return true }
    @discardableResult public func resumeTrainerPlayback() -> Bool { guard trainerPlaying && trainerPaused else { return true }; if isAuditioningChord { stopChordAudition() }; guard ensureOutputAudioRunning() else { return false }; guard trainerTransportAction(4) else { audioErrorNeedsMicSettings = false; audioErrorMessage = audioEngine.lastError ?? t("practice", "playbackError", fallback: "Playback failed. Please try again."); return false }; runKernel("resume_trainer", ["now_s": nowProvider().timeIntervalSince1970]); updatePollingState(); return true }
    public func previewTrainerChordSlot(_ index: Int, slot: TrainerSlotDisplay, capoFret: UInt8 = 0) { if trainerPlaying && !trainerPaused && !pauseTrainerPlayback() { return }; setInspectedChordSlot(index); auditionVoicing(slot.voicing, direction: 0, spreadMs: 18, capoOffset: Int32(capoFret), openMidisOverride: useProgressionLoop ? nil : selectedPracticeCapoOpenMidis) }
    public func toggleTrainerPlayback() {
        if trainerPlaying { if trainerMode == .demo { if trainerPaused { _ = resumeTrainerPlayback() } else { _ = pauseTrainerPlayback() } } else { stopTrainerPlayback() }; return }; trainerMicNotice = nil
        let go: @MainActor () -> Void = {
            if self.isAuditioningChord { self.stopChordAudition() }; if self.metroRunning && !self.stopMetronome() { return }
            self.transportOwner = .trainer; self.trainerPaused = false; self.inspectedChordSlot = nil; self.updateMixAction(self.mixParams()); self.pushTrainerConfig(); self.trainerFrame = .empty
            if !self.trainerTransportAction(0) { self.transportOwner = .none; self.audioErrorNeedsMicSettings = false; self.audioErrorMessage = self.audioEngine.lastError ?? self.t("practice", "playbackError", fallback: "Playback failed. Please try again."); return }
            self.beginTrainerSegment(now: self.nowProvider(), includeCountIn: true); self.trainerPlaying = true; self.updatePollingState()
        }
        if trainerMode == .chordDrill && trainerMicCheckEnabled {
            Task { @MainActor [weak self] in guard let self else { return }; let ok = await self.startMic(); if !ok { self.trainerMicNotice = self.t("practice", "micUnavailable", fallback: "Microphone unavailable — audio demo still works"); self.trainerMicCheckEnabled = false; guard self.ensureOutputAudioRunning() else { return } }; guard self.selectedTab == .rhythms else { return }; go() }; return
        }
        guard ensureOutputAudioRunning() else { return }; go()
    }
    @discardableResult public func stopTrainerPlayback(recordCredit: Bool = true) -> Bool {
        guard trainerTransportAction(1) || !isAudioEngineRunning() else { audioErrorNeedsMicSettings = false; audioErrorMessage = audioEngine.lastError ?? t("practice", "playbackError", fallback: "Playback failed. Please try again."); return false }
        let now = nowProvider(); trainerSessionStartedAt = nil; trainerPlaying = false; trainerPaused = false; inspectedChordSlot = nil; if transportOwner == .trainer { transportOwner = .none }
        if recordCredit { runKernel("flush_and_record_trainer_session", ["now_s": now.timeIntervalSince1970, "today_day": TonusKernelClient.dayKey(now)]) } else { runKernel("clear_pending_credit") }
        updatePollingState(); return true
    }

    // MARK: - Audio, Debug, Polling & Fixtures
    public func ensureOutputAudioRunning() -> Bool {
        if isAudioEngineRunning() { return true }
        do { updateMixAction(mixParams()); try startOutputAudioEngine(runtimeParams(), metroParams()); return true } catch { audioErrorNeedsMicSettings = false; audioErrorMessage = error.localizedDescription; return false }
    }
    private func scheduleAuditionClear(_ sec: Double) {
        auditionTimerTask?.cancel()
        auditionTimerTask = Task { @MainActor [weak self] in
            try? await Task.sleep(nanoseconds: UInt64((max(0.5, min(6.0, sec)) * 1e9).rounded()))
            guard let self, !Task.isCancelled else { return }; self.isAuditioningChord = false; if self.transportOwner == .chordAudition { self.transportOwner = .none }; self.auditionTimerTask = nil; self.updatePollingState()
        }
    }
    public func stopChordAudition(fadeMs: Float = 22.0) { auditionTimerTask?.cancel(); auditionTimerTask = nil; isAuditioningChord = false; if transportOwner == .chordAudition { transportOwner = .none }; if isAudioEngineRunning() { audioEngine.stopStrings(fadeMs: fadeMs) }; updatePollingState() }
    public func auditionVoicing(_ v: TonusLibraryChordInfo, direction: UInt8 = 0, spreadMs: Float = 0, capoOffset: Int32 = 0, openMidisOverride: [Int32]? = nil) {
        guard ensureOutputAudioRunning() else { return }; sampleBankStatus = audioEngine.sampleBankStatus
        let open = openMidisOverride ?? v.instrument.openMidis, midis = (0..<min(v.numStrings, open.count)).compactMap { v.frets[$0] >= 0 ? open[$0] + Int32(v.frets[$0]) + capoOffset : nil }
        guard !midis.isEmpty else { return }; triggerChordAction(midis, direction, direction >= 2 ? 0.60 : 0.66, spreadMs, stringMaterial, true)
        isAuditioningChord = true; if !metroRunning && !trainerPlaying { transportOwner = .chordAudition }; updatePollingState()
        scheduleAuditionClear(TonusKernelClient.auditionDuration(noteCount: midis.count, direction: direction, spreadMs: spreadMs))
    }
    public func pluckDiagramString(voicing v: TonusLibraryChordInfo, stringIndex si: Int, capoOffset: Int32 = 0, openMidisOverride: [Int32]? = nil) {
        let open = openMidisOverride ?? v.instrument.openMidis; guard si >= 0 && si < v.numStrings && si < open.count && v.frets[si] >= 0 && ensureOutputAudioRunning() else { return }
        sampleBankStatus = audioEngine.sampleBankStatus; audioEngine.triggerStringPluck(midi: open[si] + Int32(v.frets[si]) + capoOffset, stringIndex: Int8(si), velocity: 0.68, material: stringMaterial)
        isAuditioningChord = true; if !metroRunning && !trainerPlaying { transportOwner = .chordAudition }; updatePollingState(); scheduleAuditionClear(2.8)
    }
    public func currentDebugContext() -> DebugSessionContext { DebugSessionContext(a4Hz: a4Hz, sampleRate: audioStreamInfo.sampleRate > 0 ? audioStreamInfo.sampleRate : 48_000, tapSampleRate: audioStreamInfo.tapSampleRate > 0 ? audioStreamInfo.tapSampleRate : 48_000, channels: audioStreamInfo.channels > 0 ? audioStreamInfo.channels : 1, accidentalPref: accidentalPref, tuningIsFlat: currentPreset?.isFlatTuning ?? false, manualStringIndex: autoMode ? -1 : Int32(selectedStringIndex), stringIds: currentPreset?.strings.map(\.id) ?? []) }
    public func unlockDeveloperMode() { developerModeUnlocked = true }
    public func toggleDebugMode() { debugModeEnabled.toggle(); if debugModeEnabled { developerModeUnlocked = true; if !audioEngine.debugRecorder.isRecording { startDebugRecording() } } else { stopDebugRecording() } }
    public func toggleDebugRecording() { if audioEngine.debugRecorder.isRecording { stopDebugRecording() } else { startDebugRecording() } }
    public func startDebugRecording(baseDirectory: URL? = nil) { do { _ = try audioEngine.debugRecorder.start(baseDirectory: baseDirectory, context: currentDebugContext()); debugSessionStatus = audioEngine.debugRecorder.readStatus() } catch { var st = audioEngine.debugRecorder.readStatus(); st.lastError = error.localizedDescription; debugSessionStatus = st } }
    public func stopDebugRecording() { audioEngine.debugRecorder.stop(); debugSessionStatus = audioEngine.debugRecorder.readStatus() }
    public func refreshAvailableInputs(_ inputs: [AudioInputDeviceOption]? = nil) { availableInputs = inputs ?? TonusAudioEngine.listInputDevices(); if selectedInputId.isEmpty || !availableInputs.contains(where: { $0.id == selectedInputId }) { selectedInputId = availableInputs.first?.id ?? "" } }
    public func validatedInputDeviceId() -> String? { (!selectedInputId.isEmpty && availableInputs.contains(where: { $0.id == selectedInputId })) ? selectedInputId : nil }
    private func clearTunerPitchState() { frame = .empty; lastLockedString = nil; lastLockedMidi = nil; trail.removeAll() }
    private func rearmActiveTransports(wasMetro: Bool, wasTrainer: Bool) {
        if wasTrainer { let now = nowProvider(); pushSnap(); kernel.dispatch("flush_trainer_segment", ["now_s": now.timeIntervalSince1970]); pushTrainerConfig(); trainerFrame = .empty; _ = trainerTransportAction(0); trainerPlaying = true; trainerPaused = false; transportOwner = .trainer; beginTrainerSegment(now: now, includeCountIn: true) }
        else if wasMetro { updateMetronomeAction(metroParams()); audioEngine.updateMetronomeAdvanced(metroAdvancedParams()); _ = metronomeTransportAction(.start); metroRunning = true; transportOwner = .metronome }
    }
    private func recoverOutputOnly(wasMetro: Bool, wasTrainer: Bool, surfaceError: Bool) {
        do { updateMixAction(mixParams()); try startOutputAudioEngine(runtimeParams(), metroParams()); rearmActiveTransports(wasMetro: wasMetro, wasTrainer: wasTrainer) }
        catch { if wasTrainer { stopTrainerPlayback(recordCredit: false) }; if wasMetro { metroRunning = false; if transportOwner == .metronome { transportOwner = .none } }; if surfaceError { audioErrorNeedsMicSettings = false; audioErrorMessage = error.localizedDescription } }
    }
    func observeFrame(_ fr: TonusFrameSnapshot) {
        pushSnap(); _ = kernel.dispatchFrame("observe_frame", frame: fr, nowS: Date().timeIntervalSinceReferenceDate)
        if let ns = kernel.snapshot() { pullSnap(ns) }; drainEffects()
    }
    public func selectInputDevice(_ id: String) {
        selectedInputId = id; saveState(); guard micActive else { return }; if trainerPaused { stopTrainerPlayback() }; let wm = metroRunning, wt = trainerPlaying && !trainerPaused; stopAudioEngine(); micActive = false; updatePollingState()
        do { updateMixAction(mixParams()); try startAudioEngine(runtimeParams(), metroParams(), validatedInputDeviceId()); rearmCapoDetectorAfterEngineStart(); micActive = true; rearmActiveTransports(wasMetro: wm, wasTrainer: wt); dismissAudioError() }
        catch { if wt { stopTrainerPlayback(recordCredit: false) }; if wm { metroRunning = false; if transportOwner == .metronome { transportOwner = .none } }; audioErrorNeedsMicSettings = false; audioErrorMessage = error.localizedDescription }
        updatePollingState()
    }
    public func toggleMic() {
        if isSelfTesting { stopSelfTest() }
        if micActive {
            micStartTask?.cancel(); micStartTask = nil; if trainerPaused { stopTrainerPlayback() }; let wm = metroRunning, wt = trainerPlaying && !trainerPaused; stopAudioEngine(); micActive = false; clearCapoDetectState(); clearTunerPitchState(); stopChordAudition()
            if wm || wt { recoverOutputOnly(wasMetro: wm, wasTrainer: wt, surfaceError: true) } else { transportOwner = .none }
            updatePollingState()
        } else { stopChordAudition(); guard micStartTask == nil else { return }; micStartTask = Task { @MainActor [weak self] in guard let self else { return }; defer { self.micStartTask = nil }; _ = await self.startMic() } }
    }
    @discardableResult public func startMic() async -> Bool {
        if micActive { return true }
        switch micAuthorizer.authorizationStatus() {
        case .authorized: break
        case .notDetermined: let ok = await micAuthorizer.requestAccess(); guard !Task.isCancelled else { return false }; guard ok else { audioErrorNeedsMicSettings = true; audioErrorMessage = t("errors", "micDenied", fallback: Self.micDeniedErrorMessage); micActive = false; return false }
        case .denied, .restricted: audioErrorNeedsMicSettings = true; audioErrorMessage = t("errors", "micDenied", fallback: Self.micDeniedErrorMessage); micActive = false; return false
        }
        if trainerPaused { stopTrainerPlayback() }; let wm = metroRunning, wt = trainerPlaying && !trainerPaused
        do { updateMixAction(mixParams()); try startAudioEngine(runtimeParams(), metroParams(), validatedInputDeviceId()); rearmCapoDetectorAfterEngineStart(); tunedStrings.removeAll(); clearTunerPitchState(); micActive = true; rearmActiveTransports(wasMetro: wm, wasTrainer: wt); dismissAudioError(); updatePollingState(); return true }
        catch { audioErrorNeedsMicSettings = false; audioErrorMessage = error.localizedDescription; micActive = false; if (wm || wt) && !isAudioEngineRunning() { recoverOutputOnly(wasMetro: wm, wasTrainer: wt, surfaceError: false) }; updatePollingState(); return false }
    }
    public func stopSelfTest() { selfTestTask?.cancel(); selfTestTask = nil; isSelfTesting = false; if !snap.fixtureLocked && !micActive { clearTunerPitchState() } }
    public func runSelfTest() {
        if isSelfTesting { stopSelfTest(); return }; guard let p = currentPreset, !p.strings.isEmpty else { return }
        let idx = min(max(0, selectedStringIndex), p.strings.count - 1), s = p.strings[idx], midi = effectiveMidi(for: s), hz = Float(targetFrequencyHz(midi: midi))
        if micActive { if trainerPlaying { stopTrainerPlayback() }; stopAudioEngine(); micActive = false; clearCapoDetectState(); metroRunning = false; if transportOwner == .metronome || transportOwner == .trainer { transportOwner = .none }; updatePollingState() }
        playReferenceTone(midi: midi); isSelfTesting = true; trail.removeAll(); pegPulseStringId = s.id; pegPulseKey += 1; selfTestTask?.cancel()
        selfTestTask = Task { @MainActor [weak self] in
            for step in 0...90 {
                guard let self, !Task.isCancelled else { return }
                self.observeFrame(TonusKernelClient.selfTestFrame(step: step, targetHz: hz, toleranceCents: self.toleranceCents, bpm: self.bpm, midi: midi, stringIndex: Int32(idx)))
                try? await Task.sleep(nanoseconds: 25_000_000)
            }
            try? await Task.sleep(nanoseconds: 700_000_000); if let self, !Task.isCancelled { self.isSelfTesting = false; if !self.snap.fixtureLocked && !self.micActive { self.clearTunerPitchState() } }
        }
    }
    private var shouldPoll: Bool { micActive || metroRunning || (trainerPlaying && !trainerPaused) || isAuditioningChord }
    private func updatePollingState() { if shouldPoll { if pollTask == nil || pollTask?.isCancelled == true { startPolling() } } else { pollTask?.cancel(); pollTask = nil } }
    private func startPolling() {
        pollTask?.cancel()
        pollTask = Task { @MainActor [weak self] in
            while !Task.isCancelled {
                guard let self, self.shouldPoll || self.snap.fixtureLocked else { self?.pollTask = nil; return }
                if !self.snap.fixtureLocked {
                    let (fr, dbg, stream) = self.audioEngine.readTelemetry(); let tf = self.audioEngine.readTrainerFrame()
                    self.debugInfo = dbg; self.audioStreamInfo = stream; self.sampleBankStatus = self.audioEngine.sampleBankStatus; self.debugSessionStatus = self.audioEngine.debugRecorder.readStatus()
                    self.observeLiveTrainerFrame(tf, now: self.nowProvider()); self.applyPolledCapoEstimate(self.readCapoEstimateProvider()); self.metroPhaseUpdatedAt = self.tapClock(); self.observeFrame(fr)
                }
                try? await Task.sleep(nanoseconds: 16_000_000)
            }
        }
    }
    private func applyLaunchArguments() {
        let parsed = TonusKernelClient.parseLaunchOverrides(ProcessInfo.processInfo.arguments)
        if parsed.debug { developerModeUnlocked = true; debugModeEnabled = true }; if parsed.unlockDev { developerModeUnlocked = true }
        if !parsed.overrides.isEmpty { runKernel("set_launch_overrides", parsed.overrides) }
        guard let fx = parsed.fixture else { return }
        runKernel("apply_fixture", ["name": fx, "now_s": Date().timeIntervalSinceReferenceDate])
        if fx == "mic_denied" { selectedTab = .tuner; audioErrorNeedsMicSettings = true; audioErrorMessage = t("errors", "micDenied", fallback: Self.micDeniedErrorMessage) }
        else if fx == "output_error" { selectedTab = .metronome; audioErrorNeedsMicSettings = false; audioErrorMessage = "Failed to initialize audio render format." }
        recomputeChords(); if fx == "chords_capo_hero_selected" || fx == "chords_capo_12" { selectedCapoVoicingId = solvedVoicings.first?.id }
        if fx == "chords_cm_8fr", let idx = activeChordVoicings.firstIndex(where: { $0.baseFret == 8 }) { chordVoicingIndex = idx }
        if fx == "chords_ukulele_high_g" && activeChordVoicings.isEmpty { chordSlashBassPC = -1; chordLibCategory = .all; recomputeChords() }
    }
}
