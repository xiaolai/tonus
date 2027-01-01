#if os(macOS)
import AppKit
import SwiftUI
#endif
import AVFoundation
import Synchronization
import TonusCore
import XCTest
@testable import Tonus

private final class MockMicAuthorizer: TonusMicAuthorizing, @unchecked Sendable {
    private let status: TonusMicPermissionStatus
    private let grantResult: Bool
    private let countMutex = Mutex(0)

    var requestAccessCallCount: Int {
        countMutex.withLock { $0 }
    }

    init(status: TonusMicPermissionStatus, grantResult: Bool = false) {
        self.status = status
        self.grantResult = grantResult
    }

    func authorizationStatus() -> TonusMicPermissionStatus {
        status
    }

    func requestAccess() async -> Bool {
        countMutex.withLock { $0 += 1 }
        return grantResult
    }
}

@MainActor
final class TonusAppTests: XCTestCase {
    private func makeTempStateURL() -> URL {
        let dir = FileManager.default.temporaryDirectory
            .appendingPathComponent("tonus-state-test-\(UUID().uuidString)", isDirectory: true)
        addTeardownBlock {
            try? FileManager.default.removeItem(at: dir)
        }
        return dir.appendingPathComponent("state_v1.json")
    }

    func testLiveChordSurvivesOtherPolls() throws {
        for mode in [TrainerStudioMode.demo, .chordDrill] {
            let engine = try TonusEngineHandle()
            let store = TonusStore(inputDevicesProvider: { [] }, stateFileURL: makeTempStateURL())
            store.selectedTab = .rhythms
            store.trainerMode = mode
            store.trainerCountInBars = 0
            store.trainerPlaying = true
            let config = store.buildTrainerParams()
            XCTAssertEqual(config.slots.count, 4)
            try engine.configureTrainer(config)
            try engine.trainerTransport(0)
            var output = [Float](repeating: 0, count: 2048)
            var order: [Int] = []
            for _ in 0..<450 {
                let frame = try engine.processSynthOnly(synthOut: &output)
                let live = engine.readTrainerFrame()
                guard live.playing, live.activeChordSlot != order.last else { continue }
                store.observeLiveTrainerFrame(live, now: Date())
                store.applyPolledCapoEstimate(store.capoEstimate)
                store.observeFrame(frame)
                XCTAssertEqual(store.trainerFrame.activeChordSlot, live.activeChordSlot)
                XCTAssertEqual(store.trainerFrame.nextChordSlot, live.nextChordSlot)
                XCTAssertEqual(store.trainerFrame.practiceBar, live.practiceBar)
                XCTAssertEqual(store.trainerFrame.activeStep, live.activeStep)
                order.append(live.activeChordSlot)
                if order.count == 5 { break }
            }
            XCTAssertEqual(order, [0, 1, 2, 3, 0])
        }
    }

    func testChordDrillShowsEveryOtherSlotInPlaybackOrder() {
        XCTAssertEqual(PracticeChordPreviews.upcomingIndices(count: 0, active: 0), [])
        XCTAssertEqual(PracticeChordPreviews.upcomingIndices(count: 1, active: 0), [])
        XCTAssertEqual(PracticeChordPreviews.upcomingIndices(count: 2, active: 1), [0])
        XCTAssertEqual(PracticeChordPreviews.upcomingIndices(count: 3, active: 1), [2, 0])
        XCTAssertEqual(PracticeChordPreviews.upcomingIndices(count: 4, active: 0), [1, 2, 3])
        XCTAssertEqual(PracticeChordPreviews.upcomingIndices(count: 4, active: 1), [2, 3, 0])
        XCTAssertEqual(PracticeChordPreviews.upcomingIndices(count: 4, active: 2), [3, 0, 1])
        XCTAssertEqual(PracticeChordPreviews.upcomingIndices(count: 4, active: 3), [0, 1, 2])
    }

    func testThemeAndLanguageCycles() {
        XCTAssertEqual(TonusThemeID.allCases.count, 5)
        XCTAssertEqual(TonusLang.allCases.count, 22)
        XCTAssertEqual(TonusLang.resolve("zh-Hans"), .zh)
        XCTAssertEqual(TonusLang.resolve("zh_CN"), .zh)
        XCTAssertEqual(TonusLang.resolve("zh-TW"), .zhHant)
        XCTAssertEqual(TonusLang.resolve("pt"), .ptBR)
        XCTAssertEqual(TonusLang.resolve("iw"), .he)
        XCTAssertEqual(TonusLang.resolve("in"), .id)
        XCTAssertTrue(TonusLang.ar.isRTL)
        XCTAssertTrue(TonusLang.he.isRTL)
        XCTAssertFalse(TonusLang.en.isRTL)
        XCTAssertEqual(TonusHeadstockStyle.allCases.count, 4)
        XCTAssertFalse(TonusThemeID.paper.prefersDark)
        XCTAssertTrue(TonusThemeID.emerald.prefersDark)
        XCTAssertNil(TonusThemeID.auto.preferredColorScheme)
        XCTAssertEqual(TonusThemeID.paper.preferredColorScheme, .light)
        XCTAssertEqual(TonusThemeID.emerald.preferredColorScheme, .dark)
        XCTAssertEqual(TonusThemeID.resolve(.auto, systemIsDark: false), .auto)
        XCTAssertEqual(TonusThemeID.resolve(.auto, systemIsDark: true), .auto)
        XCTAssertEqual(TonusThemeID.resolve(.amber, systemIsDark: false), .amber)
        let autoInTune = TonusThemeID.auto.palette.pitchColorRGB(cents: 0, toleranceCents: 4, inTune: true)
        XCTAssertGreaterThan(autoInTune.g, autoInTune.r)
        XCTAssertGreaterThan(autoInTune.g, autoInTune.b)
    }

    func testStoreLoadsDefaultPresetAndChords() {
        let store = TonusStore(stateFileURL: makeTempStateURL())
        XCTAssertEqual(store.selectedPresetId, "guitar-standard")
        XCTAssertEqual(store.currentPreset?.id, "guitar-standard")
        XCTAssertEqual(store.currentPreset?.instrumentKind, .guitar)
        XCTAssertEqual(store.currentPreset?.stringCount, 6)
        XCTAssertEqual(store.currentPreset?.shortName, "EADGBE")
        XCTAssertEqual(store.a4Hz, 440)
        XCTAssertEqual(store.toleranceCents, 4)
        store.capoFret = 2
        store.recomputeChords()
        for v in store.solvedVoicings {
            XCTAssertTrue(v.frets.allSatisfy { $0 == -1 || $0 >= 2 })
        }
    }

    func testInvalidPersistedPresetFallsBackToGuitarStandard() throws {
        let url = makeTempStateURL()
        try FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
        for badId in ["", "legacy-removed-preset", "nonexistent-tuning"] {
            var st = TonusPersistedState()
            st.presetId = badId
            try JSONEncoder().encode(st).write(to: url, options: .atomic)
            let store = TonusStore(stateFileURL: url)
            XCTAssertEqual(store.selectedPresetId, "guitar-standard")
            XCTAssertEqual(store.currentPreset?.id, "guitar-standard")
            XCTAssertEqual(store.currentPreset?.shortName, "EADGBE")
        }
    }

    func testSelectEveryTuningPresetPersistsAndSyncsActiveInstrumentBidirectionally() {
        let url = makeTempStateURL()
        let store = TonusStore(
            micAuthorizer: MockMicAuthorizer(status: .denied),
            inputDevicesProvider: { [] },
            startEngineHandler: { _, _, _ in },
            stateFileURL: url
        )
        XCTAssertEqual(store.presets.count, 109)
        for preset in store.presets {
            store.tunedStrings = ["E2"]
            store.selectedStringIndex = 2
            store.autoMode = false

            store.selectPreset(preset)
            XCTAssertEqual(store.selectedPresetId, preset.id)
            XCTAssertEqual(store.currentPreset?.id, preset.id)
            XCTAssertEqual(store.selectedStringIndex, 0)
            XCTAssertTrue(store.autoMode)
            XCTAssertTrue(store.tunedStrings.isEmpty)

            if preset.id == "ukulele-low-g" || preset.id == "ukulele-baritone" || preset.id == "ukulele-canadian" {
                XCTAssertEqual(store.chordInstrument, .ukuleleLowG)
                XCTAssertEqual(store.stringMaterial, .nylon)
            } else if preset.instrument == "ukulele" {
                XCTAssertEqual(store.chordInstrument, .ukuleleHighG)
                XCTAssertEqual(store.stringMaterial, .nylon)
            } else if preset.shouldSyncChordInstrument && preset.instrument == "guitar" {
                XCTAssertEqual(store.chordInstrument, .guitarStandard)
            }

            let reloaded = TonusStore(
                micAuthorizer: MockMicAuthorizer(status: .denied),
                inputDevicesProvider: { [] },
                startEngineHandler: { _, _, _ in },
                stateFileURL: url
            )
            XCTAssertEqual(reloaded.selectedPresetId, preset.id)
            XCTAssertEqual(reloaded.currentPreset?.id, preset.id)
        }

        // Switching chord instrument syncs Tuner preset cleanly while preserving guitar alt tunings
        let guitarDropD = store.presets.first { $0.id == "guitar-drop-d" }!
        store.selectPreset(guitarDropD)
        store.selectChordInstrument(.guitarStandard)
        XCTAssertEqual(store.selectedPresetId, "guitar-drop-d")

        store.selectChordInstrument(.ukuleleHighG)
        XCTAssertEqual(store.selectedPresetId, "ukulele-standard")
        XCTAssertEqual(store.stringMaterial, .nylon)

        store.selectChordInstrument(.ukuleleLowG)
        XCTAssertEqual(store.selectedPresetId, "ukulele-low-g")
        XCTAssertEqual(store.stringMaterial, .nylon)

        store.selectChordInstrument(.guitarStandard)
        XCTAssertEqual(store.selectedPresetId, "guitar-standard")
        XCTAssertEqual(store.stringMaterial, .steel)
    }

    func testTunerGaugeMathNeedleNormAndAngle() {
        XCTAssertEqual(TunerGaugeMath.needleNorm(cents: 0, hasSignal: true), 0, accuracy: 1e-9)
        // High-precision linear inner zone: +-50c maps to +-70% of arc
        XCTAssertEqual(TunerGaugeMath.needleNorm(cents: 25, hasSignal: true), 0.35, accuracy: 1e-9)
        XCTAssertEqual(TunerGaugeMath.needleNorm(cents: -50, hasSignal: true), -0.70, accuracy: 1e-9)
        // Smooth compressed outer zone: 100c > 50c and continues gliding to +-230c clamp
        let norm100 = TunerGaugeMath.needleNorm(cents: 100, hasSignal: true)
        XCTAssertGreaterThan(norm100, 0.70)
        XCTAssertLessThan(norm100, 1.0)
        XCTAssertEqual(norm100, 0.70 + 0.30 * (1.0 - pow(1.0 - 50.0 / 180.0, 2.0)), accuracy: 1e-9)
        XCTAssertGreaterThan(TunerGaugeMath.needleNorm(cents: 160, hasSignal: true), norm100)
        XCTAssertEqual(TunerGaugeMath.needleNorm(cents: 230, hasSignal: true), 1.0, accuracy: 1e-9)
        XCTAssertEqual(TunerGaugeMath.needleNorm(cents: -230, hasSignal: true), -1.0, accuracy: 1e-9)
        XCTAssertEqual(TunerGaugeMath.needleNorm(cents: 320, hasSignal: true), 1.0, accuracy: 1e-9)
        XCTAssertEqual(TunerGaugeMath.needleNorm(cents: -320, hasSignal: true), -1.0, accuracy: 1e-9)
        XCTAssertEqual(TunerGaugeMath.needleNorm(cents: 25, hasSignal: false), 0, accuracy: 1e-9)
        XCTAssertEqual(TunerGaugeMath.needleNorm(cents: .nan, hasSignal: true), 0, accuracy: 1e-9)
        XCTAssertEqual(TunerGaugeMath.needleNorm(cents: .infinity, hasSignal: true), 0, accuracy: 1e-9)

        XCTAssertEqual(TunerGaugeMath.needleAngleDegrees(cents: 25, hasSignal: true), 18.9, accuracy: 1e-9)
        XCTAssertEqual(TunerGaugeMath.needleAngleDegrees(cents: -50, hasSignal: true), -37.8, accuracy: 1e-9)
        XCTAssertEqual(TunerGaugeMath.needleAngleDegrees(cents: 230, hasSignal: true), 54.0, accuracy: 1e-9)
        XCTAssertEqual(TunerGaugeMath.needleAngleDegrees(cents: 12, hasSignal: false), 0.0, accuracy: 1e-9)
    }

    func testDirectionPillHysteresisAndContinuousPitchColor() {
        var pill = TunerDirectionPillState()
        // Unified single DSP decision: no extra ±10c UI-only green hold!
        XCTAssertFalse(pill.update(hasSignal: true, inTune: false, cents: 7.0, toleranceCents: 4.0, matchedStringIndex: 0))
        // DSP reports confirmed in-tune -> pill shows locked
        XCTAssertTrue(pill.update(hasSignal: true, inTune: true, cents: 1.0, toleranceCents: 4.0, matchedStringIndex: 0))
        // Once DSP exits in-tune (e.g. +8c > 4+2c), pill IMMEDIATELY drops green lock (zero ±10c UI hold)
        XCTAssertFalse(pill.update(hasSignal: true, inTune: false, cents: 8.0, toleranceCents: 4.0, matchedStringIndex: 0))
        // Even inside ±6c, if DSP says inTune == false (still settling during 150ms enter hysteresis), UI follows DSP
        XCTAssertFalse(pill.update(hasSignal: true, inTune: false, cents: 3.0, toleranceCents: 4.0, matchedStringIndex: 0))
        // Re-lock on string 1, then drop immediately on mic blank / no signal
        XCTAssertTrue(pill.update(hasSignal: true, inTune: true, cents: 0.0, toleranceCents: 4.0, matchedStringIndex: 1))
        XCTAssertFalse(pill.update(hasSignal: false, inTune: true, cents: 0.0, toleranceCents: 4.0, matchedStringIndex: 1))

        let pal = TonusThemeID.emerald.palette
        let cGreen = pal.pitchColorRGB(cents: 0, toleranceCents: 4, inTune: true)
        let cLime = pal.pitchColorRGB(cents: 18, toleranceCents: 4, inTune: false)
        let cAmber = pal.pitchColorRGB(cents: 40, toleranceCents: 4, inTune: false)
        let cCoral = pal.pitchColorRGB(cents: 100, toleranceCents: 4, inTune: false)
        XCTAssertEqual(cGreen, pal.accentBrightRGB)
        XCTAssertEqual(cLime, TonusStudioColor.pitchLimeRGB)
        XCTAssertEqual(cAmber, pal.flatIndicatorRGB)
        XCTAssertEqual(cCoral, TonusStudioColor.pitchCoralRGB)
    }

    func testHeadstockPegIndicatorOmitsRedundantTunedHalo() {
        XCTAssertFalse(HeadstockPegIndicator.showsPostHalo(isSelected: false, isMatched: false, isTuned: true))
        XCTAssertFalse(HeadstockPegIndicator.showsPostHalo(isSelected: false, isMatched: false, isTuned: false))
        XCTAssertTrue(HeadstockPegIndicator.showsPostHalo(isSelected: true, isMatched: false, isTuned: false))
        XCTAssertTrue(HeadstockPegIndicator.showsPostHalo(isSelected: true, isMatched: false, isTuned: true))
        XCTAssertTrue(HeadstockPegIndicator.showsPostHalo(isSelected: false, isMatched: true, isTuned: false))
        XCTAssertTrue(HeadstockPegIndicator.showsPostHalo(isSelected: false, isMatched: true, isTuned: true))
    }

    func testDebugSessionRecorderWritesValidFloatWavAndTelemetryJsonl() throws {
        let tmp = FileManager.default.temporaryDirectory
            .appendingPathComponent("tonus-debug-test-\(UUID().uuidString)", isDirectory: true)
        defer { try? FileManager.default.removeItem(at: tmp) }

        let recorder = DebugSessionRecorder()
        let sr: UInt32 = 48_000
        let ctx = DebugSessionContext(
            a4Hz: 440,
            sampleRate: sr,
            tapSampleRate: 48_000,
            channels: 1,
            accidentalPref: .auto,
            tuningIsFlat: false,
            manualStringIndex: -1,
            stringIds: ["E2", "A2", "D3", "G3", "B3", "E4"]
        )
        let sessionURL = try recorder.start(baseDirectory: tmp, context: ctx)

        let n = 512
        let samples: [Float] = (0..<n).map { i in
            0.25 * sinf(Float(2.0 * .pi * 110.0 * Double(i) / Double(sr)))
        }
        let cents: Float = -12.5
        let rec = DebugTelemetryRecord(
            tsMs: 1_700_000_000_000,
            frameIdx: 7,
            sampleRate: sr,
            tapSampleRate: 48_000,
            channels: 1,
            bufferFrames: UInt32(n),
            rmsDb: -15.0,
            peakDb: -12.0,
            rawHz: 109.21,
            smoothedHz: 109.21,
            confidence: 0.96,
            rawConfidence: 0.96,
            detectedMidi: 45,
            matchedStringIndex: 1,
            targetHz: 110.0,
            cents: cents,
            signalState: TonusSignalKind.pitch.rawValue,
            inTune: false,
            decayFrozen: false,
            micBlankActive: false,
            gateState: 12,
            rejectReason: 0,
            hopRan: true,
            envSlowRms: 0.17,
            noiseFloorRms: 0.002,
            inharmonicityB: 0.0001,
            a4RefHz: 440.0,
            manualStringIndex: -1
        )
        samples.withUnsafeBufferPointer { bp in
            DebugCaptureRTState.pushBlockRT(recorder.rtStatePtr, samples: bp.baseAddress!, sampleCount: n, record: rec)
        }
        recorder.flushNow()
        recorder.stop()

        let wavData = try Data(contentsOf: sessionURL.appendingPathComponent("audio.wav"))
        XCTAssertEqual(wavData.count, DebugWavWriter.headerSize + n * 4)
        XCTAssertEqual(String(decoding: wavData[0..<4], as: UTF8.self), "RIFF")
        XCTAssertEqual(String(decoding: wavData[8..<12], as: UTF8.self), "WAVE")
        let fmtTag = wavData.withUnsafeBytes { $0.loadUnaligned(fromByteOffset: 20, as: UInt16.self).littleEndian }
        let channels = wavData.withUnsafeBytes { $0.loadUnaligned(fromByteOffset: 22, as: UInt16.self).littleEndian }
        let wavSr = wavData.withUnsafeBytes { $0.loadUnaligned(fromByteOffset: 24, as: UInt32.self).littleEndian }
        let bits = wavData.withUnsafeBytes { $0.loadUnaligned(fromByteOffset: 34, as: UInt16.self).littleEndian }
        let dataBytes = wavData.withUnsafeBytes { $0.loadUnaligned(fromByteOffset: 40, as: UInt32.self).littleEndian }
        XCTAssertEqual(fmtTag, 3)
        XCTAssertEqual(channels, 1)
        XCTAssertEqual(wavSr, sr)
        XCTAssertEqual(bits, 32)
        XCTAssertEqual(dataBytes, UInt32(n * 4))
        let sample10 = wavData.withUnsafeBytes { $0.loadUnaligned(fromByteOffset: 44 + 10 * 4, as: Float.self) }
        XCTAssertEqual(sample10, samples[10], accuracy: 1e-6)

        let jsonl = try String(contentsOf: sessionURL.appendingPathComponent("telemetry.jsonl"), encoding: .utf8)
        let lines = jsonl.split(separator: "\n")
        XCTAssertEqual(lines.count, 1)
        let obj = try XCTUnwrap(JSONSerialization.jsonObject(with: Data(lines[0].utf8)) as? [String: Any])
        XCTAssertEqual(obj["frame_idx"] as? Int, 7)
        XCTAssertEqual(obj["sample_rate"] as? Int, 48_000)
        XCTAssertEqual(obj["tap_sample_rate"] as? Double, 48_000.0)
        XCTAssertEqual(obj["channels"] as? Int, 1)
        XCTAssertEqual(obj["buffer_frames"] as? Int, n)
        XCTAssertEqual(obj["matched_string"] as? String, "A2")
        XCTAssertEqual(obj["note_name"] as? String, "A")
        XCTAssertEqual(obj["gate_state"] as? String, "locked_pitch")
        XCTAssertEqual(obj["reject_reason"] as? String, "none")
        let needleDeg = try XCTUnwrap(obj["needle_angle_deg"] as? Double)
        let needleNorm = try XCTUnwrap(obj["needle_norm"] as? Double)
        XCTAssertEqual(needleNorm, TunerGaugeMath.needleNorm(cents: Double(cents), hasSignal: true), accuracy: 1e-9)
        XCTAssertEqual(needleDeg, TunerGaugeMath.needleAngleDegrees(cents: Double(cents), hasSignal: true), accuracy: 1e-9)
        XCTAssertEqual(obj["a4_ref_hz"] as? Double, 440.0)
    }

    func testStartMicRequestsPermissionWhenNotDeterminedAndStartsWhenGranted() async {
        let auth = MockMicAuthorizer(status: .notDetermined, grantResult: true)
        let startCount = Mutex(0)
        let dev = AudioInputDeviceOption(id: "BuiltInMicUID", name: "Built-in Mic")
        let store = TonusStore(
            micAuthorizer: auth,
            inputDevicesProvider: { [dev] },
            startEngineHandler: { _, _, _ in
                startCount.withLock { $0 += 1 }
            },
            stateFileURL: makeTempStateURL()
        )

        let started = await store.startMic()
        XCTAssertTrue(started)
        XCTAssertEqual(auth.requestAccessCallCount, 1)
        XCTAssertEqual(startCount.withLock { $0 }, 1)
        XCTAssertTrue(store.micActive)
        XCTAssertNil(store.audioErrorMessage)
    }

    func testStartMicSetsErrorAndDoesNotStartWhenPermissionDeniedOnPrompt() async {
        let auth = MockMicAuthorizer(status: .notDetermined, grantResult: false)
        let startCount = Mutex(0)
        let store = TonusStore(
            micAuthorizer: auth,
            inputDevicesProvider: { [] },
            startEngineHandler: { _, _, _ in
                startCount.withLock { $0 += 1 }
            },
            stateFileURL: makeTempStateURL()
        )

        let started = await store.startMic()
        XCTAssertFalse(started)
        XCTAssertEqual(auth.requestAccessCallCount, 1)
        XCTAssertEqual(startCount.withLock { $0 }, 0)
        XCTAssertFalse(store.micActive)
        XCTAssertEqual(store.audioErrorMessage, TonusStore.micDeniedErrorMessage)
    }

    func testStartMicSetsErrorWithoutRepromptWhenAlreadyDeniedOrRestricted() async {
        for status in [TonusMicPermissionStatus.denied, .restricted] {
            let auth = MockMicAuthorizer(status: status, grantResult: true)
            let startCount = Mutex(0)
            let store = TonusStore(
                micAuthorizer: auth,
                inputDevicesProvider: { [] },
                startEngineHandler: { _, _, _ in
                    startCount.withLock { $0 += 1 }
                }
            )

            let started = await store.startMic()
            XCTAssertFalse(started)
            XCTAssertEqual(auth.requestAccessCallCount, 0)
            XCTAssertEqual(startCount.withLock { $0 }, 0)
            XCTAssertFalse(store.micActive)
            XCTAssertEqual(store.audioErrorMessage, TonusStore.micDeniedErrorMessage)
        }
    }

    func testResolveMacInputDeviceIDFallsBackOnStaleOrOutputOnlyDevice() {
        let devices = [
            MacAudioInputDevice(deviceID: 55, uid: "BuiltInMicUID", name: "MacBook Mic", isDefault: true),
            MacAudioInputDevice(deviceID: 88, uid: "USBAudioUID", name: "USB Interface", isDefault: false),
        ]

        XCTAssertEqual(TonusAudioEngine.resolveMacInputDeviceID(requestedId: "BuiltInMicUID", available: devices), 55)
        XCTAssertEqual(TonusAudioEngine.resolveMacInputDeviceID(requestedId: "USBAudioUID", available: devices), 88)
        XCTAssertEqual(TonusAudioEngine.resolveMacInputDeviceID(requestedId: "88", available: devices), 88)
        XCTAssertNil(TonusAudioEngine.resolveMacInputDeviceID(requestedId: "StaleUnpluggedUID", available: devices))
        XCTAssertNil(TonusAudioEngine.resolveMacInputDeviceID(requestedId: "999", available: devices))
        XCTAssertNil(TonusAudioEngine.resolveMacInputDeviceID(requestedId: "", available: devices))
        XCTAssertNil(TonusAudioEngine.resolveMacInputDeviceID(requestedId: nil, available: devices))
    }

    func testStoreRefreshesStaleSelectedInputId() {
        let devA = AudioInputDeviceOption(id: "UID-A", name: "Mic A")
        let devB = AudioInputDeviceOption(id: "UID-B", name: "Mic B")
        let store = TonusStore(
            micAuthorizer: MockMicAuthorizer(status: .authorized),
            inputDevicesProvider: { [devA, devB] },
            startEngineHandler: { _, _, _ in },
            stateFileURL: makeTempStateURL()
        )

        XCTAssertEqual(store.selectedInputId, "UID-A")
        XCTAssertEqual(store.validatedInputDeviceId(), "UID-A")

        store.selectedInputId = "stale-999"
        XCTAssertNil(store.validatedInputDeviceId())

        store.refreshAvailableInputs([devB])
        XCTAssertEqual(store.selectedInputId, "UID-B")
        XCTAssertEqual(store.validatedInputDeviceId(), "UID-B")

        store.refreshAvailableInputs([])
        XCTAssertEqual(store.selectedInputId, "")
        XCTAssertNil(store.validatedInputDeviceId())
    }

    func testChordLibraryGuitarAndUkuleleVoicingsAndTrainerSSOT() {
        let store = TonusStore(
            micAuthorizer: MockMicAuthorizer(status: .denied),
            inputDevicesProvider: { [] },
            startEngineHandler: { _, _, _ in },
            stateFileURL: makeTempStateURL()
        )
        XCTAssertEqual(store.libPatterns.count, 62)
        XCTAssertEqual(store.libPatterns.filter { $0.category == 0 }.count, 36)
        XCTAssertEqual(store.libPatterns.filter { $0.category == 1 }.count, 26)
        XCTAssertEqual(store.progressions.count, 20)
        XCTAssertEqual(store.practicePresets.count, 7)
        XCTAssertTrue(store.libPatterns.allSatisfy { !$0.title.isEmpty && (1...3).contains($0.difficulty) && $0.genre <= 7 })

        // Guitar Am open shape: non-colliding fingers [0, 0, 2, 3, 1, 0]
        let am = TonusTheoryAPI.queryChords(instrument: .guitarStandard, rootPC: 9, quality: 1)
        XCTAssertGreaterThanOrEqual(am.count, 2)
        XCTAssertEqual(am[0].numStrings, 6)
        XCTAssertEqual(am[0].fingers, [0, 0, 2, 3, 1, 0])

        // Ukulele High-G C shape: 4 strings, re-entrant lowestBassString == 1 (C4, not G4!)
        let cUke = TonusTheoryAPI.queryChords(instrument: .ukuleleHighG, rootPC: 0, quality: 0)
        XCTAssertGreaterThanOrEqual(cUke.count, 2)
        XCTAssertEqual(cUke[0].numStrings, 4)
        XCTAssertEqual(cUke[0].frets, [0, 0, 0, 3])
        XCTAssertEqual(cUke[0].lowestBassString, 1)

        // Ukulele Low-G C shape: 4 strings, lowestBassString == 0 (G3)
        let cLowG = TonusTheoryAPI.queryChords(instrument: .ukuleleLowG, rootPC: 0, quality: 0)
        XCTAssertEqual(cLowG[0].lowestBassString, 0)
        XCTAssertEqual(cLowG[0].primaryBassString, 1)

        // Switch instrument & verify store updates chord voicings and material
        store.selectChordInstrument(.ukuleleHighG)
        XCTAssertEqual(store.chordInstrument, .ukuleleHighG)
        XCTAssertEqual(store.stringMaterial, .nylon)
        XCTAssertEqual(store.selectedLibraryVoicing?.numStrings, 4)
    }

    func testTrainerProgressRoundTripJSON() throws {
        var st = TonusPersistedState()
        var tp = TrainerProgressState()
        tp.streakDays = 4
        tp.lastSessionDay = "2026-12-22"
        tp.totalPracticeS = 900
        tp.patternBestBpm["strum-folk-island"] = 98
        tp.presetProgress["beginner-open-guitar"] = PresetProgressRecord(
            completedSteps: ["g-open-1"], bestBpm: 76, lastPracticedUnixS: 1_766_000_000, masteryPct: 33
        )
        st.trainerProgress = tp
        let encoded = try JSONEncoder().encode(st)
        let decoded = try JSONDecoder().decode(TonusPersistedState.self, from: encoded)
        XCTAssertEqual(decoded.trainerProgress, tp)
        let migrated = try TonusTheoryAPI.migrateStoreJSON(String(decoding: encoded, as: UTF8.self))
        XCTAssertTrue(migrated.contains("beginner-open-guitar"))
        XCTAssertTrue(migrated.contains("strum-folk-island"))
    }

    func testChordAuditionStopAndLifecycleClearsState() {
        let store = TonusStore(
            micAuthorizer: MockMicAuthorizer(status: .denied),
            inputDevicesProvider: { [] },
            startEngineHandler: { _, _, _ in },
            stateFileURL: makeTempStateURL()
        )
        store.selectedTab = .chords
        XCTAssertFalse(store.isAuditioningChord)

        // Manual stop clears state
        store.isAuditioningChord = true
        store.stopChordAudition()
        XCTAssertFalse(store.isAuditioningChord)

        // Tab switch clears audition state
        store.isAuditioningChord = true
        store.selectedTab = .tuner
        XCTAssertFalse(store.isAuditioningChord)

        // Chord instrument switch clears audition state
        store.selectedTab = .chords
        store.isAuditioningChord = true
        store.selectChordInstrument(.ukuleleHighG)
        XCTAssertFalse(store.isAuditioningChord)

        // Chord change clears audition state
        store.isAuditioningChord = true
        store.selectLibraryChord(rootPC: 7, quality: 0)
        XCTAssertFalse(store.isAuditioningChord)

        // Capo change clears audition state
        store.isAuditioningChord = true
        store.setCapoFret(2)
        XCTAssertFalse(store.isAuditioningChord)
        XCTAssertEqual(store.capoFret, 2)
    }

    func testDeveloperModeUnlockAndLegacyNoiseGateUpgrade() throws {
        let url = makeTempStateURL()
        try FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
        var legacy = TonusPersistedState()
        legacy.tuner.noiseGateRms = 0.0012
        try JSONEncoder().encode(legacy).write(to: url, options: .atomic)

        let store = TonusStore(
            micAuthorizer: MockMicAuthorizer(status: .denied),
            inputDevicesProvider: { [] },
            startEngineHandler: { _, _, _ in },
            stateFileURL: url
        )
        XCTAssertFalse(store.developerModeUnlocked)
        XCTAssertFalse(store.debugModeEnabled)
        XCTAssertGreaterThanOrEqual(store.noiseGateRms, 0.0040)
        XCTAssertGreaterThanOrEqual(Double(TonusMetrics.gaugeLiveAudioFloorDb), -48.0)
        XCTAssertGreaterThanOrEqual(TonusMetrics.gaugeMeterFloorDb, -48.0)

        store.unlockDeveloperMode()
        XCTAssertTrue(store.developerModeUnlocked)
        XCTAssertFalse(store.debugModeEnabled)

        store.toggleDebugMode()
        XCTAssertTrue(store.debugModeEnabled)
        store.toggleDebugMode()
        XCTAssertFalse(store.debugModeEnabled)
    }

    func testOutputOnlyAudioForPluckRefToneSelfTestAndMetronomeWithDeniedMic() async {
        let auth = MockMicAuthorizer(status: .denied, grantResult: false)
        let fullDuplexStarts = Mutex(0)
        let outputOnlyStarts = Mutex(0)
        let stopCalls = Mutex(0)
        let engineRunning = Mutex(false)
        let plucks = Mutex<[(Int32, TonusMaterialKind)]>([])

        let store = TonusStore(
            micAuthorizer: auth,
            inputDevicesProvider: { [] },
            startEngineHandler: { _, _, _ in
                fullDuplexStarts.withLock { $0 += 1 }
                engineRunning.withLock { $0 = true }
            },
            startOutputEngineHandler: { _, _ in
                outputOnlyStarts.withLock { $0 += 1 }
                engineRunning.withLock { $0 = true }
            },
            isEngineRunningProvider: {
                engineRunning.withLock { $0 }
            },
            triggerPluckHandler: { midi, material in
                plucks.withLock { $0.append((midi, material)) }
            },
            stopEngineHandler: {
                stopCalls.withLock { $0 += 1 }
                engineRunning.withLock { $0 = false }
            },
            stateFileURL: makeTempStateURL()
        )

        // 1. Peg pluck with mic off/denied starts output-only and stays idle on polling
        let e2 = try! XCTUnwrap(store.currentPreset?.strings.first)
        store.pluckString(e2, index: 0)
        XCTAssertEqual(outputOnlyStarts.withLock { $0 }, 1)
        XCTAssertEqual(fullDuplexStarts.withLock { $0 }, 0)
        XCTAssertEqual(auth.requestAccessCallCount, 0)
        XCTAssertEqual(plucks.withLock { $0 }.last?.0, e2.midi)
        XCTAssertEqual(plucks.withLock { $0 }.last?.1, store.stringMaterial)
        XCTAssertFalse(store.isPollingActive)

        // 2. Gauge Tone helper reuses running output-only audio without mic prompt
        store.playReferenceTone()
        XCTAssertEqual(outputOnlyStarts.withLock { $0 }, 1)
        XCTAssertEqual(fullDuplexStarts.withLock { $0 }, 0)
        XCTAssertEqual(auth.requestAccessCallCount, 0)
        XCTAssertEqual(plucks.withLock { $0 }.count, 2)
        XCTAssertFalse(store.isPollingActive)

        // 3. Self-Test while mic is simulated active stops full-duplex, restarts output-only, and plucks
        store.micActive = true
        store.runSelfTest()
        XCTAssertEqual(stopCalls.withLock { $0 }, 1)
        XCTAssertEqual(outputOnlyStarts.withLock { $0 }, 2)
        XCTAssertEqual(fullDuplexStarts.withLock { $0 }, 0)
        XCTAssertEqual(auth.requestAccessCallCount, 0)
        XCTAssertEqual(plucks.withLock { $0 }.count, 3)
        XCTAssertTrue(store.isSelfTesting)
        XCTAssertFalse(store.micActive)
        XCTAssertFalse(store.isPollingActive)
        store.stopSelfTest()

        // 4. Metronome Start uses output-only audio (0 mic prompts) and enables polling only while running
        engineRunning.withLock { $0 = false }
        store.toggleMetronome()
        XCTAssertTrue(store.metroRunning)
        XCTAssertEqual(store.transportOwner, .metronome)
        XCTAssertEqual(outputOnlyStarts.withLock { $0 }, 3)
        XCTAssertEqual(fullDuplexStarts.withLock { $0 }, 0)
        XCTAssertEqual(auth.requestAccessCallCount, 0)
        XCTAssertNil(store.audioErrorMessage)
        XCTAssertTrue(store.isPollingActive)

        store.toggleMetronome()
        XCTAssertFalse(store.metroRunning)
        XCTAssertEqual(store.transportOwner, .none)
        XCTAssertFalse(store.isPollingActive)
    }

    func testFiveMissingPreferencesPersistRoundTrip() throws {
        let url = makeTempStateURL()
        let devA = AudioInputDeviceOption(id: "UID-A", name: "Built-in Mic")
        let devB = AudioInputDeviceOption(id: "UID-B", name: "USB Audio Interface")

        let store = TonusStore(
            micAuthorizer: MockMicAuthorizer(status: .denied),
            inputDevicesProvider: { [devA, devB] },
            startEngineHandler: { _, _, _ in },
            startOutputEngineHandler: { _, _ in },
            isEngineRunningProvider: { false },
            triggerPluckHandler: { _, _ in },
            stopEngineHandler: {},
            stateFileURL: url
        )

        store.temperament = .sweetened
        store.accidentalPref = .flats
        store.metroVoice = .rim
        store.bpmReference = .eighth
        store.selectInputDevice("UID-B")
        store.syncEngine()

        let rawObj = try XCTUnwrap(JSONSerialization.jsonObject(with: Data(contentsOf: url)) as? [String: Any])
        XCTAssertEqual(rawObj["input_device_label"] as? String, "UID-B")
        let tunerObj = try XCTUnwrap(rawObj["tuner"] as? [String: Any])
        XCTAssertEqual(tunerObj["temperament"] as? String, "sweetened")
        XCTAssertEqual(tunerObj["accidental_pref"] as? String, "flats")
        let metroObj = try XCTUnwrap(rawObj["metronome"] as? [String: Any])
        XCTAssertEqual(metroObj["voice"] as? String, "rim")
        XCTAssertEqual(metroObj["bpm_reference"] as? String, "eighth")

        let reloaded = TonusStore(
            micAuthorizer: MockMicAuthorizer(status: .denied),
            inputDevicesProvider: { [devA, devB] },
            startEngineHandler: { _, _, _ in },
            startOutputEngineHandler: { _, _ in },
            isEngineRunningProvider: { false },
            triggerPluckHandler: { _, _ in },
            stopEngineHandler: {},
            stateFileURL: url
        )

        XCTAssertEqual(reloaded.temperament, .sweetened)
        XCTAssertEqual(reloaded.accidentalPref, .flats)
        XCTAssertEqual(reloaded.metroVoice, .rim)
        XCTAssertEqual(reloaded.bpmReference, .eighth)
        XCTAssertEqual(reloaded.selectedInputId, "UID-B")

        // Verify dotted_quarter wire value and all enum cases round-trip losslessly
        for t in TonusTemperamentKind.allCases {
            XCTAssertEqual(TonusTemperamentKind(persistedValue: t.persistedValue), t)
        }
        for a in TonusAccidentalKind.allCases {
            XCTAssertEqual(TonusAccidentalKind(persistedValue: a.persistedValue), a)
        }
        for v in TonusMetroVoice.allCases {
            XCTAssertEqual(TonusMetroVoice(persistedValue: v.persistedValue), v)
        }
        for r in TonusBpmRef.allCases {
            XCTAssertEqual(TonusBpmRef(persistedValue: r.persistedValue), r)
        }
        reloaded.bpmReference = .dottedQuarter
        reloaded.syncEngine()
        let reloaded2 = TonusStore(
            micAuthorizer: MockMicAuthorizer(status: .denied),
            inputDevicesProvider: { [devA, devB] },
            startEngineHandler: { _, _, _ in },
            startOutputEngineHandler: { _, _ in },
            isEngineRunningProvider: { false },
            triggerPluckHandler: { _, _ in },
            stopEngineHandler: {},
            stateFileURL: url
        )
        XCTAssertEqual(reloaded2.bpmReference, .dottedQuarter)
    }

    func testTransportOwnerMutualExclusionTabSwitchAndBpmGuard() {
        let engineRunning = Mutex(false)
        let store = TonusStore(
            micAuthorizer: MockMicAuthorizer(status: .denied),
            inputDevicesProvider: { [] },
            startEngineHandler: { _, _, _ in engineRunning.withLock { $0 = true } },
            startOutputEngineHandler: { _, _ in engineRunning.withLock { $0 = true } },
            isEngineRunningProvider: { engineRunning.withLock { $0 } },
            triggerPluckHandler: { _, _ in },
            stopEngineHandler: { engineRunning.withLock { $0 = false } },
            stateFileURL: makeTempStateURL()
        )

        store.bpm = 100
        store.trainerBpm = 67.2
        store.selectedTab = .rhythms
        store.toggleTrainerPlayback()
        XCTAssertTrue(store.trainerPlaying)
        XCTAssertEqual(store.transportOwner, .trainer)
        XCTAssertTrue(store.isPollingActive)

        // Polled BPM from sequencer must NOT overwrite standalone store.bpm
        store.applyPolledMetronomeBpm(milli: 67_200)
        XCTAssertEqual(store.bpm, 100)

        // Switching Practice -> Tempo stops trainer, halts polling, and preserves store.bpm
        store.selectedTab = .metronome
        XCTAssertFalse(store.trainerPlaying)
        XCTAssertEqual(store.transportOwner, .none)
        XCTAssertFalse(store.isPollingActive)
        XCTAssertEqual(store.bpm, 100)

        // Leaving .rhythms for .chords or .settings also stops trainer
        for dest: TonusTab in [.chords, .settings, .tuner] {
            store.selectedTab = .rhythms
            store.toggleTrainerPlayback()
            XCTAssertTrue(store.trainerPlaying)
            store.selectedTab = dest
            XCTAssertFalse(store.trainerPlaying)
            XCTAssertEqual(store.transportOwner, .none)
            XCTAssertFalse(store.isPollingActive)
        }

        // Mutual exclusion: startMetronome stops trainer; toggleTrainerPlayback stops metronome
        store.selectedTab = .rhythms
        store.toggleTrainerPlayback()
        XCTAssertTrue(store.trainerPlaying)
        store.startMetronome()
        XCTAssertFalse(store.trainerPlaying)
        XCTAssertTrue(store.metroRunning)
        XCTAssertEqual(store.transportOwner, .metronome)
        XCTAssertTrue(store.isPollingActive)

        // While dragging BPM slider, polled BPM must not snap knob backward
        store.isEditingBpm = true
        store.applyPolledMetronomeBpm(milli: 82_000)
        XCTAssertEqual(store.bpm, 100)
        store.isEditingBpm = false
        store.applyPolledMetronomeBpm(milli: 112_000)
        XCTAssertEqual(store.bpm, 112)

        store.toggleTrainerPlayback()
        XCTAssertFalse(store.metroRunning)
        XCTAssertTrue(store.trainerPlaying)
        XCTAssertEqual(store.transportOwner, .trainer)
        XCTAssertTrue(store.isPollingActive)

        store.stopTrainerPlayback()
        XCTAssertFalse(store.trainerPlaying)
        XCTAssertEqual(store.transportOwner, .none)
        XCTAssertFalse(store.isPollingActive)

        // Idle poll must also stay off when stopped after resetMetronome
        store.startMetronome()
        XCTAssertTrue(store.isPollingActive)
        store.resetMetronome()
        XCTAssertFalse(store.metroRunning)
        XCTAssertEqual(store.transportOwner, .none)
        XCTAssertFalse(store.isPollingActive)
    }

    func testStoppedStateTapTempoRingBufferResetBounceAndClamp() {
        let now = Mutex(10.0)
        let store = TonusStore(
            micAuthorizer: MockMicAuthorizer(status: .denied),
            inputDevicesProvider: { [] },
            startEngineHandler: { _, _, _ in },
            startOutputEngineHandler: { _, _ in },
            isEngineRunningProvider: { false },
            triggerPluckHandler: { _, _ in },
            stopEngineHandler: {},
            tapClock: { now.withLock { $0 } },
            stateFileURL: makeTempStateURL()
        )
        XCTAssertEqual(store.bpm, 100)
        XCTAssertFalse(store.metroRunning)

        // Single tap leaves BPM unchanged
        store.tapTempo()
        XCTAssertEqual(store.bpm, 100)

        // 0.5s gap -> 120 BPM even while stopped (coreHandle == nil)
        now.withLock { $0 = 10.5 }
        store.tapTempo()
        XCTAssertEqual(store.bpm, 120)

        // Fast accidental bounce (0.05s <= 1/6s) is ignored
        now.withLock { $0 = 10.55 }
        store.tapTempo()
        XCTAssertEqual(store.bpm, 120)

        // Third clean tap maintains 120 BPM
        now.withLock { $0 = 11.0 }
        store.tapTempo()
        XCTAssertEqual(store.bpm, 120)

        // Pause >= 3.0s resets ring buffer cleanly
        now.withLock { $0 = 15.0 }
        store.tapTempo()
        XCTAssertEqual(store.bpm, 120)
        now.withLock { $0 = 15.75 }
        store.tapTempo()
        XCTAssertEqual(store.bpm, 80)

        // Ultra-fast taps just above 1/6s clamp cleanly to 300 BPM
        now.withLock { $0 = 20.0 }
        store.tapTempo()
        now.withLock { $0 = 20.18 }
        store.tapTempo()
        XCTAssertEqual(store.bpm, 300)

        // Slow tap just under 3.0s clamps cleanly to 20 BPM
        now.withLock { $0 = 25.0 }
        store.tapTempo()
        now.withLock { $0 = 27.9 }
        store.tapTempo()
        XCTAssertEqual(store.bpm, 21)
    }

    func testSubdivisionSwingGatingAndCompound68AccentSlots() {
        let store = TonusStore(
            micAuthorizer: MockMicAuthorizer(status: .denied),
            inputDevicesProvider: { [] },
            startEngineHandler: { _, _, _ in },
            startOutputEngineHandler: { _, _ in },
            isEngineRunningProvider: { false },
            triggerPluckHandler: { _, _ in },
            stopEngineHandler: {},
            stateFileURL: makeTempStateURL()
        )

        // 4/4 defaults to 1/4 subdivision -> swing disabled
        store.timeSigNum = 4
        store.timeSigDen = 4
        store.compound68 = false
        store.bpmReference = .quarter
        store.subdivision = 1
        XCTAssertFalse(store.isCompoundDottedQuarter)
        XCTAssertEqual(store.effectiveSubdivision, 1)
        XCTAssertFalse(store.isSwingEnabled)

        // 1/8 and 1/16 enable swing; Trip disables swing
        store.subdivision = 2
        XCTAssertTrue(store.isSwingEnabled)
        store.subdivision = 3
        XCTAssertFalse(store.isSwingEnabled)
        store.subdivision = 4
        XCTAssertTrue(store.isSwingEnabled)

        // 6/8 compound dotted-quarter locks effectiveSubdivision == 3 & disables swing even if subdivision == 2
        store.subdivision = 2
        store.timeSigNum = 6
        store.timeSigDen = 8
        store.compound68 = true
        store.bpmReference = .dottedQuarter
        store.accents = [2, 1, 1, 2, 1, 1]
        XCTAssertTrue(store.isCompoundDottedQuarter)
        XCTAssertEqual(store.effectiveSubdivision, 3)
        XCTAssertFalse(store.isSwingEnabled)
        XCTAssertEqual(store.accentSlot(forBeatIndex: 0), 0)
        XCTAssertEqual(store.accentSlot(forBeatIndex: 1), 3)

        // Tapping dot 2 in dotted-quarter 6/8 cycles slot 3 (macro beat 2), leaving slot 1 untouched
        store.cycleAccent(atBeatIndex: 1)
        XCTAssertEqual(store.accents[3], 1)
        XCTAssertEqual(store.accents[1], 1)
        store.cycleAccent(atBeatIndex: 1)
        XCTAssertEqual(store.accents[3], 0)
        store.cycleAccent(atBeatIndex: 1)
        XCTAssertEqual(store.accents[3], 2)

        // Switching 6/8 reference to Eighth unlocks subdivision & swing (when 1/8) and maps beat dots 1:1
        store.bpmReference = .eighth
        XCTAssertFalse(store.isCompoundDottedQuarter)
        XCTAssertEqual(store.effectiveSubdivision, 2)
        XCTAssertTrue(store.isSwingEnabled)
        XCTAssertEqual(store.accentSlot(forBeatIndex: 1), 1)
    }

    func testHeadstockRoutingAndLeftHandedExtendedMirrorParity() throws {
        let store = TonusStore(stateFileURL: makeTempStateURL())
        let byId = Dictionary(uniqueKeysWithValues: store.presets.map { ($0.id, $0) })

        let guitar6 = try XCTUnwrap(byId["guitar-standard"])
        let bass4 = try XCTUnwrap(byId["bass-standard"])
        let bass5 = try XCTUnwrap(byId["bass-5-standard"])
        let bass6 = try XCTUnwrap(byId["bass-6-standard"])
        let guitar7 = try XCTUnwrap(byId["guitar-7-standard"])
        let guitar8 = try XCTUnwrap(byId["guitar-8-standard"])
        let guitar12 = try XCTUnwrap(byId["guitar-12-standard"])
        let uke = try XCTUnwrap(byId["ukulele-standard"])
        let violin = try XCTUnwrap(byId["violin-standard"])
        let doubleBass5 = try XCTUnwrap(byId["double-bass-5-string"])
        let banjo5 = try XCTUnwrap(byId["banjo-5-open-g"])
        let mandolin8 = try XCTUnwrap(byId["mandolin-8-standard"])
        let balalaika = try XCTUnwrap(byId["balalaika-prima"])
        let cavaquinho = try XCTUnwrap(byId["cavaquinho-standard"])

        XCTAssertTrue(HeadstockRouting.showsGuitarStyleSwitcher(preset: guitar6))
        XCTAssertFalse(HeadstockRouting.usesExtendedWoodCanvas(preset: guitar6))

        XCTAssertFalse(HeadstockRouting.showsGuitarStyleSwitcher(preset: bass6))
        XCTAssertTrue(HeadstockRouting.usesExtendedWoodCanvas(preset: bass6))
        XCTAssertTrue(HeadstockRouting.isMapleWood(preset: bass6))

        XCTAssertTrue(HeadstockRouting.usesExtendedWoodCanvas(preset: bass5))
        XCTAssertTrue(HeadstockRouting.isMapleWood(preset: bass5))
        XCTAssertTrue(HeadstockRouting.usesExtendedWoodCanvas(preset: guitar7))
        XCTAssertFalse(HeadstockRouting.isMapleWood(preset: guitar7))
        XCTAssertTrue(HeadstockRouting.usesExtendedWoodCanvas(preset: guitar8))

        XCTAssertFalse(HeadstockRouting.usesExtendedWoodCanvas(preset: bass4))
        XCTAssertFalse(HeadstockRouting.usesExtendedWoodCanvas(preset: uke))

        // Wave 2B (#3304): new headstock silhouettes, wood kinds, and zero ukulele-photo bleed
        XCTAssertTrue(HeadstockRouting.usesExtendedWoodCanvas(preset: guitar12))
        XCTAssertFalse(HeadstockRouting.showsGuitarStyleSwitcher(preset: guitar12))
        XCTAssertTrue(HeadstockRouting.showsOctaveOnDials(preset: guitar12))
        XCTAssertEqual(HeadstockRouting.woodKind(preset: guitar12), .rosewood)

        XCTAssertTrue(HeadstockRouting.usesExtendedWoodCanvas(preset: violin))
        XCTAssertEqual(HeadstockRouting.silhouette(for: violin), .scroll)
        XCTAssertEqual(HeadstockRouting.woodKind(preset: violin), .scrollSpruce)

        XCTAssertTrue(HeadstockRouting.usesExtendedWoodCanvas(preset: cavaquinho))
        XCTAssertEqual(HeadstockRouting.silhouette(for: cavaquinho), .scroll)

        XCTAssertTrue(HeadstockRouting.usesExtendedWoodCanvas(preset: doubleBass5))
        XCTAssertTrue(HeadstockRouting.isMapleWood(preset: doubleBass5))
        XCTAssertEqual(HeadstockRouting.silhouette(for: doubleBass5), .scroll)

        XCTAssertTrue(HeadstockRouting.usesExtendedWoodCanvas(preset: banjo5))
        XCTAssertEqual(HeadstockRouting.silhouette(for: banjo5), .banjo5)

        XCTAssertTrue(HeadstockRouting.usesExtendedWoodCanvas(preset: mandolin8))
        XCTAssertTrue(HeadstockRouting.showsOctaveOnDials(preset: mandolin8))

        XCTAssertTrue(HeadstockRouting.usesExtendedWoodCanvas(preset: balalaika))
        XCTAssertEqual(HeadstockRouting.silhouette(for: balalaika), .triangular)

        // Single-flip parity: un-mirrored canvas + scaleEffect(-1) == mirrored overlay for all raw X positions
        for rawPct in [16.5, 18.0, 35.5, 38.5, 45.0, 55.0, 61.5, 81.0, 82.0] {
            XCTAssertEqual(
                HeadstockRouting.canvasScreenX(rawPercent: rawPct, width: 340, leftHanded: false),
                HeadstockRouting.overlayScreenX(rawPercent: rawPct, width: 340, leftHanded: false),
                accuracy: 1e-6
            )
            XCTAssertEqual(
                HeadstockRouting.canvasScreenX(rawPercent: rawPct, width: 340, leftHanded: true),
                HeadstockRouting.overlayScreenX(rawPercent: rawPct, width: 340, leftHanded: true),
                accuracy: 1e-6
            )
        }
    }

    func testTuningCatalogFamiliesSearchAndPairedCourses() throws {
        let store = TonusStore(stateFileURL: makeTempStateURL())
        let builtin = store.builtinPresets
        XCTAssertEqual(builtin.count, 109)
        XCTAssertEqual(Set(builtin.map(\.id)).count, 109)

        let families = store.tuningFamilies
        XCTAssertEqual(families.count, 10)
        XCTAssertEqual(families.map(\.id), [
            "guitar", "bass", "ukulele", "violin-family", "banjo",
            "mandolin", "cavaquinho", "balalaika", "custom", "chromatic",
        ])

        XCTAssertEqual(TuningCatalogHelper.count(in: "guitar", builtin: builtin, custom: []), 48)
        XCTAssertEqual(TuningCatalogHelper.count(in: "bass", builtin: builtin, custom: []), 14)
        XCTAssertEqual(TuningCatalogHelper.count(in: "ukulele", builtin: builtin, custom: []), 8)
        XCTAssertEqual(TuningCatalogHelper.count(in: "violin-family", builtin: builtin, custom: []), 15)
        XCTAssertEqual(TuningCatalogHelper.count(in: "banjo", builtin: builtin, custom: []), 9)
        XCTAssertEqual(TuningCatalogHelper.count(in: "mandolin", builtin: builtin, custom: []), 5)
        XCTAssertEqual(TuningCatalogHelper.count(in: "cavaquinho", builtin: builtin, custom: []), 3)
        XCTAssertEqual(TuningCatalogHelper.count(in: "balalaika", builtin: builtin, custom: []), 6)
        XCTAssertEqual(TuningCatalogHelper.count(in: "chromatic", builtin: builtin, custom: []), 1)

        // All 13 legacy v1.0.0 preset IDs remain present
        let legacyIDs = [
            "guitar-standard", "guitar-drop-d", "guitar-half-step-down", "guitar-open-g", "guitar-dadgad",
            "guitar-7-standard", "guitar-8-standard", "bass-standard", "bass-5-standard", "bass-6-standard",
            "ukulele-standard", "ukulele-low-g", "chromatic",
        ]
        let idSet = Set(builtin.map(\.id))
        for lid in legacyIDs {
            XCTAssertTrue(idSet.contains(lid), "Missing legacy preset \(lid)")
        }

        // Variants ordering
        XCTAssertEqual(TuningCatalogHelper.variants(for: "guitar", presets: builtin), ["6-string", "7-string", "8-string", "12-string"])
        XCTAssertEqual(TuningCatalogHelper.variants(for: "bass", presets: builtin), ["4-string", "5-string", "6-string"])
        XCTAssertEqual(TuningCatalogHelper.variants(for: "violin-family", presets: builtin), ["violin", "viola", "cello", "double-bass"])

        // Live search across names, tokens, variants, and notes
        XCTAssertTrue(TuningCatalogHelper.search(query: "DADGAD", builtin: builtin, custom: []).contains { $0.id == "guitar-dadgad" })
        XCTAssertTrue(TuningCatalogHelper.search(query: "12-str", builtin: builtin, custom: []).contains { $0.id == "guitar-12-standard" })
        XCTAssertTrue(TuningCatalogHelper.search(query: "E5", builtin: builtin, custom: []).contains { $0.id == "violin-standard" })
        XCTAssertTrue(TuningCatalogHelper.search(query: "B0", builtin: builtin, custom: []).contains { $0.id == "bass-5-standard" })

        // 12-string paired course grouping yields 6 courses with unique string IDs
        let g12 = try XCTUnwrap(builtin.first { $0.id == "guitar-12-standard" })
        let courses12 = TuningCatalogHelper.groupedCourses(for: g12.strings)
        XCTAssertEqual(courses12.count, 6)
        XCTAssertTrue(courses12.allSatisfy { $0.count == 2 })
        XCTAssertEqual(Set(g12.strings.map(\.id)).count, 12)
        XCTAssertEqual(TuningCatalogHelper.compactBadge(for: g12), "12-Str")

        // 8-string mandolin groups into 4 paired courses
        let m8 = try XCTUnwrap(builtin.first { $0.id == "mandolin-8-standard" })
        XCTAssertEqual(TuningCatalogHelper.groupedCourses(for: m8.strings).count, 4)
        XCTAssertEqual(Set(m8.strings.map(\.id)).count, 8)

        // DSP profile mapping via instrumentKind
        XCTAssertEqual(builtin.first { $0.id == "violin-standard" }?.instrumentKind, .ukulele)
        XCTAssertEqual(builtin.first { $0.id == "double-bass-standard" }?.instrumentKind, .bass)
        XCTAssertEqual(builtin.first { $0.id == "banjo-5-open-g" }?.instrumentKind, .ukulele)
        XCTAssertEqual(builtin.first { $0.id == "mandolin-standard" }?.instrumentKind, .ukulele)
        XCTAssertEqual(builtin.first { $0.id == "balalaika-prima" }?.instrumentKind, .ukulele)
        XCTAssertEqual(builtin.first { $0.id == "viola-standard" }?.instrumentKind, .guitar)
        XCTAssertEqual(g12.instrumentKind, .guitar)
        XCTAssertFalse(g12.shouldSyncChordInstrument)

        // Violin/12-string/8-string do not mutate chordInstrument or leak into capo solver
        store.selectChordInstrument(.ukuleleHighG)
        store.selectPreset(try XCTUnwrap(builtin.first { $0.id == "violin-standard" }))
        XCTAssertEqual(store.chordInstrument, .ukuleleHighG)
        XCTAssertNil(store.capoSolverTuningLabel)
        store.selectPreset(g12)
        XCTAssertEqual(store.chordInstrument, .ukuleleHighG)
        XCTAssertNil(store.capoSolverTuningLabel)
    }

    func testCustomTuningCRUDPersistenceAndValidation() throws {
        let url = makeTempStateURL()
        let store = TonusStore(
            micAuthorizer: MockMicAuthorizer(status: .denied),
            inputDevicesProvider: { [] },
            startEngineHandler: { _, _, _ in },
            stateFileURL: url
        )
        XCTAssertTrue(store.customTunings.isEmpty)

        // Reject blank name
        let bad = store.saveCustomTuning(name: "   ", instrument: "guitar", midis: [40, 45, 50, 55, 59, 64], pairedCourses: false)
        XCTAssertNil(bad.preset)
        XCTAssertNotNil(bad.error)

        // Create & select a paired 12-string custom tuning
        let createdRes = store.saveCustomTuning(
            name: "My Custom 12",
            instrument: "guitar",
            midis: [50, 38, 57, 45, 62, 50, 67, 55, 59, 59, 64, 64],
            pairedCourses: true,
            select: true
        )
        let created = try XCTUnwrap(createdRes.preset, "save error: \(createdRes.error ?? "none")")
        XCTAssertNil(createdRes.error)
        XCTAssertTrue(created.isCustomPreset)
        XCTAssertTrue(created.pairedCourses)
        XCTAssertEqual(created.stringCount, 12)
        XCTAssertEqual(store.selectedPresetId, created.id)
        XCTAssertEqual(store.currentPreset?.id, created.id)
        XCTAssertEqual(store.customTunings.count, 1)

        // Persist & reload across fresh TonusStore instance
        let reloaded = TonusStore(
            micAuthorizer: MockMicAuthorizer(status: .denied),
            inputDevicesProvider: { [] },
            startEngineHandler: { _, _, _ in },
            stateFileURL: url
        )
        XCTAssertEqual(reloaded.customTunings.count, 1)
        XCTAssertEqual(reloaded.selectedPresetId, created.id)
        XCTAssertEqual(reloaded.currentPreset?.name.en, "My Custom 12")
        XCTAssertEqual(reloaded.currentPreset?.strings.map(\.midi), [50, 38, 57, 45, 62, 50, 67, 55, 59, 59, 64, 64])
        XCTAssertEqual(TuningCatalogHelper.groupedCourses(for: reloaded.currentPreset?.strings ?? []).count, 6)

        // Duplicate from built-in preset
        let dupRes = reloaded.duplicatePresetToCustom(presetId: "violin-standard", name: "My Fiddle", select: false)
        let dup = try XCTUnwrap(dupRes.preset, "dup error: \(dupRes.error ?? "none")")
        XCTAssertEqual(dup.instrument, "violin")
        XCTAssertEqual(dup.strings.count, 4)
        XCTAssertEqual(reloaded.customTunings.count, 2)

        // Delete active custom tuning resets cleanly to guitar-standard
        XCTAssertTrue(reloaded.deleteCustomTuning(id: created.id))
        XCTAssertEqual(reloaded.selectedPresetId, "guitar-standard")
        XCTAssertEqual(reloaded.customTunings.count, 1)
        XCTAssertEqual(reloaded.customTunings.first?.id, dup.id)

        // Delete remaining custom tuning
        XCTAssertTrue(reloaded.deleteCustomTuning(id: dup.id))
        XCTAssertTrue(reloaded.customTunings.isEmpty)
    }

    func testContextualSpaceShortcutAndBpmRampSteppers() throws {
        let url = makeTempStateURL()
        let engineRunning = Mutex(false)
        let store = TonusStore(
            micAuthorizer: MockMicAuthorizer(status: .denied),
            inputDevicesProvider: { [] },
            startEngineHandler: { _, _, _ in engineRunning.withLock { $0 = true } },
            startOutputEngineHandler: { _, _ in engineRunning.withLock { $0 = true } },
            isEngineRunningProvider: { engineRunning.withLock { $0 } },
            triggerPluckHandler: { _, _ in },
            stopEngineHandler: { engineRunning.withLock { $0 = false } },
            stateFileURL: url
        )

        // Tuner & Settings ignore Space
        store.selectedTab = .tuner
        XCTAssertFalse(store.canHandleSpaceShortcut)
        XCTAssertFalse(store.handleSpaceShortcut())
        store.selectedTab = .settings
        XCTAssertFalse(store.canHandleSpaceShortcut)
        XCTAssertFalse(store.handleSpaceShortcut())

        // Tempo toggles metronome
        store.selectedTab = .metronome
        XCTAssertTrue(store.canHandleSpaceShortcut)
        XCTAssertTrue(store.handleSpaceShortcut())
        XCTAssertTrue(store.metroRunning)
        XCTAssertTrue(store.handleSpaceShortcut())
        XCTAssertFalse(store.metroRunning)

        // Practice (Demo) toggles Play -> Pause -> Resume on Space, and Stop clears both
        store.selectedTab = .rhythms
        store.trainerMode = .demo
        XCTAssertTrue(store.canHandleSpaceShortcut)
        XCTAssertTrue(store.handleSpaceShortcut())
        XCTAssertTrue(store.trainerPlaying)
        XCTAssertFalse(store.trainerPaused)
        XCTAssertTrue(store.handleSpaceShortcut())
        XCTAssertTrue(store.trainerPlaying)
        XCTAssertTrue(store.trainerPaused)
        XCTAssertTrue(store.handleSpaceShortcut())
        XCTAssertTrue(store.trainerPlaying)
        XCTAssertFalse(store.trainerPaused)
        XCTAssertTrue(store.stopTrainerPlayback())
        XCTAssertFalse(store.trainerPlaying)
        XCTAssertFalse(store.trainerPaused)

        // Practice (Chord Drill) keeps Play <-> Stop on Space
        store.trainerMode = .chordDrill
        XCTAssertTrue(store.handleSpaceShortcut())
        XCTAssertTrue(store.trainerPlaying)
        XCTAssertTrue(store.handleSpaceShortcut())
        XCTAssertFalse(store.trainerPlaying)

        // Chords toggles chord audition
        store.selectedTab = .chords
        XCTAssertTrue(store.canHandleSpaceShortcut)
        XCTAssertTrue(store.handleSpaceShortcut())
        XCTAssertTrue(store.isAuditioningChord)
        XCTAssertTrue(store.handleSpaceShortcut())
        XCTAssertFalse(store.isAuditioningChord)

        // BPM Ramp steppers clamp cleanly and persist
        store.setTrainerStepBpm(0.1)
        XCTAssertEqual(store.trainerStepBpm, 0.5)
        store.setTrainerStepBpm(25.0)
        XCTAssertEqual(store.trainerStepBpm, 20.0)
        store.setTrainerStepBpm(2.5)
        XCTAssertEqual(store.trainerStepBpm, 2.5)

        store.setTrainerBarsPerStep(0)
        XCTAssertEqual(store.trainerBarsPerStep, 1)
        store.setTrainerBarsPerStep(99)
        XCTAssertEqual(store.trainerBarsPerStep, 64)
        store.setTrainerBarsPerStep(8)
        XCTAssertEqual(store.trainerBarsPerStep, 8)

        let reloaded = TonusStore(
            micAuthorizer: MockMicAuthorizer(status: .denied),
            inputDevicesProvider: { [] },
            startEngineHandler: { _, _, _ in },
            startOutputEngineHandler: { _, _ in },
            isEngineRunningProvider: { false },
            triggerPluckHandler: { _, _ in },
            stopEngineHandler: {},
            stateFileURL: url
        )
        XCTAssertEqual(reloaded.trainerStepBpm, 2.5)
        XCTAssertEqual(reloaded.trainerBarsPerStep, 8)
    }

    func testSlashModeRootSwitchSyncAndInstrumentFallback() throws {
        let store = TonusStore(
            micAuthorizer: MockMicAuthorizer(status: .denied),
            inputDevicesProvider: { [] },
            startEngineHandler: { _, _, _ in },
            startOutputEngineHandler: { _, _ in },
            isEngineRunningProvider: { false },
            triggerPluckHandler: { _, _ in },
            stopEngineHandler: {},
            stateFileURL: makeTempStateURL()
        )
        store.chordInstrument = .guitarStandard
        store.chordLibCategory = .slash
        store.selectLibraryChord(rootPC: 0, quality: 0, bassPC: 4) // C/E (+4)

        store.selectChordRoot(2) // D -> D/F# (+4)
        XCTAssertEqual(store.chordRootPC, 2)
        XCTAssertEqual(store.chordQuality, 0)
        XCTAssertEqual(store.chordSlashBassPC, 6)
        XCTAssertEqual(store.selectedLibraryVoicing?.rootPC, 2)
        XCTAssertEqual(store.selectedLibraryVoicing?.bassPC, 6)

        store.selectChordRoot(7) // G -> G/B (+4)
        XCTAssertEqual(store.chordRootPC, 7)
        XCTAssertEqual(store.chordSlashBassPC, 11)

        // Switching degree to /5 (C/G -> D/A) preserves fifth bass offset
        store.selectLibraryChord(rootPC: 0, quality: 0, bassPC: 7)
        store.selectChordRoot(2)
        XCTAssertEqual(store.chordQuality, 0)
        XCTAssertEqual(store.chordSlashBassPC, 9)

        // Every root stays synced in Slash mode on both Guitar and Ukulele High-G
        for inst in [TonusChordInstrumentKind.guitarStandard, .ukuleleHighG] {
            store.selectChordInstrument(inst)
            for root in UInt8(0)..<UInt8(12) {
                store.selectChordRoot(root)
                XCTAssertEqual(store.chordRootPC, root)
                XCTAssertNotNil(store.selectedLibraryVoicing)
                if let v = store.selectedLibraryVoicing {
                    XCTAssertEqual(v.rootPC, root)
                    XCTAssertEqual(v.bassPC, store.chordSlashBassPC)
                }
            }
        }
    }

    func testCapoPitchAlignmentBadgeAndTuningMismatchLabel() throws {
        let playedMidis = Mutex<[[Int32]]>([])
        let store = TonusStore(
            micAuthorizer: MockMicAuthorizer(status: .denied),
            inputDevicesProvider: { [] },
            startEngineHandler: { _, _, _ in },
            startOutputEngineHandler: { _, _ in },
            isEngineRunningProvider: { true },
            triggerPluckHandler: { _, _ in },
            triggerChordHandler: { midis, _, _, _, _, _ in
                playedMidis.withLock { $0.append(midis) }
            },
            stopEngineHandler: {},
            stateFileURL: makeTempStateURL()
        )
        store.setCapoFret(2)
        store.selectLibraryChord(rootPC: 0, quality: 0) // C major
        let hero = try XCTUnwrap(store.selectedLibraryVoicing)

        store.auditionVoicing(hero, capoOffset: 0)
        store.auditionVoicing(hero, capoOffset: Int32(store.capoFret))
        let captured = playedMidis.withLock { $0 }
        XCTAssertEqual(captured.count, 2)
        XCTAssertEqual(captured[1], captured[0].map { $0 + 2 })

        // Capo solver badges never leak raw "score N" and synth voicings carry real intervals
        XCTAssertFalse(store.solvedVoicings.isEmpty)
        for v in store.solvedVoicings {
            let badge = TonusChordText.capoVoicingBadge(for: v, capoFret: store.capoFret)
            XCTAssertFalse(badge.lowercased().contains("score"))
            XCTAssertTrue(badge.contains("fr") && badge.contains(" · "), "Unexpected badge format: \(badge)")
            let synth = TonusChordText.capoSynthVoicing(
                from: v,
                instrument: store.chordInstrument,
                rootPC: store.chordRootPC,
                quality: store.chordQuality,
                capoFret: store.capoFret,
                openMidis: store.activeCapoSolverOpenMidis
            )
            XCTAssertTrue(synth.intervals.contains(.r))
            XCTAssertNotEqual(synth.rootStringMask, 0)
            // Verify capo-relative diagram frets match baseFret window AND reconstruct exact absolute pitches
            for s in 0..<v.frets.count {
                if v.frets[s] < 0 {
                    XCTAssertEqual(synth.frets[s], -1)
                } else {
                    XCTAssertEqual(synth.frets[s] + Int8(store.capoFret), v.frets[s])
                    if synth.frets[s] > 0 {
                        XCTAssertGreaterThanOrEqual(synth.frets[s], Int8(synth.baseFret))
                        XCTAssertLessThan(synth.frets[s], Int8(synth.baseFret) + Int8(TonusMetrics.chordFretCount))
                    }
                }
            }
        }

        // Unique Capo voicing badges across all solved voicings (zero duplicate "2fr · Open")
        let uniqueBadges = store.capoBadgeTexts(for: store.solvedVoicings)
        XCTAssertEqual(uniqueBadges.count, store.solvedVoicings.count)
        XCTAssertEqual(Set(uniqueBadges).count, uniqueBadges.count, "Duplicate capo badges found: \(uniqueBadges)")

        // Drop D matching string count shows tuning label and adjusts open midis
        let dropD = try XCTUnwrap(store.presets.first { $0.id == "guitar-drop-d" })
        store.selectPreset(dropD)
        XCTAssertEqual(store.capoSolverTuningLabel, "Drop D")
        XCTAssertEqual(store.activeCapoSolverOpenMidis.first, 38)

        // 7-string guitar does not mismatch 6-string chord diagram solver
        let guitar7 = try XCTUnwrap(store.presets.first { $0.id == "guitar-7-standard" })
        store.selectPreset(guitar7)
        XCTAssertNil(store.capoSolverTuningLabel)
        XCTAssertEqual(store.activeCapoSolverOpenMidis, TonusChordInstrumentKind.guitarStandard.openMidis)
    }

    func testChordDrillLiveEditsSlotEditorAndStalePresetClear() throws {
        let pushedConfigs = Mutex<[TonusTrainerParams]>([])
        let store = TonusStore(
            micAuthorizer: MockMicAuthorizer(status: .denied),
            inputDevicesProvider: { [] },
            startEngineHandler: { _, _, _ in },
            startOutputEngineHandler: { _, _ in },
            isEngineRunningProvider: { true },
            triggerPluckHandler: { _, _ in },
            pushTrainerConfigHandler: { params in
                pushedConfigs.withLock { $0.append(params) }
            },
            stopEngineHandler: {},
            stateFileURL: makeTempStateURL()
        )
        let preset = try XCTUnwrap(store.practicePresets.first)
        let step = try XCTUnwrap(preset.steps.first)
        store.loadStarterDrillStep(preset: preset, step: step)
        XCTAssertEqual(store.trainerMode, .chordDrill)
        XCTAssertFalse(store.trainerPlaying)
        XCTAssertEqual(store.trainerBpm, Double(step.startBpm))
        XCTAssertTrue(store.trainerRampEnabled)
        XCTAssertEqual(store.trainerRampTargetBpm, Double(step.targetBpm))

        store.toggleTrainerPlayback()
        XCTAssertTrue(store.trainerPlaying)

        let baselinePushes = pushedConfigs.withLock { $0.count }
        store.setTrainerBeatsPerChord(8)
        store.setTrainerRampEnabled(false)
        store.setTrainerRampTargetBpm(148)
        store.setTrainerMicCheckEnabled(false)
        XCTAssertEqual(pushedConfigs.withLock { $0.count }, baselinePushes + 4)
        XCTAssertEqual(pushedConfigs.withLock { $0.last?.beatsPerChord }, 8)
        XCTAssertEqual(pushedConfigs.withLock { $0.last?.rampEnabled }, false)
        XCTAssertEqual(pushedConfigs.withLock { $0.last?.rampTargetBpmMilli }, 148_000)

        // Manual slot edit pushes live config immediately
        store.updateTrainerCustomSlot(at: 0, rootPC: 7, quality: 0)
        XCTAssertEqual(store.trainerCustomSlots[0].0, 7)
        XCTAssertEqual(pushedConfigs.withLock { $0.count }, baselinePushes + 5)

        // Enforce 2...4 slot bounds
        while store.trainerCustomSlots.count < 4 {
            store.addTrainerCustomSlot(rootPC: 5, quality: 0)
        }
        XCTAssertEqual(store.trainerCustomSlots.count, 4)
        store.addTrainerCustomSlot(rootPC: 2, quality: 1)
        XCTAssertEqual(store.trainerCustomSlots.count, 4)
        while store.trainerCustomSlots.count > 2 {
            store.removeTrainerCustomSlot(at: 0)
        }
        XCTAssertEqual(store.trainerCustomSlots.count, 2)
        store.removeTrainerCustomSlot(at: 0)
        XCTAssertEqual(store.trainerCustomSlots.count, 2)

        // Load progression & starred chords into slots
        let prog = try XCTUnwrap(store.progressions.first)
        store.trainerKeyPC = 2
        store.loadProgressionIntoTrainerCustomSlots(prog)
        XCTAssertGreaterThanOrEqual(store.trainerCustomSlots.count, 2)
        XCTAssertLessThanOrEqual(store.trainerCustomSlots.count, 4)

        store.starredChords = ["9:1:-1", "5:0:-1", "0:0:-1"]
        store.loadStarredChordsIntoTrainerCustomSlots()
        XCTAssertEqual(store.trainerCustomSlots.count, 3)
        XCTAssertEqual(store.trainerCustomSlots[0].0, 9)
        XCTAssertEqual(store.trainerCustomSlots[0].1, 1)
    }

    func testRealElapsedSecondsCalendarStreakAndAutoBestBpm() throws {
        var cal = Calendar(identifier: .gregorian)
        cal.timeZone = .current
        let day1 = try XCTUnwrap(cal.date(from: DateComponents(year: 2026, month: 12, day: 10, hour: 10, minute: 0)))
        let clock = Mutex(day1)
        let url = makeTempStateURL()

        let store = TonusStore(
            micAuthorizer: MockMicAuthorizer(status: .denied),
            inputDevicesProvider: { [] },
            startEngineHandler: { _, _, _ in },
            startOutputEngineHandler: { _, _ in },
            isEngineRunningProvider: { true },
            triggerPluckHandler: { _, _ in },
            pushTrainerConfigHandler: { _ in },
            stopEngineHandler: {},
            nowProvider: { clock.withLock { $0 } },
            stateFileURL: url
        )

        let preset = try XCTUnwrap(store.practicePresets.first)
        let step1 = try XCTUnwrap(preset.steps.first)
        store.loadStarterDrillStep(preset: preset, step: step1)
        store.toggleTrainerPlayback()

        // Practice for real 137 seconds — default 1-bar 4/4 count-in at 60 BPM (4 s) is excluded,
        // so stopping records 133 active seconds, streak 1, and best BPM.
        clock.withLock { $0 = day1.addingTimeInterval(137) }
        store.stopTrainerPlayback()
        XCTAssertEqual(store.trainerProgress.totalPracticeS, 133)
        XCTAssertEqual(store.trainerProgress.streakDays, 1)
        XCTAssertEqual(store.trainerProgress.patternBestBpm[step1.patternId], Double(step1.startBpm))

        // Sub-4s active practice with 0 practiced bars must NOT pollute streak or practice time
        store.toggleTrainerPlayback()
        clock.withLock { $0 = day1.addingTimeInterval(139) }
        store.stopTrainerPlayback()
        XCTAssertEqual(store.trainerProgress.totalPracticeS, 133)

        // Next calendar day practice (+45s incl. 4s count-in = 41 active s) increments streak to 2
        let day2 = try XCTUnwrap(cal.date(from: DateComponents(year: 2026, month: 12, day: 11, hour: 9, minute: 0)))
        clock.withLock { $0 = day2 }
        store.toggleTrainerPlayback()
        clock.withLock { $0 = day2.addingTimeInterval(45) }
        store.stopTrainerPlayback()
        XCTAssertEqual(store.trainerProgress.totalPracticeS, 174)
        XCTAssertEqual(store.trainerProgress.streakDays, 2)

        // 5-day gap resets streak cleanly to 1
        let day7 = try XCTUnwrap(cal.date(from: DateComponents(year: 2026, month: 12, day: 16, hour: 9, minute: 0)))
        clock.withLock { $0 = day7 }
        store.toggleTrainerPlayback()
        clock.withLock { $0 = day7.addingTimeInterval(10) }
        store.stopTrainerPlayback()
        XCTAssertEqual(store.trainerProgress.streakDays, 1)
    }

    func testThreeTabPracticeStudioCapoPreservationAndVariableSlotBeats() throws {
        // Practice Studio cleanly reduced to 3 focused modes
        XCTAssertEqual(TrainerStudioMode.allCases, [.demo, .chordDrill, .patternDrill])

        let store = TonusStore(
            micAuthorizer: MockMicAuthorizer(status: .denied),
            inputDevicesProvider: { [] },
            startEngineHandler: { _, _, _ in },
            startOutputEngineHandler: { _, _ in },
            isEngineRunningProvider: { true },
            triggerPluckHandler: { _, _ in },
            stopEngineHandler: {},
            stateFileURL: makeTempStateURL()
        )
        store.setCapoFret(2)
        store.selectLibraryChord(rootPC: 0, quality: 0) // C shape with Capo 2 -> sounds as D
        let cVoicing = try XCTUnwrap(store.selectedLibraryVoicing)
        store.openChordInPractice(cVoicing)
        XCTAssertEqual(store.capoFret, 2)
        XCTAssertEqual(store.selectedTab, .rhythms)
        XCTAssertFalse(store.useProgressionLoop)
        let params = store.buildTrainerParams()
        XCTAssertEqual(params.slots[0].openMidis.first, 42) // E2 + Capo 2 = F#2

        // Variable beats pass through from jazz-251 ([4, 4, 8]) and blues-12bar (48 beats = 12 bars)
        store.useProgressionLoop = true
        store.selectedProgressionId = "jazz-251"
        let jazzParams = store.buildTrainerParams()
        XCTAssertEqual(jazzParams.slots.map(\.beats), [4, 4, 8])

        store.selectedProgressionId = "blues-12bar"
        let bluesParams = store.buildTrainerParams()
        XCTAssertEqual(bluesParams.slots.reduce(0) { $0 + Int($1.beats) }, 48)
    }

    func testChordSearchParserStarredChordsPersistenceAndSpaceGuard() throws {
        // Search query parser edge cases
        let fSharpMin7 = TonusChordText.parseChordQuery("F#m7")
        XCTAssertEqual(fSharpMin7.first?.rootPC, 6)
        XCTAssertEqual(fSharpMin7.first?.quality, 4)
        XCTAssertEqual(fSharpMin7.first?.bassPC, -1)

        let cMin = TonusChordText.parseChordQuery("Cm")
        XCTAssertEqual(cMin.first?.rootPC, 0)
        XCTAssertEqual(cMin.first?.quality, 1)

        let dbMaj7 = TonusChordText.parseChordQuery("dbmaj7")
        XCTAssertEqual(dbMaj7.first?.rootPC, 1)
        XCTAssertEqual(dbMaj7.first?.quality, 3)

        let slashCE = TonusChordText.parseChordQuery("C/E")
        XCTAssertEqual(slashCE.first?.rootPC, 0)
        XCTAssertEqual(slashCE.first?.quality, 0)
        XCTAssertEqual(slashCE.first?.bassPC, 4)

        let bb7 = TonusChordText.parseChordQuery("bb7")
        XCTAssertEqual(bb7.first?.rootPC, 10)
        XCTAssertEqual(bb7.first?.quality, 2)

        XCTAssertTrue(TonusChordText.parseChordQuery("not-a-chord").isEmpty)

        // Starred chords persistence round-trip through Rust migrateStoreJSON
        let url = makeTempStateURL()
        let store = TonusStore(
            micAuthorizer: MockMicAuthorizer(status: .denied),
            inputDevicesProvider: { [] },
            startEngineHandler: { _, _, _ in },
            startOutputEngineHandler: { _, _ in },
            isEngineRunningProvider: { false },
            triggerPluckHandler: { _, _ in },
            stopEngineHandler: {},
            stateFileURL: url
        )

        store.toggleStarredChord(rootPC: 6, quality: 4, bassPC: -1) // F#m7
        store.toggleStarredChord(rootPC: 0, quality: 0, bassPC: 4)  // C/E
        XCTAssertTrue(store.isChordStarred(rootPC: 6, quality: 4))
        XCTAssertTrue(store.isChordStarred(rootPC: 0, quality: 0, bassPC: 4))
        XCTAssertEqual(store.starredChordItems().count, 2)

        let rawJSON = try String(contentsOf: url, encoding: .utf8)
        XCTAssertTrue(rawJSON.contains("starred_chords"))
        let migrated = try TonusTheoryAPI.migrateStoreJSON(rawJSON)
        XCTAssertTrue(migrated.contains("6:4:-1"))
        XCTAssertTrue(migrated.contains("0:0:4"))

        let reloaded = TonusStore(
            micAuthorizer: MockMicAuthorizer(status: .denied),
            inputDevicesProvider: { [] },
            startEngineHandler: { _, _, _ in },
            startOutputEngineHandler: { _, _ in },
            isEngineRunningProvider: { false },
            triggerPluckHandler: { _, _ in },
            stopEngineHandler: {},
            stateFileURL: url
        )
        XCTAssertEqual(reloaded.starredChords, ["6:4:-1", "0:0:4"])

        reloaded.toggleStarredChord(rootPC: 6, quality: 4, bassPC: -1)
        XCTAssertFalse(reloaded.isChordStarred(rootPC: 6, quality: 4))

        // Typing inside chord search suppresses global Space shortcut
        reloaded.selectedTab = .chords
        reloaded.isChordSearchFocused = false
        XCTAssertTrue(reloaded.canHandleSpaceShortcut)
        reloaded.isChordSearchFocused = true
        XCTAssertFalse(reloaded.canHandleSpaceShortcut)
    }

    func testLocalizationParityAndChromaticKeysAcrossAllFourLocales() throws {
        func flatten(_ obj: [String: Any], prefix: String = "") -> Set<String> {
            var out: Set<String> = []
            for (k, v) in obj {
                let path = prefix.isEmpty ? k : "\(prefix).\(k)"
                if let sub = v as? [String: Any] {
                    out.formUnion(flatten(sub, prefix: path))
                } else {
                    out.insert(path)
                }
            }
            return out
        }
        var keySets: [TonusLang: Set<String>] = [:]
        for lang in TonusLang.allCases {
            let url = try XCTUnwrap(
                Bundle.main.url(forResource: lang.rawValue, withExtension: "json", subdirectory: "i18n")
                    ?? Bundle.main.url(forResource: lang.rawValue, withExtension: "json"),
                "Missing bundled i18n JSON for \(lang.rawValue)"
            )
            let obj = try XCTUnwrap(JSONSerialization.jsonObject(with: Data(contentsOf: url)) as? [String: Any])
            keySets[lang] = flatten(obj)
        }
        let enKeys = try XCTUnwrap(keySets[.en])
        for lang in TonusLang.allCases {
            let lgKeys = try XCTUnwrap(keySets[lang])
            XCTAssertEqual(lgKeys, enKeys, "i18n parity mismatch for \(lang.rawValue)")
        }

        let store = TonusStore(stateFileURL: makeTempStateURL())
        for lang in TonusLang.allCases {
            store.lang = lang
            let title = store.t("tuner", "chromaticTitle", fallback: "FALLBACK")
            let desc = store.t("tuner", "chromaticDesc", fallback: "FALLBACK")
            let allTuned = store.t("tuner", "allTuned", fallback: "FALLBACK")
            let sensitivity = store.t("settings", "sensitivityTitle", fallback: "FALLBACK")
            let autoTheme = store.t("themes", "auto", fallback: "FALLBACK")
            XCTAssertNotEqual(title, "FALLBACK")
            XCTAssertNotEqual(desc, "FALLBACK")
            XCTAssertNotEqual(allTuned, "FALLBACK")
            XCTAssertNotEqual(sensitivity, "FALLBACK")
            XCTAssertNotEqual(autoTheme, "FALLBACK")
            if lang == .zh {
                XCTAssertNotEqual(title, "Chromatic Mode")
                XCTAssertNotEqual(allTuned, "All Tuned!")
                XCTAssertNotEqual(autoTheme, "Follow System")
                XCTAssertNotEqual(store.presetStepTitle(id: "g-open-3", fallback: "Island Strum Flow"), "Island Strum Flow")
                XCTAssertNotEqual(store.presetStepTitle(id: "g-pop-2", fallback: "Pop 8th Chuck Drive"), "Pop 8th Chuck Drive")
                if let island = store.libPatterns.first(where: { $0.id == "strum-folk-island" }) {
                    XCTAssertNotEqual(store.patternDisplayTitle(island), "Island Strum")
                }
            }
        }
        // Every bundled preset step and pattern has an explicit i18n entry in all 4 locales
        for preset in store.practicePresets {
            for step in preset.steps {
                for lang in TonusLang.allCases {
                    store.lang = lang
                    XCTAssertNotEqual(store.t("presetSteps", step.id, fallback: "MISSING"), "MISSING", "Missing presetSteps.\(step.id) in \(lang.rawValue)")
                }
            }
        }
        for pat in store.libPatterns {
            for lang in TonusLang.allCases {
                store.lang = lang
                XCTAssertNotEqual(store.t("patterns", pat.id, fallback: "MISSING"), "MISSING", "Missing patterns.\(pat.id) in \(lang.rawValue)")
            }
        }
    }

    func testMicSensitivityNoiseGatePersistenceAndQuietNylonPreservation() {
        let url = makeTempStateURL()
        let store = TonusStore(
            micAuthorizer: MockMicAuthorizer(status: .denied),
            inputDevicesProvider: { [] },
            startEngineHandler: { _, _, _ in },
            startOutputEngineHandler: { _, _ in },
            isEngineRunningProvider: { false },
            triggerPluckHandler: { _, _ in },
            stopEngineHandler: {},
            stateFileURL: url
        )
        XCTAssertEqual(store.noiseGateRms, TonusMetrics.noiseGateDefaultRms, accuracy: 1e-6)

        // Quiet nylon guitar threshold below 0.0020 must persist cleanly (never overwritten to 0.0040)
        store.setNoiseGateRms(0.0015)
        XCTAssertEqual(store.noiseGateRms, 0.0015, accuracy: 1e-6)

        let reloaded = TonusStore(
            micAuthorizer: MockMicAuthorizer(status: .denied),
            inputDevicesProvider: { [] },
            startEngineHandler: { _, _, _ in },
            startOutputEngineHandler: { _, _ in },
            isEngineRunningProvider: { false },
            triggerPluckHandler: { _, _ in },
            stopEngineHandler: {},
            stateFileURL: url
        )
        XCTAssertEqual(reloaded.noiseGateRms, 0.0015, accuracy: 1e-6)

        // Schema clamping rejects out-of-range values
        reloaded.setNoiseGateRms(0.0)
        XCTAssertEqual(reloaded.noiseGateRms, TonusMetrics.noiseGateSchemaMinRms, accuracy: 1e-6)
        reloaded.setNoiseGateRms(1.0)
        XCTAssertEqual(reloaded.noiseGateRms, TonusMetrics.noiseGateSchemaMaxRms, accuracy: 1e-6)
    }

    func testAllTunedStateResetAndCompletionChime() throws {
        let chordCalls = Mutex<Int>(0)
        let store = TonusStore(
            micAuthorizer: MockMicAuthorizer(status: .denied),
            inputDevicesProvider: { [] },
            startEngineHandler: { _, _, _ in },
            startOutputEngineHandler: { _, _ in },
            isEngineRunningProvider: { true },
            triggerPluckHandler: { _, _ in },
            triggerChordHandler: { _, _, _, _, _, _ in
                chordCalls.withLock { $0 += 1 }
            },
            stopEngineHandler: {},
            stateFileURL: makeTempStateURL()
        )
        let preset = try XCTUnwrap(store.currentPreset)
        XCTAssertFalse(store.isAllTuned)
        for str in preset.strings.dropLast() {
            store.tunedStrings.insert(str.id)
        }
        XCTAssertFalse(store.isAllTuned)
        store.tunedStrings.insert(preset.strings.last!.id)
        XCTAssertTrue(store.isAllTuned)

        // Output-only completion chime executes without touching mic
        store.playAllTunedChime()
        XCTAssertEqual(chordCalls.withLock { $0 }, 1)

        // Reset clears all tuned markers
        store.resetTunedStrings()
        XCTAssertFalse(store.isAllTuned)
        XCTAssertTrue(store.tunedStrings.isEmpty)
    }

    func testFollowSystemThemeResolutionPersistenceAndSplitMinWidth() async throws {
        let url = makeTempStateURL()
        let store = TonusStore(
            micAuthorizer: MockMicAuthorizer(status: .denied),
            inputDevicesProvider: { [] },
            startEngineHandler: { _, _, _ in },
            startOutputEngineHandler: { _, _ in },
            isEngineRunningProvider: { false },
            triggerPluckHandler: { _, _ in },
            stopEngineHandler: {},
            stateFileURL: url
        )
        store.theme = .auto
        store.saveState()

        store.updateSystemColorScheme(isDark: false)
        XCTAssertEqual(store.resolvedTheme, .auto)
        XCTAssertTrue(store.usesSystemAccent)
        XCTAssertNil(store.uiTint)
        store.updateSystemColorScheme(isDark: true)
        XCTAssertEqual(store.resolvedTheme, .auto)
        XCTAssertTrue(store.usesSystemAccent)
        XCTAssertNil(store.uiTint)

        // Verify Rust migrateStoreJSON preserves "auto" theme AND advanced metro fields
        XCTAssertEqual(TonusMetroPreset.catalog.count, 22)
        if let mixed = TonusMetroPreset.preset(id: "mix-44-2223") {
            store.applyMetroPreset(mixed)
            store.polyEnabled = true
            store.polyPulses = 5
            store.gapPlayBars = 3
            store.gapMuteBars = 1
            store.saveState()
        }
        let raw = try String(contentsOf: url, encoding: .utf8)
        let migrated = try TonusTheoryAPI.migrateStoreJSON(raw)
        XCTAssertTrue(migrated.contains("\"auto\""))
        XCTAssertTrue(migrated.contains("mix-44-2223"))

        let reloaded = TonusStore(
            micAuthorizer: MockMicAuthorizer(status: .denied),
            inputDevicesProvider: { [] },
            startEngineHandler: { _, _, _ in },
            startOutputEngineHandler: { _, _ in },
            isEngineRunningProvider: { false },
            triggerPluckHandler: { _, _ in },
            stopEngineHandler: {},
            stateFileURL: url
        )
        XCTAssertEqual(reloaded.theme, .auto)
        XCTAssertEqual(reloaded.rhythmPresetId, "mix-44-2223")
        XCTAssertEqual(reloaded.beatSubdivisions, [2, 2, 2, 3])
        XCTAssertTrue(reloaded.polyEnabled)
        XCTAssertEqual(reloaded.polyPulses, 5)
        XCTAssertEqual(reloaded.gapPlayBars, 3)
        XCTAssertEqual(reloaded.gapMuteBars, 1)
        XCTAssertTrue(reloaded.metroAdvancedEnabled)

        // Min window width keeps Tuner side-by-side (980 - 220 - 40 = 720 >= 680)
        let minDetailWidth = TonusMetrics.windowMinWidth - TonusMetrics.sidebarIdealWidth - (TonusMetrics.spaceXL * 2)
        XCTAssertGreaterThanOrEqual(minDetailWidth, TonusMetrics.tunerSplitMinWidth)

        // Context-aware audioErrorNeedsMicSettings flag
        _ = await reloaded.startMic()
        XCTAssertTrue(reloaded.audioErrorNeedsMicSettings)
        XCTAssertNotNil(reloaded.audioErrorMessage)
        reloaded.dismissAudioError()
        XCTAssertFalse(reloaded.audioErrorNeedsMicSettings)
        XCTAssertNil(reloaded.audioErrorMessage)

        let failingOutputStore = TonusStore(
            micAuthorizer: MockMicAuthorizer(status: .denied),
            inputDevicesProvider: { [] },
            startEngineHandler: { _, _, _ in },
            startOutputEngineHandler: { _, _ in
                throw TonusAudioEngineError.formatInitFailed
            },
            isEngineRunningProvider: { false },
            triggerPluckHandler: { _, _ in },
            stopEngineHandler: {},
            stateFileURL: makeTempStateURL()
        )
        XCTAssertFalse(failingOutputStore.ensureOutputAudioRunning())
        XCTAssertFalse(failingOutputStore.audioErrorNeedsMicSettings)
        XCTAssertNotNil(failingOutputStore.audioErrorMessage)
    }

    func testPass2ErgonomicsSidebarTapShortcutTheoryAndTerminology() {
        // 1. 4-item macOS sidebar, 5-item iOS TabView intact
        XCTAssertEqual(TonusTab.macSidebarTabs, [.tuner, .metronome, .chords, .rhythms])
        XCTAssertEqual(TonusTab.allCases.count, 5)

        // 2. Tap Tempo [T] shortcut only active on Tempo when not editing BPM text
        let store = TonusStore(stateFileURL: makeTempStateURL())
        store.selectedTab = .tuner
        XCTAssertFalse(store.canHandleTapTempoShortcut)
        store.selectedTab = .chords
        XCTAssertFalse(store.canHandleTapTempoShortcut)
        store.selectedTab = .rhythms
        XCTAssertFalse(store.canHandleTapTempoShortcut)
        store.selectedTab = .settings
        XCTAssertFalse(store.canHandleTapTempoShortcut)
        store.selectedTab = .metronome
        store.isEditingBpm = false
        XCTAssertTrue(store.canHandleTapTempoShortcut)
        store.isEditingBpm = true
        XCTAssertFalse(store.canHandleTapTempoShortcut)

        // 3. Chord spelling & interval formulas (including bass-first slash D/F#)
        let cMaj = TonusChordText.chordNotesAndIntervals(rootPC: 0, quality: 0)
        XCTAssertEqual(cMaj.notes, ["C", "E", "G"])
        XCTAssertEqual(cMaj.intervals, ["1", "3", "5"])
        XCTAssertNil(cMaj.bassNote)

        let fSharpMin7 = TonusChordText.chordNotesAndIntervals(rootPC: 6, quality: 4)
        XCTAssertEqual(fSharpMin7.notes, ["F#", "A", "C#", "E"])
        XCTAssertEqual(fSharpMin7.intervals, ["1", "♭3", "5", "♭7"])

        let dOverFSharp = TonusChordText.chordNotesAndIntervals(rootPC: 2, quality: 0, bassPC: 6)
        XCTAssertEqual(dOverFSharp.notes, ["F#", "D", "A"])
        XCTAssertEqual(dOverFSharp.intervals, ["1", "3", "5"])
        XCTAssertEqual(dOverFSharp.bassNote, "F#")

        // 4. Unified "BPM Ramp" naming across all 4 locales
        for lang in TonusLang.allCases {
            store.lang = lang
            XCTAssertEqual(
                store.t("practice", "tempoRamp", fallback: "A"),
                store.t("metronome", "trainer", fallback: "B"),
                "BPM Ramp naming mismatch in \(lang.rawValue)"
            )
            XCTAssertNotEqual(store.t("tuner", "listenLabel", fallback: "MISSING"), "MISSING")
            XCTAssertNotEqual(store.t("tuner", "locked", fallback: "MISSING"), "MISSING")
            XCTAssertNotEqual(store.t("tuner", "capoChordsPill", fallback: "MISSING"), "MISSING")
        }
    }

    func testBugZeroSweepUkuleleCapoMicRearmAndI18n() async throws {
        let metroCmds = Mutex<[TonusMetroCommand]>([])
        let trainerCmds = Mutex<[UInt32]>([])
        let pushedConfigs = Mutex<[TonusTrainerParams]>([])
        let audioStopCount = Mutex(0)
        let outputStartCount = Mutex(0)

        let store = TonusStore(
            micAuthorizer: MockMicAuthorizer(status: .authorized),
            inputDevicesProvider: { [AudioInputDeviceOption(id: "mic-1", name: "Mic 1"), AudioInputDeviceOption(id: "mic-2", name: "Mic 2")] },
            startEngineHandler: { _, _, _ in },
            startOutputEngineHandler: { _, _ in outputStartCount.withLock { $0 += 1 } },
            isEngineRunningProvider: { true },
            triggerPluckHandler: { _, _ in },
            triggerChordHandler: { _, _, _, _, _, _ in },
            pushTrainerConfigHandler: { p in pushedConfigs.withLock { $0.append(p) } },
            updateMetronomeHandler: { _ in },
            metronomeTransportHandler: { cmd in metroCmds.withLock { $0.append(cmd) } },
            trainerTransportHandler: { cmd in trainerCmds.withLock { $0.append(cmd) } },
            stopEngineHandler: { audioStopCount.withLock { $0 += 1 } },
            stateFileURL: makeTempStateURL()
        )

        // 1. Selecting a Ukulele pattern auto-switches to 4-string Ukulele & Nylon
        let ukePat = try XCTUnwrap(store.libPatterns.first { $0.id == "strum-uke-island-chuck" })
        store.selectChordInstrument(.guitarStandard)
        XCTAssertEqual(store.chordInstrument, .guitarStandard)
        store.selectPattern(ukePat)
        XCTAssertEqual(store.chordInstrument, .ukuleleHighG)
        XCTAssertEqual(store.selectedPresetId, "ukulele-standard")
        XCTAssertEqual(store.stringMaterial, .nylon)
        XCTAssertEqual(store.trainerSlotDisplays().first?.voicing.numStrings, 4)

        let lowGPat = try XCTUnwrap(store.libPatterns.first { $0.id == "pick-uke-lowg-travis" })
        store.selectPattern(lowGPat)
        XCTAssertEqual(store.chordInstrument, .ukuleleLowG)
        XCTAssertEqual(store.selectedPresetId, "ukulele-low-g")

        // 2. Uke Hi-G / Lo-G Capo solver never cross-pollinates
        store.selectChordInstrument(.ukuleleHighG)
        XCTAssertEqual(store.activeCapoSolverOpenMidis, [67, 60, 64, 69])
        XCTAssertNil(store.capoSolverTuningLabel)
        store.selectChordInstrument(.ukuleleLowG)
        XCTAssertEqual(store.activeCapoSolverOpenMidis, [55, 60, 64, 69])
        XCTAssertNil(store.capoSolverTuningLabel)

        // 3. Capo voicing selection updates top Hero & slash capo filters by bass pitch class
        store.selectChordInstrument(.guitarStandard)
        store.selectLibraryChord(rootPC: 2, quality: 0, bassPC: -1)
        store.setCapoFret(2)
        let firstSolved = try XCTUnwrap(store.solvedVoicings.first)
        store.selectedCapoVoicingId = firstSolved.id
        XCTAssertEqual(store.selectedCapoHeroVoicing?.id, firstSolved.id)
        XCTAssertEqual(store.activeHeroVoicing?.id, firstSolved.id)

        store.selectLibraryChord(rootPC: 2, quality: 0, bassPC: 6) // D/F#
        for res in store.solvedVoicings {
            let open = store.activeCapoSolverOpenMidis
            let lowest = zip(res.frets, open).compactMap { f, o in f >= 0 ? o + Int32(f) : nil }.min()
            XCTAssertEqual(lowest.map { Int($0 % 12) }, 6)
        }

        // 4. Material picker feeds buildTrainerParams()
        store.stringMaterial = .nylon
        XCTAssertEqual(store.buildTrainerParams().material, .nylon)
        store.stringMaterial = .steel
        XCTAssertEqual(store.buildTrainerParams().material, .steel)

        // 5. startMic(), selectInputDevice(), and toggleMic() off re-arm active Metronome / Practice
        store.startMetronome()
        XCTAssertTrue(store.metroRunning)
        metroCmds.withLock { $0.removeAll() }
        let micOk = await store.startMic()
        XCTAssertTrue(micOk)
        XCTAssertTrue(store.metroRunning)
        XCTAssertEqual(metroCmds.withLock { $0 }, [.start])

        metroCmds.withLock { $0.removeAll() }
        store.selectInputDevice("mic-2")
        XCTAssertTrue(store.metroRunning)
        XCTAssertEqual(metroCmds.withLock { $0 }, [.start])

        metroCmds.withLock { $0.removeAll() }
        let outBefore = outputStartCount.withLock { $0 }
        store.toggleMic() // downgrade to output-only, keep metronome alive!
        XCTAssertFalse(store.micActive)
        XCTAssertTrue(store.metroRunning)
        XCTAssertGreaterThan(outputStartCount.withLock { $0 }, outBefore)
        XCTAssertEqual(metroCmds.withLock { $0 }, [.start])

        store.stopMetronome()
        store.selectedTab = .rhythms
        store.toggleTrainerPlayback()
        XCTAssertTrue(store.trainerPlaying)
        trainerCmds.withLock { $0.removeAll() }
        _ = await store.startMic()
        XCTAssertTrue(store.trainerPlaying)
        XCTAssertEqual(trainerCmds.withLock { $0 }, [0])
        store.stopTrainerPlayback()

        // 6. Space shortcut suppressed when Settings window is active
        store.selectedTab = .metronome
        store.isSettingsWindowFocused = true
        XCTAssertFalse(store.canHandleSpaceShortcut)
        store.isSettingsWindowFocused = false
        XCTAssertTrue(store.canHandleSpaceShortcut)

        // 7. zh/ja i18n fixes + all 20 progressions localized across all 4 locales
        store.lang = .zh
        XCTAssertEqual(store.t("metronome", "beatLabel", fallback: ""), "拍")
        XCTAssertEqual(store.t("chords", "seventh", fallback: ""), "七和弦")
        XCTAssertFalse(store.t("metronome", "trainerDesc", fallback: "").contains("4"))
        store.lang = .ja
        XCTAssertEqual(store.t("instruments", "ukeLowG", fallback: ""), "ウクレレ Low-G")
        for lang in TonusLang.allCases {
            store.lang = lang
            for prog in store.progressions {
                XCTAssertNotEqual(
                    store.t("progressions", prog.id, fallback: "MISSING"),
                    "MISSING",
                    "Missing progression translation \(prog.id) in \(lang.rawValue)"
                )
            }
        }
    }

    func testPracticeMixVolumeMuteCapoLabelAndLocaleConsistency() {
        let stateURL = makeTempStateURL()
        let store = TonusStore(stateFileURL: stateURL)
        store.setMetroVolume(0.42, persist: true)
        store.setPracticeGuitarVolume(0.77, persist: true)
        XCTAssertEqual(store.metroVolume, 0.42, accuracy: 0.001)
        XCTAssertEqual(store.practiceGuitarVolume, 0.77, accuracy: 0.001)
        XCTAssertEqual(store.mixParams().metroGain, 0.42, accuracy: 0.001)
        XCTAssertEqual(store.mixParams().guitarGain, 0.77, accuracy: 0.001)

        // Verify persistence roundtrip through schema_v1 JSON
        let reloaded = TonusStore(stateFileURL: stateURL)
        XCTAssertEqual(reloaded.metroVolume, 0.42, accuracy: 0.001)
        XCTAssertEqual(reloaded.practiceGuitarVolume, 0.77, accuracy: 0.001)

        store.toggleMetroMute()
        XCTAssertEqual(store.metroVolume, 0.0, accuracy: 0.001)
        store.toggleMetroMute()
        XCTAssertEqual(store.metroVolume, 0.42, accuracy: 0.001)

        store.toggleGuitarMute()
        XCTAssertEqual(store.practiceGuitarVolume, 0.0, accuracy: 0.001)
        store.toggleGuitarMute()
        XCTAssertEqual(store.practiceGuitarVolume, 0.77, accuracy: 0.001)

        // Capo sounding label shows sounding chord + capo + shape
        store.lang = .en
        XCTAssertEqual(
            store.practiceChordDisplayLabel(rootPC: 0, quality: 0, bassPC: -1, capoFret: 0, flats: false),
            "C"
        )
        XCTAssertEqual(
            store.practiceChordDisplayLabel(rootPC: 0, quality: 0, bassPC: -1, capoFret: 2, flats: false),
            "D · Capo 2 (C)"
        )
        store.lang = .zh
        XCTAssertEqual(store.t("practice", "timelineMute", fallback: ""), "切音")
        XCTAssertEqual(store.t("practice", "legendMute", fallback: ""), "切音")

        let requiredKeys = [
            "metroVolume", "guitarVolume", "clickVoice", "materialLabel",
            "legendDown", "legendUp", "legendBass", "legendTreble",
            "swingBadge", "capoSoundingFormat", "muteClickHelp", "muteGuitarHelp",
        ]
        for lang in TonusLang.allCases {
            store.lang = lang
            for key in requiredKeys {
                XCTAssertNotEqual(
                    store.t("practice", key, fallback: "MISSING"),
                    "MISSING",
                    "Missing practice.\(key) in \(lang.rawValue)"
                )
            }
        }
    }

    func testPass3CraftMenuBarPaletteHintCapoAndShortcuts() throws {
        // 1. Harmonized fretboard finger palette shares single source and never equals emerald accent or amber root ring
        let legend = TonusStudioColor.fingerLegendEntries
        XCTAssertEqual(legend.map(\.label), ["1", "2", "3", "4"])
        XCTAssertEqual(legend.count, 4)
        let emerald = TonusThemeID.emerald.palette.accent
        let paper = TonusThemeID.paper.palette.accent
        let allFingers = [
            TonusStudioColor.fingerIndex,
            TonusStudioColor.fingerMiddle,
            TonusStudioColor.fingerRing,
            TonusStudioColor.fingerPinky,
        ]
        for color in allFingers {
            XCTAssertNotEqual(color, emerald)
            XCTAssertNotEqual(color, paper)
            XCTAssertNotEqual(color, TonusStudioColor.rootRingAmber)
        }
        XCTAssertEqual(TonusStudioColor.fingerColor(1), TonusStudioColor.fingerIndex)
        XCTAssertEqual(TonusStudioColor.fingerColor(2), TonusStudioColor.fingerMiddle)
        XCTAssertEqual(TonusStudioColor.fingerColor(3), TonusStudioColor.fingerRing)
        XCTAssertEqual(TonusStudioColor.fingerColor(4), TonusStudioColor.fingerPinky)
        XCTAssertNil(TonusStudioColor.fingerColor(0))
        XCTAssertEqual(Set([
            TonusStudioColor.fingerIndex,
            TonusStudioColor.fingerMiddle,
            TonusStudioColor.fingerRing,
            TonusStudioColor.fingerPinky,
        ]).count, 4)

        // 2. Tuner first-run hint persists in injected UserDefaults and hides when active or dismissed
        let suiteName = "tonus.pass3.tests.\(UUID().uuidString)"
        let defaults = try XCTUnwrap(UserDefaults(suiteName: suiteName))
        defer { defaults.removePersistentDomain(forName: suiteName) }

        let stateURL = makeTempStateURL()
        let fresh = TonusStore(stateFileURL: stateURL, userDefaults: defaults)
        XCTAssertFalse(fresh.tunerHintDismissed)
        XCTAssertTrue(fresh.shouldShowTunerHint)

        fresh.micActive = true
        XCTAssertFalse(fresh.shouldShowTunerHint)
        fresh.micActive = false
        XCTAssertTrue(fresh.shouldShowTunerHint)

        fresh.dismissTunerHint()
        XCTAssertTrue(fresh.tunerHintDismissed)
        XCTAssertFalse(fresh.shouldShowTunerHint)

        let reloaded = TonusStore(stateFileURL: stateURL, userDefaults: defaults)
        XCTAssertTrue(reloaded.tunerHintDismissed)
        XCTAssertFalse(reloaded.shouldShowTunerHint)

        // 3. Capo "Shape / Sounding" transposition math (D/F# + Capo 2 -> E/G#, Bm + Capo 2 -> C#m)
        XCTAssertEqual(
            TonusChordText.transposedChordSymbol(rootPC: 2, quality: 0, bassPC: 6, semitones: 2, flats: false),
            "E/G#"
        )
        XCTAssertEqual(
            TonusChordText.transposedChordSymbol(rootPC: 11, quality: 1, bassPC: -1, semitones: 2, flats: false),
            "C#m"
        )
        XCTAssertEqual(
            TonusChordText.transposedChordSymbol(rootPC: 0, quality: 0, bassPC: -1, semitones: 3, flats: true),
            "Eb"
        )
        XCTAssertEqual(
            TonusChordText.transposedChordSymbol(rootPC: 2, quality: 0, bassPC: 6, semitones: 0, flats: false),
            "D/F#"
        )

        // 4. MenuBarExtra mini chromatic readout summary (idle + active pitch)
        let idleSummary = fresh.menuBarPitchSummary()
        XCTAssertFalse(idleSummary.hasSignal)
        XCTAssertFalse(idleSummary.inTune)
        XCTAssertEqual(idleSummary.noteLabel, "—")
        XCTAssertEqual(idleSummary.centsLabel, "— ¢")
        XCTAssertEqual(idleSummary.centsNorm, 0.0, accuracy: 0.001)

        fresh.selectedStringIndex = 2 // D3
        fresh.frame = TonusFrameSnapshot(
            frameIndex: 10, frequencyHz: 149.0, targetFrequencyHz: 146.832,
            cents: 25.0, confidence: 0.98, rms: 0.2, db: -14.0,
            detectedMidi: 50, matchedStringIndex: 2,
            signalState: .pitch, direction: .high, inTune: false, chimeTriggered: false,
            micBlankActive: false, decayFrozen: false, metroBeatIndex: 0, metroSubIndex: 0,
            metroBarCount: 1, metroBpmMilli: 100_000, metroEventFlags: 0
        )
        // Stopped microphone must NOT display a stale live pitch or suppress the first-run hint.
        fresh.micActive = false
        fresh.tunerHintDismissed = false
        let staleSummary = fresh.menuBarPitchSummary()
        XCTAssertFalse(staleSummary.hasSignal)
        XCTAssertFalse(staleSummary.inTune)
        XCTAssertEqual(staleSummary.noteLabel, "—")
        XCTAssertEqual(staleSummary.centsLabel, "— ¢")
        XCTAssertTrue(fresh.shouldShowTunerHint)

        // Active mic surfaces live pitch summary cleanly.
        fresh.micActive = true
        let activeSummary = fresh.menuBarPitchSummary()
        XCTAssertTrue(activeSummary.hasSignal)
        XCTAssertFalse(activeSummary.inTune)
        XCTAssertEqual(activeSummary.noteLabel, "D")
        XCTAssertEqual(activeSummary.centsLabel, "+25 ¢")
        XCTAssertEqual(activeSummary.centsNorm, 0.5, accuracy: 0.001)
        XCTAssertEqual(activeSummary.hzLabel, "149.0 Hz")

        // Unmatched pitch (matchedStringIndex = -1) computes cents against detectedMidi, NOT nearest preset string.
        fresh.temperament = .equal
        fresh.frame = TonusFrameSnapshot(
            frameIndex: 11, frequencyHz: 92.499, targetFrequencyHz: 82.407,
            cents: 200.0, confidence: 0.96, rms: 0.2, db: -14.0,
            detectedMidi: 42, matchedStringIndex: -1, // F#2
            signalState: .pitch, direction: .high, inTune: false, chimeTriggered: false,
            micBlankActive: false, decayFrozen: false, metroBeatIndex: 0, metroSubIndex: 0,
            metroBarCount: 1, metroBpmMilli: 100_000, metroEventFlags: 0
        )
        let unmatchedSummary = fresh.menuBarPitchSummary()
        XCTAssertTrue(unmatchedSummary.hasSignal)
        XCTAssertFalse(unmatchedSummary.inTune)
        XCTAssertEqual(unmatchedSummary.noteLabel, "F#")
        XCTAssertEqual(unmatchedSummary.cents, 0.0, accuracy: 0.1)
        XCTAssertEqual(unmatchedSummary.centsLabel, "0 ¢")
        XCTAssertEqual(unmatchedSummary.centsNorm, 0.0, accuracy: 0.01)

        // Chromatic mode returns matchedStringIndex = -1 with inTune = true; preserve inTune highlight.
        fresh.frame = TonusFrameSnapshot(
            frameIndex: 12, frequencyHz: 440.0, targetFrequencyHz: 440.0,
            cents: 0.0, confidence: 0.99, rms: 0.25, db: -12.0,
            detectedMidi: 69, matchedStringIndex: -1, // Chromatic A4
            signalState: .pitch, direction: .perfect, inTune: true, chimeTriggered: false,
            micBlankActive: false, decayFrozen: false, metroBeatIndex: 0, metroSubIndex: 0,
            metroBarCount: 1, metroBpmMilli: 100_000, metroEventFlags: 0
        )
        let chromaticSummary = fresh.menuBarPitchSummary()
        XCTAssertTrue(chromaticSummary.hasSignal)
        XCTAssertTrue(chromaticSummary.inTune)
        XCTAssertEqual(chromaticSummary.noteLabel, "A")
        XCTAssertEqual(chromaticSummary.cents, 0.0, accuracy: 0.05)
        XCTAssertEqual(chromaticSummary.centsLabel, "0 ¢")

        // Independent reference frequencies derived directly from core/tonus-theory/src/pitch.rs ratios
        // across all 5 temperaments and multiple pitch classes (A4=69 is 440.0 Hz in equal/just/pythagorean/meantone; sweetened offsets A4 by -2.0c).
        fresh.micActive = false
        let independentRefs: [(TonusTemperamentKind, Int32, Double)] = [
            (.equal,       40, 82.406889),   // E2
            (.equal,       50, 146.832384),  // D3
            (.equal,       69, 440.000000),  // A4
            (.just,        69, 440.000000),  // A4 invariant
            (.just,        50, 148.500000),  // D3 = A4 * 27/80 (146.832 * 2^((3.91+15.64)/1200) = 148.4997)
            (.just,        55, 198.000000),  // G3 = A4 * 9/20   (195.998 * 2^((1.96+15.64)/1200) = 198.000)
            (.pythagorean, 69, 440.000000),  // A4 invariant
            (.pythagorean, 40, 82.500000),   // E2 = A4 * 3/16   (82.407 * 2^((7.82-5.87)/1200) = 82.500)
            (.pythagorean, 50, 146.666667),  // D3 = A4 * 1/3    (146.832 * 2^((3.91-5.87)/1200) = 146.666)
            (.meantone,    69, 440.000000),  // A4 invariant
            (.meantone,    50, 147.122990),  // D3 = ET * 2^((-6.84+10.26)/1200)
            (.sweetened,   69, 439.491993),  // A4 = ET * 2^(-2.0/1200)
            (.sweetened,   50, 146.662845),  // D3 = ET * 2^(-2.0/1200)
            (.sweetened,   40, 82.359301),   // E2 = ET * 2^(-1.0/1200)
        ]
        for (temp, midi, expectedHz) in independentRefs {
            fresh.temperament = temp
            XCTAssertEqual(
                fresh.targetFrequencyHz(midi: midi),
                expectedHz,
                accuracy: 0.01,
                "Mismatch for \(temp) MIDI \(midi)"
            )
        }
        fresh.temperament = .just
        fresh.selectedStringIndex = 2 // D3 -> 148.5 Hz
        fresh.autoMode = true
        XCTAssertEqual(fresh.menuBarPitchSummary().hzLabel, "—")
        fresh.autoMode = false
        XCTAssertEqual(fresh.menuBarPitchSummary().hzLabel, "148.5 Hz")
        fresh.autoMode = true

        // 5. All Pass 3 i18n keys present in EVERY locale independently (zero English fallback masking).
        let requiredKeys: [(String, String)] = [
            ("tuner", "firstRunHint"),
            ("tuner", "dismissHint"),
            ("chords", "capoViewShape"),
            ("chords", "capoViewSounding"),
            ("chords", "capoShapeBadge"),
            ("chords", "capoShapeSoundsAs"),
            ("chords", "capoSoundingBadge"),
            ("menuBar", "openTonus"),
            ("menuBar", "quit"),
            ("menuBar", "tunerTitle"),
            ("menuBar", "tempoTitle"),
            ("menuBar", "listen"),
            ("menuBar", "stop"),
            ("shortcuts", "menuTitle"),
            ("shortcuts", "sheetTitle"),
            ("shortcuts", "done"),
            ("shortcuts", "space"),
            ("shortcuts", "tapTempo"),
            ("shortcuts", "toggleMic"),
            ("shortcuts", "switchTabs"),
            ("shortcuts", "openSettings"),
            ("shortcuts", "escape"),
            ("shortcuts", "showShortcuts"),
        ]
        for lang in TonusLang.allCases {
            for (section, key) in requiredKeys {
                let raw = fresh.catalog.rawValue(lang, section, key)
                XCTAssertNotNil(raw, "Missing \(lang.rawValue) key \(section).\(key)")
                XCTAssertFalse(raw?.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty ?? true, "Empty \(lang.rawValue) key \(section).\(key)")
            }
        }
    }

    func testAudit2976ValidateBeforeTeardownColdMixAndPracticeCredit() async throws {
        // 1. Cold metronome launch pushes persisted mute/volumes BEFORE first output handle starts.
        let coldURL = makeTempStateURL()
        try FileManager.default.createDirectory(at: coldURL.deletingLastPathComponent(), withIntermediateDirectories: true)
        var saved = TonusPersistedState()
        saved.metronome.metroVolume = 0.0
        saved.metronome.guitarVolume = 0.35
        saved.tuner.guitarVolume = 0.35
        try JSONEncoder().encode(saved).write(to: coldURL, options: .atomic)

        let events = Mutex<[String]>([])
        let pushedMixes = Mutex<[TonusMixParams]>([])
        let coldRunning = Mutex(false)
        let coldStore = TonusStore(
            micAuthorizer: MockMicAuthorizer(status: .denied),
            inputDevicesProvider: { [] },
            startEngineHandler: { _, _, _ in
                events.withLock { $0.append("startFull") }
            },
            startOutputEngineHandler: { _, _ in
                events.withLock { $0.append("startOut") }
                coldRunning.withLock { $0 = true }
            },
            isEngineRunningProvider: { coldRunning.withLock { $0 } },
            updateMixHandler: { params in
                events.withLock { $0.append("mix:\(String(format: "%.2f", params.metroGain)):\(String(format: "%.2f", params.guitarGain))") }
                pushedMixes.withLock { $0.append(params) }
            },
            metronomeTransportHandler: { cmd in
                events.withLock { $0.append("metro:\(cmd)") }
            },
            stopEngineHandler: { coldRunning.withLock { $0 = false } },
            stateFileURL: coldURL
        )
        XCTAssertEqual(coldStore.metroVolume, 0.0, accuracy: 0.001)
        XCTAssertEqual(coldStore.practiceGuitarVolume, 0.35, accuracy: 0.001)
        // Before any slider change or syncEngine(), start metronome cold:
        coldStore.startMetronome()
        let evs = events.withLock { $0 }
        let startOutIdx = try XCTUnwrap(evs.firstIndex(of: "startOut"))
        let metroStartIdx = try XCTUnwrap(evs.firstIndex(where: { $0.hasPrefix("metro:") }))
        let mixBeforeStart = try XCTUnwrap(evs[..<startOutIdx].last(where: { $0.hasPrefix("mix:") }))
        XCTAssertEqual(mixBeforeStart, "mix:0.00:0.35")
        XCTAssertLessThan(startOutIdx, metroStartIdx)
        XCTAssertEqual(pushedMixes.withLock { $0.last?.metroGain ?? -1 }, 0.0, accuracy: 0.001)
        XCTAssertEqual(pushedMixes.withLock { $0.last?.guitarGain ?? -1 }, 0.35, accuracy: 0.001)
        coldStore.stopMetronome()

        // 2. Mic enable failure AFTER output teardown during playback restores output OR stops controls with zero ghost credit.
        var cal = Calendar(identifier: .gregorian)
        cal.timeZone = .current
        let t0 = try XCTUnwrap(cal.date(from: DateComponents(year: 2026, month: 12, day: 24, hour: 12, minute: 0)))
        let clock = Mutex(t0)

        let running = Mutex(false)
        let shouldFailRestore = Mutex(false)
        let restoreCount = Mutex(0)
        let trainerCmds = Mutex<[UInt32]>([])
        let recoverStore = TonusStore(
            micAuthorizer: MockMicAuthorizer(status: .authorized),
            inputDevicesProvider: { [] },
            startEngineHandler: { _, _, _ in
                // Simulate teardown followed by failure during full-duplex init.
                running.withLock { $0 = false }
                throw TonusAudioEngineError.invalidInputFormat
            },
            startOutputEngineHandler: { _, _ in
                if shouldFailRestore.withLock({ $0 }) {
                    throw TonusAudioEngineError.formatInitFailed
                }
                restoreCount.withLock { $0 += 1 }
                running.withLock { $0 = true }
            },
            isEngineRunningProvider: { running.withLock { $0 } },
            trainerTransportHandler: { cmd in trainerCmds.withLock { $0.append(cmd) } },
            stopEngineHandler: { running.withLock { $0 = false } },
            nowProvider: { clock.withLock { $0 } },
            stateFileURL: makeTempStateURL()
        )
        // Case 2a: Restore succeeds during metronome playback.
        recoverStore.startMetronome()
        XCTAssertTrue(recoverStore.metroRunning)
        let okA = await recoverStore.startMic()
        XCTAssertFalse(okA)
        XCTAssertFalse(recoverStore.micActive)
        XCTAssertTrue(recoverStore.metroRunning)
        XCTAssertGreaterThanOrEqual(restoreCount.withLock { $0 }, 2)
        recoverStore.stopMetronome()

        // Case 2b: Teardown + restore ALSO fails during trainer playback -> stops controls with zero ghost credit.
        recoverStore.selectedTab = .rhythms
        recoverStore.trainerMode = .patternDrill
        recoverStore.trainerBpm = 90
        recoverStore.toggleTrainerPlayback()
        XCTAssertTrue(recoverStore.trainerPlaying)
        clock.withLock { $0 = t0.addingTimeInterval(10) }
        shouldFailRestore.withLock { $0 = true }
        let okB = await recoverStore.startMic()
        XCTAssertFalse(okB)
        XCTAssertFalse(recoverStore.micActive)
        XCTAssertFalse(recoverStore.trainerPlaying)
        XCTAssertEqual(recoverStore.transportOwner, .none)
        XCTAssertEqual(recoverStore.trainerProgress.totalPracticeS, 0)
        XCTAssertTrue(recoverStore.trainerProgress.patternBestBpm.isEmpty)

        // Case 2c: Pre-teardown failure (engine still running) leaves trainer running uninterrupted without reset.
        let keepRunning = Mutex(true)
        let cmdsKeep = Mutex<[UInt32]>([])
        let intactStore = TonusStore(
            micAuthorizer: MockMicAuthorizer(status: .authorized),
            inputDevicesProvider: { [] },
            startEngineHandler: { _, _, _ in
                // Do NOT flip keepRunning: mimics validation throwing before stopLocked().
                throw TonusAudioEngineError.invalidInputFormat
            },
            startOutputEngineHandler: { _, _ in keepRunning.withLock { $0 = true } },
            isEngineRunningProvider: { keepRunning.withLock { $0 } },
            trainerTransportHandler: { cmd in cmdsKeep.withLock { $0.append(cmd) } },
            stopEngineHandler: { keepRunning.withLock { $0 = false } },
            nowProvider: { clock.withLock { $0 } },
            stateFileURL: makeTempStateURL()
        )
        intactStore.selectedTab = .rhythms
        intactStore.trainerMode = .patternDrill
        intactStore.toggleTrainerPlayback()
        cmdsKeep.withLock { $0.removeAll() }
        let okC = await intactStore.startMic()
        XCTAssertFalse(okC)
        XCTAssertFalse(intactStore.micActive)
        XCTAssertTrue(intactStore.trainerPlaying)
        XCTAssertTrue(cmdsKeep.withLock { $0.isEmpty }, "pre-teardown validation failure must not reset playing transport")
        intactStore.stopTrainerPlayback(recordCredit: false)

        // 3. Practice credit hygiene: exclude count-in, respect live inCountIn veto, and credit per pattern ID.
        let creditClock = Mutex(t0)
        let creditStore = TonusStore(
            micAuthorizer: MockMicAuthorizer(status: .denied),
            inputDevicesProvider: { [] },
            startEngineHandler: { _, _, _ in },
            startOutputEngineHandler: { _, _ in },
            isEngineRunningProvider: { true },
            trainerTransportHandler: { _ in },
            stopEngineHandler: {},
            nowProvider: { creditClock.withLock { $0 } },
            stateFileURL: makeTempStateURL()
        )
        let patA = try XCTUnwrap(creditStore.libPatterns.first { $0.id == "strum-folk-basic" })
        let patB = try XCTUnwrap(creditStore.libPatterns.first { $0.id == "strum-folk-island" })
        creditStore.selectedTab = .rhythms
        creditStore.trainerMode = .chordDrill
        creditStore.selectPattern(patA)
        creditStore.trainerBpm = 60
        creditStore.trainerCountInBars = 2 // 2 bars of 4/4 @ 60 BPM = 8 s count-in

        // Stopping 5 s into an 8 s count-in earns ZERO time, ZERO streak, and ZERO best BPM.
        creditStore.toggleTrainerPlayback()
        creditClock.withLock { $0 = t0.addingTimeInterval(5) }
        creditStore.stopTrainerPlayback()
        XCTAssertEqual(creditStore.trainerProgress.totalPracticeS, 0)
        XCTAssertEqual(creditStore.trainerProgress.streakDays, 0)
        XCTAssertNil(creditStore.trainerProgress.patternBestBpm[patA.id])

        // Live DSP frame still in count-in vetoes credit even past 8 s wall clock.
        creditClock.withLock { $0 = t0.addingTimeInterval(20) }
        creditStore.toggleTrainerPlayback()
        let countInFrame = TonusTrainerFrameSnapshot(
            playing: true, inCountIn: true, countInBeatsLeft: 1,
            activeChordSlot: 0, nextChordSlot: 1, beatsUntilChange: 4,
            activeFingerMask: 0, activeAction: 0, activeStep: -1,
            pluckedStringMask: 0, micMatchScoreQ8: 0, practiceBar: 0,
            currentBpmMilli: 60_000, lastOnsetErrMs: 0, stringPulseQ8: (0, 0, 0, 0, 0, 0, 0, 0)
        )
        creditStore.observeLiveTrainerFrame(countInFrame, now: t0.addingTimeInterval(29))
        creditClock.withLock { $0 = t0.addingTimeInterval(32) }
        creditStore.stopTrainerPlayback()
        XCTAssertEqual(creditStore.trainerProgress.totalPracticeS, 0)
        XCTAssertNil(creditStore.trainerProgress.patternBestBpm[patA.id])

        // Play pattern A for 5 active seconds, switch to pattern B, stop immediately: credit ONLY pattern A.
        creditStore.trainerMode = .patternDrill
        creditStore.selectPattern(patA)
        creditStore.trainerBpm = 92
        creditStore.trainerSpeedPct = 100
        let tStart = t0.addingTimeInterval(100)
        creditClock.withLock { $0 = tStart }
        creditStore.toggleTrainerPlayback()
        creditClock.withLock { $0 = tStart.addingTimeInterval(5) }
        creditStore.selectPattern(patB)
        creditStore.stopTrainerPlayback()
        XCTAssertEqual(creditStore.trainerProgress.totalPracticeS, 5)
        XCTAssertEqual(creditStore.trainerProgress.patternBestBpm[patA.id], 92)
        XCTAssertNil(creditStore.trainerProgress.patternBestBpm[patB.id], "pattern B must not inherit pattern A's practice credit")
    }

    func testAllSixStringsToneReferenceAndManualOverrideAfterLiveMatch() throws {
        let plucks = Mutex<[(Int32, TonusMaterialKind)]>([])
        let running = Mutex(true)
        let store = TonusStore(
            micAuthorizer: MockMicAuthorizer(status: .authorized),
            inputDevicesProvider: { [] },
            startEngineHandler: { _, _, _ in running.withLock { $0 = true } },
            startOutputEngineHandler: { _, _ in running.withLock { $0 = true } },
            isEngineRunningProvider: { running.withLock { $0 } },
            triggerPluckHandler: { midi, mat in plucks.withLock { $0.append((midi, mat)) } },
            stopEngineHandler: { running.withLock { $0 = false } },
            stateFileURL: makeTempStateURL()
        )
        let strings = try XCTUnwrap(store.currentPreset?.strings)
        XCTAssertEqual(strings.map(\.id), ["E2", "A2", "D3", "G3", "B3", "E4"])
        XCTAssertEqual(strings.map(\.midi), [40, 45, 50, 55, 59, 64])
        XCTAssertEqual(strings.map(\.stringNumber), [6, 5, 4, 3, 2, 1])

        // 1. Explicit selection & Tone playback for every string (E2..E4, incl. G3=55 & B3=59).
        for (idx, str) in strings.enumerated() {
            plucks.withLock { $0.removeAll() }
            store.pluckString(str, index: idx)
            XCTAssertFalse(store.autoMode)
            XCTAssertEqual(store.selectedStringIndex, idx)
            XCTAssertEqual(store.resolvedTargetString()?.midi, str.midi)
            store.playReferenceTone()
            XCTAssertEqual(plucks.withLock { $0.map(\.0) }, [str.midi, str.midi], "Mismatch for explicit \(str.id)")
        }

        // 2. Live pitch match in auto mode resolves Tone button dynamically for every string.
        store.autoMode = true
        store.micActive = true
        store.selectedStringIndex = 0 // E2
        for (idx, str) in strings.enumerated() {
            let hz = Float(store.targetFrequencyHz(midi: str.midi))
            store.frame = TonusFrameSnapshot(
                frameIndex: UInt64(idx + 1), frequencyHz: hz, targetFrequencyHz: hz,
                cents: 0.0, confidence: 0.99, rms: 0.2, db: -14.0,
                detectedMidi: str.midi, matchedStringIndex: Int32(idx),
                signalState: .pitch, direction: .perfect, inTune: true, chimeTriggered: false,
                micBlankActive: false, decayFrozen: false, metroBeatIndex: 0, metroSubIndex: 0,
                metroBarCount: 1, metroBpmMilli: 100_000, metroEventFlags: 0
            )
            plucks.withLock { $0.removeAll() }
            XCTAssertEqual(store.resolvedTargetString()?.midi, str.midi)
            store.playReferenceTone()
            XCTAssertEqual(plucks.withLock { $0.map(\.0) }, [str.midi], "Mismatch for live-matched \(str.id)")
        }

        // 3. Manual override to G3 (index 3, string 3) and B3 (index 4, string 2) while stale matched frame says E2 (0).
        for manualIdx in [3, 4] {
            let str = strings[manualIdx]
            store.frame = TonusFrameSnapshot(
                frameIndex: 99, frequencyHz: 82.41, targetFrequencyHz: 82.41,
                cents: 0.0, confidence: 0.99, rms: 0.2, db: -14.0,
                detectedMidi: 40, matchedStringIndex: 0,
                signalState: .pitch, direction: .perfect, inTune: true, chimeTriggered: false,
                micBlankActive: false, decayFrozen: false, metroBeatIndex: 0, metroSubIndex: 0,
                metroBarCount: 1, metroBpmMilli: 100_000, metroEventFlags: 0
            )
            plucks.withLock { $0.removeAll() }
            store.pluckString(str, index: manualIdx)
            XCTAssertEqual(store.resolvedTargetString()?.midi, str.midi)
            store.playReferenceTone()
            XCTAssertEqual(plucks.withLock { $0.map(\.0) }, [str.midi, str.midi], "Manual override failed for \(str.id)")
        }

        // 4. Stale matchedStringIndex with silent/idle signal or stopped mic falls back to selectedStringIndex.
        store.autoMode = true
        store.selectedStringIndex = 4 // B3 (59)
        store.frame = TonusFrameSnapshot(
            frameIndex: 100, frequencyHz: 0, targetFrequencyHz: 0,
            cents: 0, confidence: 0, rms: 0, db: -80,
            detectedMidi: 40, matchedStringIndex: 0,
            signalState: .silent, direction: .none, inTune: false, chimeTriggered: false,
            micBlankActive: false, decayFrozen: false, metroBeatIndex: 0, metroSubIndex: 0,
            metroBarCount: 1, metroBpmMilli: 100_000, metroEventFlags: 0
        )
        plucks.withLock { $0.removeAll() }
        XCTAssertEqual(store.resolvedTargetString()?.midi, 59)
        store.playReferenceTone()
        XCTAssertEqual(plucks.withLock { $0.map(\.0) }, [59])

        // 5. Stopping mic and switching preset clear stale frame.
        store.toggleMic()
        XCTAssertFalse(store.micActive)
        XCTAssertEqual(store.frame.signalState, .idle)
        XCTAssertEqual(store.frame.matchedStringIndex, -1)

        if let dropD = store.presets.first(where: { $0.id == "guitar-drop-d" }) {
            store.frame = TonusFrameSnapshot(
                frameIndex: 101, frequencyHz: 196.0, targetFrequencyHz: 196.0,
                cents: 0, confidence: 0.98, rms: 0.2, db: -14.0,
                detectedMidi: 55, matchedStringIndex: 3,
                signalState: .pitch, direction: .perfect, inTune: true, chimeTriggered: false,
                micBlankActive: false, decayFrozen: false, metroBeatIndex: 0, metroSubIndex: 0,
                metroBarCount: 1, metroBpmMilli: 100_000, metroEventFlags: 0
            )
            store.selectPreset(dropD)
            XCTAssertEqual(store.frame.signalState, .idle)
            XCTAssertEqual(store.frame.matchedStringIndex, -1)
        }
    }

    func testStopAcknowledgmentFailureKeepsRunningAndSecondCountInSplitsSegment() async throws {
        // 1. Rejected Stop keeps running state and surfaces error until retry succeeds.
        let running = Mutex(true)
        let allowStop = Mutex(false)
        let ackStore = TonusStore(
            micAuthorizer: MockMicAuthorizer(status: .denied),
            inputDevicesProvider: { [] },
            startEngineHandler: { _, _, _ in running.withLock { $0 = true } },
            startOutputEngineHandler: { _, _ in running.withLock { $0 = true } },
            isEngineRunningProvider: { running.withLock { $0 } },
            metronomeTransportResultHandler: { cmd in
                if cmd == .stop || cmd == .reset { return allowStop.withLock { $0 } }
                return true
            },
            trainerTransportResultHandler: { cmd in
                if cmd == 1 { return allowStop.withLock { $0 } }
                return true
            },
            stopEngineHandler: { running.withLock { $0 = false } },
            stateFileURL: makeTempStateURL()
        )
        ackStore.startMetronome()
        XCTAssertTrue(ackStore.metroRunning)
        XCTAssertFalse(ackStore.stopMetronome())
        XCTAssertTrue(ackStore.metroRunning)
        XCTAssertEqual(ackStore.transportOwner, .metronome)
        XCTAssertNotNil(ackStore.audioErrorMessage)
        allowStop.withLock { $0 = true }
        XCTAssertTrue(ackStore.stopMetronome())
        XCTAssertFalse(ackStore.metroRunning)
        XCTAssertEqual(ackStore.transportOwner, .none)

        // Same for trainer stop acknowledgment.
        allowStop.withLock { $0 = false }
        ackStore.selectedTab = .rhythms
        ackStore.trainerMode = .patternDrill
        ackStore.toggleTrainerPlayback()
        XCTAssertTrue(ackStore.trainerPlaying)
        XCTAssertFalse(ackStore.stopTrainerPlayback())
        XCTAssertTrue(ackStore.trainerPlaying)
        XCTAssertEqual(ackStore.transportOwner, .trainer)
        allowStop.withLock { $0 = true }
        XCTAssertTrue(ackStore.stopTrainerPlayback(recordCredit: false))
        XCTAssertFalse(ackStore.trainerPlaying)
        XCTAssertEqual(ackStore.transportOwner, .none)

        // 2. Exact Finding #5 repro: 60 BPM, 2 bars 4/4 count-in (8 s), 1 s post-count-in,
        //    successful mic toggle restarts count-in, stop 5 s into restarted count-in:
        //    only 1 eligible second, 0 totalPracticeS, 0 streak, nil best BPM.
        var cal = Calendar(identifier: .gregorian)
        cal.timeZone = .current
        let t0 = try XCTUnwrap(cal.date(from: DateComponents(year: 2026, month: 12, day: 24, hour: 13, minute: 0)))
        let clock = Mutex(t0)
        let splitStore = TonusStore(
            micAuthorizer: MockMicAuthorizer(status: .authorized),
            inputDevicesProvider: { [] },
            startEngineHandler: { _, _, _ in },
            startOutputEngineHandler: { _, _ in },
            isEngineRunningProvider: { true },
            trainerTransportResultHandler: { _ in true },
            stopEngineHandler: {},
            nowProvider: { clock.withLock { $0 } },
            stateFileURL: makeTempStateURL()
        )
        let patA = try XCTUnwrap(splitStore.libPatterns.first { $0.id == "strum-folk-basic" })
        splitStore.selectedTab = .rhythms
        splitStore.trainerMode = .chordDrill
        splitStore.selectPattern(patA)
        splitStore.trainerBpm = 60
        splitStore.trainerCountInBars = 2 // 8 s count-in

        splitStore.toggleTrainerPlayback()
        // Live frame leaves count-in at t+8
        let liveFrame = TonusTrainerFrameSnapshot(
            playing: true, inCountIn: false, countInBeatsLeft: 0,
            activeChordSlot: 0, nextChordSlot: 1, beatsUntilChange: 4,
            activeFingerMask: 0, activeAction: 0, activeStep: 0,
            pluckedStringMask: 0, micMatchScoreQ8: 0, practiceBar: 0,
            currentBpmMilli: 60_000, lastOnsetErrMs: 0, stringPulseQ8: (0, 0, 0, 0, 0, 0, 0, 0)
        )
        splitStore.observeLiveTrainerFrame(liveFrame, now: t0.addingTimeInterval(8))
        // Practice 1 s post-count-in, then successfully toggle mic ON (restarts count-in!)
        clock.withLock { $0 = t0.addingTimeInterval(9) }
        let micOk = await splitStore.startMic()
        XCTAssertTrue(micOk)
        XCTAssertEqual(splitStore.pendingTrainerEligibleSeconds, 1)
        // Stop 5 s into restarted 8 s count-in -> must still have only 1 eligible second, no credit/streak/best BPM
        clock.withLock { $0 = t0.addingTimeInterval(14) }
        splitStore.stopTrainerPlayback()
        XCTAssertEqual(splitStore.trainerProgress.totalPracticeS, 0)
        XCTAssertEqual(splitStore.trainerProgress.streakDays, 0)
        XCTAssertNil(splitStore.trainerProgress.patternBestBpm[patA.id])

        // Control: 4 s post-count-in + mic toggle + 5 s into restarted count-in -> exactly 4 s (NOT 9 s)
        let t1 = t0.addingTimeInterval(100)
        clock.withLock { $0 = t1 }
        splitStore.toggleTrainerPlayback()
        splitStore.observeLiveTrainerFrame(liveFrame, now: t1.addingTimeInterval(8))
        clock.withLock { $0 = t1.addingTimeInterval(12) }
        splitStore.toggleMic() // stops mic while trainer plays -> restarts count-in & splits segment
        XCTAssertEqual(splitStore.pendingTrainerEligibleSeconds, 4)
        clock.withLock { $0 = t1.addingTimeInterval(17) }
        splitStore.stopTrainerPlayback()
        XCTAssertEqual(splitStore.trainerProgress.totalPracticeS, 4)
        XCTAssertEqual(splitStore.trainerProgress.patternBestBpm[patA.id], 60)
    }

    func testTonus3035UnifiedSignalStatesNoFakeSilenceAndCompletionReset() async throws {
        let store = TonusStore(
            micAuthorizer: MockMicAuthorizer(status: .authorized),
            inputDevicesProvider: { [] },
            startEngineHandler: { _, _, _ in },
            startOutputEngineHandler: { _, _ in },
            isEngineRunningProvider: { true },
            stopEngineHandler: {},
            stateFileURL: makeTempStateURL()
        )
        // Silence in auto mode must NEVER show fake E2 or 0 ¢
        store.autoMode = true
        let idle = store.menuBarPitchSummary()
        XCTAssertFalse(idle.hasSignal)
        XCTAssertEqual(idle.noteLabel, "—")
        XCTAssertEqual(idle.centsLabel, "— ¢")
        XCTAssertEqual(idle.hzLabel, "—")

        // Identifying state withdraws target, cents, direction, inTune, and completion mark
        store.micActive = true
        store.frame = TonusFrameSnapshot(
            frameIndex: 10, frequencyHz: 0, targetFrequencyHz: 0,
            cents: 0, confidence: 0, rms: 0.14, db: -17,
            detectedMidi: 0, matchedStringIndex: -1,
            signalState: .identifying, direction: .none, inTune: false, chimeTriggered: false,
            micBlankActive: false, decayFrozen: false, metroBeatIndex: 0, metroSubIndex: 0,
            metroBarCount: 1, metroBpmMilli: 100_000, metroEventFlags: 0
        )
        let idSummary = store.menuBarPitchSummary()
        XCTAssertFalse(idSummary.hasSignal)
        XCTAssertFalse(idSummary.inTune)
        XCTAssertEqual(idSummary.noteLabel, "—")
        XCTAssertEqual(idSummary.centsLabel, "— ¢")

        // Manual lock wrong-string keeps user target note and withdraws direction & inTune
        store.autoMode = false
        store.selectedStringIndex = 2 // D3
        store.frame = TonusFrameSnapshot(
            frameIndex: 11, frequencyHz: 110.07, targetFrequencyHz: 146.832,
            cents: 0, confidence: 0.94, rms: 0.16, db: -16,
            detectedMidi: 45, matchedStringIndex: 2,
            signalState: .wrongString, direction: .none, inTune: false, chimeTriggered: false,
            micBlankActive: false, decayFrozen: false, metroBeatIndex: 0, metroSubIndex: 0,
            metroBarCount: 1, metroBpmMilli: 100_000, metroEventFlags: 0
        )
        let wrongSummary = store.menuBarPitchSummary()
        XCTAssertFalse(wrongSummary.hasSignal)
        XCTAssertFalse(wrongSummary.inTune)
        XCTAssertEqual(wrongSummary.noteLabel, "D")
        XCTAssertEqual(wrongSummary.centsLabel, "— ¢")

        // Chime blanking suppresses inTune even if stale signalState == .pitch
        store.autoMode = true
        store.frame = TonusFrameSnapshot(
            frameIndex: 12, frequencyHz: 146.832, targetFrequencyHz: 146.832,
            cents: 0.2, confidence: 0.99, rms: 0.2, db: -14,
            detectedMidi: 50, matchedStringIndex: 2,
            signalState: .pitch, direction: .perfect, inTune: true, chimeTriggered: false,
            micBlankActive: true, decayFrozen: false, metroBeatIndex: 0, metroSubIndex: 0,
            metroBarCount: 1, metroBpmMilli: 100_000, metroEventFlags: 0
        )
        let blankSummary = store.menuBarPitchSummary()
        XCTAssertFalse(blankSummary.hasSignal)
        XCTAssertFalse(blankSummary.inTune)
        XCTAssertFalse(store.isDirectionPillSuppressed)

        // Fresh mic session clears completion marks
        store.micActive = false
        store.tunedStrings = ["E2", "A2"]
        let started = await store.startMic()
        XCTAssertTrue(started)
        XCTAssertTrue(store.tunedStrings.isEmpty)
        store.toggleMic()
    }

    func testTunerGaugeHeroDisplaySilenceAllTunedIdentifyingAndChimeBlanking() {
        let store = TonusStore(
            micAuthorizer: MockMicAuthorizer(status: .authorized),
            inputDevicesProvider: { [] },
            startEngineHandler: { _, _, _ in },
            startOutputEngineHandler: { _, _ in },
            isEngineRunningProvider: { true },
            stopEngineHandler: {},
            stateFileURL: makeTempStateURL()
        )

        // 1. Silence / idle in auto mode: never fake E2/0c and never "—"
        store.autoMode = true
        store.tunedStrings = []
        XCTAssertEqual(TunerGaugeHeroState.resolve(store: store), .idlePlaceholder)
        XCTAssertEqual(store.menuBarPitchSummary().centsLabel, "— ¢")

        // 2. All strings tuned in auto silence -> clean green checkmark (.allTuned), never "—"
        if let preset = store.currentPreset {
            store.tunedStrings = Set(preset.strings.map(\.id))
        }
        XCTAssertTrue(store.isAllTuned)
        XCTAssertEqual(TunerGaugeHeroState.resolve(store: store), .allTuned)

        // 3. String-switch identifying state -> subtle waveform (.identifying), never "—"
        store.tunedStrings = ["E2"]
        store.micActive = true
        store.frame = TonusFrameSnapshot(
            frameIndex: 20, frequencyHz: 0, targetFrequencyHz: 0,
            cents: 0, confidence: 0, rms: 0.12, db: -18.0,
            detectedMidi: 0, matchedStringIndex: -1,
            signalState: .identifying, direction: .none, inTune: false, chimeTriggered: false,
            micBlankActive: false, decayFrozen: false, metroBeatIndex: 0, metroSubIndex: 0,
            metroBarCount: 1, metroBpmMilli: 100_000, metroEventFlags: 0
        )
        XCTAssertEqual(TunerGaugeHeroState.resolve(store: store), .identifying)

        // 4. Lock D3 in-tune, then transition into post-chime blanking:
        //    hero preserves "D" in green with checkmark badge (never "—"), while direction cues stay suppressed.
        store.frame = TonusFrameSnapshot(
            frameIndex: 21, frequencyHz: 146.832, targetFrequencyHz: 146.832,
            cents: 0.3, confidence: 0.99, rms: 0.22, db: -13.0,
            detectedMidi: 50, matchedStringIndex: 2,
            signalState: .pitch, direction: .perfect, inTune: true, chimeTriggered: true,
            micBlankActive: false, decayFrozen: false, metroBeatIndex: 0, metroSubIndex: 0,
            metroBarCount: 1, metroBpmMilli: 100_000, metroEventFlags: 0
        )
        XCTAssertEqual(
            TunerGaugeHeroState.resolve(store: store),
            .note(text: "D", inTune: true, showCheckmarkBadge: false)
        )
        XCTAssertTrue(store.isDirectionPillSuppressed)

        // DSP blanks mic immediately after chime trigger
        store.frame = TonusFrameSnapshot(
            frameIndex: 22, frequencyHz: 0, targetFrequencyHz: 0,
            cents: 0, confidence: 0, rms: 0.05, db: -26.0,
            detectedMidi: 0, matchedStringIndex: -1,
            signalState: .muted, direction: .none, inTune: false, chimeTriggered: false,
            micBlankActive: true, decayFrozen: false, metroBeatIndex: 0, metroSubIndex: 0,
            metroBarCount: 1, metroBpmMilli: 100_000, metroEventFlags: 0
        )
        XCTAssertEqual(
            TunerGaugeHeroState.resolve(store: store),
            .note(text: "D", inTune: true, showCheckmarkBadge: true)
        )
        XCTAssertFalse(store.isDirectionPillSuppressed)
        XCTAssertFalse(store.menuBarPitchSummary().hasSignal)
        XCTAssertFalse(store.menuBarPitchSummary().inTune)

        // 5. After chime blanking finishes into silence, lastLockedMidi clears cleanly
        store.frame = TonusFrameSnapshot(
            frameIndex: 23, frequencyHz: 0, targetFrequencyHz: 0,
            cents: 0, confidence: 0, rms: 0.001, db: -60.0,
            detectedMidi: 0, matchedStringIndex: -1,
            signalState: .silent, direction: .none, inTune: false, chimeTriggered: false,
            micBlankActive: false, decayFrozen: false, metroBeatIndex: 0, metroSubIndex: 0,
            metroBarCount: 1, metroBpmMilli: 100_000, metroEventFlags: 0
        )
        XCTAssertNil(store.lastLockedMidi)
        XCTAssertEqual(TunerGaugeHeroState.resolve(store: store), .idlePlaceholder)

        // 6. Manual lock mode keeps locked target string on silence without faking E2
        store.autoMode = false
        store.selectedStringIndex = 4 // B3
        XCTAssertEqual(
            TunerGaugeHeroState.resolve(store: store),
            .note(text: "B", inTune: false, showCheckmarkBadge: false)
        )
    }

    func testChimeBlankTranslationsAndZeroShiftHostingHeights() throws {
        let store = TonusStore(
            micAuthorizer: MockMicAuthorizer(status: .authorized),
            inputDevicesProvider: { [] },
            startEngineHandler: { _, _, _ in },
            startOutputEngineHandler: { _, _ in },
            isEngineRunningProvider: { true },
            stopEngineHandler: {},
            stateFileURL: makeTempStateURL()
        )
        // Verify each locale carries its own distinct non-English translation (never silent EN fallback)
        store.lang = .en
        let enBadge = store.t("tuner", "chimePauseBadge", fallback: "MISSING")
        let enCaption = store.t("tuner", "micPausedBriefly", fallback: "MISSING")
        XCTAssertNotEqual(enBadge, "MISSING")
        XCTAssertNotEqual(enCaption, "MISSING")
        XCTAssertNotEqual(enBadge, enCaption)
        for lang in TonusLang.allCases where lang != .en {
            store.lang = lang
            let badge = store.t("tuner", "chimePauseBadge", fallback: "MISSING")
            let caption = store.t("tuner", "micPausedBriefly", fallback: "MISSING")
            XCTAssertNotEqual(badge, "MISSING", "missing chimePauseBadge for \(lang)")
            XCTAssertNotEqual(caption, "MISSING", "missing micPausedBriefly for \(lang)")
            XCTAssertNotEqual(badge, enBadge, "untranslated chimePauseBadge for \(lang)")
            XCTAssertNotEqual(caption, enCaption, "untranslated micPausedBriefly for \(lang)")
            XCTAssertNotEqual(badge, caption, "header badge and caption must stay distinct for \(lang)")
        }

        #if os(macOS)
        // Measures subview height with `height: nil` (exact proposal used by TunerSplitLayout),
        // never a greedy finite height like 2000pt that Spacers would blindly fill.
        struct NaturalSizeProbe: Layout {
            let width: CGFloat
            let onMeasure: @Sendable (CGSize) -> Void
            func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
                let s = subviews[0].sizeThatFits(ProposedViewSize(width: width, height: nil))
                onMeasure(s)
                return s
            }
            func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
                subviews[0].place(at: bounds.origin, proposal: ProposedViewSize(width: bounds.width, height: bounds.height))
            }
        }
        final class HeightBox: @unchecked Sendable { var value: CGFloat = -1 }

        func measureNaturalHeight<V: View>(_ view: V, width: CGFloat) -> CGFloat {
            let box = HeightBox()
            let probe = NaturalSizeProbe(width: width) { sz in box.value = sz.height }
            let host = NSHostingController(rootView: probe { view })
            host.view.frame = CGRect(x: 0, y: 0, width: width, height: 1200)
            host.view.layoutSubtreeIfNeeded()
            RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.01))
            host.view.layoutSubtreeIfNeeded()
            return box.value
        }

        // Negative control: confirm NaturalSizeProbe genuinely detects height shifts (cannot pass vacuously)
        let ctrlSmall = measureNaturalHeight(Color.clear.frame(height: 120), width: 400)
        let ctrlTall = measureNaturalHeight(Color.clear.frame(height: 165), width: 400)
        XCTAssertEqual(ctrlTall - ctrlSmall, 45, accuracy: 0.5, "NaturalSizeProbe failed to detect 45pt shift")

        // Real natural-height + narrow AX Dynamic Type width-overflow check across all 10 gauge states
        store.lang = .en
        if let guitar = store.presets.first(where: { $0.id == "guitar-standard" }) {
            store.selectPreset(guitar)
        }
        store.micActive = false
        store.autoMode = true
        store.tunedStrings = []
        store.frame = .empty
        let baseGaugeH = measureNaturalHeight(TunerGaugeView(store: store), width: 660)
        XCTAssertGreaterThan(baseGaugeH, 300)
        XCTAssertLessThan(baseGaugeH, 800, "Must measure natural height, not greedy proposal ceiling: \(baseGaugeH)")

        let stateConfigs: [(String, () -> Void)] = [
            ("idle_mic_active", {
                if let guitar = store.presets.first(where: { $0.id == "guitar-standard" }) {
                    store.selectPreset(guitar)
                }
                store.accidentalPref = .auto
                store.micActive = true
                store.autoMode = true
                store.selectedStringIndex = 0
                store.lockBurstKey = 0
                store.tunedStrings = ["E2", "A2"]
                store.frame = TonusFrameSnapshot(
                    frameIndex: 10, frequencyHz: 0, targetFrequencyHz: 0, cents: 0, confidence: 0,
                    rms: 0.002, db: -54, detectedMidi: 0, matchedStringIndex: -1, signalState: .silent,
                    direction: .none, inTune: false, chimeTriggered: false, micBlankActive: false,
                    decayFrozen: false, metroBeatIndex: 0, metroSubIndex: 0, metroBarCount: 1,
                    metroBpmMilli: 100_000, metroEventFlags: 0
                )
            }),
            ("identifying", {
                if let guitar = store.presets.first(where: { $0.id == "guitar-standard" }) {
                    store.selectPreset(guitar)
                }
                store.accidentalPref = .auto
                store.micActive = true
                store.autoMode = true
                store.selectedStringIndex = 0
                store.lockBurstKey = 0
                store.tunedStrings = ["E2", "A2"]
                store.frame = TonusFrameSnapshot(
                    frameIndex: 20, frequencyHz: 0, targetFrequencyHz: 0, cents: 0, confidence: 0,
                    rms: 0.14, db: -17, detectedMidi: 0, matchedStringIndex: -1, signalState: .identifying,
                    direction: .none, inTune: false, chimeTriggered: false, micBlankActive: false,
                    decayFrozen: false, metroBeatIndex: 0, metroSubIndex: 0, metroBarCount: 1,
                    metroBpmMilli: 100_000, metroEventFlags: 0
                )
            }),
            ("wrong_string", {
                if let guitar = store.presets.first(where: { $0.id == "guitar-standard" }) {
                    store.selectPreset(guitar)
                }
                store.accidentalPref = .auto
                store.micActive = true
                store.autoMode = false
                store.selectedStringIndex = 4
                store.lockBurstKey = 0
                store.tunedStrings = ["E2", "A2"]
                store.frame = TonusFrameSnapshot(
                    frameIndex: 30, frequencyHz: 110.07, targetFrequencyHz: 246.942, cents: 0, confidence: 0.94,
                    rms: 0.16, db: -16, detectedMidi: 45, matchedStringIndex: 4, signalState: .wrongString,
                    direction: .none, inTune: false, chimeTriggered: false, micBlankActive: false,
                    decayFrozen: false, metroBeatIndex: 0, metroSubIndex: 0, metroBarCount: 1,
                    metroBpmMilli: 100_000, metroEventFlags: 0
                )
            }),
            ("too_low_18c", {
                if let guitar = store.presets.first(where: { $0.id == "guitar-standard" }) {
                    store.selectPreset(guitar)
                }
                store.accidentalPref = .auto
                store.micActive = true
                store.autoMode = true
                store.selectedStringIndex = 4
                store.lockBurstKey = 0
                store.tunedStrings = ["E2", "A2", "D3", "G3"]
                store.frame = TonusFrameSnapshot(
                    frameIndex: 40, frequencyHz: 244.39, targetFrequencyHz: 246.942, cents: -18, confidence: 0.97,
                    rms: 0.19, db: -15, detectedMidi: 59, matchedStringIndex: 4, signalState: .pitch,
                    direction: .low, inTune: false, chimeTriggered: false, micBlankActive: false,
                    decayFrozen: false, metroBeatIndex: 0, metroSubIndex: 0, metroBarCount: 1,
                    metroBpmMilli: 100_000, metroEventFlags: 0
                )
            }),
            ("confirming", {
                if let guitar = store.presets.first(where: { $0.id == "guitar-standard" }) {
                    store.selectPreset(guitar)
                }
                store.accidentalPref = .auto
                store.micActive = true
                store.autoMode = true
                store.selectedStringIndex = 4
                store.lockBurstKey = 0
                store.tunedStrings = ["E2", "A2", "D3", "G3"]
                store.frame = TonusFrameSnapshot(
                    frameIndex: 50, frequencyHz: 247.08, targetFrequencyHz: 246.942, cents: 1.0, confidence: 0.98,
                    rms: 0.21, db: -14, detectedMidi: 59, matchedStringIndex: 4, signalState: .pitch,
                    direction: .none, inTune: false, chimeTriggered: false, micBlankActive: false,
                    decayFrozen: false, metroBeatIndex: 0, metroSubIndex: 0, metroBarCount: 1,
                    metroBpmMilli: 100_000, metroEventFlags: 0
                )
            }),
            ("locked", {
                if let guitar = store.presets.first(where: { $0.id == "guitar-standard" }) {
                    store.selectPreset(guitar)
                }
                store.accidentalPref = .auto
                store.micActive = true
                store.autoMode = true
                store.selectedStringIndex = 4
                store.lockBurstKey = 1
                store.tunedStrings = ["E2", "A2", "D3", "G3", "B3"]
                store.frame = TonusFrameSnapshot(
                    frameIndex: 60, frequencyHz: 246.99, targetFrequencyHz: 246.942, cents: 0.3, confidence: 0.99,
                    rms: 0.24, db: -12, detectedMidi: 59, matchedStringIndex: 4, signalState: .pitch,
                    direction: .perfect, inTune: true, chimeTriggered: false, micBlankActive: false,
                    decayFrozen: false, metroBeatIndex: 0, metroSubIndex: 0, metroBarCount: 1,
                    metroBpmMilli: 100_000, metroEventFlags: 0
                )
            }),
            ("chime_blank", {
                if let guitar = store.presets.first(where: { $0.id == "guitar-standard" }) {
                    store.selectPreset(guitar)
                }
                store.accidentalPref = .auto
                store.micActive = true
                store.autoMode = true
                store.selectedStringIndex = 4
                store.lockBurstKey = 0
                store.tunedStrings = ["E2", "A2", "D3", "G3", "B3"]
                // Prime lastLockedMidi with B3 before entering chime blanking
                store.frame = TonusFrameSnapshot(
                    frameIndex: 69, frequencyHz: 246.942, targetFrequencyHz: 246.942, cents: 0, confidence: 0.99,
                    rms: 0.22, db: -13, detectedMidi: 59, matchedStringIndex: 4, signalState: .pitch,
                    direction: .perfect, inTune: true, chimeTriggered: true, micBlankActive: false,
                    decayFrozen: false, metroBeatIndex: 0, metroSubIndex: 0, metroBarCount: 1,
                    metroBpmMilli: 100_000, metroEventFlags: 0
                )
                store.frame = TonusFrameSnapshot(
                    frameIndex: 70, frequencyHz: 0, targetFrequencyHz: 0, cents: 0, confidence: 0,
                    rms: 0.08, db: -22, detectedMidi: 0, matchedStringIndex: -1, signalState: .muted,
                    direction: .none, inTune: false, chimeTriggered: false, micBlankActive: true,
                    decayFrozen: false, metroBeatIndex: 0, metroSubIndex: 0, metroBarCount: 1,
                    metroBpmMilli: 100_000, metroEventFlags: 0
                )
            }),
            ("all_tuned_6of6", {
                if let guitar = store.presets.first(where: { $0.id == "guitar-standard" }) {
                    store.selectPreset(guitar)
                }
                store.accidentalPref = .auto
                store.micActive = true
                store.autoMode = true
                store.selectedStringIndex = 0
                store.lockBurstKey = 0
                store.tunedStrings = Set(store.currentPreset?.strings.map(\.id) ?? [])
                store.frame = TonusFrameSnapshot(
                    frameIndex: 80, frequencyHz: 0, targetFrequencyHz: 0, cents: 0, confidence: 0,
                    rms: 0.002, db: -54, detectedMidi: 0, matchedStringIndex: -1, signalState: .silent,
                    direction: .none, inTune: false, chimeTriggered: false, micBlankActive: false,
                    decayFrozen: false, metroBeatIndex: 0, metroSubIndex: 0, metroBarCount: 1,
                    metroBpmMilli: 100_000, metroEventFlags: 0
                )
            }),
            ("wide_accidental_csharp6", {
                if let chrom = store.presets.first(where: { $0.id == "chromatic" }) {
                    store.selectPreset(chrom)
                }
                store.accidentalPref = .sharps
                store.micActive = true
                store.autoMode = true
                store.lockBurstKey = 0
                store.frame = TonusFrameSnapshot(
                    frameIndex: 90, frequencyHz: 1108.73, targetFrequencyHz: 1108.73, cents: 0, confidence: 0.99,
                    rms: 0.22, db: -13, detectedMidi: 85, matchedStringIndex: -1, signalState: .pitch,
                    direction: .perfect, inTune: true, chimeTriggered: false, micBlankActive: false,
                    decayFrozen: false, metroBeatIndex: 0, metroSubIndex: 0, metroBarCount: 1,
                    metroBpmMilli: 100_000, metroEventFlags: 0
                )
            }),
        ]
        for (name, apply) in stateConfigs {
            apply()
            let h = measureNaturalHeight(TunerGaugeView(store: store), width: 660)
            XCTAssertEqual(h, baseGaugeH, accuracy: 0.01, "TunerGaugeView natural height shifted in \(name): \(h) vs \(baseGaugeH)")
        }

        // Verify narrow iPhone-like width (321pt) never forces horizontal overflow across every state
        // (macOS does not rescale @ScaledMetric under .dynamicTypeSize, so assert width was actually measured > 0).
        for (name, apply) in stateConfigs {
            apply()
            let axBox = HeightBox()
            let axProbe = NaturalSizeProbe(width: 321) { sz in axBox.value = sz.width }
            let axHost = NSHostingController(
                rootView: axProbe {
                    TunerGaugeView(store: store).environment(\.dynamicTypeSize, .accessibility3)
                }
            )
            axHost.view.frame = CGRect(x: 0, y: 0, width: 321, height: 1200)
            axHost.view.layoutSubtreeIfNeeded()
            RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.01))
            axHost.view.layoutSubtreeIfNeeded()
            XCTAssertGreaterThan(axBox.value, 0, "NaturalSizeProbe failed to measure width in \(name)")
            XCTAssertLessThanOrEqual(axBox.value, 321.5, "TunerGaugeView overflowed narrow 321pt width in \(name): \(axBox.value)")
        }

        // HeadstockView must not shift natural height when All Tuned banner toggles on
        if let guitar = store.presets.first(where: { $0.id == "guitar-standard" }) {
            store.selectPreset(guitar)
        }
        store.tunedStrings = []
        let hsBaseH = measureNaturalHeight(HeadstockView(store: store), width: 470)
        XCTAssertGreaterThan(hsBaseH, 300)
        XCTAssertLessThan(hsBaseH, 800, "Must measure natural height, not greedy proposal ceiling: \(hsBaseH)")
        store.tunedStrings = Set(store.currentPreset?.strings.map(\.id) ?? [])
        let hsAllH = measureNaturalHeight(HeadstockView(store: store), width: 470)
        XCTAssertEqual(hsAllH, hsBaseH, accuracy: 0.01, "HeadstockView natural height shifted on isAllTuned: \(hsAllH) vs \(hsBaseH)")

        // Pure offscreen resting-state pixel check via ImageRenderer (zero NSWindow created on screen).
        func renderGaugeBitmap(width: CGFloat = 660, height: CGFloat = 560) throws -> NSBitmapImageRep {
            let renderer = ImageRenderer(
                content: TunerGaugeView(store: store)
                    .frame(width: width, height: height)
                    .background(store.palette.surfaceTint)
                    .environment(\.colorScheme, .dark)
            )
            renderer.scale = 1.0
            let cg = try XCTUnwrap(renderer.cgImage, "ImageRenderer returned nil CGImage")
            return NSBitmapImageRep(cgImage: cg)
        }
        func scanHeaderFooterAndSep(_ rep: NSBitmapImageRep) -> (hdrTop: Int, sepX: Double, sepY: Int, ledBot: Int) {
            let w = rep.pixelsWide, h = rep.pixelsHigh
            func lum(_ x: Int, _ y: Int) -> Double {
                let c = rep.colorAt(x: x, y: y)?.usingColorSpace(.deviceRGB) ?? .black
                return Double(c.redComponent * 0.2126 + c.greenComponent * 0.7152 + c.blueComponent * 0.0722)
            }
            let bgH = lum(w - 20, 12)
            let hdrTop = (10..<60).first(where: { y in (w - 95..<w - 14).contains(where: { abs(lum($0, y) - bgH) > 0.08 }) }) ?? -1
            let bgF = lum(w - 20, h - 10)
            let ledBot = (h - 55..<h - 6).reversed().first(where: { y in (w - 135..<w - 18).filter({ abs(lum($0, y) - bgF) > 0.04 }).count > 30 }) ?? -1
            let cx = w / 2
            let sepBg = lum(cx, h - 66)
            // Scan upward from right above footerRow so Row B caption ("Pluck a string") above never interferes.
            let sepY = (h - 96..<h - 66).reversed().first(where: { y in (cx - 4...cx + 4).contains(where: { abs(lum($0, y) - sepBg) > 0.06 }) }) ?? -1
            var xs: [Int] = []
            if sepY > 0 {
                for y in max(0, sepY - 6)...min(h - 1, sepY) {
                    for x in (cx - 6)...(cx + 6) where abs(lum(x, y) - sepBg) > 0.06 {
                        xs.append(x)
                    }
                }
            }
            let sepX = xs.isEmpty ? -1.0 : Double(xs.reduce(0, +)) / Double(xs.count)
            return (hdrTop, sepX, sepY, ledBot)
        }
        if let guitar = store.presets.first(where: { $0.id == "guitar-standard" }) {
            store.selectPreset(guitar)
        }
        store.accidentalPref = .auto; store.micActive = false; store.autoMode = true; store.tunedStrings = []; store.frame = .empty
        let baseAnchor = scanHeaderFooterAndSep(try renderGaugeBitmap())
        XCTAssertGreaterThan(baseAnchor.hdrTop, 0)
        XCTAssertGreaterThan(baseAnchor.sepY, 0)
        XCTAssertGreaterThan(baseAnchor.sepX, 0)
        XCTAssertGreaterThan(baseAnchor.ledBot, 0)
        for (name, apply) in stateConfigs {
            apply()
            let cur = scanHeaderFooterAndSep(try renderGaugeBitmap())
            XCTAssertEqual(cur.hdrTop, baseAnchor.hdrTop, "header shifted in \(name)")
            XCTAssertLessThanOrEqual(abs(cur.sepY - baseAnchor.sepY), 1, "separator Y shifted in \(name): \(cur.sepY) vs \(baseAnchor.sepY)")
            XCTAssertLessThanOrEqual(abs(cur.sepX - baseAnchor.sepX), 1.5, "separator X shifted in \(name): \(cur.sepX) vs \(baseAnchor.sepX)")
            XCTAssertEqual(cur.ledBot, baseAnchor.ledBot, "footer LED shifted in \(name)")
        }
        #endif
    }

    @MainActor
    func testCapoTunerAndChordsIndependenceAndPersistence() throws {
        let tmpDir = FileManager.default.temporaryDirectory
            .appendingPathComponent("tonus-capo-test-\(UUID().uuidString)", isDirectory: true)
        try FileManager.default.createDirectory(at: tmpDir, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: tmpDir) }
        let stateURL = tmpDir.appendingPathComponent("state_v1.json")
        let suiteName = "tonus.capo.test.\(UUID().uuidString)"
        let defaults = try XCTUnwrap(UserDefaults(suiteName: suiteName))
        defer { defaults.removePersistentDomain(forName: suiteName) }

        let store = TonusStore(
            startEngineHandler: { _, _, _ in },
            startOutputEngineHandler: { _, _ in },
            isEngineRunningProvider: { true },
            stopEngineHandler: {},
            stateFileURL: stateURL,
            userDefaults: defaults
        )
        let guitar = try XCTUnwrap(store.presets.first(where: { $0.id == "guitar-standard" }))
        store.selectPreset(guitar)

        // Chords capo changes must NOT shift Tuner MIDIs.
        store.setCapoFret(5)
        XCTAssertEqual(store.capoFret, 5)
        XCTAssertEqual(store.tunerCapoFret, 0)
        XCTAssertEqual(store.runtimeParams().stringMidis, [40, 45, 50, 55, 59, 64])

        // Clamp raised from 7 -> 12.
        store.setCapoFret(12)
        XCTAssertEqual(store.capoFret, 12)
        store.setCapoFret(15)
        XCTAssertEqual(store.capoFret, 12)

        // Tuner capo carries fret shift independently (open MIDIs + tunerCapoFret)
        // so Just temperament scales by 2^(k/12) instead of re-indexing the ratio table.
        store.tunedStrings = ["E2", "A2"]
        store.applyTunerCapo(2, syncChords: false)
        XCTAssertEqual(store.tunerCapoFret, 2)
        XCTAssertEqual(store.capoFret, 12)
        XCTAssertTrue(store.tunedStrings.isEmpty)
        XCTAssertEqual(store.runtimeParams().stringMidis, [40, 45, 50, 55, 59, 64])
        XCTAssertEqual(store.runtimeParams().tunerCapoFret, 2)

        // Fresh launch restores chords capoFret (12), while tunerCapoFret stays strictly 0 (ephemeral).
        let reloaded = TonusStore(
            startEngineHandler: { _, _, _ in },
            startOutputEngineHandler: { _, _ in },
            isEngineRunningProvider: { true },
            stopEngineHandler: {},
            stateFileURL: stateURL,
            userDefaults: defaults
        )
        XCTAssertEqual(reloaded.capoFret, 12)
        XCTAssertEqual(reloaded.tunerCapoFret, 0)
        XCTAssertEqual(reloaded.runtimeParams().stringMidis, [40, 45, 50, 55, 59, 64])

        // Preset switch clears tunerCapoFret and detect state.
        store.capoDetectMode = true
        store.capoEstimate = TonusCapoEstimateSnapshot(
            state: .detected, estimatedCapo: 2, runnerUpCapo: 7,
            matchedCount: 5, unmatchedCount: 0, observationCount: 5,
            activeMode: true, huberMeanCc: 350, margin: 2,
            matchedStringMask: 0x37, distinguishingStringMask: 0
        )
        let uke = try XCTUnwrap(store.presets.first(where: { $0.id == "ukulele-standard" }))
        store.selectPreset(uke)
        XCTAssertEqual(store.tunerCapoFret, 0)
        XCTAssertFalse(store.capoDetectMode)
        XCTAssertEqual(store.capoEstimate, .empty)
    }

    @MainActor
    func testCapoEffectivePitchNotesAndMaskHintsAtCapo2() throws {
        let store = TonusStore(
            startEngineHandler: { _, _, _ in },
            startOutputEngineHandler: { _, _ in },
            isEngineRunningProvider: { true },
            stopEngineHandler: {},
            stateFileURL: FileManager.default.temporaryDirectory
                .appendingPathComponent("tonus-capo-notes-\(UUID().uuidString).json")
        )
        let guitar = try XCTUnwrap(store.presets.first(where: { $0.id == "guitar-standard" }))
        store.selectPreset(guitar)
        store.accidentalPref = .sharps

        XCTAssertEqual(store.capoMaskStringNames(0x39), "E, G, B, e")

        store.applyTunerCapo(2, syncChords: true)
        XCTAssertEqual(store.tunerCapoFret, 2)
        XCTAssertEqual(store.capoFret, 2)
        XCTAssertEqual(store.activeTuningSummaryText(), "F# B E A C# F#")

        let lowEStr = guitar.strings[0]
        XCTAssertEqual(store.effectiveMidi(for: lowEStr), 42)
        XCTAssertEqual(store.targetFrequencyHz(midi: store.effectiveMidi(for: lowEStr)), 92.499, accuracy: 0.02)

        // Manual lock & chime blanking preserve shifted sounding note C#4 (B3 + 2).
        store.autoMode = true
        store.micActive = true
        store.frame = TonusFrameSnapshot(
            frameIndex: 1, frequencyHz: 277.183, targetFrequencyHz: 277.183,
            cents: 0.0, confidence: 0.99, rms: 0.2, db: -14.0,
            detectedMidi: 61, matchedStringIndex: 4,
            signalState: .pitch, direction: .perfect, inTune: true, chimeTriggered: false,
            micBlankActive: false, decayFrozen: false, metroBeatIndex: 0, metroSubIndex: 0,
            metroBarCount: 1, metroBpmMilli: 100_000, metroEventFlags: 0
        )
        XCTAssertEqual(store.lastLockedMidi, 61)
        XCTAssertEqual(store.menuBarPitchSummary().noteLabel, "C#")
        XCTAssertEqual(TunerGaugeHeroState.resolve(store: store), .note(text: "C#", inTune: true, showCheckmarkBadge: false))

        store.frame = TonusFrameSnapshot(
            frameIndex: 2, frequencyHz: 0, targetFrequencyHz: 0,
            cents: 0, confidence: 0, rms: 0.02, db: -34.0,
            detectedMidi: 0, matchedStringIndex: -1,
            signalState: .muted, direction: .none, inTune: false, chimeTriggered: false,
            micBlankActive: true, decayFrozen: false, metroBeatIndex: 0, metroSubIndex: 0,
            metroBarCount: 1, metroBpmMilli: 100_000, metroEventFlags: 0
        )
        XCTAssertEqual(TunerGaugeHeroState.resolve(store: store), .note(text: "C#", inTune: true, showCheckmarkBadge: true))
    }

    @MainActor
    func testCapoControlZeroLayoutShiftAcrossStates() throws {
        #if os(macOS)
        struct NaturalSizeProbe: Layout {
            let width: CGFloat
            let onMeasure: @Sendable (CGSize) -> Void
            func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
                let s = subviews[0].sizeThatFits(ProposedViewSize(width: width, height: nil))
                onMeasure(s)
                return s
            }
            func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
                subviews[0].place(at: bounds.origin, proposal: ProposedViewSize(width: bounds.width, height: bounds.height))
            }
        }
        final class HeightBox: @unchecked Sendable { var value: CGFloat = -1 }

        func measureHeight<V: View>(_ view: V, width: CGFloat) -> CGFloat {
            let box = HeightBox()
            let probe = NaturalSizeProbe(width: width) { sz in box.value = sz.height }
            let host = NSHostingController(rootView: probe { view.environment(\.colorScheme, .dark) })
            host.view.frame = CGRect(x: 0, y: 0, width: width, height: 1200)
            host.view.layoutSubtreeIfNeeded()
            RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.01))
            host.view.layoutSubtreeIfNeeded()
            return box.value
        }

        let store = TonusStore(
            startEngineHandler: { _, _, _ in },
            startOutputEngineHandler: { _, _ in },
            isEngineRunningProvider: { true },
            stopEngineHandler: {},
            stateFileURL: FileManager.default.temporaryDirectory
                .appendingPathComponent("tonus-capo-layout-\(UUID().uuidString).json")
        )
        let guitar = try XCTUnwrap(store.presets.first(where: { $0.id == "guitar-standard" }))
        store.selectPreset(guitar)

        let baseGaugeH = measureHeight(TunerGaugeView(store: store), width: 660)
        let baseHeadstockH = measureHeight(HeadstockView(store: store), width: 470)
        XCTAssertGreaterThan(baseGaugeH, 300)
        XCTAssertLessThan(baseGaugeH, 800)
        XCTAssertGreaterThan(baseHeadstockH, 300)
        XCTAssertLessThan(baseHeadstockH, 800)

        let states: [(String, () -> Void)] = [
            ("chords_capo_2", { store.setCapoFret(2); store.tunerCapoFret = 0; store.capoDetectMode = false; store.capoEstimate = .empty }),
            ("detecting", { store.tunerCapoFret = 0; store.capoDetectMode = true; store.capoEstimate = TonusCapoEstimateSnapshot(state: .needMore, estimatedCapo: 0, runnerUpCapo: 0, matchedCount: 2, unmatchedCount: 0, observationCount: 2, activeMode: true, huberMeanCc: 350, margin: 0, matchedStringMask: 0x05, distinguishingStringMask: 0) }),
            ("suggested_passive", { store.tunerCapoFret = 0; store.capoDetectMode = false; store.capoEstimate = TonusCapoEstimateSnapshot(state: .detected, estimatedCapo: 2, runnerUpCapo: 7, matchedCount: 6, unmatchedCount: 0, observationCount: 6, activeMode: false, huberMeanCc: 310, margin: 3, matchedStringMask: 0x3F, distinguishingStringMask: 0) }),
            ("tuner_capo_2", { store.applyTunerCapo(2, syncChords: true) }),
        ]
        for (label, apply) in states {
            apply()
            let gH = measureHeight(TunerGaugeView(store: store), width: 660)
            let hH = measureHeight(HeadstockView(store: store), width: 470)
            XCTAssertEqual(gH, baseGaugeH, accuracy: 0.01, "TunerGaugeView shifted in \(label): \(gH) vs \(baseGaugeH)")
            XCTAssertEqual(hH, baseHeadstockH, accuracy: 0.01, "HeadstockView shifted in \(label): \(hH) vs \(baseHeadstockH)")
        }

        // Verify CapoPopoverView fits inside explicit macOS popover frame in all detection states.
        let popStates: [(String, TonusCapoEstimateSnapshot, Bool)] = [
            ("need_more", TonusCapoEstimateSnapshot(state: .needMore, estimatedCapo: 0, runnerUpCapo: 0, matchedCount: 2, unmatchedCount: 0, observationCount: 2, activeMode: true, huberMeanCc: 380, margin: 0, matchedStringMask: 0x05, distinguishingStringMask: 0), true),
            ("detected", TonusCapoEstimateSnapshot(state: .detected, estimatedCapo: 2, runnerUpCapo: 7, matchedCount: 5, unmatchedCount: 0, observationCount: 5, activeMode: true, huberMeanCc: 340, margin: 2, matchedStringMask: 0x37, distinguishingStringMask: 0), true),
            ("ambiguous", TonusCapoEstimateSnapshot(state: .ambiguous, estimatedCapo: 2, runnerUpCapo: 7, matchedCount: 4, unmatchedCount: 0, observationCount: 4, activeMode: true, huberMeanCc: 410, margin: 0, matchedStringMask: 0x1E, distinguishingStringMask: 0x39), true),
            ("no_capo", TonusCapoEstimateSnapshot(state: .noCapo, estimatedCapo: 0, runnerUpCapo: 0, matchedCount: 5, unmatchedCount: 0, observationCount: 5, activeMode: true, huberMeanCc: 210, margin: 0, matchedStringMask: 0x1F, distinguishingStringMask: 0), true),
        ]
        for (label, est, detect) in popStates {
            store.tunerCapoFret = 0
            store.capoDetectMode = detect
            store.capoEstimate = est
            let pH = measureHeight(CapoPopoverView(store: store, onDismiss: {}), width: TonusMetrics.capoPopoverWidth)
            XCTAssertGreaterThan(pH, 200, "CapoPopoverView collapsed in \(label): \(pH)")
            XCTAssertLessThanOrEqual(pH, TonusMetrics.capoPopoverHeight + 0.5, "CapoPopoverView overflowed in \(label): \(pH)")
        }
        #endif
    }

    @MainActor
    func testCapoDetectStateMachineMicRollbackAutoSwitchAndPollGating() async throws {
        final class EventLog: @unchecked Sendable {
            var detectCalls: [Bool] = []
            var resetCalls: Int = 0
        }
        final class DenyAuthorizer: TonusMicAuthorizing, @unchecked Sendable {
            func authorizationStatus() -> TonusMicPermissionStatus { .denied }
            func requestAccess() async -> Bool { false }
        }
        final class AllowAuthorizer: TonusMicAuthorizing, @unchecked Sendable {
            func authorizationStatus() -> TonusMicPermissionStatus { .authorized }
            func requestAccess() async -> Bool { true }
        }

        // 1. Enabling Detect while locked (!autoMode) & capoed (+2) forces Auto, clears tunerCapoFret,
        // starts mic, and re-arms detect mode after engine startup.
        let allowLog = EventLog()
        let store = TonusStore(
            micAuthorizer: AllowAuthorizer(),
            startEngineHandler: { _, _, _ in },
            startOutputEngineHandler: { _, _ in },
            isEngineRunningProvider: { true },
            capoSetDetectModeHandler: { allowLog.detectCalls.append($0) },
            capoResetHandler: { allowLog.resetCalls += 1 },
            stopEngineHandler: {},
            stateFileURL: FileManager.default.temporaryDirectory
                .appendingPathComponent("tonus-capo-sm-\(UUID().uuidString).json")
        )
        let guitar = try XCTUnwrap(store.presets.first(where: { $0.id == "guitar-standard" }))
        store.selectPreset(guitar)
        store.applyTunerCapo(2, syncChords: false)
        store.autoMode = false
        allowLog.detectCalls.removeAll()

        store.setCapoDetectMode(true)
        XCTAssertTrue(store.autoMode, "Detect mode must force Auto string detection")
        XCTAssertEqual(store.tunerCapoFret, 0, "Detect mode must clear active tuner capo offset")
        XCTAssertTrue(store.capoDetectMode)
        XCTAssertEqual(store.capoEstimate.state, .needMore)
        XCTAssertEqual(allowLog.detectCalls.first, true)

        try await Task.sleep(nanoseconds: 50_000_000)
        XCTAssertTrue(store.micActive)
        XCTAssertTrue(store.capoDetectMode)
        XCTAssertEqual(allowLog.detectCalls.last, true, "startMic must re-arm detect mode")

        // 2. Poll gating rules:
        let activeNeedMore = TonusCapoEstimateSnapshot(
            state: .needMore, estimatedCapo: 0, runnerUpCapo: 0,
            matchedCount: 1, unmatchedCount: 0, observationCount: 1,
            activeMode: true, huberMeanCc: 0, margin: 0,
            matchedStringMask: 0x01, distinguishingStringMask: 0
        )
        let passiveDetected = TonusCapoEstimateSnapshot(
            state: .detected, estimatedCapo: 2, runnerUpCapo: 7,
            matchedCount: 6, unmatchedCount: 0, observationCount: 6,
            activeMode: false, huberMeanCc: 310, margin: 2,
            matchedStringMask: 0x3F, distinguishingStringMask: 0
        )
        // Stale pre-drain .idle OR passive (activeMode: false) snapshots must NOT overwrite initial .needMore while detect is active.
        store.applyPolledCapoEstimate(.empty)
        XCTAssertEqual(store.capoEstimate.state, .needMore)
        store.applyPolledCapoEstimate(passiveDetected)
        XCTAssertEqual(store.capoEstimate.state, .needMore)
        store.applyPolledCapoEstimate(activeNeedMore)
        XCTAssertEqual(store.capoEstimate.observationCount, 1)

        // Locking a string after Detect is enabled cleanly disables Detect & clears estimate (never silent no-op).
        store.autoMode = false
        XCTAssertFalse(store.capoDetectMode)
        XCTAssertEqual(store.capoEstimate, .empty)
        store.autoMode = true

        // Passive mode surfaces ONLY .detected (ignores .needMore / .ambiguous).
        store.setCapoDetectMode(false)
        store.applyPolledCapoEstimate(activeNeedMore)
        XCTAssertEqual(store.capoEstimate, .empty)
        store.applyPolledCapoEstimate(passiveDetected)
        XCTAssertEqual(store.capoEstimate, passiveDetected)

        // tunerCapoFret > 0 suppresses passive estimate.
        store.tunerCapoFret = 2
        store.applyPolledCapoEstimate(passiveDetected)
        XCTAssertEqual(store.capoEstimate, .empty)
        store.tunerCapoFret = 0

        // Stopping mic clears active detect mode & stale estimate.
        store.setCapoDetectMode(true)
        store.toggleMic()
        XCTAssertFalse(store.micActive)
        XCTAssertFalse(store.capoDetectMode)
        XCTAssertEqual(store.capoEstimate, .empty)

        // 2b. Cancelling Detect while a permission prompt is pending must NOT start mic.
        final class DelayedAuthorizer: TonusMicAuthorizing, @unchecked Sendable {
            func authorizationStatus() -> TonusMicPermissionStatus { .notDetermined }
            func requestAccess() async -> Bool {
                try? await Task.sleep(nanoseconds: 80_000_000)
                return true
            }
        }
        let cancelStore = TonusStore(
            micAuthorizer: DelayedAuthorizer(),
            startEngineHandler: { _, _, _ in },
            startOutputEngineHandler: { _, _ in },
            isEngineRunningProvider: { false },
            stopEngineHandler: {},
            stateFileURL: FileManager.default.temporaryDirectory
                .appendingPathComponent("tonus-capo-cancel-\(UUID().uuidString).json")
        )
        cancelStore.setCapoDetectMode(true)
        cancelStore.setCapoDetectMode(false)
        try await Task.sleep(nanoseconds: 120_000_000)
        XCTAssertFalse(cancelStore.micActive, "Cancelled Detect start must not start mic")
        XCTAssertFalse(cancelStore.capoDetectMode)

        // 3. Denied mic permission rolls back capoDetectMode cleanly.
        let denyLog = EventLog()
        let deniedStore = TonusStore(
            micAuthorizer: DenyAuthorizer(),
            startEngineHandler: { _, _, _ in },
            startOutputEngineHandler: { _, _ in },
            isEngineRunningProvider: { false },
            capoSetDetectModeHandler: { denyLog.detectCalls.append($0) },
            stopEngineHandler: {},
            stateFileURL: FileManager.default.temporaryDirectory
                .appendingPathComponent("tonus-capo-deny-\(UUID().uuidString).json")
        )
        deniedStore.setCapoDetectMode(true)
        try await Task.sleep(nanoseconds: 50_000_000)
        XCTAssertFalse(deniedStore.capoDetectMode)
        XCTAssertEqual(deniedStore.capoEstimate, .empty)
        XCTAssertEqual(denyLog.detectCalls.last, false)

        // 4. Persisted out-of-range capoFret clamps to 12 on reload.
        let corruptURL = FileManager.default.temporaryDirectory
            .appendingPathComponent("tonus-capo-corrupt-\(UUID().uuidString).json")
        defer { try? FileManager.default.removeItem(at: corruptURL) }
        let seedStore = TonusStore(
            startEngineHandler: { _, _, _ in },
            startOutputEngineHandler: { _, _ in },
            isEngineRunningProvider: { true },
            stopEngineHandler: {},
            stateFileURL: corruptURL
        )
        seedStore.setCapoFret(3)
        let savedJSON = try String(contentsOf: corruptURL, encoding: .utf8)
        let patchedJSON = savedJSON.replacingOccurrences(of: "\"capo_fret\":3", with: "\"capo_fret\":99")
        XCTAssertNotEqual(patchedJSON, savedJSON, "Expected serialized capo_fret key")
        try Data(patchedJSON.utf8).write(to: corruptURL)
        let reloaded = TonusStore(
            startEngineHandler: { _, _, _ in },
            startOutputEngineHandler: { _, _ in },
            isEngineRunningProvider: { true },
            stopEngineHandler: {},
            stateFileURL: corruptURL
        )
        XCTAssertEqual(reloaded.capoFret, 12)
    }

    func testSpinaAdaptiveLayoutTiersAndDuoCompactLandscape() {
        let cover = TonusAdaptiveLayout.from(size: CGSize(width: 360, height: 780))
        XCTAssertEqual(cover.sizeClass, .cover)
        XCTAssertEqual(cover.effectivePaneCount, 1)
        XCTAssertFalse(cover.useSplitView)
        XCTAssertFalse(cover.isCompactHeightLandscapeDuo)
        XCTAssertEqual(cover.minTouchTargetPt, 48)

        let compact = TonusAdaptiveLayout.from(size: CGSize(width: 393, height: 852))
        XCTAssertEqual(compact.sizeClass, .compact)
        XCTAssertEqual(compact.effectivePaneCount, 1)
        XCTAssertFalse(compact.useSplitView)
        XCTAssertEqual(compact.trailingTopBarClearancePt, 0)

        let duoLandscape = TonusAdaptiveLayout.from(size: CGSize(width: 852, height: 393))
        XCTAssertTrue(duoLandscape.isCompactHeightLandscapeDuo)
        XCTAssertFalse(duoLandscape.useSplitView)
        XCTAssertEqual(duoLandscape.trailingTopBarClearancePt, 88)

        let expanded = TonusAdaptiveLayout.from(size: CGSize(width: 840, height: 1100))
        XCTAssertEqual(expanded.sizeClass, .expanded)
        XCTAssertEqual(expanded.effectivePaneCount, 2)
        XCTAssertTrue(expanded.useSplitView)

        let wide = TonusAdaptiveLayout.from(size: CGSize(width: 1200, height: 900))
        XCTAssertEqual(wide.sizeClass, .wide)
        XCTAssertEqual(wide.effectivePaneCount, 3)
        XCTAssertTrue(wide.useSplitView)

        let bad = TonusAdaptiveLayout.from(size: CGSize(width: CGFloat.nan, height: -50))
        XCTAssertEqual(bad.sizeClass, .cover)
        XCTAssertEqual(bad.minTouchTargetPt, 48)
    }

    func testTonusFlowLayoutWrappingMinWidthAndOversizedChild() {
        let chips = [CGSize(width: 42, height: 24), CGSize(width: 42, height: 24), CGSize(width: 42, height: 24)]
        // 1. Min-width probe (width == 0) puts 1 item per row (widest single item = 42, not 134).
        let minProbe = TonusFlowLayout.layoutRows(itemSizes: chips, maxWidth: 0, spacing: 4)
        XCTAssertEqual(minProbe.count, 3)
        XCTAssertEqual(minProbe.map(\.width).max() ?? 0, 42, accuracy: 0.01)

        // 2. Normal wrapping at 88pt fits 2 chips (42+4+42=88) on row 1, 1 chip on row 2.
        let wrapped = TonusFlowLayout.layoutRows(itemSizes: chips, maxWidth: 88, spacing: 4)
        XCTAssertEqual(wrapped.count, 2)
        XCTAssertEqual(wrapped[0].indices, [0, 1])
        XCTAssertEqual(wrapped[1].indices, [2])

        // 3. Oversized rigid child reports its true width instead of clamping to maxWidth.
        let oversized = TonusFlowLayout.layoutRows(
            itemSizes: [CGSize(width: 180, height: 28)],
            wrappedSizes: { _, _ in CGSize(width: 180, height: 28) },
            maxWidth: 120,
            spacing: 4
        )
        XCTAssertEqual(oversized.count, 1)
        XCTAssertEqual(oversized[0].width, 180, accuracy: 0.01)
    }

    func testLocalizedInputDeviceNamePreservesSpecificDevices() {
        let store = TonusStore(stateFileURL: makeTempStateURL())
        store.lang = .zh
        XCTAssertEqual(store.localizedInputDeviceName("MicrophoneBuiltIn"), "默认麦克风")
        XCTAssertEqual(store.localizedInputDeviceName("Built-in Microphone"), "默认麦克风")
        XCTAssertEqual(store.localizedInputDeviceName("Display Built-in Microphone"), "Display Built-in Microphone")

        store.lang = .ja
        XCTAssertEqual(store.localizedInputDeviceName("MicrophoneBuiltIn"), "既定のマイク")
        XCTAssertEqual(store.localizedInputDeviceName("Display Built-in Microphone"), "Display Built-in Microphone")

        store.lang = .en
        XCTAssertEqual(store.localizedInputDeviceName("Built-in Microphone"), "Built-in Microphone")
        XCTAssertEqual(store.localizedInputDeviceName("Display Built-in Microphone"), "Display Built-in Microphone")
    }

    func testDemoStoppedPreviewAndPauseResumePositionBpmCreditAndReset() async throws {
        let t0 = Date(timeIntervalSince1970: 1_798_500_000)
        let clock = Mutex(t0)
        let cmds = Mutex<[UInt32]>([])
        let chordsAuditioned = Mutex<[[Int32]]>([])
        let engineRunning = Mutex(true)
        let store = TonusStore(
            micAuthorizer: MockMicAuthorizer(status: .denied),
            inputDevicesProvider: { [] },
            startEngineHandler: { _, _, _ in engineRunning.withLock { $0 = true } },
            startOutputEngineHandler: { _, _ in engineRunning.withLock { $0 = true } },
            isEngineRunningProvider: { engineRunning.withLock { $0 } },
            triggerChordHandler: { midis, _, _, _, _, _ in chordsAuditioned.withLock { $0.append(midis) } },
            trainerTransportHandler: { cmd in cmds.withLock { $0.append(cmd) } },
            stopEngineHandler: { engineRunning.withLock { $0 = false } },
            nowProvider: { clock.withLock { $0 } },
            stateFileURL: makeTempStateURL()
        )
        store.selectedTab = .rhythms
        store.trainerMode = .demo
        store.useProgressionLoop = true
        store.selectedProgressionId = "pop-1564"
        let slots = store.trainerSlotDisplays()
        XCTAssertGreaterThanOrEqual(slots.count, 4)

        // 1. Stopped preview: previews clicked chord without starting playback, and survives polling frames.
        store.previewTrainerChordSlot(3, slot: slots[3])
        XCTAssertFalse(store.trainerPlaying)
        XCTAssertFalse(store.trainerPaused)
        XCTAssertEqual(store.inspectedChordSlot, 3)
        store.observeFrame(.empty)
        XCTAssertEqual(store.inspectedChordSlot, 3, "stopped preview must survive observeFrame polls")
        XCTAssertEqual(chordsAuditioned.withLock { $0.count }, 1)
        XCTAssertEqual(
            TonusChordText.demoDisplaySlotIndex(slotCount: slots.count, playing: false, paused: false, activeChordSlot: 0, inspectedChordSlot: store.inspectedChordSlot),
            3
        )
        XCTAssertEqual(
            TonusChordText.demoPreviewBadgeText(previewSymbol: "F", pausedSymbol: "G", format: store.t("practice", "previewingFormat", fallback: "Previewing %@ · Paused at %@")),
            "Previewing F · Paused at G"
        )

        // 2. Progression change, mode switch, loop toggle, tab switch reset inspectedChordSlot in the kernel.
        store.selectedProgressionId = "blues-12bar"
        store.kernel.dispatch("sync_snapshot_fields", ["selected_progression_id": "blues-12bar", "inspected_chord_slot": 3])
        XCTAssertNil(store.kernel.snapshot()?.inspectedChordSlot)
        store.selectedProgressionId = "pop-1564"

        store.previewTrainerChordSlot(2, slot: slots[2])
        XCTAssertEqual(store.inspectedChordSlot, 2)
        store.kernel.dispatch("sync_snapshot_fields", ["trainer_mode": "chord_drill", "inspected_chord_slot": 2])
        XCTAssertNil(store.kernel.snapshot()?.inspectedChordSlot)
        store.trainerMode = .demo

        store.previewTrainerChordSlot(1, slot: slots[1])
        XCTAssertEqual(store.inspectedChordSlot, 1)
        store.kernel.dispatch("sync_snapshot_fields", ["use_progression_loop": false, "inspected_chord_slot": 1])
        XCTAssertNil(store.kernel.snapshot()?.inspectedChordSlot)
        store.useProgressionLoop = true

        store.previewTrainerChordSlot(3, slot: slots[3])
        store.selectedTab = .tuner
        XCTAssertNil(store.inspectedChordSlot)
        store.selectedTab = .rhythms

        // 3. Play 3 s -> Pause (click slot 3 while playing pauses cleanly + stops polling) -> wait 60 s -> Resume 2 s -> Stop = 5 s credit!
        cmds.withLock { $0.removeAll() }
        store.trainerBpm = 96
        store.toggleTrainerPlayback()
        XCTAssertTrue(store.trainerPlaying)
        XCTAssertFalse(store.trainerPaused)
        XCTAssertTrue(store.isPollingActive)
        XCTAssertEqual(cmds.withLock { $0 }, [0])

        let liveG = TonusTrainerFrameSnapshot(
            playing: true, inCountIn: false, countInBeatsLeft: 0,
            activeChordSlot: 1, nextChordSlot: 2, beatsUntilChange: 2,
            activeFingerMask: 0, activeAction: 3, activeStep: 4,
            pluckedStringMask: 0, micMatchScoreQ8: 0, practiceBar: 2,
            currentBpmMilli: 96_000, lastOnsetErrMs: 0, paused: false,
            stringPulseQ8: (100, 120, 0, 0, 0, 0, 0, 0)
        )
        store.observeLiveTrainerFrame(liveG, now: t0)
        clock.withLock { $0 = t0.addingTimeInterval(3) }

        store.previewTrainerChordSlot(3, slot: slots[3])
        XCTAssertTrue(store.trainerPlaying)
        XCTAssertTrue(store.trainerPaused)
        XCTAssertEqual(store.inspectedChordSlot, 3)
        XCTAssertEqual(store.trainerFrame.activeChordSlot, 1)
        XCTAssertEqual(store.trainerFrame.stringPulseQ8.0, 0)
        XCTAssertEqual(cmds.withLock { $0 }, [0, 3])
        XCTAssertEqual(store.pendingTrainerEligibleSeconds, 3)

        // Advance 60 s while paused — credit must remain 3 s, spaceShortcutTitle must be Resume.
        clock.withLock { $0 = t0.addingTimeInterval(63) }
        store.stopChordAudition()
        XCTAssertFalse(store.isPollingActive)
        XCTAssertEqual(store.spaceShortcutTitle, store.t("practice", "resume", fallback: "Resume"))

        // Resume via Space shortcut — clears inspected slot, resumes with include_count_in = false.
        XCTAssertTrue(store.handleSpaceShortcut())
        XCTAssertTrue(store.trainerPlaying)
        XCTAssertFalse(store.trainerPaused)
        XCTAssertNil(store.inspectedChordSlot)
        XCTAssertEqual(store.trainerFrame.activeChordSlot, 1)
        XCTAssertEqual(cmds.withLock { $0 }, [0, 3, 4])

        clock.withLock { $0 = t0.addingTimeInterval(65) }
        store.stopTrainerPlayback()
        XCTAssertFalse(store.trainerPlaying)
        XCTAssertFalse(store.trainerPaused)
        XCTAssertNil(store.inspectedChordSlot)
        XCTAssertEqual(cmds.withLock { $0 }, [0, 3, 4, 1])
        XCTAssertEqual(store.trainerProgress.totalPracticeS, 5)

        // 4. Real DSP engine pause/resume preserves slot and rescales countdown on BPM change while paused.
        let engine = try TonusEngineHandle()
        store.trainerBpm = 60
        try engine.configureTrainer(store.buildTrainerParams())
        try engine.trainerTransport(0)
        var buf = [Float](repeating: 0, count: 256)
        _ = try engine.processSynthOnly(synthOut: &buf)
        let startStep = engine.readTrainerFrame().activeStep
        // Advance ~12,000 frames (halfway through 60 BPM 8th-note step = 24,000 frames).
        for _ in 0..<(12_000 / 256) {
            _ = try engine.processSynthOnly(synthOut: &buf)
        }
        try engine.trainerTransport(3)
        _ = try engine.processSynthOnly(synthOut: &buf)
        let pausedSnap = engine.readTrainerFrame()
        XCTAssertTrue(pausedSnap.playing)
        XCTAssertTrue(pausedSnap.paused)
        XCTAssertEqual(pausedSnap.pulse(for: 0), 0)

        store.trainerBpm = 120
        try engine.configureTrainer(store.buildTrainerParams())
        _ = try engine.processSynthOnly(synthOut: &buf)
        let afterBpm = engine.readTrainerFrame()
        XCTAssertTrue(afterBpm.paused)
        XCTAssertEqual(afterBpm.currentBpmMilli, 120_000)
        XCTAssertEqual(afterBpm.activeChordSlot, pausedSnap.activeChordSlot)
        XCTAssertEqual(afterBpm.activeStep, pausedSnap.activeStep)

        try engine.trainerTransport(4)
        var framesToNext = 0
        for _ in 0..<200 {
            _ = try engine.processSynthOnly(synthOut: &buf)
            framesToNext += 256
            if engine.readTrainerFrame().activeStep != startStep { break }
        }
        XCTAssertTrue(framesToNext > 1_000 && framesToNext < 10_000, "expected rescaled countdown ~6k frames after 2x BPM change while paused, got \(framesToNext)")
        let resumedSnap = engine.readTrainerFrame()
        XCTAssertTrue(resumedSnap.playing)
        XCTAssertFalse(resumedSnap.paused)
        try engine.trainerTransport(1)
        _ = try engine.processSynthOnly(synthOut: &buf)
        let stoppedSnap = engine.readTrainerFrame()
        XCTAssertFalse(stoppedSnap.playing)
        XCTAssertFalse(stoppedSnap.paused)

        // 5. Toggling microphone while paused cleanly stops trainer instead of leaving dead Resume state.
        let micAuth = MockMicAuthorizer(status: .authorized)
        let micStore = TonusStore(
            micAuthorizer: micAuth,
            inputDevicesProvider: { [] },
            startEngineHandler: { _, _, _ in },
            startOutputEngineHandler: { _, _ in },
            isEngineRunningProvider: { true },
            trainerTransportHandler: { _ in },
            stopEngineHandler: {},
            stateFileURL: makeTempStateURL()
        )
        micStore.selectedTab = .rhythms
        micStore.trainerMode = .demo
        micStore.toggleTrainerPlayback()
        XCTAssertTrue(micStore.pauseTrainerPlayback())
        XCTAssertTrue(micStore.trainerPlaying && micStore.trainerPaused)
        let micOk = await micStore.startMic()
        XCTAssertTrue(micOk)
        XCTAssertFalse(micStore.trainerPlaying)
        XCTAssertFalse(micStore.trainerPaused)
    }

    func testIsValidAudioFormatRejectsBadRatesAndChannels() throws {
        // Invalid sample rates / channel counts via raw AudioStreamBasicDescription
        let invalidASBDs: [(Double, UInt32)] = [
            (0, 1),
            (Double.nan, 1),
            (Double.infinity, 1),
            (4_000, 1),
            (7_999, 2),
            (384_001, 2),
            (48_000, 0),
        ]
        for (rate, channels) in invalidASBDs {
            var asbd = AudioStreamBasicDescription(
                mSampleRate: rate,
                mFormatID: kAudioFormatLinearPCM,
                mFormatFlags: kAudioFormatFlagIsFloat | kAudioFormatFlagIsPacked | kAudioFormatFlagIsNonInterleaved,
                mBytesPerPacket: 4,
                mFramesPerPacket: 1,
                mBytesPerFrame: 4,
                mChannelsPerFrame: channels,
                mBitsPerChannel: 32,
                mReserved: 0
            )
            if let fmt = AVAudioFormat(streamDescription: &asbd) {
                XCTAssertFalse(
                    TonusAudioEngine.isValidAudioFormat(fmt),
                    "Expected invalid format for rate=\(rate), ch=\(channels)"
                )
            }
        }

        for rate in [16_000.0, 44_100.0, 48_000.0, 96_000.0] {
            for channels: AVAudioChannelCount in [1, 2, 4, 8] {
                let fmt: AVAudioFormat
                if channels <= 2 {
                    fmt = try XCTUnwrap(AVAudioFormat(
                        commonFormat: .pcmFormatFloat32,
                        sampleRate: rate,
                        channels: channels,
                        interleaved: false
                    ))
                } else {
                    let layout = try XCTUnwrap(AVAudioChannelLayout(
                        layoutTag: kAudioChannelLayoutTag_DiscreteInOrder | channels
                    ))
                    fmt = AVAudioFormat(
                        commonFormat: .pcmFormatFloat32,
                        sampleRate: rate,
                        interleaved: false,
                        channelLayout: layout
                    )
                }
                XCTAssertTrue(
                    TonusAudioEngine.isValidAudioFormat(fmt),
                    "Expected valid format for rate=\(rate), ch=\(channels)"
                )
            }
        }
    }

    func testExtractMonoFloat32DownmixAndMultiChannelChunking() throws {
        // 1ch exact pass-through
        let fmt1 = try XCTUnwrap(AVAudioFormat(commonFormat: .pcmFormatFloat32, sampleRate: 48_000, channels: 1, interleaved: false))
        let buf1 = try XCTUnwrap(AVAudioPCMBuffer(pcmFormat: fmt1, frameCapacity: 4))
        buf1.frameLength = 4
        let c0 = try XCTUnwrap(buf1.floatChannelData?[0])
        c0[0] = 0.1; c0[1] = -0.25; c0[2] = 0.5; c0[3] = 0.75
        var dst = [Float](repeating: -99, count: 8)
        XCTAssertEqual(TonusAudioEngine.extractMonoFloat32(from: buf1, into: &dst), 4)
        XCTAssertEqual(Array(dst[0..<4]), [0.1, -0.25, 0.5, 0.75])

        // 2ch Ch0-only, Ch1-only, L+R
        let fmt2 = try XCTUnwrap(AVAudioFormat(commonFormat: .pcmFormatFloat32, sampleRate: 48_000, channels: 2, interleaved: false))
        let buf2 = try XCTUnwrap(AVAudioPCMBuffer(pcmFormat: fmt2, frameCapacity: 3))
        buf2.frameLength = 3
        let l2 = try XCTUnwrap(buf2.floatChannelData?[0])
        let r2 = try XCTUnwrap(buf2.floatChannelData?[1])
        l2[0] = 0.8; r2[0] = 0.0
        l2[1] = 0.0; r2[1] = 0.6
        l2[2] = 0.4; r2[2] = 0.8
        XCTAssertEqual(TonusAudioEngine.extractMonoFloat32(from: buf2, into: &dst), 3)
        XCTAssertEqual(dst[0], 0.4, accuracy: 1e-6)
        XCTAssertEqual(dst[1], 0.3, accuracy: 1e-6)
        XCTAssertEqual(dst[2], 0.6, accuracy: 1e-6)

        // 4ch and 8ch non-interleaved Float32 (discrete Ch2..7 ignored, no 1/N dilution)
        for chCount: AVAudioChannelCount in [4, 8] {
            let layout = try XCTUnwrap(AVAudioChannelLayout(layoutTag: kAudioChannelLayoutTag_DiscreteInOrder | chCount))
            let fmt = AVAudioFormat(commonFormat: .pcmFormatFloat32, sampleRate: 48_000, interleaved: false, channelLayout: layout)
            let buf = try XCTUnwrap(AVAudioPCMBuffer(pcmFormat: fmt, frameCapacity: 4))
            buf.frameLength = 4
            let data = try XCTUnwrap(buf.floatChannelData)
            for i in 0..<4 {
                data[0][i] = 0.5
                data[1][i] = 0.25
                for extra in 2..<Int(chCount) {
                    data[extra][i] = extra % 2 == 0 ? 0.0 : 0.99
                }
            }
            var out = [Float](repeating: -1, count: 4)
            XCTAssertEqual(TonusAudioEngine.extractMonoFloat32(from: buf, into: &out), 4)
            for i in 0..<4 {
                XCTAssertEqual(out[i], 0.375, accuracy: 1e-6, "chCount=\(chCount) frame=\(i)")
            }
        }

        // Chunking beyond 4096 frames
        let totalFrames: AVAudioFrameCount = 5000
        let bufBig = try XCTUnwrap(AVAudioPCMBuffer(pcmFormat: fmt1, frameCapacity: totalFrames))
        bufBig.frameLength = totalFrames
        let bigPtr = try XCTUnwrap(bufBig.floatChannelData?[0])
        for i in 0..<Int(totalFrames) {
            bigPtr[i] = Float(i) * 0.0001
        }
        var chunk = [Float](repeating: 0, count: 4096)
        let first = TonusAudioEngine.extractMonoFloat32(from: bufBig, startFrame: 0, into: &chunk)
        XCTAssertEqual(first, 4096)
        XCTAssertEqual(chunk[4095], 4095.0 * 0.0001, accuracy: 1e-6)
        let second = TonusAudioEngine.extractMonoFloat32(from: bufBig, startFrame: first, into: &chunk)
        XCTAssertEqual(second, 904)
        XCTAssertEqual(chunk[0], 4096.0 * 0.0001, accuracy: 1e-6)
        XCTAssertEqual(chunk[903], 4999.0 * 0.0001, accuracy: 1e-6)
        XCTAssertEqual(TonusAudioEngine.extractMonoFloat32(from: bufBig, startFrame: 5000, into: &chunk), 0)

        // Interleaved rejected cleanly (returns 0)
        let fmtInter = try XCTUnwrap(AVAudioFormat(commonFormat: .pcmFormatFloat32, sampleRate: 48_000, channels: 2, interleaved: true))
        let bufInter = try XCTUnwrap(AVAudioPCMBuffer(pcmFormat: fmtInter, frameCapacity: 4))
        bufInter.frameLength = 4
        XCTAssertEqual(TonusAudioEngine.extractMonoFloat32(from: bufInter, into: &dst), 0)
    }

    func testConvertMonoChunkPreservesConsumedStateAcrossMultiPassResample() throws {
        let inFormat = try XCTUnwrap(AVAudioFormat(
            commonFormat: .pcmFormatFloat32,
            sampleRate: 8_000,
            channels: 1,
            interleaved: false
        ))
        let outFormat = try XCTUnwrap(AVAudioFormat(
            commonFormat: .pcmFormatFloat32,
            sampleRate: 48_000,
            channels: 1,
            interleaved: false
        ))
        let converter = try XCTUnwrap(AVAudioConverter(from: inFormat, to: outFormat))
        converter.sampleRateConverterQuality = AVAudioQuality.high.rawValue

        let inBuf = try XCTUnwrap(AVAudioPCMBuffer(pcmFormat: inFormat, frameCapacity: 512))
        inBuf.frameLength = 512
        let src = try XCTUnwrap(inBuf.floatChannelData?[0])
        for i in 0..<512 {
            src[i] = Float(0.5 * sin(2.0 * .pi * 440.0 * Double(i) / 8_000.0))
        }

        // Small 512-frame output buffer forces ~6 multi-pass .haveData iterations for 8 kHz -> 48 kHz.
        let outBuf = try XCTUnwrap(AVAudioPCMBuffer(pcmFormat: outFormat, frameCapacity: 512))
        var emitted: [Float] = []
        let ok = TonusAudioEngine.convertMonoChunk(converter: converter, input: inBuf, output: outBuf) { ptr, count in
            emitted.append(contentsOf: UnsafeBufferPointer(start: ptr, count: count))
        }
        XCTAssertTrue(ok)
        XCTAssertGreaterThan(emitted.count, 2_500, "Expected ~3072 resampled frames (6x 512)")
        XCTAssertLessThan(emitted.count, 3_500, "Duplicated input across passes; got \(emitted.count) frames")
        XCTAssertTrue(emitted.allSatisfy { $0.isFinite })
    }

    func testShouldRestartForOutputDeviceChange() {
        XCTAssertTrue(TonusAudioEngine.shouldRestartForOutputDeviceChange(wasRunning: true, activeID: 10, currentID: 20))
        XCTAssertFalse(TonusAudioEngine.shouldRestartForOutputDeviceChange(wasRunning: true, activeID: 10, currentID: 10))
        XCTAssertFalse(TonusAudioEngine.shouldRestartForOutputDeviceChange(wasRunning: false, activeID: 10, currentID: 20))
        XCTAssertTrue(TonusAudioEngine.shouldRestartForOutputDeviceChange(wasRunning: true, activeID: 10, currentID: 0))
        XCTAssertTrue(TonusAudioEngine.shouldRestartForOutputDeviceChange(wasRunning: true, activeID: 0, currentID: 20))
    }

    func testCanDeallocateRTStateRequiresFullTeardown() {
        XCTAssertTrue(TonusAudioEngine.canDeallocateRTState(
            tapRemoved: true,
            nodeDetached: true,
            engineStopped: true,
            engineIsRunning: false
        ))
        XCTAssertFalse(TonusAudioEngine.canDeallocateRTState(
            tapRemoved: false,
            nodeDetached: true,
            engineStopped: true,
            engineIsRunning: false
        ))
        XCTAssertFalse(TonusAudioEngine.canDeallocateRTState(
            tapRemoved: true,
            nodeDetached: false,
            engineStopped: true,
            engineIsRunning: false
        ))
        XCTAssertFalse(TonusAudioEngine.canDeallocateRTState(
            tapRemoved: true,
            nodeDetached: true,
            engineStopped: false,
            engineIsRunning: false
        ))
        XCTAssertFalse(TonusAudioEngine.canDeallocateRTState(
            tapRemoved: true,
            nodeDetached: true,
            engineStopped: true,
            engineIsRunning: true
        ))
    }

    func testShouldSuppressStaleConfigChangeAndTrainerReplayCommands() {
        XCTAssertTrue(TonusAudioEngine.shouldSuppressStaleConfigChange(
            isRunning: true,
            activeID: 42,
            currentID: 42,
            nowNs: 100,
            suppressUntilNs: 200
        ))
        XCTAssertFalse(TonusAudioEngine.shouldSuppressStaleConfigChange(
            isRunning: false,
            activeID: 42,
            currentID: 42,
            nowNs: 100,
            suppressUntilNs: 200
        ))
        XCTAssertFalse(TonusAudioEngine.shouldSuppressStaleConfigChange(
            isRunning: true,
            activeID: 42,
            currentID: 99,
            nowNs: 100,
            suppressUntilNs: 200
        ))
        XCTAssertFalse(TonusAudioEngine.shouldSuppressStaleConfigChange(
            isRunning: true,
            activeID: 0,
            currentID: 0,
            nowNs: 100,
            suppressUntilNs: 200
        ))
        XCTAssertFalse(TonusAudioEngine.shouldSuppressStaleConfigChange(
            isRunning: true,
            activeID: 42,
            currentID: 42,
            nowNs: 200,
            suppressUntilNs: 200
        ))

        XCTAssertEqual(TonusAudioEngine.ActiveTrainerState.stopped.replayCommands, [])
        XCTAssertEqual(TonusAudioEngine.ActiveTrainerState.running.replayCommands, [0])
        XCTAssertEqual(TonusAudioEngine.ActiveTrainerState.paused.replayCommands, [0, 3])
    }

    func testOutputRouteRestartGuardsForResetStoppedTrainerAndSelfStoppedEngine() {
        // 1. .reset and .stop both clear activeMetroRunning; .tap preserves it.
        XCTAssertTrue(TonusAudioEngine.nextMetroRunningState(current: false, cmd: .start))
        XCTAssertFalse(TonusAudioEngine.nextMetroRunningState(current: true, cmd: .stop))
        XCTAssertFalse(TonusAudioEngine.nextMetroRunningState(current: true, cmd: .reset))
        XCTAssertTrue(TonusAudioEngine.nextMetroRunningState(current: true, cmd: .tap))
        XCTAssertFalse(TonusAudioEngine.nextMetroRunningState(current: false, cmd: .tap))

        // 2. Stopped trainer never replays/overwrites an active standalone metronome.
        XCTAssertFalse(TonusAudioEngine.shouldReplayTrainer(state: .stopped, hasParams: true))
        XCTAssertFalse(TonusAudioEngine.shouldReplayTrainer(state: .running, hasParams: false))
        XCTAssertTrue(TonusAudioEngine.shouldReplayTrainer(state: .running, hasParams: true))
        XCTAssertTrue(TonusAudioEngine.shouldReplayTrainer(state: .paused, hasParams: true))

        // 3. Restart still fires when AVAudioEngine stopped itself before the listener ran.
        XCTAssertTrue(TonusAudioEngine.shouldAttemptOutputRestart(
            engineIsRunning: false,
            sessionIntended: false,
            metroRunning: true,
            trainerState: .stopped,
            activeID: 10,
            currentID: 20,
            hasRuntime: true
        ))
        XCTAssertTrue(TonusAudioEngine.shouldAttemptOutputRestart(
            engineIsRunning: false,
            sessionIntended: false,
            metroRunning: false,
            trainerState: .running,
            activeID: 10,
            currentID: 20,
            hasRuntime: true
        ))
        XCTAssertTrue(TonusAudioEngine.shouldAttemptOutputRestart(
            engineIsRunning: false,
            sessionIntended: true,
            metroRunning: false,
            trainerState: .stopped,
            activeID: 10,
            currentID: 20,
            hasRuntime: true
        ))
        // Explicit user stop (all flags false) or unknown/same output or missing runtime -> no restart.
        XCTAssertFalse(TonusAudioEngine.shouldAttemptOutputRestart(
            engineIsRunning: false,
            sessionIntended: false,
            metroRunning: false,
            trainerState: .stopped,
            activeID: 10,
            currentID: 20,
            hasRuntime: true
        ))
        XCTAssertFalse(TonusAudioEngine.shouldAttemptOutputRestart(
            engineIsRunning: true,
            sessionIntended: true,
            metroRunning: true,
            trainerState: .running,
            activeID: 10,
            currentID: 0,
            hasRuntime: true
        ))
        XCTAssertFalse(TonusAudioEngine.shouldAttemptOutputRestart(
            engineIsRunning: true,
            sessionIntended: true,
            metroRunning: true,
            trainerState: .running,
            activeID: 10,
            currentID: 10,
            hasRuntime: true
        ))
        XCTAssertFalse(TonusAudioEngine.shouldAttemptOutputRestart(
            engineIsRunning: true,
            sessionIntended: true,
            metroRunning: true,
            trainerState: .running,
            activeID: 10,
            currentID: 20,
            hasRuntime: false
        ))
    }

    func testTonusAudioEngineErrorDescriptions() {
        XCTAssertEqual(
            TonusAudioEngineError.invalidOutputFormat.errorDescription,
            "No active audio output device or invalid output format."
        )
        XCTAssertEqual(
            TonusAudioEngineError.engineException(name: "NSInvalidArgumentException", reason: "format mismatch").errorDescription,
            "Audio engine error (NSInvalidArgumentException): format mismatch"
        )
    }

    func testEffectiveMidiShiftsDisplayOnlyForAutoDetectedCapoWithoutDoubleShiftingRuntimeParams() {
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent("tonus-capo-shift-\(UUID().uuidString)")
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: dir) }

        let store = TonusStore(stateFileURL: dir.appendingPathComponent("state.json"))
        store.selectPreset(store.presets.first { $0.id == "guitar-standard" }!)
        store.tunerCapoFret = 0
        store.capoDetectMode = true
        store.capoEstimate = TonusCapoEstimateSnapshot(
            state: .detected,
            estimatedCapo: 2,
            runnerUpCapo: 0,
            matchedCount: 6,
            unmatchedCount: 0,
            observationCount: 6,
            activeMode: true,
            huberMeanCc: 0,
            margin: 2,
            matchedStringMask: 0x3f,
            distinguishingStringMask: 0
        )

        let b3 = store.currentPreset!.strings[4]
        XCTAssertEqual(b3.midi, 59)
        XCTAssertEqual(store.effectiveMidi(for: b3), 61)
        XCTAssertEqual(store.runtimeParams().stringMidis[4], 59)
        XCTAssertEqual(store.runtimeParams().tunerCapoFret, 0)
    }

    #if os(macOS)
    func testMacAppDelegateMainWindowPredicate() {
        final class TestMainWindow: NSWindow {
            var stubCanBecomeMain = true
            override var canBecomeMain: Bool { stubCanBecomeMain }
        }

        let win = TestMainWindow(
            contentRect: NSRect(x: 0, y: 0, width: 400, height: 300),
            styleMask: [.titled, .closable],
            backing: .buffered,
            defer: false
        )
        win.identifier = NSUserInterfaceItemIdentifier("main")
        XCTAssertTrue(TonusAppDelegate.isMainWindow(win))

        win.identifier = NSUserInterfaceItemIdentifier("main-AppWindow-1")
        XCTAssertTrue(TonusAppDelegate.isMainWindow(win))

        win.stubCanBecomeMain = false
        XCTAssertFalse(TonusAppDelegate.isMainWindow(win))
        win.stubCanBecomeMain = true

        win.identifier = NSUserInterfaceItemIdentifier("settings")
        XCTAssertFalse(TonusAppDelegate.isMainWindow(win))

        win.identifier = NSUserInterfaceItemIdentifier("main")
        win.level = .floating
        XCTAssertFalse(TonusAppDelegate.isMainWindow(win))
    }
    #endif
}
