import SwiftUI
import TonusCore

/// Complete Left-Hand Chord Library for Guitar (6-str) and Ukulele (4-str High-G & Low-G).
/// Supports all 12 roots × 13 qualities + slash chords, voicing style switcher, finger/interval
/// display toggle, capo stepper, tap-any-string plucking, and deep-link to Practice Studio.
public struct ChordsView: View {
    let store: TonusStore
    @Environment(\.dynamicTypeSize) private var dynamicTypeSize
    @State private var isSearchPresented = false

    public init(store: TonusStore) {
        self.store = store
    }

    private var flats: Bool { store.useFlatsForDisplay }

    private var isShowingCapoHero: Bool {
        store.selectedCapoHeroVoicing != nil
    }

    private var selectedVoicing: TonusLibraryChordInfo? {
        guard !chordCatalogItems.isEmpty else { return nil }
        return store.activeHeroVoicing
    }

    private var trimmedSearch: String {
        store.chordSearchQuery.trimmingCharacters(in: .whitespacesAndNewlines)
    }

    private var chordCatalogItems: [(rootPC: UInt8, quality: UInt8, bassPC: Int8, symbol: String, voicing: TonusLibraryChordInfo)] {
        let inst = store.chordInstrument
        if !trimmedSearch.isEmpty {
            let matches = TonusChordText.parseChordQuery(trimmedSearch)
            return matches.compactMap { m in
                guard let v = TonusTheoryAPI.queryChords(instrument: inst, rootPC: m.rootPC, quality: m.quality, bassPC: m.bassPC, maxOut: 1).first else {
                    return nil
                }
                return (m.rootPC, m.quality, m.bassPC, TonusChordText.chordSymbol(rootPC: m.rootPC, quality: m.quality, bassPC: m.bassPC, flats: flats), v)
            }
        }
        if store.chordLibCategory == .starred {
            return store.starredChordItems().map { ($0.rootPC, $0.quality, $0.bassPC, $0.symbol, $0.voicing) }
        }
        if store.chordLibCategory == .slash {
            let r = store.chordRootPC
            return TonusChordText.slashDegrees.compactMap { deg in
                let bass = Int8((r + deg.bassOffset) % 12)
                guard let v = TonusTheoryAPI.queryChords(instrument: inst, rootPC: r, quality: deg.quality, bassPC: bass, maxOut: 1).first else {
                    return nil
                }
                return (r, deg.quality, bass, TonusChordText.chordSymbol(rootPC: r, quality: deg.quality, bassPC: bass, flats: flats), v)
            }
        }
        return store.chordLibCategory.qualities.compactMap { q in
            guard let v = TonusTheoryAPI.queryChords(instrument: inst, rootPC: store.chordRootPC, quality: q, bassPC: -1, maxOut: 1).first else {
                return nil
            }
            return (store.chordRootPC, q, -1, TonusChordText.chordSymbol(rootPC: store.chordRootPC, quality: q, flats: flats), v)
        }
    }

    public var body: some View {
        VStack(spacing: TonusMetrics.spaceZero) {
            HStack(spacing: TonusMetrics.spaceZero) {
                VStack(alignment: .leading, spacing: TonusMetrics.spaceMD) {
                    topControls
                    if trimmedSearch.isEmpty && store.chordLibCategory != .starred {
                        rootStrip
                    }
                }
                Spacer(minLength: TonusMetrics.spaceZero)
            }
            .padding(.horizontal, TonusMetrics.spaceLG)
            .padding(.vertical, TonusMetrics.spaceMD)
            .background(store.palette.surfaceTint)

            GeometryReader { geo in
                let canPinHero = selectedVoicing != nil
                    && !dynamicTypeSize.isAccessibilitySize
                    && store.activeChordVoicings.count <= 4
                    && geo.size.height >= TonusMetrics.chordsHeroPinMinHeight
                    && geo.size.width >= TonusMetrics.chordsHeroInlineMinWidth

                if canPinHero, let voicing = selectedVoicing {
                    VStack(spacing: TonusMetrics.spaceZero) {
                        HStack(spacing: TonusMetrics.spaceZero) {
                            heroCard(voicing: voicing)
                            Spacer(minLength: TonusMetrics.spaceZero)
                        }
                        .padding(.horizontal, TonusMetrics.spaceLG)
                        .padding(.vertical, TonusMetrics.spaceMD)
                        .background(store.palette.surfaceTint)

                        ScrollView {
                            VStack(alignment: .leading, spacing: TonusMetrics.spaceLG) {
                                chordGrid
                                if store.capoFret > 0 && !store.solvedVoicings.isEmpty {
                                    capoVoicingsPanel
                                }
                            }
                            .padding(TonusMetrics.spaceLG)
                            .frame(maxWidth: .infinity, alignment: .leading)
                        }
                        .tonusScrollEdgeEffect()
                    }
                    .frame(width: geo.size.width, height: geo.size.height, alignment: .top)
                } else {
                    ScrollView {
                        VStack(alignment: .leading, spacing: TonusMetrics.spaceLG) {
                            if let voicing = selectedVoicing {
                                heroCard(voicing: voicing)
                            }
                            chordGrid
                            if store.capoFret > 0 && !store.solvedVoicings.isEmpty {
                                capoVoicingsPanel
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
        #if os(macOS)
        .searchable(
            text: Binding(
                get: { store.chordSearchQuery },
                set: { query in
                    store.chordSearchQuery = query
                    if let first = TonusChordText.parseChordQuery(query).first,
                       !TonusTheoryAPI.queryChords(instrument: store.chordInstrument, rootPC: first.rootPC, quality: first.quality, bassPC: first.bassPC, maxOut: 1).isEmpty {
                        store.selectLibraryChord(rootPC: first.rootPC, quality: first.quality, bassPC: first.bassPC)
                    }
                }
            ),
            isPresented: $isSearchPresented,
            placement: .toolbar,
            prompt: Text(store.t("chords", "searchPlaceholder", fallback: "Search (e.g. F#m7, Cm)"))
        )
        #else
        .searchable(
            text: Binding(
                get: { store.chordSearchQuery },
                set: { query in
                    store.chordSearchQuery = query
                    if let first = TonusChordText.parseChordQuery(query).first,
                       !TonusTheoryAPI.queryChords(instrument: store.chordInstrument, rootPC: first.rootPC, quality: first.quality, bassPC: first.bassPC, maxOut: 1).isEmpty {
                        store.selectLibraryChord(rootPC: first.rootPC, quality: first.quality, bassPC: first.bassPC)
                    }
                }
            ),
            isPresented: $isSearchPresented,
            placement: .automatic,
            prompt: Text(store.t("chords", "searchPlaceholder", fallback: "Search (e.g. F#m7, Cm)"))
        )
        #endif
        .focusable()
        .focusEffectDisabled()
        .onChange(of: isSearchPresented) { _, presented in
            store.isChordSearchFocused = presented
        }
        .onKeyPress(.escape) {
            if isSearchPresented {
                store.chordSearchQuery = ""
                isSearchPresented = false
                return .handled
            }
            store.stopChordAudition()
            return .handled
        }
        .onDisappear {
            store.isChordSearchFocused = false
            store.stopChordAudition()
        }
    }

    private var instrumentPicker: some View {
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

    private var capoStepper: some View {
        Stepper(value: Binding(
            get: { Int(store.capoFret) },
            set: { val in
                store.setCapoFret(UInt8(val))
            }
        ), in: 0...12) {
            Text(verbatim: "\(store.t("chords", "capo", fallback: "Capo")) \(store.capoFret)")
                .font(.subheadline.weight(.semibold).monospacedDigit())
        }
    }

    private var categoryPicker: some View {
        Picker(store.t("chords", "category", fallback: "Category"), selection: Binding(
            get: { store.chordLibCategory },
            set: { cat in
                store.chordLibCategory = cat
                store.chordSearchQuery = ""
                if cat == .slash {
                    store.selectChordRoot(store.chordRootPC)
                } else if cat == .starred {
                    if let first = store.starredChordItems().first {
                        store.selectLibraryChord(rootPC: first.rootPC, quality: first.quality, bassPC: first.bassPC)
                    }
                } else if !cat.qualities.contains(store.chordQuality) || store.chordSlashBassPC >= 0 {
                    store.selectLibraryChord(rootPC: store.chordRootPC, quality: cat.qualities.first ?? 0, bassPC: -1)
                }
            }
        )) {
            Text(store.t("chords", "all", fallback: "All")).tag(ChordLibraryCategory.all)
            Text(store.t("chords", "triads", fallback: "Triads")).tag(ChordLibraryCategory.triads)
            Text(store.t("chords", "seventh", fallback: "7th")).tag(ChordLibraryCategory.seventh)
            Text(store.t("chords", "susColor", fallback: "Color")).tag(ChordLibraryCategory.susColor)
            Text(store.t("chords", "slash", fallback: "Slash")).tag(ChordLibraryCategory.slash)
            Text(verbatim: "★ \(store.t("chords", "starredShort", fallback: "Starred")) (\(store.starredChords.count))")
                .monospacedDigit()
                .tag(ChordLibraryCategory.starred)
        }
        .pickerStyle(.menu)
        .labelsHidden()
        .frame(minWidth: TonusMetrics.chordCategoryMenuWidth)
    }

    private var topControls: some View {
        ViewThatFits(in: .horizontal) {
            HStack(spacing: TonusMetrics.spaceMD) {
                instrumentPicker
                    .fixedSize(horizontal: true, vertical: false)
                categoryPicker
                    .fixedSize(horizontal: true, vertical: false)
                Spacer(minLength: TonusMetrics.spaceSM)
                capoStepper
                    .fixedSize(horizontal: true, vertical: false)
            }
            VStack(alignment: .leading, spacing: TonusMetrics.spaceSM) {
                instrumentPicker
                HStack(spacing: TonusMetrics.spaceMD) {
                    categoryPicker
                    Spacer(minLength: TonusMetrics.spaceSM)
                    capoStepper
                }
            }
            VStack(alignment: .leading, spacing: TonusMetrics.spaceSM) {
                instrumentPicker
                categoryPicker
                capoStepper
            }
            .frame(maxWidth: .infinity, alignment: .leading)
        }
    }

    private var rootStrip: some View {
        ViewThatFits(in: .horizontal) {
            HStack(spacing: TonusMetrics.spaceXS) {
                ForEach(0..<12, id: \.self) { pc in
                    rootChip(pc: pc)
                        .frame(minWidth: TonusMetrics.rootChipMinWidth)
                }
            }
            .frame(maxWidth: .infinity)

            LazyVGrid(
                columns: Array(
                    repeating: GridItem(.flexible(), spacing: TonusMetrics.spaceXS),
                    count: dynamicTypeSize.isAccessibilitySize ? 4 : 6
                ),
                spacing: TonusMetrics.spaceXS
            ) {
                ForEach(0..<12, id: \.self) { pc in
                    rootChip(pc: pc)
                }
            }
            .frame(maxWidth: .infinity)
        }
    }

    private func rootChip(pc: Int) -> some View {
        let active = Int(store.chordRootPC) == pc
        return Button {
            store.selectChordRoot(UInt8(pc))
        } label: {
            Text(TonusChordText.rootName(UInt8(pc), flats: flats))
                .font(.subheadline.weight(active ? .bold : .medium))
                .lineLimit(1)
                .frame(maxWidth: .infinity, minHeight: TonusMetrics.rootChipHeight)
                .padding(.vertical, TonusMetrics.spaceXXS)
                .background(
                    RoundedRectangle(cornerRadius: TonusMetrics.radiusSM, style: .continuous)
                        .fill(active ? store.palette.accent : Color.primary.opacity(TonusMetrics.opacitySubtle * 0.5))
                )
                .foregroundStyle(active ? store.palette.accentContrast : .primary)
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(active ? .isSelected : [])
    }

    private func heroInfoPanel(voicing: TonusLibraryChordInfo) -> some View {
        let shift = (!isShowingCapoHero && store.capoFret > 0 && store.capoViewMode == .sounding) ? Int(store.capoFret) : 0
        let displayRootPC = UInt8((Int(voicing.rootPC) + shift) % 12)
        let displayBassPC: Int8 = voicing.bassPC >= 0 ? Int8((Int(voicing.bassPC) + shift) % 12) : -1
        let theory = TonusChordText.chordNotesAndIntervals(
            rootPC: displayRootPC,
            quality: voicing.quality,
            bassPC: displayBassPC,
            flats: flats
        )
        return VStack(alignment: .leading, spacing: TonusMetrics.spaceSM) {
            if dynamicTypeSize.isAccessibilitySize {
                VStack(alignment: .leading, spacing: TonusMetrics.spaceXXS) {
                    Text(store.t("chords", "notesLabel", fallback: "Notes"))
                        .font(.caption.weight(.semibold))
                        .foregroundStyle(.secondary)
                    Text(verbatim: theory.notes.joined(separator: " · "))
                        .font(.subheadline.weight(.bold))
                        .foregroundStyle(.primary)
                }
                VStack(alignment: .leading, spacing: TonusMetrics.spaceXXS) {
                    Text(store.t("chords", "intervalsLabel", fallback: "Intervals"))
                        .font(.caption.weight(.semibold))
                        .foregroundStyle(.secondary)
                    Text(verbatim: theory.intervals.joined(separator: " · "))
                        .font(.subheadline.weight(.medium).monospacedDigit())
                        .foregroundStyle(.secondary)
                }
            } else {
                HStack(alignment: .firstTextBaseline, spacing: TonusMetrics.spaceSM) {
                    Text(store.t("chords", "notesLabel", fallback: "Notes"))
                        .font(.caption.weight(.semibold))
                        .foregroundStyle(.secondary)
                        .frame(minWidth: TonusMetrics.chordInfoLabelWidth, alignment: .leading)
                    Text(verbatim: theory.notes.joined(separator: " · "))
                        .font(.subheadline.weight(.bold))
                        .foregroundStyle(.primary)
                    Spacer(minLength: TonusMetrics.spaceZero)
                }
                HStack(alignment: .firstTextBaseline, spacing: TonusMetrics.spaceSM) {
                    Text(store.t("chords", "intervalsLabel", fallback: "Intervals"))
                        .font(.caption.weight(.semibold))
                        .foregroundStyle(.secondary)
                        .frame(minWidth: TonusMetrics.chordInfoLabelWidth, alignment: .leading)
                    Text(verbatim: theory.intervals.joined(separator: " · "))
                        .font(.subheadline.weight(.medium).monospacedDigit())
                        .foregroundStyle(.secondary)
                    Spacer(minLength: TonusMetrics.spaceZero)
                }
            }
            TonusFlowLayout(
                spacing: TonusMetrics.spaceSM,
                lineSpacing: TonusMetrics.spaceXS,
                alignment: .leading
            ) {
                ForEach(TonusStudioColor.fingerLegendEntries, id: \.label) { entry in
                    Text(verbatim: entry.label)
                        .font(.caption2.weight(.bold))
                        .foregroundStyle(entry.textColor)
                        .frame(width: TonusMetrics.chordLegendDotSize, height: TonusMetrics.chordLegendDotSize)
                        .background(Circle().fill(entry.color))
                }
                HStack(spacing: TonusMetrics.spaceXS) {
                    Circle()
                        .strokeBorder(TonusStudioColor.rootRingAmber, lineWidth: TonusMetrics.strokeMed)
                        .frame(width: TonusMetrics.chordLegendDotSize, height: TonusMetrics.chordLegendDotSize)
                    Text(store.t("chords", "rootLegendLabel", fallback: "Root"))
                        .font(.caption2.weight(.semibold))
                        .foregroundStyle(TonusStudioColor.rootRingAmber)
                }
            }
        }
        .padding(TonusMetrics.spaceMD)
        .background(
            RoundedRectangle(cornerRadius: TonusMetrics.radiusMD, style: .continuous)
                .fill(store.palette.wellTop)
        )
        .overlay(
            RoundedRectangle(cornerRadius: TonusMetrics.radiusMD, style: .continuous)
                .strokeBorder(store.palette.borderSubtle, lineWidth: TonusMetrics.hairline)
        )
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    private func heroControlsColumn(voicing: TonusLibraryChordInfo, symbol: String) -> some View {
        let soundingSymbol = (!isShowingCapoHero && store.capoFret > 0)
            ? TonusChordText.transposedChordSymbol(
                rootPC: voicing.rootPC,
                quality: voicing.quality,
                bassPC: voicing.bassPC,
                semitones: Int(store.capoFret),
                flats: flats
            )
            : symbol
        let displaySymbol = (!isShowingCapoHero && store.capoFret > 0 && store.capoViewMode == .sounding)
            ? soundingSymbol
            : symbol
        let starred = store.isChordStarred(rootPC: voicing.rootPC, quality: voicing.quality, bassPC: voicing.bassPC)
        let starButton = Button {
            store.toggleStarredChord(rootPC: voicing.rootPC, quality: voicing.quality, bassPC: voicing.bassPC)
        } label: {
            Image(systemName: starred ? "star.fill" : "star")
                .font(.title3)
                .foregroundStyle(starred ? TonusStudioColor.rootRingAmber : .secondary)
                .frame(minWidth: TonusMetrics.controlHeightMac, minHeight: TonusMetrics.controlHeightMac)
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .help(
            String(
                format: starred
                    ? store.t("chords", "unstarChord", fallback: "Unstar %@")
                    : store.t("chords", "starChord", fallback: "Star %@"),
                symbol
            )
        )
        .accessibilityLabel(
            String(
                format: starred
                    ? store.t("chords", "unstarChord", fallback: "Unstar %@")
                    : store.t("chords", "starChord", fallback: "Star %@"),
                symbol
            )
        )

        let titlePair = HStack(alignment: .firstTextBaseline, spacing: TonusMetrics.spaceSM) {
            Text(displaySymbol)
                .font(.largeTitle.weight(.bold))
                .foregroundStyle(store.palette.accentBright)
            Text(store.chordQualityTitle(voicing.quality))
                .font(.headline)
                .foregroundStyle(.secondary)
                .lineLimit(dynamicTypeSize.isAccessibilitySize ? 2 : 1)
        }

        let capoBadgeView: AnyView? = store.capoFret > 0 ? AnyView({
            let badgeText: String = {
                if isShowingCapoHero {
                    return String(
                        format: store.t("chords", "capoShapeBadge", fallback: "Capo %d · %@"),
                        Int(store.capoFret),
                        symbol
                    )
                }
                if store.capoViewMode == .sounding {
                    return String(
                        format: store.t("chords", "capoSoundingBadge", fallback: "Sounds: %@ (Shape: %@)"),
                        soundingSymbol,
                        symbol
                    )
                }
                return String(
                    format: store.t("chords", "capoShapeSoundsAs", fallback: "%@ shape · Sounds as %@"),
                    symbol,
                    soundingSymbol
                )
            }()
            return Text(verbatim: badgeText)
                .font(.caption.weight(.semibold).monospacedDigit())
                .lineLimit(dynamicTypeSize.isAccessibilitySize ? 2 : 1)
                .padding(.horizontal, TonusMetrics.spaceSM)
                .padding(.vertical, TonusMetrics.spaceXXS)
                .background(Capsule().fill(store.palette.flatIndicator.opacity(TonusMetrics.opacitySoft)))
                .foregroundStyle(store.palette.flatIndicator)
        }()) : nil

        return VStack(alignment: .leading, spacing: TonusMetrics.spaceMD) {
            ViewThatFits(in: .horizontal) {
                HStack(alignment: .center, spacing: TonusMetrics.spaceSM) {
                    titlePair
                        .fixedSize(horizontal: true, vertical: false)
                    if let capoBadgeView {
                        capoBadgeView
                            .fixedSize(horizontal: true, vertical: false)
                    }
                    Spacer(minLength: TonusMetrics.spaceXS)
                    starButton
                }
                VStack(alignment: .leading, spacing: TonusMetrics.spaceXS) {
                    HStack(alignment: .center, spacing: TonusMetrics.spaceSM) {
                        titlePair
                        Spacer(minLength: TonusMetrics.spaceXS)
                        starButton
                    }
                    if let capoBadgeView {
                        capoBadgeView
                    }
                }
            }

            if store.capoFret > 0 && !isShowingCapoHero {
                Picker(store.t("chords", "capo", fallback: "Capo"), selection: Binding(
                    get: { store.capoViewMode },
                    set: { store.capoViewMode = $0 }
                )) {
                    Text(store.t("chords", "capoViewShape", fallback: "Shape")).tag(CapoChordViewMode.shape)
                    Text(store.t("chords", "capoViewSounding", fallback: "Sounding")).tag(CapoChordViewMode.sounding)
                }
                .pickerStyle(.segmented)
                .labelsHidden()
                .fixedSize(horizontal: true, vertical: false)
                .accessibilityIdentifier("capo-view-mode-picker")
            }

            if store.chordInstrument == .ukuleleHighG && voicing.bassPC >= 0 && !voicing.reentrantBassExact {
                Text(store.t("chords", "reentrantHint", fallback: "Re-entrant (High-G)"))
                    .font(.caption.weight(.semibold))
                    .lineLimit(1)
                    .padding(.horizontal, TonusMetrics.spaceSM)
                    .padding(.vertical, TonusMetrics.spaceXS)
                    .background(Capsule().fill(TonusStudioColor.rootRingAmber.opacity(TonusMetrics.opacitySoft)))
                    .foregroundStyle(TonusStudioColor.rootRingAmber)
            }

            let displayBinding = Binding(
                get: { store.chordDisplayMode },
                set: { store.chordDisplayMode = $0 }
            )
            if dynamicTypeSize.isAccessibilitySize {
                Picker("Display", selection: displayBinding) {
                    Text(store.t("chords", "fingers", fallback: "Fingers")).tag(ChordDiagramDisplayMode.fingers)
                    Text(store.t("chords", "intervals", fallback: "Intervals")).tag(ChordDiagramDisplayMode.intervals)
                    Text(store.t("chords", "both", fallback: "Both")).tag(ChordDiagramDisplayMode.both)
                }
                .pickerStyle(.menu)
                .frame(maxWidth: .infinity, alignment: .leading)
            } else {
                Picker("Display", selection: displayBinding) {
                    Text(store.t("chords", "fingers", fallback: "Fingers")).tag(ChordDiagramDisplayMode.fingers)
                    Text(store.t("chords", "intervals", fallback: "Intervals")).tag(ChordDiagramDisplayMode.intervals)
                    Text(store.t("chords", "both", fallback: "Both")).tag(ChordDiagramDisplayMode.both)
                }
                .pickerStyle(.segmented)
                .labelsHidden()
                .frame(maxWidth: .infinity)
            }

            // Adaptive wrapping voicing chips — zero horizontal peeks (e.g. clipped "High" chip on iPhone)
            TonusFlowLayout(
                spacing: TonusMetrics.spaceXS,
                lineSpacing: TonusMetrics.spaceXS,
                alignment: .leading
            ) {
                ForEach(Array(store.activeChordVoicings.enumerated()), id: \.element.id) { idx, v in
                    let active = !isShowingCapoHero && idx == store.chordVoicingIndex
                    let cagedSuffix = v.caged != .none ? " · \(v.caged.label)" : ""
                    let label = "\(store.voicingStyleLabel(v.style))\(cagedSuffix) (\(v.baseFret)\(store.t("chords", "fretShort", fallback: "fr")))"
                    Button {
                        store.selectedCapoVoicingId = nil
                        store.chordVoicingIndex = idx
                        store.auditionVoicing(v, capoOffset: Int32(store.capoFret))
                    } label: {
                        Text(label)
                            .font(.caption.weight(active ? .bold : .medium).monospacedDigit())
                            .lineLimit(1)
                            .padding(.horizontal, TonusMetrics.spaceSM)
                            .padding(.vertical, TonusMetrics.spaceXS)
                            .background(
                                Capsule().fill(active ? store.palette.accent : Color.primary.opacity(TonusMetrics.opacitySubtle * 0.5))
                            )
                            .foregroundStyle(active ? store.palette.accentContrast : .primary)
                    }
                    .buttonStyle(.plain)
                    .help(store.t("chords", "libraryShapeHelp", fallback: "Return to standard library voicing"))
                }
                if isShowingCapoHero {
                    Button {
                        store.selectedCapoVoicingId = nil
                    } label: {
                        Text(store.t("chords", "clearCapoSelection", fallback: "Library shape"))
                            .font(.caption.weight(.semibold))
                            .lineLimit(1)
                            .padding(.horizontal, TonusMetrics.spaceSM)
                            .padding(.vertical, TonusMetrics.spaceXS)
                            .background(Capsule().fill(store.palette.flatIndicator.opacity(TonusMetrics.opacitySoft)))
                            .foregroundStyle(store.palette.flatIndicator)
                    }
                    .buttonStyle(.plain)
                    .help(store.t("chords", "libraryShapeHelp", fallback: "Return to standard library voicing"))
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)

            ViewThatFits(in: .horizontal) {
                let openOverride = isShowingCapoHero ? store.activeCapoSolverOpenMidis : nil
                HStack(spacing: TonusMetrics.spaceSM) {
                    Button {
                        store.auditionVoicing(voicing, direction: 0, spreadMs: 18, capoOffset: Int32(store.capoFret), openMidisOverride: openOverride)
                    } label: {
                        Label(store.t("chords", "hearStrum", fallback: "Strum"), systemImage: "speaker.wave.2.fill")
                            .lineLimit(1)
                    }
                    .tonusSolidProminentButtonStyle(
                        fill: store.usesSystemAccent ? Color.accentColor : store.palette.accent,
                        foreground: store.palette.accentContrast
                    )
                    .help(store.t("chords", "hearStrumHelp", fallback: "Strum chord (Space)"))

                    Button {
                        store.auditionVoicing(voicing, direction: 2, spreadMs: 115, capoOffset: Int32(store.capoFret), openMidisOverride: openOverride)
                    } label: {
                        Label(store.t("chords", "hearArp", fallback: "Arp"), systemImage: "waveform")
                            .lineLimit(1)
                    }
                    .tonusGlassButtonStyle(prominent: false)
                    .help(store.t("chords", "hearArpHelp", fallback: "Play arpeggio"))

                    if store.isAuditioningChord {
                        Button {
                            store.stopChordAudition()
                        } label: {
                            Label(store.t("chords", "stop", fallback: "Stop"), systemImage: "stop.fill")
                                .foregroundStyle(store.palette.onFlatIndicator)
                                .lineLimit(1)
                        }
                        .tonusSolidProminentButtonStyle(
                            fill: store.palette.flatIndicator,
                            foreground: store.palette.onFlatIndicator
                        )
                        .help(store.t("chords", "stopEscHelp", fallback: "Stop strings (Esc)"))
                    }

                    Button {
                        store.openChordInPractice(
                            voicing,
                            capoFret: store.capoFret,
                            openMidisOverride: openOverride
                        )
                    } label: {
                        Label(store.t("chords", "practice", fallback: "Practice"), systemImage: "arrow.right.circle.fill")
                            .lineLimit(1)
                    }
                    .tonusGlassButtonStyle(prominent: false)
                    .help(store.t("chords", "openPracticeHelp", fallback: "Open in Practice Studio"))
                }
                VStack(alignment: .leading, spacing: TonusMetrics.spaceSM) {
                    let openOverride = isShowingCapoHero ? store.activeCapoSolverOpenMidis : nil
                    HStack(spacing: TonusMetrics.spaceSM) {
                        Button {
                            store.auditionVoicing(voicing, direction: 0, spreadMs: 18, capoOffset: Int32(store.capoFret), openMidisOverride: openOverride)
                        } label: {
                            Label(store.t("chords", "hearStrum", fallback: "Strum"), systemImage: "speaker.wave.2.fill")
                                .frame(maxWidth: .infinity)
                        }
                        .tonusSolidProminentButtonStyle(
                            fill: store.usesSystemAccent ? Color.accentColor : store.palette.accent,
                            foreground: store.palette.accentContrast,
                            fullWidth: true
                        )
                        .help(store.t("chords", "hearStrumHelp", fallback: "Strum chord (Space)"))

                        Button {
                            store.auditionVoicing(voicing, direction: 2, spreadMs: 115, capoOffset: Int32(store.capoFret), openMidisOverride: openOverride)
                        } label: {
                            Label(store.t("chords", "hearArp", fallback: "Arp"), systemImage: "waveform")
                                .frame(maxWidth: .infinity)
                        }
                        .tonusGlassButtonStyle(prominent: false)
                        .help(store.t("chords", "hearArpHelp", fallback: "Play arpeggio"))
                    }
                    HStack(spacing: TonusMetrics.spaceSM) {
                        if store.isAuditioningChord {
                            Button {
                                store.stopChordAudition()
                            } label: {
                                Label(store.t("chords", "stop", fallback: "Stop"), systemImage: "stop.fill")
                                    .foregroundStyle(store.palette.onFlatIndicator)
                                    .frame(maxWidth: .infinity)
                            }
                            .tonusSolidProminentButtonStyle(
                                fill: store.palette.flatIndicator,
                                foreground: store.palette.onFlatIndicator,
                                fullWidth: true
                            )
                            .help(store.t("chords", "stopEscHelp", fallback: "Stop strings (Esc)"))
                        }

                        Button {
                            store.openChordInPractice(
                                voicing,
                                capoFret: store.capoFret,
                                openMidisOverride: openOverride
                            )
                        } label: {
                            Label(store.t("chords", "practice", fallback: "Practice"), systemImage: "arrow.right.circle.fill")
                                .frame(maxWidth: .infinity)
                        }
                        .tonusGlassButtonStyle(prominent: false)
                    }
                }
            }

            heroInfoPanel(voicing: voicing)
        }
    }

    private func heroCard(voicing: TonusLibraryChordInfo) -> some View {
        let symbol = TonusChordText.chordSymbol(rootPC: voicing.rootPC, quality: voicing.quality, bassPC: voicing.bassPC, flats: flats)
        let pulses = (0..<max(4, voicing.numStrings)).map { store.trainerFrame.pulse(for: $0) }
        let openOverride = isShowingCapoHero ? store.activeCapoSolverOpenMidis : nil
        let pluckFmt = store.t("chords", "pluckStringA11y", fallback: "Pluck string %d")
        return TonusCard(palette: store.palette) {
            ViewThatFits(in: .horizontal) {
                HStack(alignment: .top, spacing: TonusMetrics.spaceXL) {
                    FretboardDiagramView(
                        voicing: voicing,
                        palette: store.palette,
                        displayMode: store.chordDisplayMode,
                        leftHanded: store.leftHanded,
                        capoFret: Int(store.capoFret),
                        stringPulses: pulses,
                        pluckLabelFormat: pluckFmt,
                        onPluckString: { idx in
                            store.pluckDiagramString(voicing: voicing, stringIndex: idx, capoOffset: Int32(store.capoFret), openMidisOverride: openOverride)
                        }
                    )
                    heroControlsColumn(voicing: voicing, symbol: symbol)
                        .frame(minWidth: TonusMetrics.sidebarIdealWidth * 1.4, maxWidth: .infinity, alignment: .leading)
                }
                VStack(alignment: .center, spacing: TonusMetrics.spaceMD) {
                    FretboardDiagramView(
                        voicing: voicing,
                        palette: store.palette,
                        displayMode: store.chordDisplayMode,
                        leftHanded: store.leftHanded,
                        capoFret: Int(store.capoFret),
                        stringPulses: pulses,
                        pluckLabelFormat: pluckFmt,
                        onPluckString: { idx in
                            store.pluckDiagramString(voicing: voicing, stringIndex: idx, capoOffset: Int32(store.capoFret), openMidisOverride: openOverride)
                        }
                    )
                    heroControlsColumn(voicing: voicing, symbol: symbol)
                        .frame(maxWidth: .infinity, alignment: .leading)
                }
            }
            .padding(TonusMetrics.spaceLG)
        }
    }

    @ViewBuilder
    private var chordGrid: some View {
        let items = chordCatalogItems
        if items.isEmpty {
            TonusCard(palette: store.palette) {
                HStack(spacing: TonusMetrics.spaceSM) {
                    Image(systemName: !trimmedSearch.isEmpty ? "magnifyingglass" : "star")
                        .foregroundStyle(.secondary)
                    Text(
                        !trimmedSearch.isEmpty
                            ? String(format: store.t("chords", "noMatchingChords", fallback: "No matching chords for \"%@\""), trimmedSearch)
                            : store.t("chords", "noStarredChords", fallback: "No starred chords yet — click the star on any chord to save it here.")
                    )
                    .font(.subheadline)
                    .foregroundStyle(.secondary)
                    Spacer()
                }
                .padding(TonusMetrics.spaceLG)
            }
        } else if !trimmedSearch.isEmpty && items.count == 1 {
            // Avoid duplicating the exact Hero card in a lonely 1-card grid cell; show alternative voicings instead.
            let alts = Array(store.activeChordVoicings.enumerated()).filter { $0.offset != store.chordVoicingIndex }
            if !alts.isEmpty {
                VStack(alignment: .leading, spacing: TonusMetrics.spaceSM) {
                    Text(store.t("chords", "altVoicingsTitle", fallback: "Alternative Voicings"))
                        .font(.headline)
                        .foregroundStyle(.secondary)
                    LazyVGrid(
                        columns: [GridItem(.adaptive(minimum: TonusMetrics.chordCardMinWidth), spacing: TonusMetrics.spaceMD)],
                        spacing: TonusMetrics.spaceMD
                    ) {
                        ForEach(alts, id: \.element.id) { idx, v in
                            let cagedSuffix = v.caged != .none ? " · \(v.caged.label)" : ""
                            Button {
                                store.chordVoicingIndex = idx
                                store.auditionVoicing(v, capoOffset: Int32(store.capoFret))
                            } label: {
                                TonusCard(palette: store.palette) {
                                    VStack(spacing: TonusMetrics.spaceSM) {
                                        HStack(alignment: .firstTextBaseline, spacing: TonusMetrics.spaceXS) {
                                            Text(verbatim: "\(store.voicingStyleLabel(v.style))\(cagedSuffix)")
                                                .font(.subheadline.weight(.semibold))
                                                .foregroundStyle(.primary)
                                                .lineLimit(1)
                                            Spacer()
                                            Text(verbatim: "\(v.baseFret)\(store.t("chords", "fretShort", fallback: "fr"))")
                                                .font(.caption.monospacedDigit())
                                                .foregroundStyle(.secondary)
                                        }
                                        FretboardDiagramView(
                                            voicing: v,
                                            palette: store.palette,
                                            displayMode: store.chordDisplayMode,
                                            leftHanded: store.leftHanded,
                                            compact: true
                                        )
                                    }
                                    .padding(TonusMetrics.spaceMD)
                                }
                            }
                            .buttonStyle(.plain)
                        }
                    }
                }
            }
        } else {
            LazyVGrid(
                columns: [GridItem(.adaptive(minimum: TonusMetrics.chordCardMinWidth), spacing: TonusMetrics.spaceMD)],
                spacing: TonusMetrics.spaceMD
            ) {
                ForEach(items, id: \.symbol) { item in
                    let isSelected = item.rootPC == store.chordRootPC
                        && item.quality == store.chordQuality
                        && item.bassPC == store.chordSlashBassPC
                    let starred = store.isChordStarred(rootPC: item.rootPC, quality: item.quality, bassPC: item.bassPC)
                    ZStack(alignment: .topTrailing) {
                        Button {
                            store.selectLibraryChord(rootPC: item.rootPC, quality: item.quality, bassPC: item.bassPC)
                            store.auditionVoicing(item.voicing, capoOffset: Int32(store.capoFret))
                        } label: {
                            TonusCard(palette: store.palette) {
                                VStack(spacing: TonusMetrics.spaceSM) {
                                    HStack(alignment: .firstTextBaseline, spacing: TonusMetrics.spaceXS) {
                                        Text(item.symbol)
                                            .font(.title3.weight(.bold))
                                            .foregroundStyle(isSelected ? store.palette.accentBright : .primary)
                                        Spacer()
                                        Text(store.voicingStyleLabel(item.voicing.style))
                                            .font(.caption2.weight(.medium))
                                            .foregroundStyle(.secondary)
                                            .padding(.trailing, TonusMetrics.controlHeightMac)
                                    }
                                    FretboardDiagramView(
                                        voicing: item.voicing,
                                        palette: store.palette,
                                        displayMode: store.chordDisplayMode,
                                        leftHanded: store.leftHanded,
                                        compact: true
                                    )
                                }
                                .padding(TonusMetrics.spaceMD)
                            }
                            .overlay(
                                RoundedRectangle(cornerRadius: TonusMetrics.radiusLG, style: .continuous)
                                    .strokeBorder(isSelected ? store.palette.accentBright : .clear, lineWidth: TonusMetrics.strokeMed)
                            )
                        }
                        .buttonStyle(.plain)
                        .accessibilityAddTraits(isSelected ? .isSelected : [])

                        let starLabel = String(
                            format: starred
                                ? store.t("chords", "unstarChord", fallback: "Unstar %@")
                                : store.t("chords", "starChord", fallback: "Star %@"),
                            item.symbol
                        )
                        Button {
                            store.toggleStarredChord(rootPC: item.rootPC, quality: item.quality, bassPC: item.bassPC)
                        } label: {
                            Image(systemName: starred ? "star.fill" : "star")
                                .font(.caption.weight(.semibold))
                                .foregroundStyle(starred ? TonusStudioColor.rootRingAmber : .secondary)
                                .frame(minWidth: TonusMetrics.controlHeightMac - TonusMetrics.spaceXS, minHeight: TonusMetrics.controlHeightMac - TonusMetrics.spaceXS)
                                .contentShape(Rectangle())
                        }
                        .buttonStyle(.plain)
                        .accessibilityLabel(starLabel)
                        .help(starLabel)
                        .padding(.top, TonusMetrics.spaceSM)
                        .padding(.trailing, TonusMetrics.spaceXS)
                    }
                }
            }
        }
    }

    private var capoVoicingsPanel: some View {
        let openMidis = store.activeCapoSolverOpenMidis
        let badges = store.capoBadgeTexts(for: store.solvedVoicings)
        let targetSoundingSymbol = TonusChordText.chordSymbol(
            rootPC: store.chordRootPC,
            quality: store.chordQuality,
            flats: flats
        )
        return TonusCard(palette: store.palette) {
            VStack(alignment: .leading, spacing: TonusMetrics.spaceMD) {
                ViewThatFits(in: .horizontal) {
                    HStack(spacing: TonusMetrics.spaceSM) {
                        Text(
                            verbatim: String(
                                format: store.t("chords", "capoSoundsAsTitle", fallback: "Capo %d Voicings · Sounds as %@"),
                                Int(store.capoFret),
                                targetSoundingSymbol
                            )
                        )
                        .font(.headline.monospacedDigit())
                        if let tuningLabel = store.capoSolverTuningLabel {
                            Text(verbatim: String(format: store.t("chords", "tuningSuffix", fallback: "%@ tuning"), tuningLabel))
                                .font(.caption.weight(.semibold))
                                .padding(.horizontal, TonusMetrics.spaceSM)
                                .padding(.vertical, TonusMetrics.spaceXXS)
                                .background(Capsule().fill(TonusStudioColor.rootRingAmber.opacity(TonusMetrics.opacitySoft)))
                                .foregroundStyle(TonusStudioColor.rootRingAmber)
                        }
                        Spacer()
                        Text(store.t("chords", "tapToHear", fallback: "Tap to hear"))
                            .font(.caption)
                            .foregroundStyle(.secondary)
                    }
                    VStack(alignment: .leading, spacing: TonusMetrics.spaceXS) {
                        Text(
                            verbatim: String(
                                format: store.t("chords", "capoSoundsAsTitle", fallback: "Capo %d Voicings · Sounds as %@"),
                                Int(store.capoFret),
                                targetSoundingSymbol
                            )
                        )
                        .font(.headline.monospacedDigit())
                        HStack(spacing: TonusMetrics.spaceSM) {
                            if let tuningLabel = store.capoSolverTuningLabel {
                                Text(verbatim: String(format: store.t("chords", "tuningSuffix", fallback: "%@ tuning"), tuningLabel))
                                    .font(.caption.weight(.semibold))
                                    .padding(.horizontal, TonusMetrics.spaceSM)
                                    .padding(.vertical, TonusMetrics.spaceXXS)
                                    .background(Capsule().fill(TonusStudioColor.rootRingAmber.opacity(TonusMetrics.opacitySoft)))
                                    .foregroundStyle(TonusStudioColor.rootRingAmber)
                            }
                            Text(store.t("chords", "tapToHear", fallback: "Tap to hear"))
                                .font(.caption)
                                .foregroundStyle(.secondary)
                        }
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                }
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: TonusMetrics.spaceMD) {
                        ForEach(Array(store.solvedVoicings.enumerated()), id: \.element.id) { idx, v in
                            let synthInfo = TonusChordText.capoSynthVoicing(
                                from: v,
                                instrument: store.chordInstrument,
                                rootPC: store.chordRootPC,
                                quality: store.chordQuality,
                                capoFret: store.capoFret,
                                openMidis: openMidis
                            )
                            let isSelected = store.selectedCapoVoicingId == v.id
                            let badge = badges[idx]
                            VStack(spacing: TonusMetrics.spaceXS) {
                                Button {
                                    store.selectedCapoVoicingId = v.id
                                    store.auditionVoicing(synthInfo, direction: 0, spreadMs: 18, capoOffset: Int32(store.capoFret), openMidisOverride: openMidis)
                                } label: {
                                    VStack(spacing: TonusMetrics.spaceXS) {
                                        FretboardDiagramView(
                                            voicing: synthInfo,
                                            palette: store.palette,
                                            displayMode: store.chordDisplayMode == .intervals ? .intervals : .fingers,
                                            leftHanded: store.leftHanded,
                                            capoFret: Int(store.capoFret),
                                            compact: true
                                        )
                                        Text(badge)
                                            .font(.caption.weight(.semibold).monospacedDigit())
                                            .foregroundStyle(isSelected ? store.palette.accentBright : .secondary)
                                            .lineLimit(1)
                                    }
                                    .contentShape(Rectangle())
                                }
                                .buttonStyle(.plain)
                                .accessibilityAddTraits(isSelected ? .isSelected : [])
                                .accessibilityLabel(String(format: store.t("chords", "capoBadgeA11y", fallback: "Capo %d %@"), Int(store.capoFret), badge))

                                Button {
                                    store.selectedCapoVoicingId = v.id
                                    store.openChordInPractice(
                                        synthInfo,
                                        capoFret: store.capoFret,
                                        openMidisOverride: openMidis
                                    )
                                } label: {
                                    Image(systemName: "arrow.right.circle")
                                        .frame(minWidth: TonusMetrics.spaceLG)
                                        .contentShape(Rectangle())
                                }
                                .tonusGlassButtonStyle(prominent: false)
                                .controlSize(.mini)
                                .help(store.t("chords", "openPracticeHelp", fallback: "Open in Practice Studio"))
                                .accessibilityLabel(store.t("chords", "openPracticeHelp", fallback: "Open in Practice Studio"))
                            }
                            .frame(minWidth: TonusMetrics.capoCardMinWidth)
                            .padding(TonusMetrics.spaceSM)
                            .background(
                                RoundedRectangle(cornerRadius: TonusMetrics.radiusSM, style: .continuous)
                                    .fill(isSelected ? store.palette.accentSoft : Color.primary.opacity(TonusMetrics.opacitySubtle * 0.45))
                            )
                            .overlay(
                                RoundedRectangle(cornerRadius: TonusMetrics.radiusSM, style: .continuous)
                                    .strokeBorder(isSelected ? store.palette.accentBright : .clear, lineWidth: TonusMetrics.strokeThin)
                            )
                        }
                    }
                    .padding(.trailing, TonusMetrics.spaceXXL)
                }
                .tonusHorizontalScrollFade(fadeWidth: TonusMetrics.spaceSection)
            }
            .padding(TonusMetrics.spaceLG)
        }
    }
}
