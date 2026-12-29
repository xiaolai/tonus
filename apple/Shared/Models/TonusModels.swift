import AVFoundation
import Foundation
import TonusCore

public enum TonusMicPermissionStatus: Sendable, Equatable { case authorized, notDetermined, denied, restricted }

public protocol TonusMicAuthorizing: Sendable {
    func authorizationStatus() -> TonusMicPermissionStatus
    func requestAccess() async -> Bool
}

public struct SystemMicAuthorizer: TonusMicAuthorizing {
    public init() {}
    public func authorizationStatus() -> TonusMicPermissionStatus {
        #if os(macOS)
        return switch AVCaptureDevice.authorizationStatus(for: .audio) {
        case .authorized: .authorized
        case .notDetermined: .notDetermined
        case .denied: .denied
        case .restricted: .restricted
        @unknown default: .denied
        }
        #else
        return switch AVAudioApplication.shared.recordPermission {
        case .granted: .authorized
        case .undetermined: .notDetermined
        case .denied: .denied
        @unknown default: .denied
        }
        #endif
    }
    public func requestAccess() async -> Bool {
        #if os(macOS)
        await AVCaptureDevice.requestAccess(for: .audio)
        #else
        await AVAudioApplication.requestRecordPermission()
        #endif
    }
}

public enum TonusTab: String, CaseIterable, Identifiable, Sendable {
    case tuner
    case metronome
    case chords
    case rhythms
    case settings

    public var id: String { rawValue }

    /// Focused 4-item macOS sidebar (`Settings` lives cleanly in bottom `SettingsLink` / `⌘,`).
    public static let macSidebarTabs: [TonusTab] = [.tuner, .metronome, .chords, .rhythms]

    public var systemImage: String {
        switch self {
        case .tuner: "tuningfork"
        case .metronome: "metronome"
        case .chords: "music.note.list"
        case .rhythms: "waveform.path.ecg"
        case .settings: "slider.horizontal.3"
        }
    }
}

public enum TonusLang: String, CaseIterable, Identifiable, Sendable, Codable {
    case en, zh
    case zhHant = "zh-Hant"
    case ja, ko, es, fr, de, it
    case ptBR = "pt-BR"
    case ru, uk, pl, nl, sv, tr, ar, he, hi, id, th, vi

    public var id: String { rawValue }

    public var isRTL: Bool { self == .ar || self == .he }

    public var nativeName: String {
        switch self {
        case .en: "English"
        case .zh: "简体中文"
        case .zhHant: "繁體中文"
        case .ja: "日本語"
        case .ko: "한국어"
        case .es: "Español"
        case .fr: "Français"
        case .de: "Deutsch"
        case .it: "Italiano"
        case .ptBR: "Português (Brasil)"
        case .ru: "Русский"
        case .uk: "Українська"
        case .pl: "Polski"
        case .nl: "Nederlands"
        case .sv: "Svenska"
        case .tr: "Türkçe"
        case .ar: "العربية"
        case .he: "עברית"
        case .hi: "हिन्दी"
        case .id: "Bahasa Indonesia"
        case .th: "ไทย"
        case .vi: "Tiếng Việt"
        }
    }

    /// Resolves canonical or legacy locale codes (`zh-Hans`, `zh-CN`, `zh-TW`, `pt`, `iw`, `in`).
    public static func resolve(_ raw: String?) -> TonusLang {
        guard let raw else { return .en }
        let normalized = raw.trimmingCharacters(in: .whitespacesAndNewlines).replacingOccurrences(of: "_", with: "-").lowercased()
        switch normalized {
        case "zh-hans", "zh-cn", "zh-sg", "zh-hans-cn", "zh-hans-sg": return .zh
        case "zh-hant", "zh-tw", "zh-hk", "zh-mo", "zh-hant-tw", "zh-hant-hk", "zh-hant-mo": return .zhHant
        case "pt", "pt-br": return .ptBR
        case "iw": return .he
        case "in": return .id
        default:
            return Self.allCases.first { $0.rawValue.lowercased() == normalized } ?? .en
        }
    }
}

public enum TonusHeadstockStyle: String, CaseIterable, Identifiable, Sendable, Codable {
    case acoustic, electric, classical, minimal
    public var id: String { rawValue }
}

public enum TonusMetroVoice: UInt8, CaseIterable, Identifiable, Sendable, Codable {
    case wood = 0
    case digital = 1
    case rim = 2
    public var id: UInt8 { rawValue }

    public var persistedValue: String {
        switch self {
        case .wood: "wood"
        case .digital: "digital"
        case .rim: "rim"
        }
    }

    public init?(persistedValue: String) {
        switch persistedValue {
        case "wood": self = .wood
        case "digital": self = .digital
        case "rim": self = .rim
        default: return nil
        }
    }
}

public enum TonusTransportOwner: String, Sendable, Equatable {
    case none
    case metronome
    case trainer
    case chordAudition
    public var kernelKey: String { switch self { case .metronome: "metronome"; case .trainer: "trainer"; case .chordAudition: "chord_audition"; case .none: "none" } }
    public init(kernelKey: String) { self = switch kernelKey { case "metronome": .metronome; case "trainer": .trainer; case "chord_audition": .chordAudition; default: .none } }
}

public extension TonusTemperamentKind {
    var persistedValue: String {
        switch self {
        case .equal: "equal"
        case .just: "just"
        case .pythagorean: "pythagorean"
        case .meantone: "meantone"
        case .sweetened: "sweetened"
        }
    }

    init?(persistedValue: String) {
        switch persistedValue {
        case "equal": self = .equal
        case "just": self = .just
        case "pythagorean": self = .pythagorean
        case "meantone": self = .meantone
        case "sweetened": self = .sweetened
        default: return nil
        }
    }
}

public extension TonusAccidentalKind {
    var persistedValue: String {
        switch self {
        case .auto: "auto"
        case .sharps: "sharps"
        case .flats: "flats"
        }
    }

    init?(persistedValue: String) {
        switch persistedValue {
        case "auto": self = .auto
        case "sharps": self = .sharps
        case "flats": self = .flats
        default: return nil
        }
    }
}

public extension TonusBpmRef {
    var persistedValue: String {
        switch self {
        case .quarter: "quarter"
        case .dottedQuarter: "dotted_quarter"
        case .eighth: "eighth"
        }
    }

    init?(persistedValue: String) {
        switch persistedValue {
        case "quarter": self = .quarter
        case "dotted_quarter": self = .dottedQuarter
        case "eighth": self = .eighth
        default: return nil
        }
    }
}

public enum TrainerStudioMode: String, CaseIterable, Identifiable, Sendable {
    case demo
    case chordDrill
    case patternDrill
    public var id: String { rawValue }
    public var kernelKey: String { switch self { case .chordDrill: "chord_drill"; case .patternDrill: "pattern_drill"; case .demo: "demo" } }
    public init(kernelKey: String) { self = switch kernelKey { case "chord_drill": .chordDrill; case "pattern_drill": .patternDrill; default: .demo } }
}

public enum CapoChordViewMode: String, CaseIterable, Identifiable, Sendable {
    case shape
    case sounding
    public var id: String { rawValue }
}

public struct MenuBarPitchSummary: Sendable, Equatable {
    public let noteLabel: String
    public let cents: Double
    public let centsLabel: String
    /// Normalized pitch offset in `-1...1` for the mini chromatic bar (`-50..+50` cents linear).
    public let centsNorm: Double
    public let hzLabel: String
    public let hasSignal: Bool
    public let inTune: Bool

    public init(
        noteLabel: String,
        cents: Double = 0.0,
        centsLabel: String,
        centsNorm: Double,
        hzLabel: String,
        hasSignal: Bool,
        inTune: Bool
    ) {
        self.noteLabel = noteLabel
        self.cents = cents
        self.centsLabel = centsLabel
        self.centsNorm = centsNorm
        self.hzLabel = hzLabel
        self.hasSignal = hasSignal
        self.inTune = inTune
    }
}

public enum ChordDiagramDisplayMode: String, CaseIterable, Identifiable, Sendable {
    case fingers
    case intervals
    case both
    public var id: String { rawValue }
    public var kernelKey: String { rawValue }
    public init(kernelKey: String) { self = ChordDiagramDisplayMode(rawValue: kernelKey) ?? .fingers }
}

public enum ChordLibraryCategory: String, CaseIterable, Identifiable, Sendable {
    case all
    case triads
    case seventh
    case susColor
    case slash
    case starred
    public var id: String { rawValue }
    public var kernelKey: String { switch self { case .susColor: "sus_color"; default: rawValue } }
    public init(kernelKey: String) { self = switch kernelKey { case "triads": .triads; case "seventh": .seventh; case "sus_color": .susColor; case "slash": .slash; case "starred": .starred; default: .all } }

    public var qualities: [UInt8] {
        switch self {
        case .all: Array(0...12)
        case .triads: [0, 1, 8, 9, 10]
        case .seventh: [2, 3, 4]
        case .susColor: [5, 6, 7, 11, 12]
        case .slash: [0, 1]
        case .starred: []
        }
    }
}

public struct ProgressionChordSpec: Codable, Sendable, Equatable {
    public let semiOffset: UInt8
    public let quality: UInt8
    public let beats: UInt8
    public let roman: String

    enum CodingKeys: String, CodingKey {
        case semiOffset = "semi_offset"
        case quality, beats, roman
    }
}

public struct ProgressionDefModel: Codable, Identifiable, Sendable, Equatable {
    public let id: String
    public let name: String
    public let defaultBpm: Int
    public let suggestedPatternId: String
    public let chords: [ProgressionChordSpec]

    enum CodingKeys: String, CodingKey {
        case id, name, chords
        case defaultBpm = "default_bpm"
        case suggestedPatternId = "suggested_pattern_id"
    }
}

public struct PracticePresetChordRef: Codable, Sendable, Equatable {
    public let rootPC: UInt8
    public let quality: UInt8

    enum CodingKeys: String, CodingKey {
        case rootPC = "root_pc"
        case quality
    }
}

public struct PracticePresetStepModel: Codable, Identifiable, Sendable, Equatable {
    public let id: String
    public let title: String
    public let patternId: String
    public let startBpm: Int
    public let targetBpm: Int
    public let beatsPerChord: Int
    public let chords: [PracticePresetChordRef]

    enum CodingKeys: String, CodingKey {
        case id, title, chords
        case patternId = "pattern_id"
        case startBpm = "start_bpm"
        case targetBpm = "target_bpm"
        case beatsPerChord = "beats_per_chord"
    }
}

public struct PracticePresetModel: Codable, Identifiable, Sendable, Equatable {
    public let id: String
    public let name: String
    public let instrumentPresetId: String
    public let level: String
    public let minBpm: Int
    public let targetBpm: Int
    public let steps: [PracticePresetStepModel]

    enum CodingKeys: String, CodingKey {
        case id, name, level, steps
        case instrumentPresetId = "instrument_preset_id"
        case minBpm = "min_bpm"
        case targetBpm = "target_bpm"
    }
}

public struct ProgressionsBundleJSON: Codable, Sendable {
    public let progressions: [ProgressionDefModel]
    public let practicePresets: [PracticePresetModel]

    enum CodingKeys: String, CodingKey {
        case progressions
        case practicePresets = "practice_presets"
    }
}

public struct TrainerSlotDisplay: Identifiable, Sendable, Equatable {
    public let id: String
    public let symbol: String
    public let roman: String
    public let voicing: TonusLibraryChordInfo
    public let beats: UInt8

    public init(id: String, symbol: String, roman: String, voicing: TonusLibraryChordInfo, beats: UInt8 = 0) {
        self.id = id
        self.symbol = symbol
        self.roman = roman
        self.voicing = voicing
        self.beats = beats
    }
}

public struct PresetProgressRecord: Codable, Sendable, Equatable {
    public var completedSteps: [String] = []
    public var bestBpm: Double = 0
    public var lastPracticedUnixS: Int64 = 0
    public var masteryPct: Int = 0

    enum CodingKeys: String, CodingKey {
        case completedSteps = "completed_steps"
        case bestBpm = "best_bpm"
        case lastPracticedUnixS = "last_practiced_unix_s"
        case masteryPct = "mastery_pct"
    }
}

public struct TrainerProgressState: Codable, Sendable, Equatable {
    public var presetProgress: [String: PresetProgressRecord] = [:]
    public var patternBestBpm: [String: Double] = [:]
    public var streakDays: Int = 0
    public var lastSessionDay: String = ""
    public var totalPracticeS: Int64 = 0

    public init() {}

    public init(kernel k: TonusKernelTrainerProgressJSON) {
        self.patternBestBpm = k.patternBestBpm
        self.streakDays = k.streakDays
        self.lastSessionDay = k.lastSessionDay
        self.totalPracticeS = k.totalPracticeS
        self.presetProgress = k.presetProgress.mapValues {
            var r = PresetProgressRecord()
            r.completedSteps = $0.completedSteps; r.bestBpm = $0.bestBpm
            r.lastPracticedUnixS = $0.lastPracticedUnixS; r.masteryPct = $0.masteryPct
            return r
        }
    }

    public var kernelJSON: TonusKernelTrainerProgressJSON {
        TonusKernelTrainerProgressJSON(
            presetProgress: presetProgress.mapValues {
                TonusKernelPresetProgressJSON(completedSteps: $0.completedSteps, bestBpm: $0.bestBpm, lastPracticedUnixS: $0.lastPracticedUnixS, masteryPct: $0.masteryPct)
            },
            patternBestBpm: patternBestBpm,
            streakDays: streakDays,
            lastSessionDay: lastSessionDay,
            totalPracticeS: totalPracticeS
        )
    }

    enum CodingKeys: String, CodingKey {
        case presetProgress = "preset_progress"
        case patternBestBpm = "pattern_best_bpm"
        case streakDays = "streak_days"
        case lastSessionDay = "last_session_day"
        case totalPracticeS = "total_practice_s"
    }
}

public enum TonusChordText {
    public static let sharpRoots = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"]
    public static let flatRoots = ["C", "Db", "D", "Eb", "E", "F", "Gb", "G", "Ab", "A", "Bb", "B"]
    public static let qualitySymbols = ["", "m", "7", "maj7", "m7", "sus4", "add9", "sus2", "dim", "aug", "5", "6", "m6"]
    public static let qualityNames = [
        "Major", "Minor", "Dom 7", "Maj 7", "Min 7", "Sus4", "Add9",
        "Sus2", "Dim", "Aug", "Power 5", "Maj 6", "Min 6",
    ]
    public static let qualityFormulas: [[(semi: Int, label: String)]] = [
        [(0, "1"), (4, "3"), (7, "5")],                 // 0 Major
        [(0, "1"), (3, "♭3"), (7, "5")],                // 1 Minor
        [(0, "1"), (4, "3"), (7, "5"), (10, "♭7")],     // 2 Dom 7
        [(0, "1"), (4, "3"), (7, "5"), (11, "7")],      // 3 Maj 7
        [(0, "1"), (3, "♭3"), (7, "5"), (10, "♭7")],    // 4 Min 7
        [(0, "1"), (5, "4"), (7, "5")],                 // 5 Sus4
        [(0, "1"), (4, "3"), (7, "5"), (2, "9")],       // 6 Add9
        [(0, "1"), (2, "2"), (7, "5")],                 // 7 Sus2
        [(0, "1"), (3, "♭3"), (6, "♭5")],               // 8 Dim
        [(0, "1"), (4, "3"), (8, "♯5")],                // 9 Aug
        [(0, "1"), (7, "5")],                           // 10 Power 5
        [(0, "1"), (4, "3"), (7, "5"), (9, "6")],       // 11 Maj 6
        [(0, "1"), (3, "♭3"), (7, "5"), (9, "6")],      // 12 Min 6
    ]

    /// Returns canonical chord spelling notes (bass-first when slash chord) and interval formula.
    public static func chordNotesAndIntervals(
        rootPC: UInt8,
        quality: UInt8,
        bassPC: Int8 = -1,
        flats: Bool = false
    ) -> (notes: [String], intervals: [String], bassNote: String?) {
        let r = Int(rootPC % 12)
        let qi = Int(quality) < qualityFormulas.count ? Int(quality) : 0
        let formula = qualityFormulas[qi]
        let flatKey = flats || (quality == 1 && [0, 2, 5, 7, 10].contains(rootPC % 12))
        var pairs: [(pc: Int, note: String, interval: String)] = formula.map { step in
            let pc = (r + step.semi) % 12
            return (pc, rootName(UInt8(pc), flats: flatKey), step.label)
        }
        var bassNote: String?
        if bassPC >= 0 {
            let b = Int(bassPC) % 12
            let bName = rootName(UInt8(b), flats: flatKey)
            bassNote = bName
            if let existingIdx = pairs.firstIndex(where: { $0.pc == b }) {
                let bassEntry = pairs.remove(at: existingIdx)
                pairs.insert(bassEntry, at: 0)
            } else {
                let iv = intervalKind(semitonesFromRoot: b - r).label
                pairs.insert((b, bName, iv), at: 0)
            }
            return (
                notes: pairs.map(\.note),
                intervals: formula.map(\.label),
                bassNote: bassNote
            )
        }
        return (
            notes: pairs.map(\.note),
            intervals: pairs.map(\.interval),
            bassNote: nil
        )
    }
    public static let slashDegrees: [(quality: UInt8, bassOffset: UInt8)] = [
        (0, 4), (0, 7), (1, 3), (1, 7), (1, 10),
    ]

    public static func chordKey(rootPC: UInt8, quality: UInt8, bassPC: Int8 = -1) -> String {
        "\(rootPC % 12):\(quality):\(bassPC)"
    }

    public static func parseChordKey(_ key: String) -> (rootPC: UInt8, quality: UInt8, bassPC: Int8)? {
        let parts = key.split(separator: ":")
        guard parts.count == 3,
              let r = UInt8(parts[0]),
              let q = UInt8(parts[1]), Int(q) < qualitySymbols.count,
              let b = Int8(parts[2]), b >= -1 && b < 12 else {
            return nil
        }
        return (r % 12, q, b)
    }

    private static func parseRootToken(_ input: Substring) -> (pc: UInt8, rest: Substring)? {
        guard let first = input.first else { return nil }
        let basePC: Int
        switch first.uppercased() {
        case "C": basePC = 0
        case "D": basePC = 2
        case "E": basePC = 4
        case "F": basePC = 5
        case "G": basePC = 7
        case "A": basePC = 9
        case "B": basePC = 11
        default: return nil
        }
        var rest = input.dropFirst()
        var offset = 0
        if let acc = rest.first {
            if acc == "#" || acc == "♯" {
                offset = 1
                rest = rest.dropFirst()
            } else if acc == "b" || acc == "♭" {
                offset = -1
                rest = rest.dropFirst()
            }
        }
        return (UInt8((basePC + offset + 12) % 12), rest)
    }

    public static func transposedChordSymbol(
        rootPC: UInt8,
        quality: UInt8,
        bassPC: Int8 = -1,
        semitones: Int,
        flats: Bool = false
    ) -> String {
        let shift = ((semitones % 12) + 12) % 12
        let r = UInt8((Int(rootPC) + shift) % 12)
        let b: Int8 = bassPC >= 0 ? Int8((Int(bassPC) + shift) % 12) : -1
        return chordSymbol(rootPC: r, quality: quality, bassPC: b, flats: flats)
    }

    /// Parses user chord search text (e.g. "F#m7", "Cm", "Dbmaj7", "C/E") into matching chord tuples.
    public static func parseChordQuery(_ raw: String) -> [(rootPC: UInt8, quality: UInt8, bassPC: Int8)] {
        let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return [] }
        let compact = trimmed.replacingOccurrences(of: " ", with: "")
        let slashParts = compact.split(separator: "/", omittingEmptySubsequences: false)
        guard slashParts.count <= 2,
              let (rootPC, qualSub) = parseRootToken(slashParts[0]) else {
            return []
        }

        var bassPC: Int8 = -1
        if slashParts.count == 2 {
            guard let (bPC, bassRest) = parseRootToken(slashParts[1]), bassRest.isEmpty else {
                return []
            }
            bassPC = Int8(bPC)
        }

        let rawQ = String(qualSub)
        if rawQ.isEmpty {
            if bassPC >= 0 {
                return [(rootPC, 0, bassPC)]
            }
            return (0..<UInt8(qualitySymbols.count)).map { (rootPC, $0, -1) }
        }

        let lowerQ = rawQ.lowercased()
        // Distinguish "M7" (maj7) from "m7" (min7) cleanly
        let aliases: [(token: String, caseSensitive: Bool, quality: UInt8)] = [
            ("", false, 0),
            ("maj", false, 0),
            ("M", true, 0),
            ("m", true, 1),
            ("min", false, 1),
            ("minor", false, 1),
            ("7", false, 2),
            ("dom7", false, 2),
            ("maj7", false, 3),
            ("M7", true, 3),
            ("m7", true, 4),
            ("min7", false, 4),
            ("sus4", false, 5),
            ("add9", false, 6),
            ("sus2", false, 7),
            ("dim", false, 8),
            ("aug", false, 9),
            ("5", false, 10),
            ("6", false, 11),
            ("m6", true, 12),
            ("min6", false, 12),
        ]

        var exact: [UInt8] = []
        var prefix: [UInt8] = []
        for alias in aliases where !alias.token.isEmpty {
            let matchesExact = alias.caseSensitive ? (rawQ == alias.token) : (lowerQ == alias.token.lowercased())
            if matchesExact {
                if !exact.contains(alias.quality) { exact.append(alias.quality) }
            } else {
                let matchesPrefix = alias.caseSensitive
                    ? alias.token.hasPrefix(rawQ)
                    : alias.token.lowercased().hasPrefix(lowerQ)
                if matchesPrefix && !exact.contains(alias.quality) && !prefix.contains(alias.quality) {
                    prefix.append(alias.quality)
                }
            }
        }

        let matchedQualities = exact + prefix
        return matchedQualities.map { (rootPC, $0, bassPC) }
    }

    public static func intervalKind(semitonesFromRoot: Int) -> TonusIntervalKind {
        switch ((semitonesFromRoot % 12) + 12) % 12 {
        case 0: .r
        case 1: .b2
        case 2: .maj2
        case 3: .b3
        case 4: .maj3
        case 5: .p4
        case 6: .b5
        case 7: .p5
        case 8: .aug5
        case 9: .maj6
        case 10: .b7
        case 11: .maj7
        default: .muted
        }
    }

    public static func capoSynthVoicing(
        from result: TonusChordResult,
        instrument: TonusChordInstrumentKind,
        rootPC: UInt8,
        quality: UInt8,
        capoFret: UInt8,
        openMidis: [Int32]
    ) -> TonusLibraryChordInfo {
        // Rust `solve_chords` returns absolute frets (`>= capoFret`) and capo-relative `baseFret` (`1..=8`).
        // Convert display frets/barre to capo-relative coordinates so FretboardDiagramView aligns every dot
        // to its real fret row while audition callers pass `capoOffset: Int32(capoFret)` for exact MIDI pitch.
        let capo = Int8(capoFret)
        let relFrets: [Int8] = result.frets.map { f in
            f >= 0 ? max(0, f - capo) : -1
        }
        var rootMask: UInt8 = 0
        var intervals: [TonusIntervalKind] = []
        var lowestBass = 0
        var lowestMidi = Int32.max
        for s in 0..<result.frets.count {
            let f = result.frets[s]
            if f < 0 || s >= openMidis.count {
                intervals.append(.muted)
                continue
            }
            let midi = openMidis[s] + Int32(f)
            let semi = Int(midi) - Int(rootPC)
            let iv = intervalKind(semitonesFromRoot: semi)
            intervals.append(iv)
            if iv == .r && s < 8 {
                rootMask |= (1 << s)
            }
            if midi < lowestMidi {
                lowestMidi = midi
                lowestBass = s
            }
        }
        let relBarre: UInt8 = result.barreFret > capoFret ? (result.barreFret - capoFret) : 0
        let hasBarre = relBarre > 0
        let style: TonusVoicingStyleKind = hasBarre
            ? .barre
            : (relFrets.contains(0) ? .open : .high)
        let activeFrets = relFrets.filter { $0 > 0 }.map(Int.init)
        let span = (activeFrets.max() ?? 0) - (activeFrets.min() ?? 0)
        let difficulty: UInt8 = hasBarre ? 2 : (span <= 2 ? 1 : 3)
        return TonusLibraryChordInfo(
            id: result.id,
            instrument: instrument,
            rootPC: rootPC,
            quality: quality,
            bassPC: -1,
            style: style,
            caged: .none,
            numStrings: relFrets.count,
            baseFret: result.baseFret,
            barreFret: relBarre,
            barreFromString: Int(result.barreFromString),
            barreToString: Int(result.barreToString),
            rootStringMask: rootMask,
            lowestBassString: lowestBass,
            primaryBassString: lowestBass,
            altBassString: lowestBass,
            difficulty: difficulty,
            reentrantBassExact: true,
            frets: relFrets,
            fingers: result.fingers,
            intervals: intervals
        )
    }

    /// Infers classic 6-string CAGED shape letter (`"C"`, `"A"`, `"G"`, `"E"`, `"D"`) from capo-relative frets.
    public static func inferCagedShape(
        for result: TonusChordResult,
        capoFret: UInt8
    ) -> String? {
        guard result.frets.count == 6 else { return nil }
        let rel = result.frets.map { $0 >= 0 ? max(0, Int($0) - Int(capoFret)) : -1 }
        let active = rel.filter { $0 > 0 }
        guard let anchor = active.min() else { return nil }
        let r0 = rel[0]
        let r1 = rel[1]
        let r2 = rel[2]
        let r3 = rel[3]
        if r0 < 0 && r1 < 0 && r2 >= 0 {
            return "D"
        }
        if r0 < 0 && r1 >= 0 {
            if r1 >= anchor + 2 || (r1 > 0 && r3 >= 0 && r3 < r1) {
                return "C"
            }
            return "A"
        }
        if r0 >= 0 {
            if r0 > 0 && r1 > 0 && r0 == r1 && rel[2] < r0 && rel[2] >= 0 {
                return "C"
            }
            if r0 >= anchor + 2 || (r0 > 0 && r1 >= 0 && r1 < r0) {
                return "G"
            }
            return "E"
        }
        return nil
    }

    public static func capoVoicingKind(for result: TonusChordResult, capoFret: UInt8) -> String {
        if result.barreFret > 0 && result.barreFret != capoFret {
            return "Barre"
        }
        if result.frets.contains(Int8(capoFret)) || result.frets.contains(0) {
            return "Open"
        }
        let activeFrets = result.frets.filter { $0 > Int8(capoFret) }.map(Int.init)
        let span = (activeFrets.max() ?? 0) - (activeFrets.min() ?? 0)
        if result.baseFret >= 5 {
            return "High"
        }
        return span <= 2 ? "Easy" : "Moveable"
    }

    public static func capoVoicingBadge(for result: TonusChordResult, capoFret: UInt8) -> String {
        let base = "\(max(1, Int(result.baseFret)))fr"
        if let caged = inferCagedShape(for: result, capoFret: capoFret) {
            return "\(caged) shape · \(base)"
        }
        return "\(base) · \(capoVoicingKind(for: result, capoFret: capoFret))"
    }

    public static func loadBundled() -> (patterns: [TonusPatternDef], progressions: [ProgressionDefModel], presets: [PracticePresetModel]) {
        let pats = TonusTheoryAPI.allPatterns()
        guard let data = TonusTheoryAPI.progressionsJSON().data(using: .utf8),
              let b = try? JSONDecoder().decode(ProgressionsBundleJSON.self, from: data) else {
            return (pats, [], [])
        }
        return (pats, b.progressions, b.practicePresets)
    }

    public static func starredItems(keys: [String], instrument: TonusChordInstrumentKind, flats: Bool) -> [(key: String, rootPC: UInt8, quality: UInt8, bassPC: Int8, symbol: String, voicing: TonusLibraryChordInfo)] {
        keys.compactMap { key in
            guard let p = parseChordKey(key),
                  let v = TonusTheoryAPI.queryChords(instrument: instrument, rootPC: p.rootPC, quality: p.quality, bassPC: p.bassPC, maxOut: 1).first else {
                return nil
            }
            return (key, p.rootPC, p.quality, p.bassPC, chordSymbol(rootPC: p.rootPC, quality: p.quality, bassPC: p.bassPC, flats: flats), v)
        }
    }

    public static func buildTrainerSlots(
        mode: TrainerStudioMode, useProgressionLoop: Bool,
        practiceCapoVoicing: TonusLibraryChordInfo?, selectedLibraryVoicing: TonusLibraryChordInfo?,
        instrument: TonusChordInstrumentKind, rootPC: UInt8, quality: UInt8,
        customSlots: [(UInt8, UInt8)], progressions: [ProgressionDefModel],
        selectedProgressionId: String, trainerKeyPC: UInt8, flats: Bool
    ) -> [TrainerSlotDisplay] {
        if mode == .patternDrill || (!useProgressionLoop && mode == .demo) {
            guard let v = practiceCapoVoicing ?? selectedLibraryVoicing ?? TonusTheoryAPI.queryChords(instrument: instrument, rootPC: rootPC, quality: quality).first else { return [] }
            let s = chordSymbol(rootPC: v.rootPC, quality: v.quality, bassPC: v.bassPC, flats: flats)
            return [TrainerSlotDisplay(id: "single-\(s)", symbol: s, roman: "I", voicing: v)]
        }
        if mode == .chordDrill {
            return customSlots.enumerated().compactMap { i, p in
                guard let v = TonusTheoryAPI.queryChords(instrument: instrument, rootPC: p.0 % 12, quality: p.1).first else { return nil }
                let s = chordSymbol(rootPC: p.0 % 12, quality: p.1, flats: flats)
                return TrainerSlotDisplay(id: "slot-\(i)-\(s)", symbol: s, roman: "", voicing: v)
            }
        }
        guard let prog = progressions.first(where: { $0.id == selectedProgressionId }) ?? progressions.first else { return [] }
        return prog.chords.enumerated().compactMap { i, c in
            let r = (trainerKeyPC + c.semiOffset) % 12
            guard let v = TonusTheoryAPI.queryChords(instrument: instrument, rootPC: r, quality: c.quality).first else { return nil }
            let s = chordSymbol(rootPC: r, quality: c.quality, flats: flats)
            return TrainerSlotDisplay(id: "prog-\(i)-\(s)", symbol: s, roman: c.roman, voicing: v, beats: c.beats)
        }
    }

    public static func localizedCapoBadges(for results: [TonusChordResult], capoFret: UInt8, t: (String, String, String) -> String) -> [String] {
        let fr = t("chords", "fretShort", "fr")
        let base = results.map { r -> String in
            let b = "\(max(1, Int(r.baseFret)))\(fr)"
            if let c = inferCagedShape(for: r, capoFret: capoFret) {
                return "\(String(format: t("chords", "shapeLabel", "%@ shape"), c)) · \(b)"
            }
            let k = capoVoicingKind(for: r, capoFret: capoFret)
            return "\(b) · \(t("chords", "badge\(k)", k))"
        }
        var counts: [String: Int] = [:], seen: [String: Int] = [:]
        base.forEach { counts[$0, default: 0] += 1 }
        return results.enumerated().map { i, r in
            let lbl = base[i]; guard (counts[lbl] ?? 0) > 1 else { return lbl }
            let k = capoVoicingKind(for: r, capoFret: capoFret)
            let suf = k == "Moveable" ? t("chords", "badgeMoveable", k) : t("chords", "shapeSuffix\(k)", k)
            let wk = "\(lbl) · \(suf)"; let n = (seen[wk] ?? 0) + 1; seen[wk] = n
            return n == 1 ? wk : "\(wk) #\(n)"
        }
    }

    public static func practiceChordLabel(rootPC: UInt8, quality: UInt8, bassPC: Int8, capoFret: UInt8, flats: Bool, format: String) -> String {
        let shape = chordSymbol(rootPC: rootPC, quality: quality, bassPC: bassPC, flats: flats)
        guard capoFret > 0 else { return shape }
        let snd = chordSymbol(rootPC: UInt8((Int(rootPC) + Int(capoFret)) % 12), quality: quality, bassPC: bassPC >= 0 ? Int8((Int(bassPC) + Int(capoFret)) % 12) : -1, flats: flats)
        return String(format: format, snd, Int(capoFret), shape)
    }

    public static func demoDisplaySlotIndex(slotCount: Int, playing: Bool, paused: Bool, activeChordSlot: Int, inspectedChordSlot: Int?) -> Int {
        guard slotCount > 0 else { return 0 }
        if let inspected = inspectedChordSlot, inspected >= 0 && inspected < slotCount { return inspected }
        return (playing || paused) ? ((activeChordSlot % slotCount) + slotCount) % slotCount : 0
    }

    public static func demoPreviewBadgeText(previewSymbol: String, pausedSymbol: String, format: String) -> String {
        String(format: format, previewSymbol, pausedSymbol)
    }

    public static func rootName(_ pc: UInt8, flats: Bool) -> String {
        let i = Int(pc % 12)
        return flats ? flatRoots[i] : sharpRoots[i]
    }

    public static func chordSymbol(rootPC: UInt8, quality: UInt8, bassPC: Int8 = -1, flats: Bool = false) -> String {
        let flatKey = flats || (quality == 1 && [0, 2, 5, 7, 10].contains(rootPC % 12))
        let r = rootName(rootPC, flats: flatKey)
        let qi = Int(quality) < qualitySymbols.count ? Int(quality) : 0
        let base = r + qualitySymbols[qi]
        if bassPC >= 0 {
            return "\(base)/\(rootName(UInt8(bassPC % 12), flats: flatKey))"
        }
        return base
    }

    public static func qualityTitle(_ q: UInt8) -> String {
        let qi = Int(q)
        return qi < qualityNames.count ? qualityNames[qi] : "Major"
    }

    public static let patternGenres: [(Int, String)] = [
        (-1, "All Styles"),
        (0, "Essential"),
        (1, "Pop"),
        (2, "Rock & Blues"),
        (3, "Folk & Country"),
        (4, "Funk & Reggae"),
        (5, "Latin & Jazz"),
        (6, "Classical"),
        (7, "Ukulele"),
    ]

    public static func genreTitle(_ genre: UInt8) -> String {
        patternGenres.first(where: { $0.0 == Int(genre) })?.1 ?? "Style"
    }

    public static func difficultyLabel(_ difficulty: UInt8) -> String {
        switch difficulty {
        case 1: "Easy"
        case 2: "Mid"
        case 3: "Adv"
        default: "Mid"
        }
    }

    public static func patternDisplayTitle(_ p: TonusPatternDef) -> String {
        p.title.isEmpty ? patternTitle(p.id) : p.title
    }

    public static func patternTitle(_ id: String) -> String {
        switch id {
        case "strum-folk-basic": "Folk Basic"
        case "strum-folk-island": "Island Strum"
        case "strum-uke-island-chuck": "Uke Island Chuck"
        case "strum-pop-8": "Pop 8th Chuck"
        case "strum-pop-driving": "Pop Driving"
        case "strum-ballad-44": "4/4 Ballad"
        case "strum-rock-drive": "Rock Drive"
        case "strum-funk-16": "Funk 16th"
        case "strum-reggae-skank": "Reggae Skank"
        case "strum-waltz-34": "Waltz 3/4"
        case "strum-ballad-68": "6/8 Ballad"
        case "strum-blues-shuffle": "Blues Shuffle"
        case "pick-classical-pima": "Classical p-i-m-a"
        case "pick-pop-arpeggio": "Pop Arpeggio"
        case "pick-travis": "Travis Picking"
        case "pick-folk-alt-bass": "Alt-Bass Folk"
        case "pick-68-ballad": "6/8 Fingerpick"
        case "pick-waltz-34": "3/4 Fingerpick"
        case "pick-bossa": "Bossa Nova"
        case "pick-uke-cima": "Uke T-I-M-A Roll"
        default: id
        }
    }
}

public struct LocalizedText: Codable, Sendable, Equatable {
    public let zh: String
    public let en: String
    public let ja: String
    public let es: String

    public init(zh: String, en: String, ja: String, es: String) {
        self.zh = zh
        self.en = en
        self.ja = ja
        self.es = es
    }

    public init(same text: String) {
        self.zh = text
        self.en = text
        self.ja = text
        self.es = text
    }

    public func value(for lang: TonusLang) -> String {
        switch lang {
        case .zh: zh
        case .en: en
        case .ja: ja
        case .es: es
        default: en
        }
    }
}

public struct TuningFamilyDef: Codable, Identifiable, Sendable, Equatable {
    public let id: String
    public let nameKey: String
    public let icon: String
    public let sortOrder: Int

    public init(id: String, nameKey: String, icon: String, sortOrder: Int) {
        self.id = id
        self.nameKey = nameKey
        self.icon = icon
        self.sortOrder = sortOrder
    }

    enum CodingKeys: String, CodingKey {
        case id, icon
        case nameKey = "name_key"
        case sortOrder = "sort_order"
    }
}

public struct InstrumentCatalogDef: Codable, Identifiable, Sendable, Equatable {
    public let id: String
    public let family: String
    public let dspProfile: String
    public let key: String
    public let bowed: Bool?

    public init(id: String, family: String, dspProfile: String, key: String, bowed: Bool? = nil) {
        self.id = id
        self.family = family
        self.dspProfile = dspProfile
        self.key = key
        self.bowed = bowed
    }

    enum CodingKeys: String, CodingKey {
        case id, family, key, bowed
        case dspProfile = "dsp_profile"
    }
}

public struct TuningStringDef: Codable, Identifiable, Sendable, Equatable {
    public let id: String
    public let label: String
    public let octave: Int
    public let midi: Int32
    public let side: String
    public let position: Int
    public let gauge: Int
    public let stringNumber: Int
    public let courseId: Int?
    public let courseRole: String?

    public init(
        id: String,
        label: String,
        octave: Int,
        midi: Int32,
        side: String,
        position: Int,
        gauge: Int,
        stringNumber: Int,
        courseId: Int? = nil,
        courseRole: String? = nil
    ) {
        self.id = id
        self.label = label
        self.octave = octave
        self.midi = midi
        self.side = side
        self.position = position
        self.gauge = gauge
        self.stringNumber = stringNumber
        self.courseId = courseId
        self.courseRole = courseRole
    }

    public var noteOctaveText: String {
        "\(label)\(octave)"
    }

    enum CodingKeys: String, CodingKey {
        case id, label, octave, midi, side, position, gauge
        case stringNumber = "string_number"
        case courseId = "course_id"
        case courseRole = "course_role"
    }
}

public struct TuningPresetModel: Codable, Identifiable, Sendable, Equatable {
    public let id: String
    public let instrument: String
    public let family: String
    public let variant: String
    public let category: String
    public let dspProfile: String
    public let stringCount: Int
    public let pairedCourses: Bool
    public let accidentalContext: String
    public let headstockType: String
    public let nameKey: String?
    public let name: LocalizedText
    public let shortName: String
    public let strings: [TuningStringDef]
    public let isCustom: Bool?
    public let createdAtUnixS: Int64?
    public let updatedAtUnixS: Int64?

    public init(
        id: String,
        instrument: String,
        family: String = "",
        variant: String = "",
        category: String = "",
        dspProfile: String = "",
        stringCount: Int,
        pairedCourses: Bool = false,
        accidentalContext: String,
        headstockType: String,
        nameKey: String? = nil,
        name: LocalizedText,
        shortName: String,
        strings: [TuningStringDef],
        isCustom: Bool? = nil,
        createdAtUnixS: Int64? = nil,
        updatedAtUnixS: Int64? = nil
    ) {
        self.id = id
        self.instrument = instrument
        self.family = family
        self.variant = variant
        self.category = category
        self.dspProfile = dspProfile
        self.stringCount = stringCount
        self.pairedCourses = pairedCourses
        self.accidentalContext = accidentalContext
        self.headstockType = headstockType
        self.nameKey = nameKey
        self.name = name
        self.shortName = shortName
        self.strings = strings
        self.isCustom = isCustom
        self.createdAtUnixS = createdAtUnixS
        self.updatedAtUnixS = updatedAtUnixS
    }

    enum CodingKeys: String, CodingKey {
        case id, instrument, family, variant, category, name, strings
        case dspProfile = "dsp_profile"
        case stringCount = "string_count"
        case pairedCourses = "paired_courses"
        case accidentalContext = "accidental_context"
        case headstockType = "headstock_type"
        case nameKey = "name_key"
        case shortName = "short_name"
        case isCustom = "is_custom"
        case createdAtUnixS = "created_at_unix_s"
        case updatedAtUnixS = "updated_at_unix_s"
    }

    public init(from decoder: any Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        instrument = try c.decode(String.self, forKey: .instrument)
        family = try c.decodeIfPresent(String.self, forKey: .family) ?? ""
        variant = try c.decodeIfPresent(String.self, forKey: .variant) ?? ""
        category = try c.decodeIfPresent(String.self, forKey: .category) ?? ""
        dspProfile = try c.decodeIfPresent(String.self, forKey: .dspProfile) ?? ""
        stringCount = try c.decode(Int.self, forKey: .stringCount)
        pairedCourses = try c.decodeIfPresent(Bool.self, forKey: .pairedCourses) ?? false
        accidentalContext = try c.decode(String.self, forKey: .accidentalContext)
        headstockType = try c.decode(String.self, forKey: .headstockType)
        nameKey = try c.decodeIfPresent(String.self, forKey: .nameKey)
        name = try c.decode(LocalizedText.self, forKey: .name)
        shortName = try c.decode(String.self, forKey: .shortName)
        strings = try c.decode([TuningStringDef].self, forKey: .strings)
        isCustom = try c.decodeIfPresent(Bool.self, forKey: .isCustom)
        createdAtUnixS = try c.decodeIfPresent(Int64.self, forKey: .createdAtUnixS)
        updatedAtUnixS = try c.decodeIfPresent(Int64.self, forKey: .updatedAtUnixS)
    }

    public var isCustomPreset: Bool {
        isCustom == true
    }

    public var resolvedFamily: String {
        if !family.isEmpty { return family }
        if isCustomPreset { return "custom" }
        switch instrument {
        case "violin", "viola", "cello", "double_bass": return "violin-family"
        default: return instrument
        }
    }

    public var resolvedCategory: String {
        if !category.isEmpty { return category }
        return isCustomPreset ? "custom" : "standard"
    }

    public var shouldSyncChordInstrument: Bool {
        instrument == "ukulele" || (instrument == "guitar" && stringCount == 6 && !pairedCourses)
    }

    public var instrumentKind: TonusInstrumentKind {
        let key = dspProfile.isEmpty ? instrument : dspProfile
        return switch key {
        case "bass", "double_bass": .bass
        case "ukulele", "violin", "banjo", "mandolin", "cavaquinho", "balalaika": .ukulele
        case "chromatic": .chromatic
        default: .guitar
        }
    }

    public var isFlatTuning: Bool {
        accidentalContext == "flats"
    }
}

public struct TuningsSeedFile: Codable, Sendable {
    public let schemaVersion: Int
    public let catalogVersion: Int?
    public let families: [TuningFamilyDef]?
    public let instruments: [InstrumentCatalogDef]?
    public let presets: [TuningPresetModel]

    public static func loadBundledCatalog() -> (families: [TuningFamilyDef], instruments: [InstrumentCatalogDef], presets: [TuningPresetModel]) {
        guard let url = Bundle.main.url(forResource: "tunings_seed", withExtension: "json"),
              let data = try? Data(contentsOf: url),
              let file = try? JSONDecoder().decode(TuningsSeedFile.self, from: data) else {
            return ([], [], [])
        }
        return (file.families ?? [], file.instruments ?? [], file.presets)
    }

    public static func loadBundled() -> [TuningPresetModel] {
        loadBundledCatalog().presets
    }

    enum CodingKeys: String, CodingKey {
        case schemaVersion = "schema_version"
        case catalogVersion = "catalog_version"
        case families, instruments, presets
    }
}

public struct PitchTrailSample: Sendable, Equatable, Identifiable {
    public let id: UInt64
    public let cents: Double
    public let inTune: Bool
    public let timestamp: TimeInterval

    public init(id: UInt64, cents: Double, inTune: Bool, timestamp: TimeInterval = Date().timeIntervalSinceReferenceDate) {
        self.id = id
        self.cents = cents
        self.inTune = inTune
        self.timestamp = timestamp
    }
}

public struct AudioInputDeviceOption: Identifiable, Sendable, Equatable, Hashable {
    public let id: String
    public let name: String
}

/// Loads single-SoT localization dictionary from bundled `i18n/<lang>.json`.
public final class TonusCatalog: @unchecked Sendable {
    private var tables: [TonusLang: [String: [String: String]]] = [:]

    public init() {
        for lang in TonusLang.allCases {
            if let url = Bundle.main.url(forResource: lang.rawValue, withExtension: "json", subdirectory: "i18n")
                ?? Bundle.main.url(forResource: lang.rawValue, withExtension: "json"),
               let data = try? Data(contentsOf: url),
               let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any] {
                var parsed: [String: [String: String]] = [:]
                for (k, v) in obj {
                    if let str = v as? String {
                        parsed["_root", default: [:]][k] = str
                    } else if let dict = v as? [String: String] {
                        parsed[k] = dict
                    }
                }
                tables[lang] = parsed
            }
        }
    }

    /// Returns the locale's own entry without English fallback (used by localization parity tests).
    public func rawValue(_ lang: TonusLang, _ section: String, _ key: String) -> String? {
        tables[lang]?[section]?[key]
    }

    public func t(_ lang: TonusLang, _ section: String, _ key: String, fallback: String) -> String {
        tables[lang]?[section]?[key] ?? tables[.en]?[section]?[key] ?? fallback
    }

    public func appName(_ lang: TonusLang) -> String {
        tables[lang]?["_root"]?["appName"] ?? "Tonus"
    }

    public func voicingStyleLabel(_ lang: TonusLang, _ s: TonusVoicingStyleKind) -> String {
        switch s {
        case .open: t(lang, "chords", "styleOpen", fallback: s.label)
        case .barre: t(lang, "chords", "styleBarre", fallback: s.label)
        case .easy: t(lang, "chords", "badgeEasy", fallback: s.label)
        case .high: t(lang, "chords", "styleHigh", fallback: s.label)
        case .slash: t(lang, "chords", "styleSlash", fallback: s.label)
        }
    }

    public func chordQualityTitle(_ lang: TonusLang, _ q: UInt8) -> String { t(lang, "chordQualities", "\(q)", fallback: TonusChordText.qualityTitle(q)) }
    public func genreTitle(_ lang: TonusLang, _ g: UInt8) -> String { t(lang, "genres", "\(g)", fallback: TonusChordText.genreTitle(g)) }
    public func genreFilterTitle(_ lang: TonusLang, _ c: Int) -> String { t(lang, "genres", c < 0 ? "all" : "\(c)", fallback: TonusChordText.patternGenres.first { $0.0 == c }?.1 ?? "Style") }
    public func difficultyLabel(_ lang: TonusLang, _ d: UInt8) -> String { t(lang, "difficulty", "\(d)", fallback: TonusChordText.difficultyLabel(d)) }
}

/// Persisted schema v1 model mirroring `contracts/schema_v1.json`.
public struct TonusPersistedState: Codable, Sendable, Equatable {
    public var schemaVersion: Int = 1
    public var language: String = "en"
    public var theme: String = "emerald"
    public var headstockStyle: String = "acoustic"
    public var stringMaterial: String = "steel"
    public var leftHanded: Bool = false
    public var presetId: String = "guitar-standard"
    public var inputDeviceLabel: String?
    public var tuner: TunerCfg = TunerCfg()
    public var metronome: MetroCfg = MetroCfg()
    public var tunedStrings: [String: Bool] = [:]
    public var starredChords: [String]?
    public var trainerProgress: TrainerProgressState?

    public struct TunerCfg: Codable, Sendable, Equatable {
        public var a4Hz: Double = 440
        public var temperament: String = "equal"
        public var accidentalPref: String = "auto"
        public var toleranceCents: Double = 4
        public var noiseGateRms: Double = 0.0040
        public var soundEnabled: Bool = true
        public var chimeBlankMs: UInt32 = 900
        public var hapticsEnabled: Bool = true
        public var autoMode: Bool = true
        public var capoFret: UInt8 = 0
        public var guitarVolume: Double?
        enum CodingKeys: String, CodingKey {
            case a4Hz = "a4_hz"
            case temperament
            case accidentalPref = "accidental_pref"
            case toleranceCents = "tolerance_cents"
            case noiseGateRms = "noise_gate_rms"
            case soundEnabled = "sound_enabled"
            case chimeBlankMs = "chime_blank_ms"
            case hapticsEnabled = "haptics_enabled"
            case autoMode = "auto_mode"
            case capoFret = "capo_fret"
            case guitarVolume = "guitar_volume"
        }
    }

    public struct MetroCfg: Codable, Sendable, Equatable {
        public var bpm: Double = 100
        public var timeSigNum: UInt8 = 4
        public var timeSigDen: UInt8 = 4
        public var compound68: Bool = false
        public var bpmReference: String = "quarter"
        public var subdivision: UInt8 = 1
        public var swingBps: UInt16 = 5000
        public var voice: String = "wood"
        public var accents: [UInt8] = [2, 1, 1, 1]
        public var trainerEnabled: Bool = false
        public var trainerTargetBpm: Double = 140
        public var trainerStepBpm: Double = 2
        public var trainerBarsPerStep: UInt8 = 4
        public var rhythmPresetId: String?
        public var beatWeights: [UInt8]?
        public var beatSubdivisions: [UInt8]?
        public var beatSubMasks: [UInt8]?
        public var subAccentLevel: UInt8?
        public var polyEnabled: Bool?
        public var polyPulses: UInt8?
        public var polySpanBeats: UInt8?
        public var polyVoice: UInt8?
        public var gapPlayBars: UInt8?
        public var gapMuteBars: UInt8?
        public var metroVolume: Double?
        public var guitarVolume: Double?
        enum CodingKeys: String, CodingKey {
            case bpm
            case timeSigNum = "time_sig_num"
            case timeSigDen = "time_sig_den"
            case compound68 = "compound_6_8"
            case bpmReference = "bpm_reference"
            case subdivision
            case swingBps = "swing_bps"
            case voice, accents
            case trainerEnabled = "trainer_enabled"
            case trainerTargetBpm = "trainer_target_bpm"
            case trainerStepBpm = "trainer_step_bpm"
            case trainerBarsPerStep = "trainer_bars_per_step"
            case rhythmPresetId = "rhythm_preset_id"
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
            case metroVolume = "metro_volume"
            case guitarVolume = "guitar_volume"
        }
    }

    enum CodingKeys: String, CodingKey {
        case schemaVersion = "schema_version"
        case language, theme, tuner, metronome
        case headstockStyle = "headstock_style"
        case stringMaterial = "string_material"
        case leftHanded = "left_handed"
        case presetId = "preset_id"
        case inputDeviceLabel = "input_device_label"
        case tunedStrings = "tuned_strings"
        case starredChords = "starred_chords"
        case trainerProgress = "trainer_progress"
    }
}

public enum TonusMetroPresetCategory: String, CaseIterable, Identifiable, Sendable {
    case standard
    case mixed
    case odd
    case poly
    case pocket

    public var id: String { rawValue }

    public var titleKey: String {
        switch self {
        case .standard: "presetCatStandard"
        case .mixed: "presetCatMixed"
        case .odd: "presetCatOdd"
        case .poly: "presetCatPoly"
        case .pocket: "presetCatPocket"
        }
    }

    public var titleFallback: String {
        switch self {
        case .standard: "Standard"
        case .mixed: "Mixed Fills"
        case .odd: "Odd & Aksak"
        case .poly: "Polyrhythms"
        case .pocket: "Pocket & Gap"
        }
    }
}

/// Curated SSOT rhythm preset catalog (22 presets spanning standard, mixed fills, Aksak, polyrhythms, and gap drills).
public struct TonusMetroPreset: Identifiable, Sendable, Equatable {
    public let id: String
    public let category: TonusMetroPresetCategory
    public let nameKey: String
    public let nameFallback: String
    public let timeSigNum: UInt8
    public let timeSigDen: UInt8
    public let compound68: Bool
    public let bpmReference: TonusBpmRef
    public let beatWeights: [UInt8]
    public let beatSubdivisions: [UInt8]
    public let beatSubMasks: [UInt8]
    public let beatAccents: [UInt8]
    public let subAccentLevel: UInt8
    public let polyEnabled: Bool
    public let polyPulses: UInt8
    public let polySpanBeats: UInt8
    public let polyVoice: UInt8
    public let gapPlayBars: UInt8
    public let gapMuteBars: UInt8
    public let usesAdvancedEngine: Bool

    public var beatCount: Int { beatAccents.count }

    public static let catalog: [TonusMetroPreset] = [
        // Standard (4)
        TonusMetroPreset(id: "std-4-4", category: .standard, nameKey: "presetStd44", nameFallback: "4/4 Standard", timeSigNum: 4, timeSigDen: 4, compound68: false, bpmReference: .quarter, beatWeights: [1, 1, 1, 1], beatSubdivisions: [1, 1, 1, 1], beatSubMasks: [0x3F, 0x3F, 0x3F, 0x3F], beatAccents: [2, 1, 1, 1], subAccentLevel: 0, polyEnabled: false, polyPulses: 3, polySpanBeats: 0, polyVoice: 3, gapPlayBars: 0, gapMuteBars: 0, usesAdvancedEngine: false),
        TonusMetroPreset(id: "std-3-4", category: .standard, nameKey: "presetStd34", nameFallback: "3/4 Waltz", timeSigNum: 3, timeSigDen: 4, compound68: false, bpmReference: .quarter, beatWeights: [1, 1, 1], beatSubdivisions: [1, 1, 1], beatSubMasks: [0x3F, 0x3F, 0x3F], beatAccents: [2, 1, 1], subAccentLevel: 0, polyEnabled: false, polyPulses: 3, polySpanBeats: 0, polyVoice: 3, gapPlayBars: 0, gapMuteBars: 0, usesAdvancedEngine: false),
        TonusMetroPreset(id: "std-2-4", category: .standard, nameKey: "presetStd24", nameFallback: "2/4 March", timeSigNum: 2, timeSigDen: 4, compound68: false, bpmReference: .quarter, beatWeights: [1, 1], beatSubdivisions: [1, 1], beatSubMasks: [0x3F, 0x3F], beatAccents: [2, 1], subAccentLevel: 0, polyEnabled: false, polyPulses: 3, polySpanBeats: 0, polyVoice: 3, gapPlayBars: 0, gapMuteBars: 0, usesAdvancedEngine: false),
        TonusMetroPreset(id: "std-6-8", category: .standard, nameKey: "presetStd68", nameFallback: "6/8 Compound", timeSigNum: 6, timeSigDen: 8, compound68: true, bpmReference: .dottedQuarter, beatWeights: [3, 3], beatSubdivisions: [3, 3], beatSubMasks: [0x3F, 0x3F], beatAccents: [2, 1, 1, 3, 1, 1], subAccentLevel: 0, polyEnabled: false, polyPulses: 3, polySpanBeats: 0, polyVoice: 3, gapPlayBars: 0, gapMuteBars: 0, usesAdvancedEngine: false),
        // Mixed Fills (6)
        TonusMetroPreset(id: "mix-44-2223", category: .mixed, nameKey: "presetMix44_2223", nameFallback: "4/4 [2-2-2-3] Triplet Turn", timeSigNum: 4, timeSigDen: 4, compound68: false, bpmReference: .quarter, beatWeights: [1, 1, 1, 1], beatSubdivisions: [2, 2, 2, 3], beatSubMasks: [0x3F, 0x3F, 0x3F, 0x3F], beatAccents: [2, 1, 1, 1], subAccentLevel: 0, polyEnabled: false, polyPulses: 3, polySpanBeats: 0, polyVoice: 3, gapPlayBars: 0, gapMuteBars: 0, usesAdvancedEngine: true),
        TonusMetroPreset(id: "mix-44-2233", category: .mixed, nameKey: "presetMix44_2233", nameFallback: "4/4 [2-2-3-3] Half-Bar Shift", timeSigNum: 4, timeSigDen: 4, compound68: false, bpmReference: .quarter, beatWeights: [1, 1, 1, 1], beatSubdivisions: [2, 2, 3, 3], beatSubMasks: [0x3F, 0x3F, 0x3F, 0x3F], beatAccents: [2, 1, 3, 1], subAccentLevel: 0, polyEnabled: false, polyPulses: 3, polySpanBeats: 0, polyVoice: 3, gapPlayBars: 0, gapMuteBars: 0, usesAdvancedEngine: true),
        TonusMetroPreset(id: "mix-44-4443", category: .mixed, nameKey: "presetMix44_4443", nameFallback: "4/4 [4-4-4-3] 16th-to-Triplet", timeSigNum: 4, timeSigDen: 4, compound68: false, bpmReference: .quarter, beatWeights: [1, 1, 1, 1], beatSubdivisions: [4, 4, 4, 3], beatSubMasks: [0x3F, 0x3F, 0x3F, 0x3F], beatAccents: [2, 1, 1, 1], subAccentLevel: 0, polyEnabled: false, polyPulses: 3, polySpanBeats: 0, polyVoice: 3, gapPlayBars: 0, gapMuteBars: 0, usesAdvancedEngine: true),
        TonusMetroPreset(id: "mix-44-2232", category: .mixed, nameKey: "presetMix44_2232", nameFallback: "4/4 [2-2-3-2] Beat-3 Triplet", timeSigNum: 4, timeSigDen: 4, compound68: false, bpmReference: .quarter, beatWeights: [1, 1, 1, 1], beatSubdivisions: [2, 2, 3, 2], beatSubMasks: [0x3F, 0x3F, 0x3F, 0x3F], beatAccents: [2, 1, 3, 1], subAccentLevel: 0, polyEnabled: false, polyPulses: 3, polySpanBeats: 0, polyVoice: 3, gapPlayBars: 0, gapMuteBars: 0, usesAdvancedEngine: true),
        TonusMetroPreset(id: "mix-44-3222", category: .mixed, nameKey: "presetMix44_3222", nameFallback: "4/4 [3-2-2-2] Opening Triplet", timeSigNum: 4, timeSigDen: 4, compound68: false, bpmReference: .quarter, beatWeights: [1, 1, 1, 1], beatSubdivisions: [3, 2, 2, 2], beatSubMasks: [0x3F, 0x3F, 0x3F, 0x3F], beatAccents: [2, 1, 1, 1], subAccentLevel: 0, polyEnabled: false, polyPulses: 3, polySpanBeats: 0, polyVoice: 3, gapPlayBars: 0, gapMuteBars: 0, usesAdvancedEngine: true),
        TonusMetroPreset(id: "mix-44-4445", category: .mixed, nameKey: "presetMix44_4445", nameFallback: "4/4 [4-4-4-5] Quintuplet Ramp", timeSigNum: 4, timeSigDen: 4, compound68: false, bpmReference: .quarter, beatWeights: [1, 1, 1, 1], beatSubdivisions: [4, 4, 4, 5], beatSubMasks: [0x3F, 0x3F, 0x3F, 0x3F], beatAccents: [2, 1, 1, 1], subAccentLevel: 0, polyEnabled: false, polyPulses: 3, polySpanBeats: 0, polyVoice: 3, gapPlayBars: 0, gapMuteBars: 0, usesAdvancedEngine: true),
        // Odd & Aksak (5)
        TonusMetroPreset(id: "odd-54-32", category: .odd, nameKey: "presetOdd54_32", nameFallback: "5/4 [3+2] Take Five", timeSigNum: 5, timeSigDen: 4, compound68: false, bpmReference: .quarter, beatWeights: [1, 1, 1, 1, 1], beatSubdivisions: [1, 1, 1, 1, 1], beatSubMasks: [0x3F, 0x3F, 0x3F, 0x3F, 0x3F], beatAccents: [2, 1, 1, 3, 1], subAccentLevel: 0, polyEnabled: false, polyPulses: 3, polySpanBeats: 0, polyVoice: 3, gapPlayBars: 0, gapMuteBars: 0, usesAdvancedEngine: true),
        TonusMetroPreset(id: "odd-54-23", category: .odd, nameKey: "presetOdd54_23", nameFallback: "5/4 [2+3] Asymmetric", timeSigNum: 5, timeSigDen: 4, compound68: false, bpmReference: .quarter, beatWeights: [1, 1, 1, 1, 1], beatSubdivisions: [1, 1, 1, 1, 1], beatSubMasks: [0x3F, 0x3F, 0x3F, 0x3F, 0x3F], beatAccents: [2, 1, 3, 1, 1], subAccentLevel: 0, polyEnabled: false, polyPulses: 3, polySpanBeats: 0, polyVoice: 3, gapPlayBars: 0, gapMuteBars: 0, usesAdvancedEngine: true),
        TonusMetroPreset(id: "odd-78-223", category: .odd, nameKey: "presetOdd78_223", nameFallback: "7/8 [2+2+3] Balkan Aksak", timeSigNum: 7, timeSigDen: 8, compound68: false, bpmReference: .quarter, beatWeights: [2, 2, 3], beatSubdivisions: [2, 2, 3], beatSubMasks: [0x3F, 0x3F, 0x3F], beatAccents: [2, 3, 3], subAccentLevel: 0, polyEnabled: false, polyPulses: 3, polySpanBeats: 0, polyVoice: 3, gapPlayBars: 0, gapMuteBars: 0, usesAdvancedEngine: true),
        TonusMetroPreset(id: "odd-78-322", category: .odd, nameKey: "presetOdd78_322", nameFallback: "7/8 [3+2+2] Balkan Aksak", timeSigNum: 7, timeSigDen: 8, compound68: false, bpmReference: .quarter, beatWeights: [3, 2, 2], beatSubdivisions: [3, 2, 2], beatSubMasks: [0x3F, 0x3F, 0x3F], beatAccents: [2, 3, 3], subAccentLevel: 0, polyEnabled: false, polyPulses: 3, polySpanBeats: 0, polyVoice: 3, gapPlayBars: 0, gapMuteBars: 0, usesAdvancedEngine: true),
        TonusMetroPreset(id: "odd-98-2223", category: .odd, nameKey: "presetOdd98_2223", nameFallback: "9/8 [2+2+2+3] Blue Rondo", timeSigNum: 9, timeSigDen: 8, compound68: false, bpmReference: .quarter, beatWeights: [2, 2, 2, 3], beatSubdivisions: [2, 2, 2, 3], beatSubMasks: [0x3F, 0x3F, 0x3F, 0x3F], beatAccents: [2, 3, 3, 3], subAccentLevel: 0, polyEnabled: false, polyPulses: 3, polySpanBeats: 0, polyVoice: 3, gapPlayBars: 0, gapMuteBars: 0, usesAdvancedEngine: true),
        // Polyrhythm (3)
        TonusMetroPreset(id: "poly-3-2", category: .poly, nameKey: "presetPoly32", nameFallback: "3:2 Hemiola", timeSigNum: 2, timeSigDen: 4, compound68: false, bpmReference: .quarter, beatWeights: [1, 1], beatSubdivisions: [1, 1], beatSubMasks: [0x3F, 0x3F], beatAccents: [2, 1], subAccentLevel: 0, polyEnabled: true, polyPulses: 3, polySpanBeats: 0, polyVoice: 3, gapPlayBars: 0, gapMuteBars: 0, usesAdvancedEngine: true),
        TonusMetroPreset(id: "poly-4-3", category: .poly, nameKey: "presetPoly43", nameFallback: "4:3 Cross-Rhythm", timeSigNum: 3, timeSigDen: 4, compound68: false, bpmReference: .quarter, beatWeights: [1, 1, 1], beatSubdivisions: [1, 1, 1], beatSubMasks: [0x3F, 0x3F, 0x3F], beatAccents: [2, 1, 1], subAccentLevel: 0, polyEnabled: true, polyPulses: 4, polySpanBeats: 0, polyVoice: 3, gapPlayBars: 0, gapMuteBars: 0, usesAdvancedEngine: true),
        TonusMetroPreset(id: "poly-5-4", category: .poly, nameKey: "presetPoly54", nameFallback: "5:4 Cross-Rhythm", timeSigNum: 4, timeSigDen: 4, compound68: false, bpmReference: .quarter, beatWeights: [1, 1, 1, 1], beatSubdivisions: [1, 1, 1, 1], beatSubMasks: [0x3F, 0x3F, 0x3F, 0x3F], beatAccents: [2, 1, 1, 1], subAccentLevel: 0, polyEnabled: true, polyPulses: 5, polySpanBeats: 0, polyVoice: 3, gapPlayBars: 0, gapMuteBars: 0, usesAdvancedEngine: true),
        // Pocket & Gap (4)
        TonusMetroPreset(id: "pocket-backbeat", category: .pocket, nameKey: "presetPocketBackbeat", nameFallback: "4/4 Backbeat (2 & 4)", timeSigNum: 4, timeSigDen: 4, compound68: false, bpmReference: .quarter, beatWeights: [1, 1, 1, 1], beatSubdivisions: [1, 1, 1, 1], beatSubMasks: [0x3F, 0x3F, 0x3F, 0x3F], beatAccents: [0, 2, 0, 2], subAccentLevel: 0, polyEnabled: false, polyPulses: 3, polySpanBeats: 0, polyVoice: 3, gapPlayBars: 0, gapMuteBars: 0, usesAdvancedEngine: true),
        TonusMetroPreset(id: "pocket-offbeat-and", category: .pocket, nameKey: "presetPocketOffbeatAnd", nameFallback: "4/4 Off-beat \"&\"", timeSigNum: 4, timeSigDen: 4, compound68: false, bpmReference: .quarter, beatWeights: [1, 1, 1, 1], beatSubdivisions: [2, 2, 2, 2], beatSubMasks: [0b10, 0b10, 0b10, 0b10], beatAccents: [2, 1, 1, 1], subAccentLevel: 1, polyEnabled: false, polyPulses: 3, polySpanBeats: 0, polyVoice: 3, gapPlayBars: 0, gapMuteBars: 0, usesAdvancedEngine: true),
        TonusMetroPreset(id: "gap-3-1", category: .pocket, nameKey: "presetGap31", nameFallback: "Gap 3 Play / 1 Mute", timeSigNum: 4, timeSigDen: 4, compound68: false, bpmReference: .quarter, beatWeights: [1, 1, 1, 1], beatSubdivisions: [1, 1, 1, 1], beatSubMasks: [0x3F, 0x3F, 0x3F, 0x3F], beatAccents: [2, 1, 1, 1], subAccentLevel: 0, polyEnabled: false, polyPulses: 3, polySpanBeats: 0, polyVoice: 3, gapPlayBars: 3, gapMuteBars: 1, usesAdvancedEngine: true),
        TonusMetroPreset(id: "gap-2-2", category: .pocket, nameKey: "presetGap22", nameFallback: "Gap 2 Play / 2 Mute", timeSigNum: 4, timeSigDen: 4, compound68: false, bpmReference: .quarter, beatWeights: [1, 1, 1, 1], beatSubdivisions: [1, 1, 1, 1], beatSubMasks: [0x3F, 0x3F, 0x3F, 0x3F], beatAccents: [2, 1, 1, 1], subAccentLevel: 0, polyEnabled: false, polyPulses: 3, polySpanBeats: 0, polyVoice: 3, gapPlayBars: 2, gapMuteBars: 2, usesAdvancedEngine: true),
    ]

    public static func preset(id: String?) -> TonusMetroPreset? {
        guard let id else { return nil }
        return catalog.first { $0.id == id }
    }
}
