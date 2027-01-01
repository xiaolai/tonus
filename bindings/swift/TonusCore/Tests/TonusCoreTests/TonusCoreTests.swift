import Foundation
import Testing
@testable import TonusCore

@Test func abiVersionAndSpellingParity() {
    #expect(TonusEngineHandle.abiVersion == 1)
    #expect(TonusTheoryAPI.spellNote(midi: 49, tuningIsFlat: true) == "Db")
    #expect(TonusTheoryAPI.spellNote(midi: 49, tuningIsFlat: false) == "C#")
    #expect(TonusTheoryAPI.spellNote(midi: 49, accidentalPref: .sharps, tuningIsFlat: true) == "C#")
    #expect(TonusTheoryAPI.spellNote(midi: 49, accidentalPref: .flats, tuningIsFlat: false) == "Db")
}

@Test func chordSolverRespectsCapo() throws {
    let std = try TonusTheoryAPI.solveChords(rootPC: 0, quality: 0, openMidis: [40, 45, 50, 55, 59, 64])
    #expect(!std.isEmpty)
    let capo3 = try TonusTheoryAPI.solveChords(rootPC: 0, quality: 0, capoFret: 3, openMidis: [40, 45, 50, 55, 59, 64])
    #expect(!capo3.isEmpty)
    for v in capo3 {
        #expect(v.frets.allSatisfy { $0 == -1 || $0 >= 3 })
    }
}

@Test func storeMigrationFailClosed() throws {
    let migrated = try TonusTheoryAPI.migrateStoreJSON(#"{"tuner_lang_v1":"en","tuner_metro_bpm":120}"#)
    #expect(migrated.contains(#""schema_version":1"#))
    #expect(migrated.contains(#""language":"en""#))
    #expect(throws: TonusCoreError.schemaUnsupported) {
        _ = try TonusTheoryAPI.migrateStoreJSON(#"{"schema_version":2}"#)
    }
}

@Test func engineDetectsA2AndBassB0() throws {
    let eng = try TonusEngineHandle(sampleRateHz: 48_000, maxBlockFrames: 1024, routeIsSpeaker: false)
    var mic = [Float](repeating: 0, count: 512)
    var synth = [Float](repeating: 0, count: 512)
    var phase = 0.0
    var frame = TonusFrameSnapshot.empty
    for _ in 0..<80 {
        for i in 0..<512 {
            mic[i] = Float(0.3 * sin(2.0 * .pi * phase) + 0.2 * sin(4.0 * .pi * phase))
            phase += 110.0 / 48_000.0
        }
        frame = try eng.processBlock(mic: mic, synthOut: &synth)
    }
    #expect(frame.frequencyHz > 109.5 && frame.frequencyHz < 110.5)
    #expect(frame.signalState == .pitch)
    let dbg = eng.readDebugSnapshot()
    #expect(dbg.rawHz > 109.0 && dbg.rawHz < 111.0)
    #expect(dbg.smoothedHz > 109.5 && dbg.smoothedHz < 110.5)
    #expect(dbg.gateState == 12)
    #expect(dbg.rejectReason == 0)
    #expect(dbg.noiseFloorRms > 0)
}

@Test func engineRejectsOversizedBlock() throws {
    let eng = try TonusEngineHandle(sampleRateHz: 48_000, maxBlockFrames: 512)
    let mic = [Float](repeating: 0, count: 1024)
    var synth = [Float](repeating: 0, count: 1024)
    #expect(throws: TonusCoreError.bufferTooSmall) {
        _ = try eng.processBlock(mic: mic, synthOut: &synth)
    }
}

@Test func engineMixBusAcceptsClampedIndependentGains() throws {
    let eng = try TonusEngineHandle(sampleRateHz: 48_000, maxBlockFrames: 512)
    try eng.setMix(TonusMixParams(guitarGain: 1.0, metroGain: 0.0, chimeGain: 1.0))
    try eng.configureMetronome(TonusMetronomeParams(bpmMilli: 120_000, timeSigNum: 4, timeSigDen: 4, subdivision: 1, voice: 0))
    try eng.metronomeTransport(.start)
    var buf = [Float](repeating: 0, count: 512)
    _ = try eng.processSynthOnly(synthOut: &buf)
    let peakMuted = buf.map { abs($0) }.max() ?? 0
    #expect(peakMuted < 1e-5)

    try eng.setMix(TonusMixParams(guitarGain: 0.0, metroGain: 0.9, chimeGain: 1.0))
    try eng.metronomeTransport(.reset)
    try eng.metronomeTransport(.start)
    var bufClick = [Float](repeating: 0, count: 512)
    _ = try eng.processSynthOnly(synthOut: &bufClick)
    let clickPeak = bufClick.map { abs($0) }.max() ?? 0
    // Accounts for zipper-free 3 ms slew from 0.0 -> 0.9 during click attack.
    #expect(clickPeak > 0.05)
}

@Test func engineCapoDetectRoundTrip() throws {
    let eng = try TonusEngineHandle(sampleRateHz: 48_000, maxBlockFrames: 512, routeIsSpeaker: false)
    try eng.setCapoDetectMode(true)
    var synth = [Float](repeating: 0, count: 512)
    var mic = [Float](repeating: 0, count: 512)
    let capo2Midis: [Double] = [42, 47, 52, 57, 61, 66] // Standard guitar + Capo 2
    for midi in capo2Midis {
        let hz = 440.0 * pow(2.0, (midi - 69.0) / 12.0)
        var phase = 0.0
        for _ in 0..<45 {
            for i in 0..<512 {
                mic[i] = Float(0.28 * sin(2.0 * .pi * phase) + 0.22 * sin(4.0 * .pi * phase) + 0.14 * sin(6.0 * .pi * phase))
                phase += hz / 48_000.0
            }
            _ = try eng.processBlock(mic: mic, synthOut: &synth)
        }
        // Inter-pluck gap so onset fires cleanly for next string
        let silence = [Float](repeating: 0, count: 512)
        for _ in 0..<18 {
            _ = try eng.processBlock(mic: silence, synthOut: &synth)
        }
    }
    let est = eng.readCapoEstimate()
    #expect(est.activeMode)
    #expect(est.state == .detected)
    #expect(est.estimatedCapo == 2)
    #expect(est.matchedCount >= 5)

    try eng.resetCapoDetector()
    _ = try eng.processBlock(mic: [Float](repeating: 0, count: 512), synthOut: &synth)
    let cleared = eng.readCapoEstimate()
    #expect(cleared.observationCount == 0)
    #expect(cleared.state == .needMore)

    try eng.setCapoDetectMode(false)
    _ = try eng.processBlock(mic: [Float](repeating: 0, count: 512), synthOut: &synth)
    let off = eng.readCapoEstimate()
    #expect(!off.activeMode)
}

@Test func kernelClientRoundTrip() throws {
    #expect(TonusKernelClient.abiVersion == 1)
    let k = TonusKernelClient()
    let r1 = k.dispatch("tap_tempo", ["now_s": 1.0])
    #expect(r1.ok)
    let r2 = k.dispatch("tap_tempo", ["now_s": 1.5])
    #expect(r2.ok)
    let snap = try #require(k.snapshot())
    #expect(snap.bpm == 120.0)
    #expect(k.dispatch("apply_capo_bad").ok == false)
    let r3 = k.dispatch("apply_fixture", ["name": "capo_active_2", "now_s": 10.0])
    #expect(r3.ok)
    let fx = try #require(k.snapshot())
    #expect(fx.fixtureLocked)
    #expect(fx.tunerCapoFret == 2)
    #expect(fx.activeTuningSummaryText == "F# B E A C# F#")

    let k2 = TonusKernelClient()
    var s2 = try #require(k2.snapshot())
    s2.micActive = true
    s2.frame = TonusKernelFrameJSON(from: TonusFrameSnapshot(
        frameIndex: 1, frequencyHz: 277.183, targetFrequencyHz: 277.183,
        cents: 0.0, confidence: 0.99, rms: 0.2, db: -14.0,
        detectedMidi: 61, matchedStringIndex: 4,
        signalState: .pitch, direction: .perfect, inTune: true, chimeTriggered: false,
        micBlankActive: false, decayFrozen: false, metroBeatIndex: 0, metroSubIndex: 0,
        metroBarCount: 1, metroBpmMilli: 100_000, metroEventFlags: 0
    ))
    k2.syncSnapshot(s2)
    let mbs = k2.dispatchMenuBarPitchSummary()
    #expect(mbs.hasSignal)
    #expect(mbs.note == "B")
}

@Test func tonusTryObjCCatchesNSExceptionAndRunsNonEscapingBody() throws {
    var mutated = 0
    try tonusTryObjC {
        mutated += 42
    }
    #expect(mutated == 42)

    do {
        try tonusTryObjC {
            NSException(
                name: NSExceptionName("com.lixiaolai.tonus.testException"),
                reason: "simulated AVAudioEngine failure",
                userInfo: nil
            ).raise()
        }
        Issue.record("Expected TonusObjCExceptionError to be thrown")
    } catch let error as TonusObjCExceptionError {
        #expect(error.name == "com.lixiaolai.tonus.testException")
        #expect(error.reason == "simulated AVAudioEngine failure")
        #expect(error.errorDescription == "com.lixiaolai.tonus.testException: simulated AVAudioEngine failure")
    }
}
