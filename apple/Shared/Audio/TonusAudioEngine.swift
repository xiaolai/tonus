import AVFoundation
import Foundation
import Synchronization
import TonusCore

#if os(macOS)
import AppKit
import CoreAudio
#else
import CoreHaptics
import UIKit
#endif

/// Pure C-layout state block heap-allocated once per running session so CoreAudio
/// render callbacks and mic-tap closures never capture `self` or any Swift class
/// reference (zero retain cycle, zero ARC retain/release in RT callback, stable lock address).
private struct TonusRTState {
    let handlePtr: OpaquePointer
    let debugPtr: UnsafeMutablePointer<DebugCaptureRTState>
    let sampleRate: UInt32
    let tapSampleRate: Double
    let channels: UInt32
    let a4MilliHz: UnsafeMutablePointer<Atomic<UInt32>>
    let manualStringIdx: UnsafeMutablePointer<Atomic<Int32>>
    let ringBuf: UnsafeMutablePointer<Float>
    let ringCap: Int
    let micScratch: UnsafeMutablePointer<Float>
    let synthStereoScratch: UnsafeMutablePointer<Float>
    let micCap: Int
    let writeIdx: UnsafeMutablePointer<Atomic<Int>>
    let readIdx: UnsafeMutablePointer<Atomic<Int>>
    let droppedFrames: UnsafeMutablePointer<Atomic<UInt64>>
    let prefilled: UnsafeMutablePointer<Atomic<Bool>>
    let latestFrameLock: UnsafeMutablePointer<os_unfair_lock_s>
    let latestFramePtr: UnsafeMutablePointer<TonusFrameSnapshot>
    let latestDebugPtr: UnsafeMutablePointer<TonusDebugSnapshot>
    let latestTrainerPtr: UnsafeMutablePointer<TonusTrainerFrameSnapshot>
    let latestStreamPtr: UnsafeMutablePointer<TonusAudioStreamInfo>
    let trainerHistoryCap: Int
    let trainerHistoryFrames: UnsafeMutablePointer<UInt64>
    let trainerHistorySnaps: UnsafeMutablePointer<TonusTrainerFrameSnapshot>
    let trainerHistoryWriteIdx: UnsafeMutablePointer<Int>
    let trainerHistoryCount: UnsafeMutablePointer<Int>
    let rtRenderedFrames: UnsafeMutablePointer<Atomic<UInt64>>
    let outputLatencyFrames: UnsafeMutablePointer<Atomic<UInt64>>

    static func allocate(
        handlePtr: OpaquePointer,
        debugPtr: UnsafeMutablePointer<DebugCaptureRTState>,
        sampleRate: UInt32,
        tapSampleRate: Double,
        channels: UInt32,
        a4MilliHz: UInt32,
        manualStringIdx: Int32,
        outputLatencyFrames initialLatencyFrames: UInt64 = 0,
        ringCap: Int = 32_768,
        micCap: Int = 4096,
        historyCap: Int = TonusMetrics.trainerHistoryCap
    ) -> UnsafeMutablePointer<TonusRTState> {
        let ring = UnsafeMutablePointer<Float>.allocate(capacity: ringCap)
        ring.initialize(repeating: 0, count: ringCap)
        let scratch = UnsafeMutablePointer<Float>.allocate(capacity: micCap)
        scratch.initialize(repeating: 0, count: micCap)
        let stereoScratch = UnsafeMutablePointer<Float>.allocate(capacity: micCap * 2)
        stereoScratch.initialize(repeating: 0, count: micCap * 2)
        let a4 = UnsafeMutablePointer<Atomic<UInt32>>.allocate(capacity: 1)
        a4.initialize(to: Atomic<UInt32>(a4MilliHz))
        let ms = UnsafeMutablePointer<Atomic<Int32>>.allocate(capacity: 1)
        ms.initialize(to: Atomic<Int32>(manualStringIdx))
        let w = UnsafeMutablePointer<Atomic<Int>>.allocate(capacity: 1)
        w.initialize(to: Atomic<Int>(0))
        let r = UnsafeMutablePointer<Atomic<Int>>.allocate(capacity: 1)
        r.initialize(to: Atomic<Int>(0))
        let d = UnsafeMutablePointer<Atomic<UInt64>>.allocate(capacity: 1)
        d.initialize(to: Atomic<UInt64>(0))
        let pf = UnsafeMutablePointer<Atomic<Bool>>.allocate(capacity: 1)
        pf.initialize(to: Atomic<Bool>(false))
        let fl = UnsafeMutablePointer<os_unfair_lock_s>.allocate(capacity: 1)
        fl.initialize(to: os_unfair_lock_s())
        let fp = UnsafeMutablePointer<TonusFrameSnapshot>.allocate(capacity: 1)
        fp.initialize(to: .empty)
        let dp = UnsafeMutablePointer<TonusDebugSnapshot>.allocate(capacity: 1)
        dp.initialize(to: .empty)
        let tp = UnsafeMutablePointer<TonusTrainerFrameSnapshot>.allocate(capacity: 1)
        tp.initialize(to: .empty)
        let sp = UnsafeMutablePointer<TonusAudioStreamInfo>.allocate(capacity: 1)
        sp.initialize(to: TonusAudioStreamInfo(
            sampleRate: sampleRate,
            tapSampleRate: tapSampleRate,
            channels: channels,
            lastBufferFrames: 0,
            lastPeakDb: -80,
            droppedInputFrames: 0
        ))
        let thf = UnsafeMutablePointer<UInt64>.allocate(capacity: historyCap)
        thf.initialize(repeating: 0, count: historyCap)
        let ths = UnsafeMutablePointer<TonusTrainerFrameSnapshot>.allocate(capacity: historyCap)
        ths.initialize(repeating: .empty, count: historyCap)
        let thw = UnsafeMutablePointer<Int>.allocate(capacity: 1)
        thw.initialize(to: 0)
        let thc = UnsafeMutablePointer<Int>.allocate(capacity: 1)
        thc.initialize(to: 0)
        let rfc = UnsafeMutablePointer<Atomic<UInt64>>.allocate(capacity: 1)
        rfc.initialize(to: Atomic<UInt64>(0))
        let olf = UnsafeMutablePointer<Atomic<UInt64>>.allocate(capacity: 1)
        olf.initialize(to: Atomic<UInt64>(initialLatencyFrames))

        let ptr = UnsafeMutablePointer<TonusRTState>.allocate(capacity: 1)
        ptr.initialize(to: TonusRTState(
            handlePtr: handlePtr,
            debugPtr: debugPtr,
            sampleRate: sampleRate,
            tapSampleRate: tapSampleRate,
            channels: channels,
            a4MilliHz: a4,
            manualStringIdx: ms,
            ringBuf: ring,
            ringCap: ringCap,
            micScratch: scratch,
            synthStereoScratch: stereoScratch,
            micCap: micCap,
            writeIdx: w,
            readIdx: r,
            droppedFrames: d,
            prefilled: pf,
            latestFrameLock: fl,
            latestFramePtr: fp,
            latestDebugPtr: dp,
            latestTrainerPtr: tp,
            latestStreamPtr: sp,
            trainerHistoryCap: historyCap,
            trainerHistoryFrames: thf,
            trainerHistorySnaps: ths,
            trainerHistoryWriteIdx: thw,
            trainerHistoryCount: thc,
            rtRenderedFrames: rfc,
            outputLatencyFrames: olf
        ))
        return ptr
    }

    static func deallocate(_ ptr: UnsafeMutablePointer<TonusRTState>) {
        let s = ptr.pointee
        s.a4MilliHz.deinitialize(count: 1)
        s.a4MilliHz.deallocate()
        s.manualStringIdx.deinitialize(count: 1)
        s.manualStringIdx.deallocate()
        s.ringBuf.deallocate()
        s.micScratch.deallocate()
        s.synthStereoScratch.deallocate()
        s.writeIdx.deinitialize(count: 1)
        s.writeIdx.deallocate()
        s.readIdx.deinitialize(count: 1)
        s.readIdx.deallocate()
        s.droppedFrames.deinitialize(count: 1)
        s.droppedFrames.deallocate()
        s.prefilled.deinitialize(count: 1)
        s.prefilled.deallocate()
        s.latestFrameLock.deallocate()
        s.latestFramePtr.deinitialize(count: 1)
        s.latestFramePtr.deallocate()
        s.latestDebugPtr.deinitialize(count: 1)
        s.latestDebugPtr.deallocate()
        s.latestTrainerPtr.deinitialize(count: 1)
        s.latestTrainerPtr.deallocate()
        s.latestStreamPtr.deinitialize(count: 1)
        s.latestStreamPtr.deallocate()
        s.trainerHistoryFrames.deallocate()
        s.trainerHistorySnaps.deinitialize(count: s.trainerHistoryCap)
        s.trainerHistorySnaps.deallocate()
        s.trainerHistoryWriteIdx.deallocate()
        s.trainerHistoryCount.deallocate()
        s.rtRenderedFrames.deinitialize(count: 1)
        s.rtRenderedFrames.deallocate()
        s.outputLatencyFrames.deinitialize(count: 1)
        s.outputLatencyFrames.deallocate()
        ptr.deinitialize(count: 1)
        ptr.deallocate()
    }
}

public enum TonusAudioEngineError: Error, Sendable, Equatable, LocalizedError {
    case invalidInputFormat
    case invalidOutputFormat
    case converterInitFailed
    case formatInitFailed
    case engineException(name: String, reason: String)

    public var errorDescription: String? {
        switch self {
        case .invalidInputFormat:
            "No active audio input device or invalid microphone format."
        case .invalidOutputFormat:
            "No active audio output device or invalid output format."
        case .converterInitFailed:
            "Failed to initialize audio sample-rate converter."
        case .formatInitFailed:
            "Failed to initialize audio render format."
        case .engineException(let name, let reason):
            "Audio engine error (\(name)): \(reason)"
        }
    }
}

public struct MacAudioInputDevice: Sendable, Equatable {
    public let deviceID: UInt32
    public let uid: String
    public let name: String
    public let isDefault: Bool

    public init(deviceID: UInt32, uid: String, name: String, isDefault: Bool) {
        self.deviceID = deviceID
        self.uid = uid
        self.name = name
        self.isDefault = isDefault
    }
}

/// Real-time audio bridge calling `TonusEngineHandle.processBlockRTSnapshotRaw` directly on
/// the CoreAudio/AVAudioEngine callback thread (zero blocking locks, zero ARC, zero retain cycles).
/// Handles sample-rate conversion via `AVAudioConverter`, bounded non-overwriting SPSC ring
/// buffering, full output-buffer chunking/zeroing, failed-start rollback, and route/config changes.
public final class TonusAudioEngine: @unchecked Sendable {
    public let debugRecorder = DebugSessionRecorder()
    private let engine = AVAudioEngine()
    private let lifecycleLockPtr: UnsafeMutablePointer<os_unfair_lock_s>
    private var coreHandle: TonusEngineHandle?
    private var sourceNode: AVAudioSourceNode?
    private var rtState: UnsafeMutablePointer<TonusRTState>?
    enum ActiveTrainerState: Sendable, Equatable {
        case stopped
        case running
        case paused

        var replayCommands: [UInt32] {
            switch self {
            case .stopped: []
            case .running: [0]
            case .paused: [0, 3]
            }
        }
    }

    private var activeRuntime: TonusRuntimeParams?
    private var activeMetroParams: TonusMetronomeParams?
    private var activeMetroAdvanced: TonusMetronomeAdvancedParams = .init()
    private var activeMix: TonusMixParams = .init()
    private var activeTrainerParams: TonusTrainerParams?
    private var activeInputDeviceId: String?
    private var activeMetroRunning = false
    private var activeTrainerState: ActiveTrainerState = .stopped
    private var userIntendsSessionRunning = false
    private var outputOnlyActive = false
    private var inputTapInstalled = false
    private var observers: [NSObjectProtocol] = []
    #if os(macOS)
    private var devicesListenerBlock: AudioObjectPropertyListenerBlock?
    private var defaultInputListenerBlock: AudioObjectPropertyListenerBlock?
    private var defaultOutputListenerBlock: AudioObjectPropertyListenerBlock?
    private var activeOutputDeviceID: AudioDeviceID = AudioDeviceID(kAudioObjectUnknown)
    private var suppressStaleConfigChangeUntilNs: UInt64 = 0
    #endif
    private let errorLockPtr: UnsafeMutablePointer<os_unfair_lock_s>
    private var lastErrorStorage: String?
    private var steelBankLoadedStorage = false
    private var nylonBankLoadedStorage = false

    public var sampleBankStatus: (steel: Bool, nylon: Bool) {
        os_unfair_lock_lock(errorLockPtr)
        defer { os_unfair_lock_unlock(errorLockPtr) }
        return (steelBankLoadedStorage, nylonBankLoadedStorage)
    }

    public var isRunning: Bool {
        os_unfair_lock_lock(lifecycleLockPtr)
        defer { os_unfair_lock_unlock(lifecycleLockPtr) }
        #if os(macOS)
        return engine.isRunning
            && activeOutputDeviceID != AudioDeviceID(kAudioObjectUnknown)
            && activeOutputDeviceID == Self.defaultMacOutputDeviceID()
        #else
        return engine.isRunning
        #endif
    }
    public var isOutputOnly: Bool {
        os_unfair_lock_lock(lifecycleLockPtr)
        defer { os_unfair_lock_unlock(lifecycleLockPtr) }
        #if os(macOS)
        return engine.isRunning
            && outputOnlyActive
            && activeOutputDeviceID != AudioDeviceID(kAudioObjectUnknown)
            && activeOutputDeviceID == Self.defaultMacOutputDeviceID()
        #else
        return engine.isRunning && outputOnlyActive
        #endif
    }
    public var onConfigurationChange: (@Sendable () -> Void)?

    public var lastError: String? {
        os_unfair_lock_lock(errorLockPtr)
        defer { os_unfair_lock_unlock(errorLockPtr) }
        return lastErrorStorage
    }

    public var droppedInputFrames: UInt64 {
        os_unfair_lock_lock(lifecycleLockPtr)
        defer { os_unfair_lock_unlock(lifecycleLockPtr) }
        guard let rt = rtState else { return 0 }
        return rt.pointee.droppedFrames.pointee.load(ordering: .relaxed)
    }

    public init() {
        let lp = UnsafeMutablePointer<os_unfair_lock_s>.allocate(capacity: 1)
        lp.initialize(to: os_unfair_lock_s())
        self.errorLockPtr = lp
        let lcp = UnsafeMutablePointer<os_unfair_lock_s>.allocate(capacity: 1)
        lcp.initialize(to: os_unfair_lock_s())
        self.lifecycleLockPtr = lcp
        registerObservers()
    }

    deinit {
        #if os(macOS)
        unregisterMacAudioDeviceListeners()
        #endif
        for tok in observers {
            NotificationCenter.default.removeObserver(tok)
        }
        observers.removeAll()
        stop()
        lifecycleLockPtr.deallocate()
        errorLockPtr.deallocate()
    }

    private func recordError(_ error: Error, context: String) {
        os_unfair_lock_lock(errorLockPtr)
        lastErrorStorage = "\(context): \(error)"
        os_unfair_lock_unlock(errorLockPtr)
    }

    private func registerObservers() {
        let cfgObs = NotificationCenter.default.addObserver(
            forName: .AVAudioEngineConfigurationChange,
            object: engine,
            queue: .main
        ) { [weak self] _ in
            guard let self else { return }
            #if os(macOS)
            let nowNs = DispatchTime.now().uptimeNanoseconds
            let currentOutID = Self.defaultMacOutputDeviceID()
            os_unfair_lock_lock(self.lifecycleLockPtr)
            let running = (try? Self.catchEngine("configChange.isRunning") { self.engine.isRunning }) ?? false
            if Self.shouldSuppressStaleConfigChange(
                isRunning: running,
                activeID: UInt32(self.activeOutputDeviceID),
                currentID: UInt32(currentOutID),
                nowNs: nowNs,
                suppressUntilNs: self.suppressStaleConfigChangeUntilNs
            ) {
                self.refreshOutputLatencyLocked()
                os_unfair_lock_unlock(self.lifecycleLockPtr)
                return
            }
            if self.activeOutputDeviceID != currentOutID {
                let handled = self.handleOutputDeviceChangeLocked(currentOutID: currentOutID)
                os_unfair_lock_unlock(self.lifecycleLockPtr)
                if !handled {
                    self.onConfigurationChange?()
                }
                return
            }
            os_unfair_lock_unlock(self.lifecycleLockPtr)
            #endif
            self.stop()
            self.onConfigurationChange?()
        }
        observers.append(cfgObs)

        #if os(iOS)
        let routeObs = NotificationCenter.default.addObserver(
            forName: AVAudioSession.routeChangeNotification,
            object: nil,
            queue: .main
        ) { [weak self] _ in
            guard let self else { return }
            os_unfair_lock_lock(self.lifecycleLockPtr)
            if var rt = self.activeRuntime, let handle = self.coreHandle {
                rt.routeIsSpeaker = Self.currentRouteIsSpeaker()
                self.activeRuntime = rt
                do {
                    try handle.setConfig(rt)
                } catch {
                    self.recordError(error, context: "routeChange.setConfig")
                }
            }
            self.refreshOutputLatencyLocked()
            os_unfair_lock_unlock(self.lifecycleLockPtr)
            self.onConfigurationChange?()
        }
        observers.append(routeObs)

        let intObs = NotificationCenter.default.addObserver(
            forName: AVAudioSession.interruptionNotification,
            object: nil,
            queue: .main
        ) { [weak self] note in
            guard let self,
                  let raw = note.userInfo?[AVAudioSessionInterruptionTypeKey] as? UInt,
                  let type = AVAudioSession.InterruptionType(rawValue: raw) else { return }
            if type == .began {
                self.stop()
                self.onConfigurationChange?()
            }
        }
        observers.append(intObs)
        #else
        registerMacAudioDeviceListeners()
        #endif
    }

    #if os(macOS)
    private func registerMacAudioDeviceListeners() {
        let sysObj = AudioObjectID(kAudioObjectSystemObject)
        var devicesAddr = AudioObjectPropertyAddress(
            mSelector: kAudioHardwarePropertyDevices,
            mScope: kAudioObjectPropertyScopeGlobal,
            mElement: kAudioObjectPropertyElementMain
        )
        let devBlock: AudioObjectPropertyListenerBlock = { [weak self] _, _ in
            self?.onConfigurationChange?()
        }
        if AudioObjectAddPropertyListenerBlock(sysObj, &devicesAddr, DispatchQueue.main, devBlock) == noErr {
            devicesListenerBlock = devBlock
        }

        var defaultInputAddr = AudioObjectPropertyAddress(
            mSelector: kAudioHardwarePropertyDefaultInputDevice,
            mScope: kAudioObjectPropertyScopeGlobal,
            mElement: kAudioObjectPropertyElementMain
        )
        let defBlock: AudioObjectPropertyListenerBlock = { [weak self] _, _ in
            self?.onConfigurationChange?()
        }
        if AudioObjectAddPropertyListenerBlock(sysObj, &defaultInputAddr, DispatchQueue.main, defBlock) == noErr {
            defaultInputListenerBlock = defBlock
        }

        var defaultOutputAddr = AudioObjectPropertyAddress(
            mSelector: kAudioHardwarePropertyDefaultOutputDevice,
            mScope: kAudioObjectPropertyScopeGlobal,
            mElement: kAudioObjectPropertyElementMain
        )
        let defOutBlock: AudioObjectPropertyListenerBlock = { [weak self] _, _ in
            guard let self else { return }
            let currentOutID = Self.defaultMacOutputDeviceID()
            os_unfair_lock_lock(self.lifecycleLockPtr)
            let handled = self.handleOutputDeviceChangeLocked(currentOutID: currentOutID)
            os_unfair_lock_unlock(self.lifecycleLockPtr)
            if !handled {
                self.onConfigurationChange?()
            }
        }
        if AudioObjectAddPropertyListenerBlock(sysObj, &defaultOutputAddr, DispatchQueue.main, defOutBlock) == noErr {
            defaultOutputListenerBlock = defOutBlock
        }
    }

    /// Handles a macOS default-output-device change while holding `lifecycleLockPtr`.
    /// Returns `true` if handled without notifying `onConfigurationChange` (restarted,
    /// idle-reset, or latency refreshed); returns `false` after calling `stopLocked()`
    /// so the caller notifies `onConfigurationChange?()` outside the lock.
    private func handleOutputDeviceChangeLocked(currentOutID: AudioDeviceID) -> Bool {
        let running = (try? Self.catchEngine("defaultOutputChange.isRunning") { engine.isRunning }) ?? false
        let activeID = UInt32(activeOutputDeviceID)
        let curID = UInt32(currentOutID)
        let sessionActive = running
            || userIntendsSessionRunning
            || activeMetroRunning
            || activeTrainerState == .running
        if Self.shouldAttemptOutputRestart(
            engineIsRunning: running,
            sessionIntended: userIntendsSessionRunning,
            metroRunning: activeMetroRunning,
            trainerState: activeTrainerState,
            activeID: activeID,
            currentID: curID,
            hasRuntime: activeRuntime != nil
        ) {
            if restartForOutputDeviceChangeLocked() {
                suppressStaleConfigChangeUntilNs = DispatchTime.now().uptimeNanoseconds &+ 250_000_000
                return true
            }
            _ = stopLocked()
            return false
        }
        if Self.shouldRestartForOutputDeviceChange(
            wasRunning: sessionActive,
            activeID: activeID,
            currentID: curID
        ) {
            _ = stopLocked()
            return false
        }
        if !running && activeOutputDeviceID != currentOutID {
            if inputTapInstalled || sourceNode != nil || rtState != nil {
                _ = stopLocked()
            } else {
                do {
                    try Self.catchEngine("defaultOutputChange.reset") { engine.reset() }
                } catch {
                    recordError(error, context: "defaultOutputChange.reset")
                }
                activeOutputDeviceID = currentOutID
            }
            return true
        }
        refreshOutputLatencyLocked()
        return true
    }

    private func unregisterMacAudioDeviceListeners() {
        let sysObj = AudioObjectID(kAudioObjectSystemObject)
        if let block = devicesListenerBlock {
            var devicesAddr = AudioObjectPropertyAddress(
                mSelector: kAudioHardwarePropertyDevices,
                mScope: kAudioObjectPropertyScopeGlobal,
                mElement: kAudioObjectPropertyElementMain
            )
            AudioObjectRemovePropertyListenerBlock(sysObj, &devicesAddr, DispatchQueue.main, block)
            devicesListenerBlock = nil
        }
        if let block = defaultInputListenerBlock {
            var defaultInputAddr = AudioObjectPropertyAddress(
                mSelector: kAudioHardwarePropertyDefaultInputDevice,
                mScope: kAudioObjectPropertyScopeGlobal,
                mElement: kAudioObjectPropertyElementMain
            )
            AudioObjectRemovePropertyListenerBlock(sysObj, &defaultInputAddr, DispatchQueue.main, block)
            defaultInputListenerBlock = nil
        }
        if let block = defaultOutputListenerBlock {
            var defaultOutputAddr = AudioObjectPropertyAddress(
                mSelector: kAudioHardwarePropertyDefaultOutputDevice,
                mScope: kAudioObjectPropertyScopeGlobal,
                mElement: kAudioObjectPropertyElementMain
            )
            AudioObjectRemovePropertyListenerBlock(sysObj, &defaultOutputAddr, DispatchQueue.main, block)
            defaultOutputListenerBlock = nil
        }
    }
    #endif

    public func readSnapshot() -> TonusFrameSnapshot {
        os_unfair_lock_lock(lifecycleLockPtr)
        defer { os_unfair_lock_unlock(lifecycleLockPtr) }
        guard let rt = rtState else { return .empty }
        os_unfair_lock_lock(rt.pointee.latestFrameLock)
        let snap = rt.pointee.latestFramePtr.pointee
        os_unfair_lock_unlock(rt.pointee.latestFrameLock)
        return snap
    }

    public func setCapoDetectMode(_ enabled: Bool) {
        os_unfair_lock_lock(lifecycleLockPtr)
        defer { os_unfair_lock_unlock(lifecycleLockPtr) }
        guard let handle = coreHandle else { return }
        do {
            try handle.setCapoDetectMode(enabled)
        } catch {
            recordError(error, context: "setCapoDetectMode")
        }
    }

    public func resetCapoDetector() {
        os_unfair_lock_lock(lifecycleLockPtr)
        defer { os_unfair_lock_unlock(lifecycleLockPtr) }
        guard let handle = coreHandle else { return }
        do {
            try handle.resetCapoDetector()
        } catch {
            recordError(error, context: "resetCapoDetector")
        }
    }

    public func readCapoEstimate() -> TonusCapoEstimateSnapshot {
        os_unfair_lock_lock(lifecycleLockPtr)
        defer { os_unfair_lock_unlock(lifecycleLockPtr) }
        guard let handle = coreHandle else { return .empty }
        return handle.readCapoEstimate()
    }

    public func readTrainerFrame() -> TonusTrainerFrameSnapshot {
        os_unfair_lock_lock(lifecycleLockPtr)
        defer { os_unfair_lock_unlock(lifecycleLockPtr) }
        guard let rt = rtState else { return .empty }
        let latFrames = rt.pointee.outputLatencyFrames.pointee.load(ordering: .relaxed)
        os_unfair_lock_lock(rt.pointee.latestFrameLock)
        let latest = rt.pointee.latestTrainerPtr.pointee
        let count = rt.pointee.trainerHistoryCount.pointee
        let cap = rt.pointee.trainerHistoryCap
        let writeIdx = rt.pointee.trainerHistoryWriteIdx.pointee
        let latestRenderFrame = rt.pointee.rtRenderedFrames.pointee.load(ordering: .acquiring)
        var chosen = latest
        if latest.playing && latFrames > 0 && count > 0 && cap > 0 {
            let targetFrame = latestRenderFrame > latFrames ? (latestRenderFrame - latFrames) : 0
            // Walk backward from newest entry to find the snapshot heard at the speaker/headphones now.
            var found = false
            for age in 0..<count {
                let idx = (writeIdx - 1 - age + cap) % cap
                let entryFrame = rt.pointee.trainerHistoryFrames[idx]
                if entryFrame <= targetFrame {
                    chosen = rt.pointee.trainerHistorySnaps[idx]
                    found = true
                    break
                }
            }
            if !found {
                let oldestIdx = (writeIdx - count + cap) % cap
                chosen = rt.pointee.trainerHistorySnaps[oldestIdx]
            }
        }
        os_unfair_lock_unlock(rt.pointee.latestFrameLock)
        return chosen
    }

    public func updateMix(_ params: TonusMixParams) {
        os_unfair_lock_lock(lifecycleLockPtr)
        defer { os_unfair_lock_unlock(lifecycleLockPtr) }
        activeMix = params
        guard let handle = coreHandle else { return }
        do {
            try handle.setMix(params)
        } catch {
            recordError(error, context: "setMix")
        }
    }

    private func refreshOutputLatencyLocked() {
        guard let rt = rtState else { return }
        let updated = computeOutputLatencyFrames(sampleRate: rt.pointee.sampleRate)
        rt.pointee.outputLatencyFrames.pointee.store(updated, ordering: .relaxed)
    }

    private func computeOutputLatencyFrames(sampleRate: UInt32) -> UInt64 {
        var secs = (try? Self.catchEngine("outputNode.presentationLatency") {
            engine.outputNode.presentationLatency
        }) ?? 0
        #if os(iOS)
        if !secs.isFinite || secs <= 0.0001 {
            let session = AVAudioSession.sharedInstance()
            secs = session.outputLatency + session.ioBufferDuration
        }
        #elseif os(macOS)
        if !secs.isFinite || secs <= 0.0001 {
            var defaultAddr = AudioObjectPropertyAddress(
                mSelector: kAudioHardwarePropertyDefaultOutputDevice,
                mScope: kAudioObjectPropertyScopeGlobal,
                mElement: kAudioObjectPropertyElementMain
            )
            var devID = AudioDeviceID(kAudioObjectUnknown)
            var devSize = UInt32(MemoryLayout<AudioDeviceID>.size)
            if AudioObjectGetPropertyData(
                AudioObjectID(kAudioObjectSystemObject),
                &defaultAddr,
                0,
                nil,
                &devSize,
                &devID
            ) == noErr, devID != AudioDeviceID(kAudioObjectUnknown) {
                var lat: UInt32 = 0
                var safety: UInt32 = 0
                var bufFrames: UInt32 = 0
                var streamLat: UInt32 = 0
                var deviceSR: Float64 = 0
                var sz = UInt32(MemoryLayout<UInt32>.size)
                var latAddr = AudioObjectPropertyAddress(
                    mSelector: kAudioDevicePropertyLatency,
                    mScope: kAudioDevicePropertyScopeOutput,
                    mElement: kAudioObjectPropertyElementMain
                )
                AudioObjectGetPropertyData(devID, &latAddr, 0, nil, &sz, &lat)
                var safAddr = AudioObjectPropertyAddress(
                    mSelector: kAudioDevicePropertySafetyOffset,
                    mScope: kAudioDevicePropertyScopeOutput,
                    mElement: kAudioObjectPropertyElementMain
                )
                sz = UInt32(MemoryLayout<UInt32>.size)
                AudioObjectGetPropertyData(devID, &safAddr, 0, nil, &sz, &safety)
                var bufAddr = AudioObjectPropertyAddress(
                    mSelector: kAudioDevicePropertyBufferFrameSize,
                    mScope: kAudioObjectPropertyScopeGlobal,
                    mElement: kAudioObjectPropertyElementMain
                )
                sz = UInt32(MemoryLayout<UInt32>.size)
                AudioObjectGetPropertyData(devID, &bufAddr, 0, nil, &sz, &bufFrames)
                var streamsAddr = AudioObjectPropertyAddress(
                    mSelector: kAudioDevicePropertyStreams,
                    mScope: kAudioDevicePropertyScopeOutput,
                    mElement: kAudioObjectPropertyElementMain
                )
                var streamsSize: UInt32 = 0
                if AudioObjectGetPropertyDataSize(devID, &streamsAddr, 0, nil, &streamsSize) == noErr,
                   streamsSize >= UInt32(MemoryLayout<AudioStreamID>.size) {
                    let streamCount = Int(streamsSize) / MemoryLayout<AudioStreamID>.size
                    var streamIDs = [AudioStreamID](repeating: 0, count: streamCount)
                    if AudioObjectGetPropertyData(devID, &streamsAddr, 0, nil, &streamsSize, &streamIDs) == noErr {
                        var sLatAddr = AudioObjectPropertyAddress(
                            mSelector: kAudioStreamPropertyLatency,
                            mScope: kAudioObjectPropertyScopeGlobal,
                            mElement: kAudioObjectPropertyElementMain
                        )
                        for sID in streamIDs {
                            var sLat: UInt32 = 0
                            var sSz = UInt32(MemoryLayout<UInt32>.size)
                            if AudioObjectGetPropertyData(sID, &sLatAddr, 0, nil, &sSz, &sLat) == noErr {
                                streamLat = max(streamLat, sLat)
                            }
                        }
                    }
                }
                var srAddr = AudioObjectPropertyAddress(
                    mSelector: kAudioDevicePropertyNominalSampleRate,
                    mScope: kAudioObjectPropertyScopeGlobal,
                    mElement: kAudioObjectPropertyElementMain
                )
                var srSz = UInt32(MemoryLayout<Float64>.size)
                _ = AudioObjectGetPropertyData(devID, &srAddr, 0, nil, &srSz, &deviceSR)
                let effSR = (deviceSR.isFinite && deviceSR >= 8000) ? deviceSR : Double(max(8000, sampleRate))
                let totalFrames = Double(lat) + Double(safety) + Double(bufFrames) + Double(streamLat)
                secs = totalFrames / effSR
            }
        }
        #endif
        if !secs.isFinite || secs < 0 { secs = 0 }
        let clamped = min(TonusMetrics.maxOutputLatencySeconds, secs)
        return UInt64((clamped * Double(sampleRate)).rounded())
    }

    public func readTelemetry() -> (TonusFrameSnapshot, TonusDebugSnapshot, TonusAudioStreamInfo) {
        os_unfair_lock_lock(lifecycleLockPtr)
        defer { os_unfair_lock_unlock(lifecycleLockPtr) }
        guard let rt = rtState else { return (.empty, .empty, .empty) }
        os_unfair_lock_lock(rt.pointee.latestFrameLock)
        let snap = rt.pointee.latestFramePtr.pointee
        let dbg = rt.pointee.latestDebugPtr.pointee
        var stream = rt.pointee.latestStreamPtr.pointee
        os_unfair_lock_unlock(rt.pointee.latestFrameLock)
        stream.droppedInputFrames = rt.pointee.droppedFrames.pointee.load(ordering: .relaxed)
        return (snap, dbg, stream)
    }

    public func updateRuntime(_ params: TonusRuntimeParams) {
        os_unfair_lock_lock(lifecycleLockPtr)
        defer { os_unfair_lock_unlock(lifecycleLockPtr) }
        activeRuntime = params
        if let rt = rtState {
            rt.pointee.a4MilliHz.pointee.store(params.a4MilliHz, ordering: .relaxed)
            rt.pointee.manualStringIdx.pointee.store(params.manualStringIndex, ordering: .relaxed)
        }
        guard let handle = coreHandle else { return }
        do {
            try handle.setConfig(params)
        } catch {
            recordError(error, context: "setConfig")
        }
    }

    public func updateMetronome(_ params: TonusMetronomeParams) {
        os_unfair_lock_lock(lifecycleLockPtr)
        defer { os_unfair_lock_unlock(lifecycleLockPtr) }
        activeMetroParams = params
        guard let handle = coreHandle else { return }
        do {
            try handle.configureMetronome(params)
        } catch {
            recordError(error, context: "configureMetronome")
        }
    }

    public func updateMetronomeAdvanced(_ params: TonusMetronomeAdvancedParams) {
        os_unfair_lock_lock(lifecycleLockPtr)
        defer { os_unfair_lock_unlock(lifecycleLockPtr) }
        guard let handle = coreHandle else {
            activeMetroAdvanced = params
            return
        }
        do {
            try handle.configureMetronomeAdvanced(params)
            activeMetroAdvanced = params
        } catch {
            recordError(error, context: "configureMetronomeAdvanced")
        }
    }

    @discardableResult
    public func metronomeTransport(_ cmd: TonusMetroCommand) -> Bool {
        os_unfair_lock_lock(lifecycleLockPtr)
        defer { os_unfair_lock_unlock(lifecycleLockPtr) }
        guard let handle = coreHandle else { return true }
        do {
            try handle.metronomeTransport(cmd)
            activeMetroRunning = Self.nextMetroRunningState(current: activeMetroRunning, cmd: cmd)
            return true
        } catch {
            recordError(error, context: "metronomeTransport")
            return false
        }
    }

    public func triggerPluck(midi: Int32, material: TonusMaterialKind) {
        os_unfair_lock_lock(lifecycleLockPtr)
        defer { os_unfair_lock_unlock(lifecycleLockPtr) }
        guard let handle = coreHandle else { return }
        do {
            try handle.triggerPluck(midiOrFreqMilliHz: UInt32(max(0, midi)), material: material)
        } catch {
            recordError(error, context: "triggerPluck")
        }
    }

    public func triggerChuck() {
        os_unfair_lock_lock(lifecycleLockPtr)
        defer { os_unfair_lock_unlock(lifecycleLockPtr) }
        guard let handle = coreHandle else { return }
        do {
            try handle.triggerChuck()
        } catch {
            recordError(error, context: "triggerChuck")
        }
    }

    public func triggerChord(
        midis: [Int32],
        direction: UInt8 = 0,
        velocity: Float = 0.85,
        spreadMs: Float = 0.0,
        material: TonusMaterialKind,
        dampPrev: Bool = true
    ) {
        os_unfair_lock_lock(lifecycleLockPtr)
        defer { os_unfair_lock_unlock(lifecycleLockPtr) }
        guard let handle = coreHandle else { return }
        do {
            try handle.triggerChord(
                midis: midis,
                direction: direction,
                velocity: velocity,
                spreadMs: spreadMs,
                material: material,
                dampPrev: dampPrev
            )
        } catch {
            recordError(error, context: "triggerChord")
        }
    }

    public func stopStrings(fadeMs: Float = 22.0) {
        os_unfair_lock_lock(lifecycleLockPtr)
        defer { os_unfair_lock_unlock(lifecycleLockPtr) }
        guard let handle = coreHandle else { return }
        do {
            try handle.stopStrings(fadeMs: fadeMs)
        } catch {
            recordError(error, context: "stopStrings")
        }
    }

    public func triggerStringPluck(
        midi: Int32,
        stringIndex: Int8,
        velocity: Float = 0.85,
        material: TonusMaterialKind
    ) {
        os_unfair_lock_lock(lifecycleLockPtr)
        defer { os_unfair_lock_unlock(lifecycleLockPtr) }
        guard let handle = coreHandle else { return }
        do {
            try handle.triggerStringPluck(midi: midi, stringIndex: stringIndex, velocity: velocity, material: material)
        } catch {
            recordError(error, context: "triggerStringPluck")
        }
    }

    public func configureTrainer(_ params: TonusTrainerParams) {
        os_unfair_lock_lock(lifecycleLockPtr)
        defer { os_unfair_lock_unlock(lifecycleLockPtr) }
        activeTrainerParams = params
        guard let handle = coreHandle else { return }
        do {
            try handle.configureTrainer(params)
        } catch {
            recordError(error, context: "configureTrainer")
        }
    }

    @discardableResult
    public func trainerTransport(_ cmd: UInt32) -> Bool {
        os_unfair_lock_lock(lifecycleLockPtr)
        defer { os_unfair_lock_unlock(lifecycleLockPtr) }
        guard let handle = coreHandle else { return true }
        do {
            try handle.trainerTransport(cmd)
            switch cmd {
            case 0, 4: activeTrainerState = .running
            case 1:
                activeTrainerState = .stopped
                activeTrainerParams = nil
            case 3: activeTrainerState = .paused
            default: break
            }
            return true
        } catch {
            recordError(error, context: "trainerTransport")
            return false
        }
    }

    private func loadBundledSampleBanks(into handle: TonusEngineHandle) {
        var steelOK = false
        var nylonOK = false
        let specs: [(String, TonusMaterialKind)] = [
            ("steel_guitar", .steel),
            ("nylon_guitar", .nylon),
        ]
        for (name, material) in specs {
            guard let url = Bundle.main.url(forResource: name, withExtension: "tnbank")
                ?? Bundle.main.url(forResource: name, withExtension: "tnbank", subdirectory: "audio")
            else {
                recordError(
                    NSError(
                        domain: "com.lixiaolai.tonus.audio",
                        code: -2,
                        userInfo: [NSLocalizedDescriptionKey: "Missing bundled sample bank: \(name).tnbank"]
                    ),
                    context: "loadSampleBank.\(name).missing"
                )
                continue
            }
            do {
                let data = try Data(contentsOf: url)
                try handle.loadSampleBank(data: data, material: material)
                let verified = handle.hasSampleBank(material: material)
                if material == .steel {
                    steelOK = verified
                } else {
                    nylonOK = verified
                }
            } catch {
                recordError(error, context: "loadSampleBank.\(name)")
            }
        }
        os_unfair_lock_lock(errorLockPtr)
        steelBankLoadedStorage = steelOK
        nylonBankLoadedStorage = nylonOK
        os_unfair_lock_unlock(errorLockPtr)
    }

    public static func currentRouteIsSpeaker() -> Bool {
        #if os(iOS)
        let outputs = AVAudioSession.sharedInstance().currentRoute.outputs
        return outputs.contains { $0.portType == .builtInSpeaker || $0.portType == .builtInReceiver }
        #else
        var defaultAddr = AudioObjectPropertyAddress(
            mSelector: kAudioHardwarePropertyDefaultOutputDevice,
            mScope: kAudioObjectPropertyScopeGlobal,
            mElement: kAudioObjectPropertyElementMain
        )
        var devID = AudioDeviceID(kAudioObjectUnknown)
        var devSize = UInt32(MemoryLayout<AudioDeviceID>.size)
        guard AudioObjectGetPropertyData(AudioObjectID(kAudioObjectSystemObject), &defaultAddr, 0, nil, &devSize, &devID) == noErr,
              devID != AudioDeviceID(kAudioObjectUnknown) else {
            return true
        }
        var transportAddr = AudioObjectPropertyAddress(
            mSelector: kAudioDevicePropertyTransportType,
            mScope: kAudioObjectPropertyScopeGlobal,
            mElement: kAudioObjectPropertyElementMain
        )
        var transport: UInt32 = 0
        var transportSize = UInt32(MemoryLayout<UInt32>.size)
        guard AudioObjectGetPropertyData(devID, &transportAddr, 0, nil, &transportSize, &transport) == noErr else {
            return true
        }
        // Default to speaker on macOS (covers built-in, monitor/HDMI/DP, USB, dock, and desktop speakers).
        // Disable speaker blanking when confirmed wired headphones or Bluetooth headphones/earbuds are active.
        if transport == kAudioDeviceTransportTypeBluetooth || transport == kAudioDeviceTransportTypeBluetoothLE {
            var nameRef: Unmanaged<CFString>?
            var nameSize = UInt32(MemoryLayout<Unmanaged<CFString>?>.size)
            var nameAddr = AudioObjectPropertyAddress(
                mSelector: kAudioObjectPropertyName,
                mScope: kAudioObjectPropertyScopeGlobal,
                mElement: kAudioObjectPropertyElementMain
            )
            if AudioObjectGetPropertyData(devID, &nameAddr, 0, nil, &nameSize, &nameRef) == noErr,
               let name = nameRef?.takeRetainedValue() as String? {
                let lower = name.lowercased()
                let isSpeakerName = lower.contains("speaker")
                    || lower.contains("pill")
                    || lower.contains("soundbar")
                    || lower.contains("boom")
                    || lower.contains("homepod")
                let isHeadphone = !isSpeakerName && (
                    lower.contains("airpods")
                    || lower.contains("headphone")
                    || lower.contains("headset")
                    || lower.contains("earbud")
                    || lower.contains("earphone")
                    || lower.contains("beats")
                    || lower.contains("buds")
                    || lower.contains("wh-1000")
                    || lower.contains("wf-1000")
                    || lower.contains("quietcomfort")
                )
                if isHeadphone {
                    return false
                }
            }
            return true
        }
        if transport != kAudioDeviceTransportTypeBuiltIn {
            return true
        }
        var srcAddr = AudioObjectPropertyAddress(
            mSelector: kAudioDevicePropertyDataSource,
            mScope: kAudioDevicePropertyScopeOutput,
            mElement: kAudioObjectPropertyElementMain
        )
        var src: UInt32 = 0
        var srcSize = UInt32(MemoryLayout<UInt32>.size)
        if AudioObjectGetPropertyData(devID, &srcAddr, 0, nil, &srcSize, &src) == noErr {
            // 'hdpn' = 0x6864706e (wired headphones)
            return src != 0x6864_706e
        }
        return true
        #endif
    }

    public static func resolveMacInputDeviceID(
        requestedId: String?,
        available: [MacAudioInputDevice]
    ) -> UInt32? {
        guard let requested = requestedId?.trimmingCharacters(in: .whitespacesAndNewlines),
              !requested.isEmpty else {
            return nil
        }
        if let byUID = available.first(where: { $0.uid == requested }) {
            return byUID.deviceID
        }
        if let rawID = UInt32(requested),
           let byDeviceID = available.first(where: { $0.deviceID == rawID }) {
            return byDeviceID.deviceID
        }
        return nil
    }

    private static func catchEngine<T>(_ context: String, _ body: () throws -> T) throws -> T {
        var outcome: Result<T, Error>?
        do {
            try tonusTryObjC {
                outcome = Result { try body() }
            }
        } catch let exc as TonusObjCExceptionError {
            throw TonusAudioEngineError.engineException(name: exc.name, reason: exc.reason)
        }
        switch outcome {
        case .success(let value):
            return value
        case .failure(let error):
            throw error
        case .none:
            throw TonusAudioEngineError.engineException(
                name: "NSException",
                reason: "\(context) did not complete."
            )
        }
    }

    static func isValidAudioFormat(_ format: AVAudioFormat) -> Bool {
        format.channelCount > 0
            && format.sampleRate.isFinite
            && format.sampleRate >= 8_000
            && format.sampleRate <= 384_000
    }

    static func shouldRestartForOutputDeviceChange(
        wasRunning: Bool,
        activeID: UInt32,
        currentID: UInt32
    ) -> Bool {
        wasRunning && activeID != currentID
    }

    static func shouldAttemptOutputRestart(
        engineIsRunning: Bool,
        sessionIntended: Bool,
        metroRunning: Bool,
        trainerState: ActiveTrainerState,
        activeID: UInt32,
        currentID: UInt32,
        hasRuntime: Bool
    ) -> Bool {
        let sessionActive = engineIsRunning || sessionIntended || metroRunning || trainerState == .running
        return sessionActive
            && hasRuntime
            && activeID != currentID
            && currentID != 0
    }

    static func nextMetroRunningState(current: Bool, cmd: TonusMetroCommand) -> Bool {
        switch cmd {
        case .start: true
        case .stop, .reset: false
        case .tap: current
        }
    }

    static func shouldReplayTrainer(state: ActiveTrainerState, hasParams: Bool) -> Bool {
        state != .stopped && hasParams
    }

    static func shouldSuppressStaleConfigChange(
        isRunning: Bool,
        activeID: UInt32,
        currentID: UInt32,
        nowNs: UInt64,
        suppressUntilNs: UInt64
    ) -> Bool {
        isRunning
            && activeID != 0
            && activeID == currentID
            && nowNs < suppressUntilNs
    }

    static func canDeallocateRTState(
        tapRemoved: Bool,
        nodeDetached: Bool,
        engineStopped: Bool,
        engineIsRunning: Bool
    ) -> Bool {
        tapRemoved && nodeDetached && engineStopped && !engineIsRunning
    }

    static func extractMonoFloat32(from buffer: AVAudioPCMBuffer, into dst: inout [Float]) -> Int {
        extractMonoFloat32(from: buffer, startFrame: 0, into: &dst)
    }

    static func extractMonoFloat32(
        from buffer: AVAudioPCMBuffer,
        startFrame: Int,
        into dst: inout [Float]
    ) -> Int {
        guard buffer.format.commonFormat == .pcmFormatFloat32,
              !buffer.format.isInterleaved,
              let channelData = buffer.floatChannelData else {
            return 0
        }
        let totalFrames = Int(buffer.frameLength)
        let channels = Int(buffer.format.channelCount)
        guard startFrame >= 0, startFrame < totalFrames, channels > 0, !dst.isEmpty else {
            return 0
        }
        let count = min(totalFrames - startFrame, dst.count)
        let ch0 = channelData[0]
        if channels == 1 {
            for i in 0..<count {
                dst[i] = ch0[startFrame + i]
            }
        } else {
            let ch1 = channelData[1]
            for i in 0..<count {
                dst[i] = 0.5 * (ch0[startFrame + i] + ch1[startFrame + i])
            }
        }
        return count
    }

    #if os(macOS)
    private static func defaultMacInputDeviceID() -> AudioDeviceID {
        var defaultAddr = AudioObjectPropertyAddress(
            mSelector: kAudioHardwarePropertyDefaultInputDevice,
            mScope: kAudioObjectPropertyScopeGlobal,
            mElement: kAudioObjectPropertyElementMain
        )
        var devID = AudioDeviceID(kAudioObjectUnknown)
        var devSize = UInt32(MemoryLayout<AudioDeviceID>.size)
        guard AudioObjectGetPropertyData(
            AudioObjectID(kAudioObjectSystemObject),
            &defaultAddr,
            0,
            nil,
            &devSize,
            &devID
        ) == noErr else {
            return AudioDeviceID(kAudioObjectUnknown)
        }
        return devID
    }

    private static func defaultMacOutputDeviceID() -> AudioDeviceID {
        var defaultAddr = AudioObjectPropertyAddress(
            mSelector: kAudioHardwarePropertyDefaultOutputDevice,
            mScope: kAudioObjectPropertyScopeGlobal,
            mElement: kAudioObjectPropertyElementMain
        )
        var devID = AudioDeviceID(kAudioObjectUnknown)
        var devSize = UInt32(MemoryLayout<AudioDeviceID>.size)
        guard AudioObjectGetPropertyData(
            AudioObjectID(kAudioObjectSystemObject),
            &defaultAddr,
            0,
            nil,
            &devSize,
            &devID
        ) == noErr else {
            return AudioDeviceID(kAudioObjectUnknown)
        }
        return devID
    }

    private static func copyStringProperty(
        deviceID: AudioDeviceID,
        selector: AudioObjectPropertySelector
    ) -> String? {
        var addr = AudioObjectPropertyAddress(
            mSelector: selector,
            mScope: kAudioObjectPropertyScopeGlobal,
            mElement: kAudioObjectPropertyElementMain
        )
        var cfStr: Unmanaged<CFString>?
        var size = UInt32(MemoryLayout<Unmanaged<CFString>?>.size)
        guard AudioObjectGetPropertyData(deviceID, &addr, 0, nil, &size, &cfStr) == noErr,
              let value = cfStr?.takeRetainedValue() as String? else {
            return nil
        }
        return value
    }

    public static func availableMacInputDevices() -> [MacAudioInputDevice] {
        var propAddr = AudioObjectPropertyAddress(
            mSelector: kAudioHardwarePropertyDevices,
            mScope: kAudioObjectPropertyScopeGlobal,
            mElement: kAudioObjectPropertyElementMain
        )
        var dataSize: UInt32 = 0
        guard AudioObjectGetPropertyDataSize(AudioObjectID(kAudioObjectSystemObject), &propAddr, 0, nil, &dataSize) == noErr else {
            return []
        }
        let count = Int(dataSize) / MemoryLayout<AudioDeviceID>.size
        var deviceIDs = [AudioDeviceID](repeating: 0, count: count)
        guard AudioObjectGetPropertyData(AudioObjectID(kAudioObjectSystemObject), &propAddr, 0, nil, &dataSize, &deviceIDs) == noErr else {
            return []
        }
        let defaultID = defaultMacInputDeviceID()
        var result: [MacAudioInputDevice] = []
        for devID in deviceIDs {
            var streamAddr = AudioObjectPropertyAddress(
                mSelector: kAudioDevicePropertyStreams,
                mScope: kAudioObjectPropertyScopeInput,
                mElement: kAudioObjectPropertyElementMain
            )
            var streamSize: UInt32 = 0
            guard AudioObjectGetPropertyDataSize(devID, &streamAddr, 0, nil, &streamSize) == noErr,
                  streamSize > 0 else {
                continue
            }
            guard let name = copyStringProperty(deviceID: devID, selector: kAudioObjectPropertyName) else {
                continue
            }
            let uid = copyStringProperty(deviceID: devID, selector: kAudioDevicePropertyDeviceUID) ?? String(devID)
            result.append(MacAudioInputDevice(
                deviceID: UInt32(devID),
                uid: uid,
                name: name,
                isDefault: devID == defaultID
            ))
        }
        result.sort { lhs, rhs in
            if lhs.isDefault != rhs.isDefault {
                return lhs.isDefault
            }
            return false
        }
        return result
    }

    @discardableResult
    private func applySelectedInputDevice(_ inputDeviceId: String?) -> Bool {
        let available = Self.availableMacInputDevices()
        guard let resolvedID = Self.resolveMacInputDeviceID(requestedId: inputDeviceId, available: available) else {
            if let requested = inputDeviceId, !requested.isEmpty {
                recordError(
                    NSError(
                        domain: "com.lixiaolai.tonus.audio",
                        code: -1,
                        userInfo: [NSLocalizedDescriptionKey: "Stale input device '\(requested)' not found; falling back to default input."]
                    ),
                    context: "resolveInputDevice.fallbackDefault"
                )
            }
            return false
        }
        if let match = available.first(where: { $0.deviceID == resolvedID }), match.isDefault {
            return false
        }
        let appliedStatus: OSStatus?
        do {
            appliedStatus = try Self.catchEngine("setInputDevice") {
                let inputNode = engine.inputNode
                guard let unit = inputNode.audioUnit else {
                    return nil
                }
                var devID = AudioDeviceID(resolvedID)
                return AudioUnitSetProperty(
                    unit,
                    kAudioOutputUnitProperty_CurrentDevice,
                    kAudioUnitScope_Global,
                    0,
                    &devID,
                    UInt32(MemoryLayout<AudioDeviceID>.size)
                )
            }
        } catch {
            recordError(error, context: "setInputDevice.exception")
            do {
                try Self.catchEngine("setInputDevice.exception.reset") { engine.reset() }
            } catch {
                recordError(error, context: "setInputDevice.exception.reset")
            }
            return false
        }
        guard let status = appliedStatus else {
            return false
        }
        if status != noErr {
            recordError(
                NSError(domain: NSOSStatusErrorDomain, code: Int(status)),
                context: "setInputDevice.fallbackDefault"
            )
            do {
                try Self.catchEngine("setInputDevice.reset") { engine.reset() }
            } catch {
                recordError(error, context: "setInputDevice.reset")
            }
            return false
        }
        return true
    }
    #endif

    /// Converts raw AVAudioSession camelCase port tokens (e.g. "MicrophoneBuiltIn") into
    /// human-readable device names without altering normal user-facing labels.
    public static func humanReadableInputPortName(_ raw: String) -> String {
        switch raw.trimmingCharacters(in: .whitespacesAndNewlines) {
        case "MicrophoneBuiltIn": return "Built-in Microphone"
        case "MicrophoneWired": return "Wired Microphone"
        case "HeadsetMic": return "Headset Microphone"
        case "BluetoothHFP", "BluetoothA2DP": return "Bluetooth Microphone"
        case "USBAudio": return "USB Audio Input"
        case "CarAudio": return "Car Audio"
        case "AirPlay": return "AirPlay"
        default: return raw
        }
    }

    public static func listInputDevices() -> [AudioInputDeviceOption] {
        #if os(macOS)
        return availableMacInputDevices().map { AudioInputDeviceOption(id: $0.uid, name: $0.name) }
        #else
        let inputs = AVAudioSession.sharedInstance().availableInputs ?? []
        return inputs.map { dev in
            AudioInputDeviceOption(id: dev.uid, name: humanReadableInputPortName(dev.portName))
        }
        #endif
    }

    public static func triggerInTuneHaptic() {
        #if os(iOS)
        let generator = UINotificationFeedbackGenerator()
        generator.notificationOccurred(.success)
        #elseif os(macOS)
        NSHapticFeedbackManager.defaultPerformer.perform(.alignment, performanceTime: .now)
        #endif
    }

    private static func selectSupportedSampleRate(for inputRate: Double) -> UInt32 {
        if inputRate >= 72_000 { return 96_000 }
        if inputRate <= 46_000 { return 44_100 }
        return 48_000
    }

    /// Start synth/sequencer/metronome output ONLY — does NOT touch `inputNode` or prompt
    /// for microphone permission so Chords, Demo, and Practice drills play even when mic is off/denied.
    public func startOutputOnly(
        initialRuntime: TonusRuntimeParams,
        initialMetro: TonusMetronomeParams
    ) throws {
        os_unfair_lock_lock(lifecycleLockPtr)
        defer { os_unfair_lock_unlock(lifecycleLockPtr) }
        try startOutputOnlyLocked(initialRuntime: initialRuntime, initialMetro: initialMetro)
    }

    private func startOutputOnlyLocked(
        initialRuntime: TonusRuntimeParams,
        initialMetro: TonusMetronomeParams
    ) throws {
        if engine.isRunning {
            let formatOK = (try? Self.catchEngine("startOutputOnly.checkFormat") {
                Self.isValidAudioFormat(engine.outputNode.outputFormat(forBus: 0))
            }) ?? false
            #if os(macOS)
            let sameDevice = activeOutputDeviceID != AudioDeviceID(kAudioObjectUnknown)
                && activeOutputDeviceID == Self.defaultMacOutputDeviceID()
            if sameDevice && formatOK { return }
            #else
            if formatOK { return }
            #endif
        }
        guard stopLocked() else {
            throw TonusAudioEngineError.engineException(
                name: "TeardownIncomplete",
                reason: "Previous audio engine callbacks could not be removed cleanly."
            )
        }

        do {
            #if os(iOS)
            let session = AVAudioSession.sharedInstance()
            try session.setCategory(.playback, mode: .default, options: [])
            try session.setPreferredSampleRate(48_000)
            try session.setActive(true)
            let supportedSR: UInt32 = 48_000
            #else
            let outFormat = try Self.catchEngine("startOutputOnly.outputFormat") {
                engine.outputNode.outputFormat(forBus: 0)
            }
            guard Self.isValidAudioFormat(outFormat) else {
                throw TonusAudioEngineError.invalidOutputFormat
            }
            let supportedSR = Self.selectSupportedSampleRate(for: outFormat.sampleRate)
            #endif
            guard let renderFormat = AVAudioFormat(standardFormatWithSampleRate: Double(supportedSR), channels: 2) else {
                throw TonusAudioEngineError.formatInitFailed
            }

            var rtParams = initialRuntime
            rtParams.routeIsSpeaker = Self.currentRouteIsSpeaker()
            let handle = try TonusEngineHandle(
                sampleRateHz: supportedSR,
                maxBlockFrames: 4096,
                a4MilliHz: rtParams.a4MilliHz,
                instrument: rtParams.instrument,
                stringMaterial: rtParams.stringMaterial,
                temperament: rtParams.temperament,
                routeIsSpeaker: rtParams.routeIsSpeaker
            )
            try handle.setConfig(rtParams)
            try handle.setMix(activeMix)
            try handle.configureMetronome(initialMetro)
            try handle.configureMetronomeAdvanced(activeMetroAdvanced)
            loadBundledSampleBanks(into: handle)
            self.activeRuntime = rtParams
            self.activeMetroParams = initialMetro
            self.activeInputDeviceId = nil
            self.coreHandle = handle
            self.outputOnlyActive = true

            let latFrames = computeOutputLatencyFrames(sampleRate: supportedSR)
            let statePtr = TonusRTState.allocate(
                handlePtr: handle.rawHandle,
                debugPtr: debugRecorder.rtStatePtr,
                sampleRate: supportedSR,
                tapSampleRate: Double(supportedSR),
                channels: 1,
                a4MilliHz: rtParams.a4MilliHz,
                manualStringIdx: rtParams.manualStringIndex,
                outputLatencyFrames: latFrames
            )
            self.rtState = statePtr

            let node = Self.makeSourceNode(format: renderFormat, statePtr: statePtr)
            try Self.catchEngine("startOutputOnly.wireGraph") {
                engine.attach(node)
                self.sourceNode = node
                engine.connect(node, to: engine.mainMixerNode, format: renderFormat)
                engine.prepare()
            }
            #if os(macOS)
            let outID = Self.defaultMacOutputDeviceID()
            guard outID != AudioDeviceID(kAudioObjectUnknown) else {
                throw TonusAudioEngineError.invalidOutputFormat
            }
            self.activeOutputDeviceID = outID
            #endif
            try Self.catchEngine("startOutputOnly.start") {
                try engine.start()
            }
            userIntendsSessionRunning = true
            refreshOutputLatencyLocked()
        } catch {
            recordError(error, context: "startOutputOnly")
            _ = stopLocked()
            throw error
        }
    }

    #if os(macOS)
    private static func probeMacInputFormat(deviceID: AudioDeviceID) -> (sampleRate: Double, channels: UInt32)? {
        guard deviceID != AudioDeviceID(kAudioObjectUnknown) else { return nil }
        var srAddr = AudioObjectPropertyAddress(
            mSelector: kAudioDevicePropertyNominalSampleRate,
            mScope: kAudioObjectPropertyScopeGlobal,
            mElement: kAudioObjectPropertyElementMain
        )
        var sampleRate: Float64 = 0
        var srSize = UInt32(MemoryLayout<Float64>.size)
        guard AudioObjectGetPropertyData(deviceID, &srAddr, 0, nil, &srSize, &sampleRate) == noErr,
              sampleRate.isFinite, sampleRate >= 8_000, sampleRate <= 384_000 else {
            return nil
        }
        var cfgAddr = AudioObjectPropertyAddress(
            mSelector: kAudioDevicePropertyStreamConfiguration,
            mScope: kAudioObjectPropertyScopeInput,
            mElement: kAudioObjectPropertyElementMain
        )
        var cfgSize: UInt32 = 0
        guard AudioObjectGetPropertyDataSize(deviceID, &cfgAddr, 0, nil, &cfgSize) == noErr,
              cfgSize >= UInt32(MemoryLayout<AudioBufferList>.size) else {
            return nil
        }
        let raw = UnsafeMutableRawPointer.allocate(
            byteCount: Int(cfgSize),
            alignment: MemoryLayout<AudioBufferList>.alignment
        )
        defer { raw.deallocate() }
        guard AudioObjectGetPropertyData(deviceID, &cfgAddr, 0, nil, &cfgSize, raw) == noErr else {
            return nil
        }
        let ablPtr = raw.assumingMemoryBound(to: AudioBufferList.self)
        var channels: UInt32 = 0
        for buf in UnsafeMutableAudioBufferListPointer(ablPtr) {
            channels &+= buf.mNumberChannels
        }
        guard channels > 0 else { return nil }
        return (sampleRate, channels)
    }

    private static func validateInputBeforeTeardown(inputDeviceId: String?) throws {
        let available = availableMacInputDevices()
        let probed: (sampleRate: Double, channels: UInt32)
        if let resolvedID = resolveMacInputDeviceID(requestedId: inputDeviceId, available: available),
           let custom = probeMacInputFormat(deviceID: AudioDeviceID(resolvedID)) {
            probed = custom
        } else if let fallback = probeMacInputFormat(deviceID: defaultMacInputDeviceID()) {
            probed = fallback
        } else {
            throw TonusAudioEngineError.invalidInputFormat
        }
        let supportedSR = selectSupportedSampleRate(for: probed.sampleRate)
        guard AVAudioFormat(standardFormatWithSampleRate: Double(supportedSR), channels: 1) != nil,
              AVAudioFormat(standardFormatWithSampleRate: Double(supportedSR), channels: 2) != nil else {
            throw TonusAudioEngineError.formatInitFailed
        }
    }
    #else
    private static func validateInputBeforeTeardown(inputDeviceId: String?) throws {
        guard AVAudioSession.sharedInstance().isInputAvailable else {
            throw TonusAudioEngineError.invalidInputFormat
        }
    }
    #endif

    public func start(
        initialRuntime: TonusRuntimeParams,
        initialMetro: TonusMetronomeParams,
        inputDeviceId: String? = nil
    ) throws {
        os_unfair_lock_lock(lifecycleLockPtr)
        defer { os_unfair_lock_unlock(lifecycleLockPtr) }
        try startLocked(
            initialRuntime: initialRuntime,
            initialMetro: initialMetro,
            inputDeviceId: inputDeviceId
        )
    }

    private func startLocked(
        initialRuntime: TonusRuntimeParams,
        initialMetro: TonusMetronomeParams,
        inputDeviceId: String? = nil
    ) throws {
        #if os(macOS)
        let outMatches = activeOutputDeviceID != AudioDeviceID(kAudioObjectUnknown)
            && activeOutputDeviceID == Self.defaultMacOutputDeviceID()
        if engine.isRunning && !outputOnlyActive && outMatches { return }
        #else
        if engine.isRunning && !outputOnlyActive { return }
        #endif

        // Validate input device/format BEFORE tearing down any running output-only session.
        do {
            try Self.validateInputBeforeTeardown(inputDeviceId: inputDeviceId)
        } catch {
            recordError(error, context: "start.prevalidate")
            throw error
        }

        // Guarantee clean state before wiring nodes (and cleanly promote output-only -> full-duplex)
        guard stopLocked() else {
            throw TonusAudioEngineError.engineException(
                name: "TeardownIncomplete",
                reason: "Previous audio engine callbacks could not be removed cleanly."
            )
        }

        do {
            #if os(iOS)
            let session = AVAudioSession.sharedInstance()
            // Avoid .allowBluetooth HFP fallback (8/16 kHz destroys tuning accuracy)
            try session.setCategory(.playAndRecord, mode: .measurement, options: [.defaultToSpeaker])
            try session.setPreferredSampleRate(48_000)
            if let uid = inputDeviceId, !uid.isEmpty,
               let match = session.availableInputs?.first(where: { $0.uid == uid }) {
                try session.setPreferredInput(match)
            }
            try session.setActive(true)
            #endif

            #if os(macOS)
            let usedCustomDevice = applySelectedInputDevice(inputDeviceId)
            var inputNode = try Self.catchEngine("start.inputNode") { engine.inputNode }
            var inputFormat = try Self.catchEngine("start.inputFormat") { inputNode.outputFormat(forBus: 0) }
            if usedCustomDevice && !Self.isValidAudioFormat(inputFormat) {
                recordError(
                    TonusAudioEngineError.invalidInputFormat,
                    context: "inputFormat.fallbackDefault"
                )
                try Self.catchEngine("start.fallbackReset") { engine.reset() }
                inputTapInstalled = false
                inputNode = try Self.catchEngine("start.fallbackInputNode") { engine.inputNode }
                inputFormat = try Self.catchEngine("start.fallbackInputFormat") { inputNode.outputFormat(forBus: 0) }
            }
            #else
            let inputNode = try Self.catchEngine("start.inputNode") { engine.inputNode }
            let inputFormat = try Self.catchEngine("start.inputFormat") { inputNode.outputFormat(forBus: 0) }
            #endif
            guard Self.isValidAudioFormat(inputFormat) else {
                throw TonusAudioEngineError.invalidInputFormat
            }
            let outputFormat = try Self.catchEngine("start.outputFormat") {
                engine.outputNode.outputFormat(forBus: 0)
            }
            guard Self.isValidAudioFormat(outputFormat) else {
                throw TonusAudioEngineError.invalidOutputFormat
            }

            let supportedSR = Self.selectSupportedSampleRate(for: inputFormat.sampleRate)
            guard let micFormat = AVAudioFormat(standardFormatWithSampleRate: Double(supportedSR), channels: 1),
                  let renderFormat = AVAudioFormat(standardFormatWithSampleRate: Double(supportedSR), channels: 2) else {
                throw TonusAudioEngineError.formatInitFailed
            }

            let isNonInterleavedFloat32 = inputFormat.commonFormat == .pcmFormatFloat32 && !inputFormat.isInterleaved
            let needsResample = abs(inputFormat.sampleRate - Double(supportedSR)) > 1.0
            let converter: AVAudioConverter?
            let monoResampleFormat: AVAudioFormat?
            if isNonInterleavedFloat32 {
                if needsResample {
                    guard let monoInFormat = AVAudioFormat(standardFormatWithSampleRate: inputFormat.sampleRate, channels: 1) else {
                        throw TonusAudioEngineError.formatInitFailed
                    }
                    guard let conv = try Self.catchEngine("start.monoConverterInit", {
                        AVAudioConverter(from: monoInFormat, to: micFormat)
                    }) else {
                        throw TonusAudioEngineError.converterInitFailed
                    }
                    conv.sampleRateConverterQuality = AVAudioQuality.high.rawValue
                    converter = conv
                    monoResampleFormat = monoInFormat
                } else {
                    converter = nil
                    monoResampleFormat = nil
                }
            } else {
                guard let conv = try Self.catchEngine("start.converterInit", {
                    AVAudioConverter(from: inputFormat, to: micFormat)
                }) else {
                    throw TonusAudioEngineError.converterInitFailed
                }
                conv.sampleRateConverterQuality = AVAudioQuality.high.rawValue
                converter = conv
                monoResampleFormat = nil
            }

            var rtParams = initialRuntime
            rtParams.routeIsSpeaker = Self.currentRouteIsSpeaker()
            let handle = try TonusEngineHandle(
                sampleRateHz: supportedSR,
                maxBlockFrames: 4096,
                a4MilliHz: rtParams.a4MilliHz,
                instrument: rtParams.instrument,
                stringMaterial: rtParams.stringMaterial,
                temperament: rtParams.temperament,
                routeIsSpeaker: rtParams.routeIsSpeaker
            )
            try handle.setConfig(rtParams)
            try handle.setMix(activeMix)
            try handle.configureMetronome(initialMetro)
            try handle.configureMetronomeAdvanced(activeMetroAdvanced)
            // Decode CC0 steel/nylon .tnbank acoustic guitar banks off-RT before engine.start().
            loadBundledSampleBanks(into: handle)
            self.activeRuntime = rtParams
            self.activeMetroParams = initialMetro
            self.activeInputDeviceId = inputDeviceId
            self.coreHandle = handle
            self.outputOnlyActive = false

            let latFrames = computeOutputLatencyFrames(sampleRate: supportedSR)
            let statePtr = TonusRTState.allocate(
                handlePtr: handle.rawHandle,
                debugPtr: debugRecorder.rtStatePtr,
                sampleRate: supportedSR,
                tapSampleRate: inputFormat.sampleRate,
                channels: inputFormat.channelCount,
                a4MilliHz: rtParams.a4MilliHz,
                manualStringIdx: rtParams.manualStringIndex,
                outputLatencyFrames: latFrames
            )
            self.rtState = statePtr
            debugRecorder.syncSampleRateIfEmpty(supportedSR)

            try Self.catchEngine("start.installMicTap") {
                Self.installMicTap(
                    on: inputNode,
                    inputFormat: inputFormat,
                    targetFormat: micFormat,
                    monoResampleFormat: monoResampleFormat,
                    converter: converter,
                    statePtr: statePtr
                )
            }
            self.inputTapInstalled = true

            let node = Self.makeSourceNode(format: renderFormat, statePtr: statePtr)
            try Self.catchEngine("start.wireGraph") {
                engine.attach(node)
                self.sourceNode = node
                engine.connect(node, to: engine.mainMixerNode, format: renderFormat)
                engine.prepare()
            }
            #if os(macOS)
            let outID = Self.defaultMacOutputDeviceID()
            guard outID != AudioDeviceID(kAudioObjectUnknown) else {
                throw TonusAudioEngineError.invalidOutputFormat
            }
            self.activeOutputDeviceID = outID
            #endif
            try Self.catchEngine("start.engineStart") {
                try engine.start()
            }
            userIntendsSessionRunning = true
            refreshOutputLatencyLocked()
        } catch {
            recordError(error, context: "start")
            _ = stopLocked()
            throw error
        }
    }

    #if os(macOS)
    private func restartForOutputDeviceChangeLocked() -> Bool {
        guard let savedRuntime = activeRuntime, let savedMetro = activeMetroParams else {
            return false
        }
        let savedWasOutputOnly = outputOnlyActive
        let savedInputID = activeInputDeviceId
        let savedMetroRunning = activeMetroRunning
        let savedTrainerParams = activeTrainerParams
        let savedTrainerState = activeTrainerState

        do {
            if savedWasOutputOnly {
                try startOutputOnlyLocked(initialRuntime: savedRuntime, initialMetro: savedMetro)
            } else {
                try startLocked(
                    initialRuntime: savedRuntime,
                    initialMetro: savedMetro,
                    inputDeviceId: savedInputID
                )
            }
            guard let handle = coreHandle else { return false }
            if savedMetroRunning {
                try handle.metronomeTransport(.start)
                activeMetroRunning = true
            }
            if Self.shouldReplayTrainer(state: savedTrainerState, hasParams: savedTrainerParams != nil),
               let tp = savedTrainerParams {
                try handle.configureTrainer(tp)
                for cmd in savedTrainerState.replayCommands {
                    try handle.trainerTransport(cmd)
                }
                activeTrainerParams = tp
                activeTrainerState = savedTrainerState
            }
            return true
        } catch {
            recordError(error, context: "restartForOutputDeviceChange")
            return false
        }
    }
    #endif

    public func stop() {
        os_unfair_lock_lock(lifecycleLockPtr)
        defer { os_unfair_lock_unlock(lifecycleLockPtr) }
        userIntendsSessionRunning = false
        activeMetroRunning = false
        activeTrainerState = .stopped
        _ = stopLocked()
    }

    @discardableResult
    private func stopLocked() -> Bool {
        let wasTapInstalled = inputTapInstalled
        let nodeToDetach = sourceNode
        var tapRemovedOK = !wasTapInstalled
        var nodeDetachedOK = (nodeToDetach == nil)
        var engineStoppedOK = true
        var isStillRunning = false

        if wasTapInstalled {
            do {
                try Self.catchEngine("stop.removeTap") {
                    engine.inputNode.removeTap(onBus: 0)
                }
                tapRemovedOK = true
                inputTapInstalled = false
            } catch {
                recordError(error, context: "stop.removeTap")
            }
        }
        do {
            isStillRunning = try Self.catchEngine("stop.engineStop") {
                if engine.isRunning {
                    engine.stop()
                }
                return engine.isRunning
            }
            engineStoppedOK = !isStillRunning
        } catch {
            engineStoppedOK = false
            isStillRunning = true
            recordError(error, context: "stop.engineStop")
        }
        if let node = nodeToDetach {
            do {
                try Self.catchEngine("stop.detach") {
                    engine.detach(node)
                }
                nodeDetachedOK = true
                sourceNode = nil
            } catch {
                recordError(error, context: "stop.detach")
            }
        }
        do {
            try Self.catchEngine("stop.reset") {
                engine.reset()
            }
        } catch {
            recordError(error, context: "stop.reset")
        }

        let safeToRelease = Self.canDeallocateRTState(
            tapRemoved: tapRemovedOK,
            nodeDetached: nodeDetachedOK,
            engineStopped: engineStoppedOK,
            engineIsRunning: isStillRunning
        )
        guard safeToRelease else {
            return false
        }

        outputOnlyActive = false
        userIntendsSessionRunning = false
        activeMetroRunning = false
        activeTrainerState = .stopped
        #if os(macOS)
        activeOutputDeviceID = AudioDeviceID(kAudioObjectUnknown)
        #endif
        #if os(iOS)
        try? AVAudioSession.sharedInstance().setActive(false, options: .notifyOthersOnDeactivation)
        #endif
        if let ptr = rtState {
            TonusRTState.deallocate(ptr)
            rtState = nil
        }
        coreHandle = nil
        os_unfair_lock_lock(errorLockPtr)
        steelBankLoadedStorage = false
        nylonBankLoadedStorage = false
        os_unfair_lock_unlock(errorLockPtr)
        return true
    }

    /// Writes `samples` into the bounded SPSC ring buffer without overwriting unread data.
    /// Any excess samples increment `droppedFrames`.
    private nonisolated static func pushSamples(
        _ samples: UnsafePointer<Float>,
        count: Int,
        statePtr: UnsafeMutablePointer<TonusRTState>
    ) {
        let state = statePtr.pointee
        let cap = state.ringCap
        let ring = state.ringBuf
        var w = state.writeIdx.pointee.load(ordering: .relaxed)
        let r = state.readIdx.pointee.load(ordering: .acquiring)
        let used = (w - r + cap) % cap
        let free = (cap - 1) - used
        let toWrite = min(count, free)
        if toWrite < count {
            state.droppedFrames.pointee.wrappingAdd(UInt64(count - toWrite), ordering: .relaxed)
        }
        for i in 0..<toWrite {
            ring[w] = samples[i]
            w += 1
            if w >= cap { w = 0 }
        }
        state.writeIdx.pointee.store(w, ordering: .releasing)
    }

    /// Converts a single input PCM buffer through `converter` into `output` across up to 8
    /// multi-pass `.haveData` iterations while feeding `input` exactly once.
    @discardableResult
    nonisolated static func convertMonoChunk(
        converter: AVAudioConverter,
        input: AVAudioPCMBuffer,
        output: AVAudioPCMBuffer,
        onSamples: (UnsafePointer<Float>, Int) -> Void
    ) -> Bool {
        var consumed = false
        for _ in 0..<8 {
            output.frameLength = 0
            var err: NSError?
            var status: AVAudioConverterOutputStatus = .error
            do {
                try tonusTryObjC {
                    status = converter.convert(to: output, error: &err) { _, outStatus in
                        if consumed {
                            outStatus.pointee = .noDataNow
                            return nil
                        }
                        consumed = true
                        outStatus.pointee = .haveData
                        return input
                    }
                }
            } catch {
                return false
            }
            if status == .error || err != nil {
                return false
            }
            if let ch = output.floatChannelData?[0], output.frameLength > 0 {
                onSamples(ch, Int(output.frameLength))
            } else {
                break
            }
            if status != .haveData {
                break
            }
        }
        return true
    }

    /// Captures ONLY `statePtr` (raw pointer) + preallocated buffers/converter — zero `self` retain cycle.
    private nonisolated static func installMicTap(
        on inputNode: AVAudioInputNode,
        inputFormat: AVAudioFormat,
        targetFormat: AVAudioFormat,
        monoResampleFormat: AVAudioFormat?,
        converter: AVAudioConverter?,
        statePtr: UnsafeMutablePointer<TonusRTState>
    ) {
        inputNode.removeTap(onBus: 0)
        let chunkCap = 4096
        let ratio = targetFormat.sampleRate / max(1.0, inputFormat.sampleRate)
        let maxOutFrames = AVAudioFrameCount(max(8192, Int((inputFormat.sampleRate * 0.25 * ratio).rounded(.up))))
        let convertedBuffer = converter != nil ? AVAudioPCMBuffer(pcmFormat: targetFormat, frameCapacity: maxOutFrames) : nil
        let isNonInterleavedFloat32 = inputFormat.commonFormat == .pcmFormatFloat32 && !inputFormat.isInterleaved
        let monoInBuffer = monoResampleFormat.flatMap {
            AVAudioPCMBuffer(pcmFormat: $0, frameCapacity: AVAudioFrameCount(chunkCap))
        }
        var monoScratch = isNonInterleavedFloat32 ? [Float](repeating: 0, count: chunkCap) : []

        inputNode.installTap(onBus: 0, bufferSize: 512, format: inputFormat) { buffer, _ in
            guard buffer.frameLength > 0,
                  abs(buffer.format.sampleRate - inputFormat.sampleRate) <= 1.0,
                  buffer.format.channelCount == inputFormat.channelCount,
                  buffer.format.commonFormat == inputFormat.commonFormat,
                  buffer.format.isInterleaved == inputFormat.isInterleaved else {
                return
            }
            if isNonInterleavedFloat32 {
                if let conv = converter, let monoIn = monoInBuffer, let outBuf = convertedBuffer,
                   let monoDst = monoIn.floatChannelData?[0] {
                    var offset = 0
                    let totalFrames = Int(buffer.frameLength)
                    while offset < totalFrames {
                        let written = Self.extractMonoFloat32(from: buffer, startFrame: offset, into: &monoScratch)
                        if written <= 0 { break }
                        offset += written
                        for i in 0..<written {
                            monoDst[i] = monoScratch[i]
                        }
                        monoIn.frameLength = AVAudioFrameCount(written)
                        let ok = Self.convertMonoChunk(converter: conv, input: monoIn, output: outBuf) { ch, count in
                            Self.pushSamples(ch, count: count, statePtr: statePtr)
                        }
                        if !ok { break }
                    }
                } else {
                    var offset = 0
                    let totalFrames = Int(buffer.frameLength)
                    while offset < totalFrames {
                        let written = Self.extractMonoFloat32(from: buffer, startFrame: offset, into: &monoScratch)
                        if written <= 0 { break }
                        monoScratch.withUnsafeBufferPointer { bp in
                            if let base = bp.baseAddress {
                                Self.pushSamples(base, count: written, statePtr: statePtr)
                            }
                        }
                        offset += written
                    }
                }
            } else if let conv = converter, let outBuf = convertedBuffer {
                Self.convertMonoChunk(converter: conv, input: buffer, output: outBuf) { ch, count in
                    Self.pushSamples(ch, count: count, statePtr: statePtr)
                }
            }
        }
    }

    /// Captures ONLY `statePtr` (raw pointer) — zero `self` reference, zero ARC retain/release,
    /// zero blocking locks, 1024-frame startup prefill, and `process_synth_only` on underrun so
    /// capture jitter never zero-pads or corrupts microphone DSP state.
    private nonisolated static func makeSourceNode(
        format: AVAudioFormat,
        statePtr: UnsafeMutablePointer<TonusRTState>
    ) -> AVAudioSourceNode {
        AVAudioSourceNode(format: format) { _, _, frameCount, audioBufferList -> OSStatus in
            let state = statePtr.pointee
            let totalFrames = Int(frameCount)
            let abl = UnsafeMutableAudioBufferListPointer(audioBufferList)
            let outLPtr = abl.first?.mData?.assumingMemoryBound(to: Float.self)
            let outRPtr = abl.count > 1 ? abl[1].mData?.assumingMemoryBound(to: Float.self) : nil

            let cap = state.ringCap
            let ring = state.ringBuf
            let scratch = state.micScratch
            let stereoScratch = state.synthStereoScratch
            let micCap = state.micCap

            var r = state.readIdx.pointee.load(ordering: .relaxed)
            let w = state.writeIdx.pointee.load(ordering: .acquiring)
            var avail = (w - r + cap) % cap

            var snap = TonusFrameSnapshot.empty
            var dbg = TonusDebugSnapshot.empty
            var gotSnapshot = false
            var lastChunkFrames: UInt32 = 0
            var lastPeakDb: Float = -80

            // Wait for 1024 frames of initial capture prefill before feeding the DSP pipeline.
            var ready = state.prefilled.pointee.load(ordering: .acquiring)
            if !ready {
                if avail >= 1024 {
                    state.prefilled.pointee.store(true, ordering: .releasing)
                    ready = true
                }
            }

            let nowMs = Int64(Date().timeIntervalSince1970 * 1000.0)
            var offset = 0
            while offset < totalFrames {
                let chunk = min(totalFrames - offset, micCap)
                let dstStereo = (outLPtr != nil) ? stereoScratch : nil
                let ok: Bool
                if ready && avail >= chunk {
                    var peakAbs: Float = 0
                    for i in 0..<chunk {
                        let sample = ring[r]
                        scratch[i] = sample
                        let a = abs(sample)
                        if a > peakAbs { peakAbs = a }
                        r += 1
                        if r >= cap { r = 0 }
                    }
                    avail -= chunk
                    lastChunkFrames = UInt32(chunk)
                    lastPeakDb = peakAbs > 1e-5 ? max(-80, min(0, 20.0 * log10(peakAbs))) : -80
                    ok = TonusEngineHandle.processBlockStereoRTSnapshotRaw(
                        handlePtr: state.handlePtr,
                        micIn: scratch,
                        frameCount: chunk,
                        synthOutStereo: dstStereo,
                        outSnapshot: &snap
                    )
                    if ok {
                        _ = TonusEngineHandle.readDebugSnapshotRaw(handlePtr: state.handlePtr, outDebug: &dbg)
                        let rec = DebugTelemetryRecord(
                            tsMs: nowMs,
                            frameIdx: snap.frameIndex,
                            sampleRate: state.sampleRate,
                            tapSampleRate: state.tapSampleRate,
                            channels: state.channels,
                            bufferFrames: UInt32(chunk),
                            rmsDb: snap.db,
                            peakDb: lastPeakDb,
                            rawHz: dbg.rawHz,
                            smoothedHz: dbg.smoothedHz,
                            confidence: snap.confidence,
                            rawConfidence: dbg.rawConfidence,
                            detectedMidi: snap.detectedMidi,
                            matchedStringIndex: snap.matchedStringIndex,
                            targetHz: snap.targetFrequencyHz,
                            cents: snap.cents,
                            signalState: snap.signalState.rawValue,
                            inTune: snap.inTune,
                            decayFrozen: snap.decayFrozen,
                            micBlankActive: snap.micBlankActive,
                            gateState: dbg.gateState,
                            rejectReason: dbg.rejectReason,
                            hopRan: dbg.hopRan,
                            envSlowRms: dbg.envSlowRms,
                            noiseFloorRms: dbg.noiseFloorRms,
                            inharmonicityB: dbg.inharmonicityB,
                            a4RefHz: Double(state.a4MilliHz.pointee.load(ordering: .relaxed)) * 0.001,
                            manualStringIndex: state.manualStringIdx.pointee.load(ordering: .relaxed)
                        )
                        DebugCaptureRTState.pushBlockRT(state.debugPtr, samples: scratch, sampleCount: chunk, record: rec)
                    }
                } else {
                    // Underrun or startup prefill: keep unread ring samples intact and advance synth only.
                    ok = TonusEngineHandle.processSynthOnlyStereoRTSnapshotRaw(
                        handlePtr: state.handlePtr,
                        frameCount: chunk,
                        synthOutStereo: dstStereo,
                        outSnapshot: &snap
                    )
                    if ok {
                        _ = TonusEngineHandle.readDebugSnapshotRaw(handlePtr: state.handlePtr, outDebug: &dbg)
                    }
                }
                if ok {
                    gotSnapshot = true
                    if let lDst = outLPtr {
                        if let rDst = outRPtr {
                            for i in 0..<chunk {
                                lDst[offset + i] = stereoScratch[i * 2]
                                rDst[offset + i] = stereoScratch[i * 2 + 1]
                            }
                        } else {
                            for i in 0..<chunk {
                                lDst[offset + i] = 0.5 * (stereoScratch[i * 2] + stereoScratch[i * 2 + 1])
                            }
                        }
                    }
                } else {
                    if let lDst = outLPtr {
                        for i in 0..<chunk { lDst[offset + i] = 0 }
                    }
                    if let rDst = outRPtr {
                        for i in 0..<chunk { rDst[offset + i] = 0 }
                    }
                }
                offset += chunk
            }
            state.readIdx.pointee.store(r, ordering: .releasing)

            // Zero any extra channels beyond stereo L/R if supplied by the host
            if abl.count > 2 {
                for chIdx in 2..<abl.count {
                    if let extraPtr = abl[chIdx].mData?.assumingMemoryBound(to: Float.self) {
                        for i in 0..<totalFrames { extraPtr[i] = 0 }
                    }
                }
            }

            // Unconditionally advance RT frame counter so trylock contention never skews latency lookup.
            let curFrame = state.rtRenderedFrames.pointee.load(ordering: .relaxed) &+ UInt64(totalFrames)
            state.rtRenderedFrames.pointee.store(curFrame, ordering: .releasing)

            if gotSnapshot && os_unfair_lock_trylock(state.latestFrameLock) {
                state.latestFramePtr.pointee = snap
                state.latestDebugPtr.pointee = dbg
                var tf = state.latestTrainerPtr.pointee
                if TonusEngineHandle.readTrainerFrameRaw(handlePtr: state.handlePtr, outFrame: &tf) {
                    state.latestTrainerPtr.pointee = tf
                    let wIdx = state.trainerHistoryWriteIdx.pointee
                    let cap = state.trainerHistoryCap
                    state.trainerHistoryFrames[wIdx] = curFrame
                    state.trainerHistorySnaps[wIdx] = tf
                    state.trainerHistoryWriteIdx.pointee = (wIdx + 1) % cap
                    let cnt = state.trainerHistoryCount.pointee
                    if cnt < cap {
                        state.trainerHistoryCount.pointee = cnt + 1
                    }
                }
                if lastChunkFrames > 0 {
                    state.latestStreamPtr.pointee = TonusAudioStreamInfo(
                        sampleRate: state.sampleRate,
                        tapSampleRate: state.tapSampleRate,
                        channels: state.channels,
                        lastBufferFrames: lastChunkFrames,
                        lastPeakDb: lastPeakDb,
                        droppedInputFrames: 0
                    )
                }
                os_unfair_lock_unlock(state.latestFrameLock)
            }
            return noErr
        }
    }
}
