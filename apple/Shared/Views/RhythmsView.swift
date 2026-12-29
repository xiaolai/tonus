import SwiftUI
import TonusCore

/// Practice Studio (`nav.rhythms`): Demo | Chord Drill | Pattern Drill.
/// Driven 100% by the sample-accurate 0-alloc `tonus-dsp` `PatternSequencer`.
public struct RhythmsView: View {
    let store: TonusStore
    @Environment(\.dynamicTypeSize) private var dynamicTypeSize
    @Environment(\.tonusAdaptive) private var adaptive
    @State private var showSingleChordPicker = false

    public init(store: TonusStore) {
        self.store = store
    }

    public var body: some View {
        let modeBinding = Binding(
            get: { store.trainerMode },
            set: { next in
                if store.trainerPlaying {
                    store.stopTrainerPlayback()
                }
                store.setInspectedChordSlot(nil)
                store.trainerMode = next
            }
        )
        return VStack(spacing: TonusMetrics.spaceZero) {
            HStack(spacing: TonusMetrics.spaceZero) {
                ViewThatFits(in: .horizontal) {
                    Picker("Mode", selection: modeBinding) {
                        Text(store.t("practice", "modeDemo", fallback: "Demo")).tag(TrainerStudioMode.demo)
                        Text(store.t("practice", "modeChordDrill", fallback: "Chord Drill")).tag(TrainerStudioMode.chordDrill)
                        Text(store.t("practice", "modePatternDrill", fallback: "Pattern Drill")).tag(TrainerStudioMode.patternDrill)
                    }
                    .pickerStyle(.segmented)
                    .labelsHidden()
                    .fixedSize(horizontal: true, vertical: false)

                    Picker("Mode", selection: modeBinding) {
                        Text(store.t("practice", "modeDemo", fallback: "Demo")).tag(TrainerStudioMode.demo)
                        Text(store.t("practice", "modeChordDrill", fallback: "Chord Drill")).tag(TrainerStudioMode.chordDrill)
                        Text(store.t("practice", "modePatternDrill", fallback: "Pattern Drill")).tag(TrainerStudioMode.patternDrill)
                    }
                    .pickerStyle(.menu)
                    .frame(maxWidth: .infinity, alignment: .leading)
                }
            }
            .padding(.horizontal, TonusMetrics.spaceLG)
            .padding(.vertical, TonusMetrics.spaceSM)
            .background(store.palette.surfaceTint)

            Group {
                switch store.trainerMode {
                case .demo:
                    demoStudio
                case .chordDrill:
                    ChordDrillView(store: store)
                case .patternDrill:
                    PatternDrillView(store: store)
                }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
        }
    }

    private var demoInstrumentPicker: some View {
        Picker("Instrument", selection: Binding(
            get: { store.chordInstrument },
            set: { store.selectChordInstrument($0) }
        )) {
            Text(store.t("instruments", "guitarShort", fallback: "Guitar")).tag(TonusChordInstrumentKind.guitarStandard)
            Text(store.t("instruments", "ukeHighG", fallback: "Uke Hi-G")).tag(TonusChordInstrumentKind.ukuleleHighG)
            Text(store.t("instruments", "ukeLowG", fallback: "Uke Lo-G")).tag(TonusChordInstrumentKind.ukuleleLowG)
        }
        .pickerStyle(.segmented)
        .labelsHidden()
    }

    private var demoSingleChordPicker: some View {
        let flats = store.useFlatsForDisplay
        let activeChordSymbol = store.practiceChordDisplayLabel(
            rootPC: store.chordRootPC,
            quality: store.chordQuality,
            bassPC: store.chordSlashBassPC,
            capoFret: store.capoFret,
            flats: flats
        )
        return Button {
            showSingleChordPicker = true
        } label: {
            Label(activeChordSymbol, systemImage: "music.note")
                .font(.caption.weight(.bold))
                .padding(.horizontal, TonusMetrics.spaceSM)
                .padding(.vertical, TonusMetrics.spaceXS)
                .background(Capsule().fill(store.palette.accentSoft))
                .foregroundStyle(store.palette.accentBright)
        }
        .buttonStyle(.plain)
        .help(store.t("practice", "changeChordHelp", fallback: "Change practice chord"))
        .accessibilityLabel(String(format: store.t("practice", "activeChordA11y", fallback: "Active chord: %@. Click to change."), activeChordSymbol))
        .popover(isPresented: $showSingleChordPicker) {
            #if os(macOS)
            ChordSlotPickerPopover(
                title: store.t("practice", "practiceChordTitle", fallback: "Practice Chord"),
                rootPC: store.chordRootPC,
                quality: store.chordQuality,
                flats: flats,
                palette: store.palette,
                rootLabel: store.t("practice", "rootLabel", fallback: "Root"),
                qualityLabel: store.t("practice", "qualityLabel", fallback: "Quality"),
                removeLabel: store.t("practice", "removeLabel", fallback: "Remove"),
                doneLabel: store.t("practice", "doneLabel", fallback: "Done"),
                qualityTitleProvider: { store.chordQualityTitle(UInt8($0)) },
                onSelect: { r, q in
                    store.selectLibraryChord(rootPC: r, quality: q, bassPC: -1)
                    if store.trainerPlaying { store.pushTrainerConfig() }
                },
                onClose: {
                    showSingleChordPicker = false
                }
            )
            .frame(width: TonusMetrics.chordEditorPopoverWidth, height: TonusMetrics.chordEditorPopoverHeight)
            #else
            ScrollView {
                ChordSlotPickerPopover(
                    title: store.t("practice", "practiceChordTitle", fallback: "Practice Chord"),
                    rootPC: store.chordRootPC,
                    quality: store.chordQuality,
                    flats: flats,
                    palette: store.palette,
                    rootLabel: store.t("practice", "rootLabel", fallback: "Root"),
                    qualityLabel: store.t("practice", "qualityLabel", fallback: "Quality"),
                    removeLabel: store.t("practice", "removeLabel", fallback: "Remove"),
                    doneLabel: store.t("practice", "doneLabel", fallback: "Done"),
                    qualityTitleProvider: { store.chordQualityTitle(UInt8($0)) },
                    onSelect: { r, q in
                        store.selectLibraryChord(rootPC: r, quality: q, bassPC: -1)
                        if store.trainerPlaying { store.pushTrainerConfig() }
                    },
                    onClose: {
                        showSingleChordPicker = false
                    }
                )
            }
            .frame(maxWidth: .infinity, minHeight: TonusMetrics.chordEditorPopoverHeight)
            #endif
        }
    }

    private var demoProgressionToggle: some View {
        Toggle(store.t("practice", "progression", fallback: "Progression"), isOn: Binding(
            get: { store.useProgressionLoop },
            set: { val in
                if store.trainerPaused { store.stopTrainerPlayback() }
                store.useProgressionLoop = val
                store.setInspectedChordSlot(nil)
                if store.trainerPlaying { store.pushTrainerConfig() }
            }
        ))
        .tonusSwitchToggle(tint: store.uiTint, expands: false)
    }

    private var demoStudio: some View {
        let kindFiltered = store.libPatterns.filter { p in
            switch store.trainerPatternFilter {
            case "strum": p.category == 0
            case "pick": p.category == 1
            default: true
            }
        }
        let availableGenres = TonusChordText.patternGenres.filter { code, _ in
            code == -1 || kindFiltered.contains { Int($0.genre) == code }
        }
        let effectiveGenre = availableGenres.contains(where: { $0.0 == store.trainerGenreFilter })
            ? store.trainerGenreFilter
            : -1
        let filteredPatterns = kindFiltered.filter { p in
            effectiveGenre < 0 || Int(p.genre) == effectiveGenre
        }
        let strumTotal = store.libPatterns.filter { $0.category == 0 }.count
        let pickTotal = store.libPatterns.filter { $0.category == 1 }.count

        return GeometryReader { geo in
            let hasFingerRow = (store.activeLibPattern?.category == 1)
                || (store.activeLibPattern?.steps.contains(where: { $0.action == 5 }) == true)
            let upcomingCount = PracticeChordPreviews.upcomingIndices(count: store.trainerSlotDisplays().count, active: 0).count
            let demoChordsWidth = TonusMetrics.chordDiagramWidth
                + CGFloat(upcomingCount) * (PracticeChordPreviews.previewCardWidth + TonusMetrics.spaceMD)
            let demoStageMinWidth = 4 * TonusMetrics.spaceLG
                + demoChordsWidth
                + TonusMetrics.spaceXL
                + TonusMetrics.sidebarIdealWidth * 1.4
            let requiredPinHeight = TonusMetrics.practiceDemoPinMinHeight
                + (hasFingerRow ? TonusMetrics.practiceDemoFingerRowExtraHeight : 0)
                + (store.useProgressionLoop ? TonusMetrics.practiceDemoProgressionExtraHeight : 0)
            // Keep the stacked progression stage unpinned so the 62-pattern grid stays usable at 980-1180pt widths.
            let canPinStage = !dynamicTypeSize.isAccessibilitySize
                && dynamicTypeSize < .xxLarge
                && (store.activeLibPattern?.steps.count ?? 0) <= 8
                && geo.size.height >= requiredPinHeight
                && geo.size.width >= max(TonusMetrics.timelineWrapMinDetailWidth, demoStageMinWidth)
            // Dedicated subview isolates 60 Hz `trainerFrame.stringPulseQ8` updates from the 62-pattern grid.
            let stage = DemoStageCardView(
                store: store,
                instrumentPicker: AnyView(demoInstrumentPicker.fixedSize(horizontal: true, vertical: false)),
                progressionToggle: AnyView(demoProgressionToggle.fixedSize(horizontal: true, vertical: false)),
                keyStrip: AnyView(demoKeyStrip),
                singleChordPicker: AnyView(demoSingleChordPicker.fixedSize(horizontal: true, vertical: false)),
                progressionStrip: AnyView(demoProgressionStrip)
            )
            let filterBar = patternPickerFilterBar(
                availableGenres: availableGenres,
                effectiveGenre: effectiveGenre,
                strumTotal: strumTotal,
                pickTotal: pickTotal
            )
            let grid = patternPickerGrid(filteredPatterns)

            if canPinStage {
                VStack(spacing: TonusMetrics.spaceZero) {
                    HStack(spacing: TonusMetrics.spaceZero) {
                        stage
                        Spacer(minLength: TonusMetrics.spaceZero)
                    }
                    .padding(.horizontal, TonusMetrics.spaceLG)
                    .padding(.vertical, TonusMetrics.spaceSM)
                    .background(store.palette.surfaceTint)

                    HStack(spacing: TonusMetrics.spaceZero) {
                        filterBar
                        Spacer(minLength: TonusMetrics.spaceZero)
                    }
                    .padding(.horizontal, TonusMetrics.spaceLG)
                    .padding(.vertical, TonusMetrics.spaceSM)
                    .background(store.palette.surfaceTint)

                    ScrollView {
                        grid
                            .padding(.horizontal, TonusMetrics.spaceLG)
                            .padding(.vertical, TonusMetrics.spaceMD)
                            .frame(maxWidth: .infinity, alignment: .leading)
                    }
                    .tonusScrollEdgeEffect()
                }
                .frame(width: geo.size.width, height: geo.size.height, alignment: .top)
            } else {
                ScrollView {
                    VStack(alignment: .leading, spacing: TonusMetrics.spaceMD) {
                        stage
                        TonusCard(palette: store.palette) {
                            VStack(alignment: .leading, spacing: TonusMetrics.spaceMD) {
                                filterBar
                                grid
                            }
                            .padding(TonusMetrics.spaceMD)
                        }
                    }
                    .padding(TonusMetrics.spaceLG)
                    .frame(maxWidth: .infinity, alignment: .leading)
                }
                .tonusScrollEdgeEffect()
                .frame(width: geo.size.width, height: geo.size.height, alignment: .top)
            }
        }
    }

    private var demoKeyStrip: some View {
        ViewThatFits(in: .horizontal) {
            HStack(spacing: TonusMetrics.spaceXS) {
                Text(store.t("practice", "key", fallback: "Key"))
                    .font(.caption.weight(.semibold))
                    .foregroundStyle(.secondary)
                    .fixedSize(horizontal: true, vertical: false)
                ForEach(0..<12, id: \.self) { pc in
                    let active = Int(store.trainerKeyPC) == pc
                    Button {
                        store.trainerKeyPC = UInt8(pc)
                        if store.trainerPlaying { store.pushTrainerConfig() }
                    } label: {
                        Text(TonusChordText.rootName(UInt8(pc), flats: store.useFlatsForDisplay))
                            .font(.caption.weight(active ? .bold : .medium))
                            .frame(minWidth: TonusMetrics.rootChipMinWidth - TonusMetrics.spaceXS, minHeight: TonusMetrics.controlHeightMac - TonusMetrics.spaceXS)
                            .background(RoundedRectangle(cornerRadius: TonusMetrics.radiusXS, style: .continuous).fill(active ? store.palette.accent : Color.primary.opacity(TonusMetrics.opacitySubtle * 0.45)))
                            .foregroundStyle(active ? store.palette.accentContrast : .primary)
                    }
                    .buttonStyle(.plain)
                }
            }
            VStack(alignment: .leading, spacing: TonusMetrics.spaceXS) {
                Text(store.t("practice", "key", fallback: "Key"))
                    .font(.caption.weight(.semibold))
                    .foregroundStyle(.secondary)
                LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: TonusMetrics.spaceXS), count: 6), spacing: TonusMetrics.spaceXS) {
                    ForEach(0..<12, id: \.self) { pc in
                        let active = Int(store.trainerKeyPC) == pc
                        Button {
                            store.trainerKeyPC = UInt8(pc)
                            if store.trainerPlaying { store.pushTrainerConfig() }
                        } label: {
                            Text(TonusChordText.rootName(UInt8(pc), flats: store.useFlatsForDisplay))
                                .font(.caption.weight(active ? .bold : .medium))
                                .frame(maxWidth: .infinity, minHeight: TonusMetrics.controlHeightMac - TonusMetrics.spaceXS)
                                .background(RoundedRectangle(cornerRadius: TonusMetrics.radiusXS, style: .continuous).fill(active ? store.palette.accent : Color.primary.opacity(TonusMetrics.opacitySubtle * 0.45)))
                                .foregroundStyle(active ? store.palette.accentContrast : .primary)
                        }
                        .buttonStyle(.plain)
                    }
                }
            }
        }
    }

    @ViewBuilder
    private var demoProgressionStrip: some View {
        let activeProg = store.progressions.first(where: { $0.id == store.selectedProgressionId })
        if dynamicTypeSize.isAccessibilitySize || adaptive.sizeClass <= .compact {
            // Compact/AX XL: show full active progression name inside a clean menu pill (zero clipped "(Ball" peeks).
            Menu {
                ForEach(store.progressions) { prog in
                    Button {
                        selectProgression(prog)
                    } label: {
                        if prog.id == store.selectedProgressionId {
                            Label(store.progressionDisplayName(prog), systemImage: "checkmark")
                        } else {
                            Text(store.progressionDisplayName(prog))
                        }
                    }
                }
            } label: {
                HStack(spacing: TonusMetrics.spaceSM) {
                    Image(systemName: "list.bullet")
                        .font(.caption.weight(.semibold))
                        .foregroundStyle(store.palette.accentBright)
                    Text(activeProg.map { store.progressionDisplayName($0) } ?? store.t("practice", "progressionsLabel", fallback: "Progressions"))
                        .font(.caption.weight(.semibold))
                        .foregroundStyle(.primary)
                        .multilineTextAlignment(.leading)
                        .fixedSize(horizontal: false, vertical: true)
                    Spacer(minLength: TonusMetrics.spaceXS)
                    Image(systemName: "chevron.up.chevron.down")
                        .font(.caption2.weight(.semibold))
                        .foregroundStyle(.secondary)
                }
                .padding(.horizontal, TonusMetrics.spaceMD)
                .padding(.vertical, TonusMetrics.spaceXS)
                .frame(minHeight: TonusMetrics.controlHeightMac)
                .background(
                    RoundedRectangle(cornerRadius: TonusMetrics.radiusSM, style: .continuous)
                        .fill(store.palette.accentSoft)
                )
                .overlay(
                    RoundedRectangle(cornerRadius: TonusMetrics.radiusSM, style: .continuous)
                        .strokeBorder(store.palette.accentBright.opacity(TonusMetrics.opacitySoft), lineWidth: TonusMetrics.hairline)
                )
                .contentShape(RoundedRectangle(cornerRadius: TonusMetrics.radiusSM, style: .continuous))
                .frame(maxWidth: .infinity, alignment: .leading)
            }
            .menuStyle(.borderlessButton)
            .help(store.t("practice", "progressionsLabel", fallback: "Progressions"))
            .accessibilityLabel(store.t("practice", "progressionsLabel", fallback: "Progressions"))
            .accessibilityValue(activeProg.map { store.progressionDisplayName($0) } ?? "")
        } else {
            HStack(spacing: TonusMetrics.spaceSM) {
                ScrollViewReader { proxy in
                    ScrollView(.horizontal, showsIndicators: false) {
                        HStack(spacing: TonusMetrics.spaceXS) {
                            ForEach(store.progressions) { prog in
                                let active = prog.id == store.selectedProgressionId
                                Button {
                                    selectProgression(prog)
                                } label: {
                                    Text(store.progressionDisplayName(prog))
                                        .font(.caption.weight(active ? .bold : .medium))
                                        .lineLimit(1)
                                        .padding(.horizontal, TonusMetrics.spaceSM)
                                        .padding(.vertical, TonusMetrics.spaceXS)
                                        .background(Capsule().fill(active ? store.palette.accent : Color.primary.opacity(TonusMetrics.opacitySubtle * 0.5)))
                                        .foregroundStyle(active ? store.palette.accentContrast : .primary)
                                }
                                .buttonStyle(.plain)
                                .id(prog.id)
                            }
                        }
                        .padding(.horizontal, TonusMetrics.spaceXXS)
                    }
                    .tonusHorizontalScrollFade(fadeWidth: TonusMetrics.spaceXL)
                    .onAppear {
                        proxy.scrollTo(store.selectedProgressionId, anchor: .center)
                    }
                    .onChange(of: store.selectedProgressionId) { _, newId in
                        proxy.scrollTo(newId, anchor: .center)
                    }
                }

                Menu {
                    ForEach(store.progressions) { prog in
                        Button {
                            selectProgression(prog)
                        } label: {
                            if prog.id == store.selectedProgressionId {
                                Label(store.progressionDisplayName(prog), systemImage: "checkmark")
                            } else {
                                Text(store.progressionDisplayName(prog))
                            }
                        }
                    }
                } label: {
                    Image(systemName: "list.bullet")
                        .font(.caption.weight(.semibold))
                        .foregroundStyle(.secondary)
                        .frame(width: TonusMetrics.mixIconBtnSize, height: TonusMetrics.mixIconBtnSize)
                        .contentShape(Rectangle())
                }
                .menuStyle(.borderlessButton)
                .fixedSize(horizontal: true, vertical: false)
                .help(store.t("practice", "progressionsLabel", fallback: "Progressions"))
                .accessibilityLabel(store.t("practice", "progressionsLabel", fallback: "Progressions"))
            }
        }
    }

    private func selectProgression(_ prog: ProgressionDefModel) {
        if store.trainerPaused { store.stopTrainerPlayback() }
        store.selectedProgressionId = prog.id
        store.setInspectedChordSlot(nil)
        store.trainerBpm = Double(prog.defaultBpm)
        if let idx = store.libPatterns.firstIndex(where: { $0.id == prog.suggestedPatternId }) {
            store.selectedPatternIndex = idx
        }
        if store.trainerPlaying { store.pushTrainerConfig() }
    }

    private func patternPickerFilterBar(
        availableGenres: [(Int, String)],
        effectiveGenre: Int,
        strumTotal: Int,
        pickTotal: Int
    ) -> some View {
        let kindBinding = Binding(
            get: { store.trainerPatternFilter },
            set: { next in
                store.trainerPatternFilter = next
                store.trainerGenreFilter = -1
            }
        )
        let kindPicker = ViewThatFits(in: .horizontal) {
            Picker("Filter", selection: kindBinding) {
                Text(verbatim: "\(store.t("rhythms", "all", fallback: "All")) (\(store.libPatterns.count))")
                    .monospacedDigit()
                    .tag("all")
                Text(verbatim: "\(store.t("rhythms", "strum", fallback: "Strum")) (\(strumTotal))")
                    .monospacedDigit()
                    .tag("strum")
                Text(verbatim: "\(store.t("rhythms", "pick", fallback: "Pick")) (\(pickTotal))")
                    .monospacedDigit()
                    .tag("pick")
            }
            .pickerStyle(.segmented)
            .labelsHidden()
            .fixedSize(horizontal: true, vertical: false)

            Picker("Filter", selection: kindBinding) {
                Text(verbatim: "\(store.t("rhythms", "all", fallback: "All")) (\(store.libPatterns.count))")
                    .monospacedDigit()
                    .tag("all")
                Text(verbatim: "\(store.t("rhythms", "strum", fallback: "Strum")) (\(strumTotal))")
                    .monospacedDigit()
                    .tag("strum")
                Text(verbatim: "\(store.t("rhythms", "pick", fallback: "Pick")) (\(pickTotal))")
                    .monospacedDigit()
                    .tag("pick")
            }
            .pickerStyle(.menu)
        }

        let genreStrip = ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: TonusMetrics.spaceXS) {
                ForEach(availableGenres, id: \.0) { code, _ in
                    let active = effectiveGenre == code
                    Button {
                        store.trainerGenreFilter = code
                    } label: {
                        Text(store.genreFilterTitle(code))
                            .font(.caption.weight(active ? .bold : .medium))
                            .lineLimit(1)
                            .padding(.horizontal, TonusMetrics.spaceSM)
                            .padding(.vertical, TonusMetrics.spaceXS)
                            .background(Capsule().fill(active ? store.palette.accent : Color.primary.opacity(TonusMetrics.opacitySubtle * 0.45)))
                            .foregroundStyle(active ? store.palette.accentContrast : .primary)
                    }
                    .buttonStyle(.plain)
                }
            }
            .padding(.horizontal, TonusMetrics.spaceXXS)
        }
        .tonusHorizontalScrollFade()

        return ViewThatFits(in: .horizontal) {
            HStack(spacing: TonusMetrics.spaceMD) {
                kindPicker
                    .fixedSize(horizontal: true, vertical: false)
                genreStrip
                    .frame(minWidth: TonusMetrics.sidebarMinWidth, maxWidth: .infinity, alignment: .leading)
            }
            VStack(alignment: .leading, spacing: TonusMetrics.spaceSM) {
                kindPicker
                genreStrip
                    .frame(maxWidth: .infinity, alignment: .leading)
            }
        }
    }

    private func patternPickerGrid(_ filtered: [TonusPatternDef]) -> some View {
        LazyVGrid(
            columns: [GridItem(.adaptive(minimum: TonusMetrics.chordCardMinWidth), spacing: TonusMetrics.spaceSM)],
            spacing: TonusMetrics.spaceSM
        ) {
            ForEach(filtered) { p in
                let active = Int(p.index) == store.selectedPatternIndex
                let bestBpm = Int((store.trainerProgress.patternBestBpm[p.id] ?? 0).rounded())
                Button {
                    store.selectPattern(p)
                } label: {
                    HStack {
                        VStack(alignment: .leading, spacing: TonusMetrics.spaceXXS) {
                            Text(store.patternDisplayTitle(p))
                                .font(.subheadline.weight(active ? .bold : .medium))
                                .lineLimit(1)
                            Text(verbatim: "\(p.timeSigNum)/\(p.timeSigDen) · \(p.defaultBpm) BPM · \(store.difficultyLabel(p.difficulty))")
                                .font(.caption2.monospacedDigit())
                                .foregroundStyle(.secondary)
                                .lineLimit(1)
                            HStack(spacing: TonusMetrics.spaceXS) {
                                Text(store.genreTitle(p.genre))
                                    .font(.caption2)
                                    .foregroundStyle(active ? store.palette.accentBright : .secondary)
                                    .lineLimit(1)
                                if bestBpm > 0 {
                                    Text(verbatim: "· \(store.t("practice", "bestBpm", fallback: "Best")) \(bestBpm)")
                                        .font(.caption2.weight(.semibold).monospacedDigit())
                                        .foregroundStyle(store.palette.accentBright)
                                        .lineLimit(1)
                                }
                            }
                        }
                        Spacer()
                        if active {
                            Image(systemName: "waveform")
                                .foregroundStyle(store.palette.accentBright)
                        }
                    }
                    .padding(TonusMetrics.spaceSM)
                    .background(RoundedRectangle(cornerRadius: TonusMetrics.radiusSM, style: .continuous).fill(active ? store.palette.accent.opacity(TonusMetrics.opacitySoft) : Color.primary.opacity(TonusMetrics.opacitySubtle * 0.4)))
                    .overlay(RoundedRectangle(cornerRadius: TonusMetrics.radiusSM, style: .continuous).strokeBorder(active ? store.palette.accentBright : .clear, lineWidth: TonusMetrics.strokeThin))
                }
                .buttonStyle(.plain)
            }
        }
    }
}

/// Isolated stage card view so 60 Hz `store.trainerFrame.stringPulseQ8` changes never re-filter
/// or re-evaluate the 62-pattern picker grid in `RhythmsView`.
private struct DemoStageCardView: View {
    let store: TonusStore
    let instrumentPicker: AnyView
    let progressionToggle: AnyView
    let keyStrip: AnyView
    let singleChordPicker: AnyView
    let progressionStrip: AnyView

    var body: some View {
        let slots = store.trainerSlotDisplays()
        let pausedIdx = slots.isEmpty ? 0 : (store.trainerPlaying ? (store.trainerFrame.activeChordSlot % slots.count) : 0)
        let displayIdx = TonusChordText.demoDisplaySlotIndex(
            slotCount: slots.count,
            playing: store.trainerPlaying,
            paused: store.trainerPaused,
            activeChordSlot: store.trainerFrame.activeChordSlot,
            inspectedChordSlot: store.inspectedChordSlot
        )
        let showPausedBadge = store.trainerPlaying
            && store.trainerPaused
            && store.inspectedChordSlot.map({ $0 >= 0 && $0 < slots.count && $0 != pausedIdx }) == true
        let upcomingAnchor = store.trainerPlaying ? pausedIdx : displayIdx
        let upcoming = PracticeChordPreviews.upcomingIndices(count: slots.count, active: upcomingAnchor)
        let activeSlot = slots.indices.contains(displayIdx) ? slots[displayIdx] : nil
        let pattern = store.activeLibPattern
        let pulseCount = max(4, store.chordInstrument.openMidis.count)
        let pulses: [Float] = store.trainerPaused
            ? Array(repeating: 0, count: pulseCount)
            : (0..<pulseCount).map { store.trainerFrame.pulse(for: $0) }
        let singleCapo = store.useProgressionLoop ? UInt8(0) : store.capoFret

        let activeChordBlock: AnyView? = activeSlot.map { active in
            AnyView(
                VStack(alignment: .leading, spacing: TonusMetrics.spaceXXS) {
                    HStack(alignment: .firstTextBaseline, spacing: TonusMetrics.spaceXS) {
                        let titleText = (!store.useProgressionLoop && singleCapo > 0)
                            ? store.practiceChordDisplayLabel(
                                rootPC: active.voicing.rootPC,
                                quality: active.voicing.quality,
                                bassPC: active.voicing.bassPC,
                                capoFret: singleCapo,
                                flats: store.useFlatsForDisplay
                            )
                            : active.symbol
                        Text(titleText)
                            .font(.title2.weight(.bold))
                            .foregroundStyle(store.palette.accentBright)
                            .lineLimit(1)
                        if !active.roman.isEmpty {
                            Text(active.roman)
                                .font(.subheadline.weight(.semibold))
                                .foregroundStyle(.secondary)
                        }
                    }
                    if showPausedBadge && slots.indices.contains(pausedIdx) {
                        Text(TonusChordText.demoPreviewBadgeText(
                            previewSymbol: active.symbol,
                            pausedSymbol: slots[pausedIdx].symbol,
                            format: store.t("practice", "previewingFormat", fallback: "Previewing %@ · Paused at %@")
                        ))
                        .font(.caption.weight(.semibold))
                        .padding(.horizontal, TonusMetrics.spaceSM)
                        .padding(.vertical, TonusMetrics.spaceXXS)
                        .background(Capsule().fill(store.palette.accentSoft))
                        .foregroundStyle(store.palette.accentBright)
                        .lineLimit(1)
                    }
                    FretboardDiagramView(
                        voicing: active.voicing,
                        palette: store.palette,
                        displayMode: store.chordDisplayMode,
                        leftHanded: store.leftHanded,
                        capoFret: Int(singleCapo),
                        compact: true,
                        stringPulses: pulses,
                        pluckLabelFormat: store.t("chords", "pluckStringA11y", fallback: "Pluck string %d"),
                        onPluckString: { idx in
                            store.pluckDiagramString(
                                voicing: active.voicing,
                                stringIndex: idx,
                                capoOffset: Int32(singleCapo),
                                openMidisOverride: store.useProgressionLoop ? nil : store.selectedPracticeCapoOpenMidis
                            )
                        }
                    )
                }
            )
        }

        let previews = PracticeChordPreviews(
            store: store,
            slots: slots,
            upcoming: upcoming,
            inspectedSlotIndex: (showPausedBadge || (!store.trainerPlaying && store.inspectedChordSlot != nil)) ? displayIdx : nil,
            pausedSlotIndex: showPausedBadge ? pausedIdx : nil,
            onSelectSlot: { idx in
                store.previewTrainerChordSlot(idx, slot: slots[idx], capoFret: singleCapo)
            }
        )
        let stageChords = ViewThatFits(in: .horizontal) {
            HStack(alignment: .bottom, spacing: TonusMetrics.spaceMD) {
                if let activeChordBlock { activeChordBlock }
                if !upcoming.isEmpty { previews }
            }
            VStack(spacing: TonusMetrics.spaceMD) {
                if let activeChordBlock { activeChordBlock }
                if !upcoming.isEmpty { previews }
            }
        }

        let stageControls = VStack(alignment: .leading, spacing: TonusMetrics.spaceSM) {
            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: TonusMetrics.spaceXS) {
                    ForEach(Array(slots.enumerated()), id: \.element.id) { idx, s in
                        let lit = idx == displayIdx
                        let isPausedHeld = showPausedBadge && idx == pausedIdx
                        Button {
                            store.previewTrainerChordSlot(idx, slot: s, capoFret: singleCapo)
                        } label: {
                            Text(s.symbol)
                                .font(.subheadline.weight(lit ? .bold : .medium))
                                .padding(.horizontal, TonusMetrics.spaceSM)
                                .padding(.vertical, TonusMetrics.spaceXS)
                                #if os(iOS)
                                .frame(minWidth: TonusMetrics.touchMin, minHeight: TonusMetrics.touchMin)
                                #else
                                .frame(minHeight: TonusMetrics.controlHeightMac)
                                #endif
                                .background(RoundedRectangle(cornerRadius: TonusMetrics.radiusXS, style: .continuous).fill(lit ? store.palette.accent : Color.primary.opacity(TonusMetrics.opacitySubtle * 0.45)))
                                .overlay(RoundedRectangle(cornerRadius: TonusMetrics.radiusXS, style: .continuous).strokeBorder(isPausedHeld ? store.palette.accentBright : Color.clear, lineWidth: TonusMetrics.strokeMed))
                                .foregroundStyle(lit ? store.palette.accentContrast : .primary)
                                .contentShape(RoundedRectangle(cornerRadius: TonusMetrics.radiusXS, style: .continuous))
                        }
                        .buttonStyle(.plain)
                        .accessibilityLabel(isPausedHeld ? "\(s.symbol), \(store.t("practice", "pause", fallback: "Pause"))" : s.symbol)
                        .accessibilityHint(store.t("chords", "tapToHear", fallback: "Tap to hear"))
                        .accessibilityAddTraits(lit ? .isSelected : [])
                    }
                }
            }
            .tonusHorizontalScrollFade()

            let primaryLabel = store.trainerPlaying
                ? (store.trainerPaused ? store.t("practice", "resume", fallback: "Resume") : store.t("practice", "pause", fallback: "Pause"))
                : store.t("practice", "play", fallback: "Play")
            let primaryIcon = (store.trainerPlaying && !store.trainerPaused) ? "pause.fill" : "play.fill"
            let playBtn = Button {
                store.toggleTrainerPlayback()
            } label: {
                Label(primaryLabel, systemImage: primaryIcon)
                    .foregroundStyle(store.palette.accentContrast)
                    .lineLimit(1)
            }
            .tonusSolidProminentButtonStyle(
                fill: store.usesSystemAccent ? Color.accentColor : store.palette.accent,
                foreground: store.palette.accentContrast
            )
            .help(store.t("practice", "playPauseHelp", fallback: "Play, pause, or resume practice loop (Space)"))

            let stopBtn: AnyView? = store.trainerPlaying ? AnyView(
                Button {
                    store.stopTrainerPlayback()
                } label: {
                    Label(store.t("practice", "stop", fallback: "Stop"), systemImage: "stop.fill")
                        .lineLimit(1)
                }
                .buttonStyle(.bordered)
                .tint(store.palette.flatIndicator)
                .help(store.t("practice", "stop", fallback: "Stop"))
            ) : nil

            let bpmCtrl = Stepper(value: Binding(
                get: { Int(store.trainerBpm.rounded()) },
                set: { v in
                    store.trainerBpm = Double(v)
                    if store.trainerPlaying { store.pushTrainerConfig() }
                }
            ), in: 40...220) {
                Text(verbatim: "\(Int(store.trainerBpm.rounded())) BPM")
                    .font(.subheadline.weight(.semibold).monospacedDigit())
                    .lineLimit(1)
                    .frame(minWidth: TonusMetrics.bpmReadoutMinWidth, alignment: .leading)
            }
            .fixedSize(horizontal: true, vertical: false)

            ViewThatFits(in: .horizontal) {
                HStack(spacing: TonusMetrics.spaceSM) {
                    playBtn
                    if let stopBtn { stopBtn }
                    bpmCtrl
                    Spacer(minLength: TonusMetrics.spaceZero)
                }
                VStack(alignment: .leading, spacing: TonusMetrics.spaceSM) {
                    HStack(spacing: TonusMetrics.spaceSM) {
                        playBtn
                        if let stopBtn { stopBtn }
                    }
                    bpmCtrl
                }
            }
        }

        TonusCard(palette: store.palette) {
            VStack(alignment: .leading, spacing: TonusMetrics.spaceSM) {
                ViewThatFits(in: .horizontal) {
                    HStack(spacing: TonusMetrics.spaceMD) {
                        instrumentPicker
                        progressionToggle
                        if store.useProgressionLoop {
                            keyStrip.fixedSize(horizontal: true, vertical: false)
                        } else {
                            singleChordPicker
                        }
                        Spacer(minLength: TonusMetrics.spaceZero)
                    }
                    VStack(alignment: .leading, spacing: TonusMetrics.spaceSM) {
                        HStack(spacing: TonusMetrics.spaceMD) {
                            instrumentPicker
                            Spacer(minLength: TonusMetrics.spaceSM)
                            progressionToggle
                        }
                        if store.useProgressionLoop {
                            keyStrip
                        } else {
                            singleChordPicker
                        }
                    }
                    VStack(alignment: .leading, spacing: TonusMetrics.spaceSM) {
                        instrumentPicker
                        progressionToggle
                        if store.useProgressionLoop {
                            keyStrip
                        } else {
                            singleChordPicker
                        }
                    }
                }

                if store.useProgressionLoop {
                    progressionStrip
                }

                ViewThatFits(in: .horizontal) {
                    HStack(alignment: .center, spacing: TonusMetrics.spaceXL) {
                        stageChords
                        stageControls
                            .frame(minWidth: TonusMetrics.sidebarIdealWidth * 1.4, maxWidth: .infinity, alignment: .leading)
                    }
                    VStack(alignment: .leading, spacing: TonusMetrics.spaceSM) {
                        stageChords
                            .frame(maxWidth: .infinity, alignment: .center)
                        stageControls
                            .frame(maxWidth: .infinity, alignment: .leading)
                    }
                }

                PracticeMixBar(store: store)

                if let pattern {
                    VStack(alignment: .leading, spacing: TonusMetrics.spaceXS) {
                        ViewThatFits(in: .horizontal) {
                            HStack {
                                Text(store.patternDisplayTitle(pattern))
                                    .font(.headline)
                                    .lineLimit(1)
                                Spacer()
                                Text(verbatim: "\(pattern.timeSigNum)/\(pattern.timeSigDen) · \(store.genreTitle(pattern.genre)) · \(store.t("practice", "bar", fallback: "Bar")) \(store.trainerFrame.practiceBar + 1)")
                                    .font(.caption.monospacedDigit())
                                    .foregroundStyle(.secondary)
                                    .lineLimit(1)
                            }
                            VStack(alignment: .leading, spacing: TonusMetrics.spaceXXS) {
                                Text(store.patternDisplayTitle(pattern))
                                    .font(.headline)
                                Text(verbatim: "\(pattern.timeSigNum)/\(pattern.timeSigDen) · \(store.genreTitle(pattern.genre)) · \(store.t("practice", "bar", fallback: "Bar")) \(store.trainerFrame.practiceBar + 1)")
                                    .font(.caption.monospacedDigit())
                                    .foregroundStyle(.secondary)
                            }
                            .frame(maxWidth: .infinity, alignment: .leading)
                        }
                        RightHandTimelineView(
                            pattern: pattern,
                            activeStep: store.trainerPlaying ? store.trainerFrame.activeStep : -1,
                            isUkulele: store.chordInstrument.isUkulele,
                            palette: store.palette,
                            showLegend: true,
                            roleLabels: RightHandTimelineView.TimelineRoleLabels(
                                accent: store.t("practice", "timelineAccent", fallback: "Accent"),
                                bass: store.t("practice", "timelineBass", fallback: "Bass"),
                                treble: store.t("practice", "timelineTreble", fallback: "Treble"),
                                pinch: store.t("practice", "timelinePinch", fallback: "Pinch"),
                                pluck: store.t("practice", "timelinePluck", fallback: "Pluck"),
                                hold: store.t("practice", "timelineRest", fallback: "Rest"),
                                mute: store.t("practice", "timelineMute", fallback: "Mute"),
                                roll: store.t("practice", "timelineArp", fallback: "Tie"),
                                down: store.t("rhythms", "down", fallback: "Down"),
                                up: store.t("rhythms", "up", fallback: "Up"),
                                swingBadgeFormat: store.t("practice", "swingBadge", fallback: "Swing %d%%")
                            )
                        )
                    }
                }
            }
            .padding(.horizontal, TonusMetrics.spaceLG)
            .padding(.vertical, TonusMetrics.spaceMD)
        }
    }
}
