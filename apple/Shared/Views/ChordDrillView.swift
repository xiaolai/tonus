import SwiftUI
import TonusCore

/// Chord Change Drill: Stage header with Play + BPM + beat anticipation dots (`1 · 2 · 3 · 4`),
/// 2–4 editable chord slots with separated delete affordance, count-in, live BPM Ramp & Tone Match.
public struct ChordDrillView: View {
    let store: TonusStore
    @State private var editingSlotIndex: Int?

    public init(store: TonusStore) {
        self.store = store
    }

    private var displayBpm: Int {
        if store.trainerPlaying && store.trainerFrame.currentBpmMilli >= 20_000 {
            return Int(store.trainerFrame.currentBpmMilli / 1000)
        }
        return Int(store.trainerBpm.rounded())
    }

    private var displayBar: Int {
        store.trainerPlaying ? Int(store.trainerFrame.practiceBar) + 1 : 1
    }

    public var body: some View {
        let slots = store.trainerSlotDisplays()
        let activeIdx = slots.isEmpty ? 0 : (store.trainerPlaying ? (store.trainerFrame.activeChordSlot % slots.count) : 0)
        let upcoming = PracticeChordPreviews.upcomingIndices(count: slots.count, active: activeIdx)
        let totalBeats = max(1, store.trainerBeatsPerChord)
        let beatsLeft = Int(store.trainerFrame.beatsUntilChange)
        let elapsedBeat = max(0, min(totalBeats - 1, totalBeats - min(totalBeats, beatsLeft)))
        let ringProgress: Double = {
            guard store.trainerPlaying && !store.trainerFrame.inCountIn else { return 0.0 }
            let patBeats = max(1, Int(store.activeLibPattern?.timeSigNum ?? 4))
            let barFrac = Double(store.metroPhaseQ16) / 65536.0
            let beatInBar = barFrac * Double(patBeats)
            let fracInBeat = beatInBar - floor(beatInBar)
            return min(1.0, max(0.0, (Double(elapsedBeat) + fracInBeat) / Double(totalBeats)))
        }()
        let pulses = (0..<max(4, store.chordInstrument.openMidis.count)).map { store.trainerFrame.pulse(for: $0) }
        let displayDotCount = min(4, totalBeats)

        GeometryReader { geo in
            // A wrapped stage must scroll with the editor instead of covering it.
            let rowWidth = 4 * TonusMetrics.spaceLG + TonusMetrics.drillRingSize
                + TonusMetrics.spaceXL + TonusMetrics.chordDiagramWidth
                + CGFloat(upcoming.count) * (PracticeChordPreviews.previewCardWidth + TonusMetrics.spaceMD)
            let canPinStage = geo.size.height >= TonusMetrics.practiceDrillPinMinHeight
                && geo.size.width >= max(TonusMetrics.practiceDemoInlineMinWidth, rowWidth)
            let stage = stageCard(
                slots: slots,
                activeIdx: activeIdx,
                upcoming: upcoming,
                displayDotCount: displayDotCount,
                elapsedBeat: elapsedBeat,
                ringProgress: ringProgress,
                pulses: pulses
            )
            let details = detailsContent(activeIdx: activeIdx)

            if canPinStage {
                VStack(spacing: TonusMetrics.spaceZero) {
                    HStack(spacing: TonusMetrics.spaceZero) {
                        stage
                        Spacer(minLength: TonusMetrics.spaceZero)
                    }
                    .padding(.horizontal, TonusMetrics.spaceLG)
                    .padding(.vertical, TonusMetrics.spaceMD)
                    .background(store.palette.surfaceTint)

                    ScrollView {
                        details
                            .padding(TonusMetrics.spaceLG)
                            .frame(maxWidth: .infinity, alignment: .leading)
                    }
                    .tonusScrollEdgeEffect()
                }
                .frame(width: geo.size.width, height: geo.size.height, alignment: .top)
            } else {
                ScrollView {
                    VStack(alignment: .leading, spacing: TonusMetrics.spaceLG) {
                        stage
                        details
                    }
                    .padding(TonusMetrics.spaceLG)
                    .frame(maxWidth: .infinity, alignment: .leading)
                }
                .tonusScrollEdgeEffect()
                .frame(width: geo.size.width, height: geo.size.height, alignment: .top)
            }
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

    private func stageCard(
        slots: [TrainerSlotDisplay],
        activeIdx: Int,
        upcoming: [Int],
        displayDotCount: Int,
        elapsedBeat: Int,
        ringProgress: Double,
        pulses: [Float]
    ) -> some View {
        let activeSlot = slots.indices.contains(activeIdx) ? slots[activeIdx] : nil
        return TonusCard(palette: store.palette) {
            VStack(alignment: .leading, spacing: TonusMetrics.spaceMD) {
                ViewThatFits(in: .horizontal) {
                    HStack(spacing: TonusMetrics.spaceMD) {
                        stageTransportControls
                        Spacer(minLength: TonusMetrics.spaceSM)
                        instrumentPicker
                            .fixedSize(horizontal: true, vertical: false)
                        beatAnticipationDots(count: displayDotCount, activeBeat: elapsedBeat % displayDotCount)
                    }
                    VStack(alignment: .leading, spacing: TonusMetrics.spaceSM) {
                        HStack(spacing: TonusMetrics.spaceSM) {
                            playStopButton
                            Spacer(minLength: TonusMetrics.spaceSM)
                            bpmStepper
                        }
                        HStack(spacing: TonusMetrics.spaceSM) {
                            stageBadges
                            Spacer(minLength: TonusMetrics.spaceSM)
                            beatAnticipationDots(count: displayDotCount, activeBeat: elapsedBeat % displayDotCount)
                        }
                        instrumentPicker
                            .frame(maxWidth: .infinity)
                    }
                }

                let ring = ZStack {
                    Circle()
                        .stroke(Color.primary.opacity(TonusMetrics.opacitySubtle), lineWidth: TonusMetrics.drillRingStroke)
                    Circle()
                        .trim(from: 0, to: CGFloat(max(0.02, ringProgress)))
                        .stroke(
                            store.trainerFrame.inCountIn ? TonusStudioColor.rootRingAmber : store.palette.accentBright,
                            style: StrokeStyle(lineWidth: TonusMetrics.drillRingStroke, lineCap: .round)
                        )
                        .rotationEffect(.degrees(-90))
                    VStack(spacing: TonusMetrics.spaceXXS) {
                        if store.trainerPlaying && store.trainerFrame.inCountIn {
                            Text(store.t("practice", "countIn", fallback: "Count-In"))
                                .font(.caption2.weight(.semibold))
                                .foregroundStyle(TonusStudioColor.rootRingAmber)
                            Text(verbatim: "\(store.trainerFrame.countInBeatsLeft)")
                                .font(.largeTitle.weight(.bold).monospacedDigit())
                        } else {
                            Text(verbatim: "\(displayBpm)")
                                .font(.title.weight(.bold).monospacedDigit())
                            Text(verbatim: "BPM · \(store.t("practice", "bar", fallback: "Bar")) \(displayBar)")
                                .font(.caption2.monospacedDigit())
                                .foregroundStyle(.secondary)
                        }
                    }
                }
                .frame(width: TonusMetrics.drillRingSize, height: TonusMetrics.drillRingSize)

                let activeChordBlock: AnyView? = activeSlot.map { active in
                    AnyView(
                        VStack(alignment: .leading, spacing: TonusMetrics.spaceXS) {
                            Text(verbatim: "\(activeIdx + 1) · \(active.symbol)")
                                .font(.largeTitle.weight(.bold))
                                .foregroundStyle(store.palette.accentBright)
                                .lineLimit(1)
                                .minimumScaleFactor(TonusMetrics.practiceChordTitleMinScaleFactor)
                                .frame(width: TonusMetrics.chordDiagramWidth, alignment: .leading)
                            FretboardDiagramView(
                                voicing: active.voicing,
                                palette: store.palette,
                                displayMode: store.chordDisplayMode,
                                leftHanded: store.leftHanded,
                                compact: true,
                                stringPulses: pulses,
                                pluckLabelFormat: store.t("chords", "pluckStringA11y", fallback: "Pluck string %d"),
                                onPluckString: { idx in
                                    store.pluckDiagramString(voicing: active.voicing, stringIndex: idx)
                                }
                            )
                        }
                    )
                }

                let previews = PracticeChordPreviews(store: store, slots: slots, upcoming: upcoming)

                ViewThatFits(in: .horizontal) {
                    HStack(spacing: TonusMetrics.spaceXL) {
                        ring
                        HStack(alignment: .bottom, spacing: TonusMetrics.spaceMD) {
                            if let activeChordBlock { activeChordBlock }
                            previews
                        }
                    }
                    VStack(spacing: TonusMetrics.spaceMD) {
                        ViewThatFits(in: .horizontal) {
                            HStack(spacing: TonusMetrics.spaceXL) {
                                ring
                                if let activeChordBlock { activeChordBlock }
                            }
                            VStack(spacing: TonusMetrics.spaceMD) {
                                ring
                                if let activeChordBlock { activeChordBlock }
                            }
                        }
                        previews
                    }
                    .frame(maxWidth: .infinity)
                }
                .frame(maxWidth: .infinity, alignment: .leading)

                PracticeMixBar(store: store)
            }
            .padding(TonusMetrics.spaceLG)
        }
    }

    private func detailsContent(activeIdx: Int) -> some View {
        VStack(alignment: .leading, spacing: TonusMetrics.spaceLG) {
            if let notice = store.trainerMicNotice {
                TonusCard(palette: store.palette) {
                    HStack(spacing: TonusMetrics.spaceSM) {
                        Image(systemName: "mic.slash.fill")
                            .foregroundStyle(TonusStudioColor.rootRingAmber)
                        Text(notice)
                            .font(.subheadline)
                        Spacer()
                    }
                    .padding(TonusMetrics.spaceMD)
                }
            }

            // Inline 2–4 Slot Chord Editor
            slotEditorCard(activeIdx: activeIdx)

            // Drill Configuration Card
            TonusCard(palette: store.palette) {
                VStack(alignment: .leading, spacing: TonusMetrics.spaceMD) {
                    let countInBox = VStack(alignment: .leading, spacing: TonusMetrics.spaceXS) {
                        Text(store.t("practice", "countIn", fallback: "Count-In"))
                            .font(.caption.weight(.semibold))
                            .foregroundStyle(.secondary)
                        Picker(store.t("practice", "countIn", fallback: "Count-In"), selection: Binding(
                            get: { store.trainerCountInBars },
                            set: { store.trainerCountInBars = $0 }
                        )) {
                            Text(verbatim: "0").tag(0)
                            Text(store.t("practice", "barOne", fallback: "1 bar")).tag(1)
                            Text(store.t("practice", "barTwo", fallback: "2 bars")).tag(2)
                        }
                        .pickerStyle(.segmented)
                        .labelsHidden()
                        .disabled(store.trainerPlaying)
                    }
                    let lengthBox = VStack(alignment: .leading, spacing: TonusMetrics.spaceXS) {
                        Text(store.t("practice", "length", fallback: "Length"))
                            .font(.caption.weight(.semibold))
                            .foregroundStyle(.secondary)
                        Picker(store.t("practice", "length", fallback: "Length"), selection: Binding(
                            get: { store.trainerBeatsPerChord },
                            set: { store.setTrainerBeatsPerChord($0) }
                        )) {
                            Text(store.t("practice", "beatsTwoShort", fallback: "2b")).tag(2)
                            Text(store.t("practice", "beatsFourShort", fallback: "4b")).tag(4)
                            Text(store.t("practice", "beatsEightShort", fallback: "8b")).tag(8)
                        }
                        .pickerStyle(.segmented)
                        .labelsHidden()
                    }
                    ViewThatFits(in: .horizontal) {
                        HStack(spacing: TonusMetrics.spaceLG) {
                            countInBox
                            lengthBox
                        }
                        VStack(spacing: TonusMetrics.spaceSM) {
                            countInBox
                            lengthBox
                        }
                    }

                    VStack(alignment: .leading, spacing: TonusMetrics.spaceSM) {
                        Toggle(store.t("practice", "tempoRamp", fallback: "BPM Ramp"), isOn: Binding(
                            get: { store.trainerRampEnabled },
                            set: { store.setTrainerRampEnabled($0) }
                        ))
                        .tonusSwitchToggle(tint: store.uiTint)

                        if store.trainerRampEnabled {
                            ViewThatFits(in: .horizontal) {
                                HStack(spacing: TonusMetrics.spaceLG) {
                                    Stepper(value: Binding(
                                        get: { Int(store.trainerRampTargetBpm) },
                                        set: { store.setTrainerRampTargetBpm(Double($0)) }
                                    ), in: 60...220, step: 4) {
                                        Text(verbatim: String(format: store.t("practice", "targetBpm", fallback: "Target %d BPM"), Int(store.trainerRampTargetBpm)))
                                            .font(.subheadline.weight(.medium).monospacedDigit())
                                            .lineLimit(1)
                                    }
                                    Stepper(value: Binding(
                                        get: { store.trainerRampStepBpm },
                                        set: { val in
                                            store.trainerRampStepBpm = max(0.5, min(20.0, (val * 2.0).rounded() / 2.0))
                                            if store.trainerPlaying { store.pushTrainerConfig() }
                                        }
                                    ), in: 0.5...20, step: 0.5) {
                                        Text(verbatim: "\(store.t("metronome", "stepLabel", fallback: "Step")) \(String(format: store.trainerRampStepBpm.rounded() == store.trainerRampStepBpm ? "%.0f" : "%.1f", store.trainerRampStepBpm))")
                                            .font(.subheadline.weight(.medium).monospacedDigit())
                                            .lineLimit(1)
                                    }
                                    Stepper(value: Binding(
                                        get: { store.trainerRampBarsPerStep },
                                        set: { val in
                                            store.trainerRampBarsPerStep = max(1, min(64, val))
                                            if store.trainerPlaying { store.pushTrainerConfig() }
                                        }
                                    ), in: 1...64, step: 1) {
                                        let unit = store.trainerRampBarsPerStep == 1
                                            ? store.t("metronome", "barSingular", fallback: "bar")
                                            : store.t("metronome", "barPlural", fallback: "bars")
                                        Text(verbatim: "\(store.t("metronome", "everyLabel", fallback: "Every")) \(store.trainerRampBarsPerStep) \(unit)")
                                            .font(.subheadline.weight(.medium).monospacedDigit())
                                            .lineLimit(1)
                                    }
                                }
                                VStack(alignment: .leading, spacing: TonusMetrics.spaceSM) {
                                    Stepper(value: Binding(
                                        get: { Int(store.trainerRampTargetBpm) },
                                        set: { store.setTrainerRampTargetBpm(Double($0)) }
                                    ), in: 60...220, step: 4) {
                                        Text(verbatim: String(format: store.t("practice", "targetBpm", fallback: "Target %d BPM"), Int(store.trainerRampTargetBpm)))
                                            .font(.subheadline.weight(.medium).monospacedDigit())
                                            .lineLimit(1)
                                    }
                                    Stepper(value: Binding(
                                        get: { store.trainerRampStepBpm },
                                        set: { val in
                                            store.trainerRampStepBpm = max(0.5, min(20.0, (val * 2.0).rounded() / 2.0))
                                            if store.trainerPlaying { store.pushTrainerConfig() }
                                        }
                                    ), in: 0.5...20, step: 0.5) {
                                        Text(verbatim: "\(store.t("metronome", "stepLabel", fallback: "Step")) \(String(format: store.trainerRampStepBpm.rounded() == store.trainerRampStepBpm ? "%.0f" : "%.1f", store.trainerRampStepBpm))")
                                            .font(.subheadline.weight(.medium).monospacedDigit())
                                            .lineLimit(1)
                                    }
                                    Stepper(value: Binding(
                                        get: { store.trainerRampBarsPerStep },
                                        set: { val in
                                            store.trainerRampBarsPerStep = max(1, min(64, val))
                                            if store.trainerPlaying { store.pushTrainerConfig() }
                                        }
                                    ), in: 1...64, step: 1) {
                                        let unit = store.trainerRampBarsPerStep == 1
                                            ? store.t("metronome", "barSingular", fallback: "bar")
                                            : store.t("metronome", "barPlural", fallback: "bars")
                                        Text(verbatim: "\(store.t("metronome", "everyLabel", fallback: "Every")) \(store.trainerRampBarsPerStep) \(unit)")
                                            .font(.subheadline.weight(.medium).monospacedDigit())
                                            .lineLimit(1)
                                    }
                                }
                            }
                            if store.trainerBpm >= store.trainerRampTargetBpm {
                                Text(store.t("practice", "rampTargetTooLow", fallback: "Raise Target BPM above current BPM to ramp up."))
                                    .font(.caption)
                                    .foregroundStyle(TonusStudioColor.rootRingAmber)
                            }
                        }

                        Toggle(store.t("practice", "micCheck", fallback: "Tone Match (Mic)"), isOn: Binding(
                            get: { store.trainerMicCheckEnabled },
                            set: { store.setTrainerMicCheckEnabled($0) }
                        ))
                        .tonusSwitchToggle(tint: store.uiTint)
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(TonusMetrics.spaceLG)
            }
        }
    }

    private var playStopButton: some View {
        Button {
            store.toggleTrainerPlayback()
        } label: {
            Label(
                store.trainerPlaying ? store.t("practice", "stop", fallback: "Stop") : store.t("practice", "play", fallback: "Play"),
                systemImage: store.trainerPlaying ? "stop.fill" : "play.fill"
            )
            .foregroundStyle(store.trainerPlaying ? store.palette.onFlatIndicator : store.palette.accentContrast)
            .lineLimit(1)
        }
        .tonusSolidProminentButtonStyle(
            fill: store.trainerPlaying ? store.palette.flatIndicator : (store.usesSystemAccent ? Color.accentColor : store.palette.accent),
            foreground: store.trainerPlaying ? store.palette.onFlatIndicator : store.palette.accentContrast
        )
        .fixedSize(horizontal: true, vertical: false)
        .help(store.t("practice", "playStopHelp", fallback: "Play or stop practice loop (Space)"))
    }

    private var bpmStepper: some View {
        Stepper(value: Binding(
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
    }

    @ViewBuilder
    private var stageBadges: some View {
        if let pat = store.activeLibPattern,
           let best = store.trainerProgress.patternBestBpm[pat.id],
           best >= 20 {
            Text(verbatim: "\(store.t("practice", "bestBpm", fallback: "Best")) \(Int(best.rounded())) BPM")
                .font(.caption.weight(.semibold).monospacedDigit())
                .lineLimit(1)
                .fixedSize(horizontal: true, vertical: false)
                .padding(.horizontal, TonusMetrics.spaceSM)
                .padding(.vertical, TonusMetrics.spaceXS)
                .background(Capsule().fill(store.palette.accentSoft))
                .foregroundStyle(store.palette.accentBright)
        }

        if store.trainerMicCheckEnabled {
            let pct = Int(Double(store.trainerFrame.micMatchScoreQ8) / 255.0 * 100.0)
            Text(verbatim: String(format: store.t("practice", "matchPct", fallback: "Match %d%%"), pct))
                .font(.subheadline.weight(.bold).monospacedDigit())
                .lineLimit(1)
                .fixedSize(horizontal: true, vertical: false)
                .foregroundStyle(pct >= 65 ? store.palette.accentBright : .secondary)
        }
    }

    private var stageTransportControls: some View {
        HStack(spacing: TonusMetrics.spaceMD) {
            playStopButton
            bpmStepper
            stageBadges
        }
    }

    private func beatAnticipationDots(count: Int, activeBeat: Int) -> some View {
        let isCountIn = store.trainerPlaying && store.trainerFrame.inCountIn
        let countInActive = max(0, count - Int(store.trainerFrame.countInBeatsLeft))
        return HStack(spacing: TonusMetrics.spaceXS) {
            ForEach(0..<count, id: \.self) { idx in
                let lit = store.trainerPlaying && (isCountIn ? idx == min(count - 1, countInActive) : idx == activeBeat)
                let dotColor = isCountIn ? TonusStudioColor.rootRingAmber : store.palette.accentBright
                ZStack {
                    Circle()
                        .fill(lit ? dotColor : Color.primary.opacity(TonusMetrics.opacitySubtle * 0.45))
                    Circle()
                        .strokeBorder(lit ? dotColor : store.palette.borderStrong, lineWidth: lit ? TonusMetrics.strokeThin : TonusMetrics.hairline)
                    Text(verbatim: "\(idx + 1)")
                        .font(.caption2.weight(.bold).monospacedDigit())
                        .foregroundStyle(lit ? store.palette.accentContrast : .secondary)
                }
                .frame(width: TonusMetrics.drillBeatDotSize, height: TonusMetrics.drillBeatDotSize)
            }
        }
        .accessibilityLabel(store.t("metronome", "beatLabel", fallback: "Beat"))
    }

    private func slotEditorCard(activeIdx: Int) -> some View {
        let flats = store.useFlatsForDisplay
        let starredCount = store.starredChords.compactMap(TonusChordText.parseChordKey).count
        let atSlotCap = store.trainerCustomSlots.count >= 4
        return TonusCard(palette: store.palette) {
            VStack(alignment: .leading, spacing: TonusMetrics.spaceSM) {
                let titleText = Text(verbatim: String(format: store.t("practice", "chordSlotsTitle", fallback: "Chord Slots (%d/4)"), store.trainerCustomSlots.count))
                    .font(.subheadline.weight(.semibold).monospacedDigit())
                    .lineLimit(1)
                let loadMenu = Menu {
                    if starredCount >= 2 {
                        Section(store.t("practice", "starredLabel", fallback: "Starred")) {
                            Button {
                                store.loadStarredChordsIntoTrainerCustomSlots()
                            } label: {
                                Text(verbatim: String(format: store.t("practice", "loadFromStarred", fallback: "Load from Starred (%d)"), min(4, starredCount)))
                                    .monospacedDigit()
                            }
                        }
                    }
                    if !store.practicePresets.isEmpty {
                        Section(store.t("practice", "starterDrillsLabel", fallback: "Starter Drills")) {
                            ForEach(store.practicePresets) { preset in
                                Menu(store.presetDisplayName(preset)) {
                                    ForEach(preset.steps) { step in
                                        Button {
                                            store.loadStarterDrillStep(preset: preset, step: step)
                                        } label: {
                                            Text(verbatim: "\(store.presetStepTitle(step)) (\(step.startBpm)→\(step.targetBpm) BPM)")
                                                .monospacedDigit()
                                        }
                                    }
                                }
                            }
                        }
                    }
                    Section(store.t("practice", "progressionsLabel", fallback: "Progressions")) {
                        ForEach(store.progressions) { prog in
                            Button(store.progressionDisplayName(prog)) {
                                store.loadProgressionIntoTrainerCustomSlots(prog)
                            }
                        }
                    }
                } label: {
                    Label(store.t("practice", "loadProgression", fallback: "Load Progression"), systemImage: "music.note.list")
                        .font(.caption.weight(.semibold))
                }
                .menuStyle(.borderlessButton)
                .fixedSize(horizontal: true, vertical: false)
                .help(store.t("practice", "loadProgressionHelp", fallback: "Load a chord progression or starter drill"))

                let addBtn = Button {
                    store.addTrainerCustomSlot(rootPC: store.chordRootPC, quality: store.chordQuality)
                } label: {
                    Image(systemName: "plus.circle")
                        .frame(minWidth: TonusMetrics.controlHeightMac - TonusMetrics.spaceXS, minHeight: TonusMetrics.controlHeightMac - TonusMetrics.spaceXS)
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .disabled(atSlotCap)
                .help(atSlotCap
                    ? store.t("practice", "maxFourSlotsHint", fallback: "Max 4 slots")
                    : store.t("practice", "addChordSlot", fallback: "Add chord slot"))
                .accessibilityLabel(store.t("practice", "addChordSlot", fallback: "Add chord slot"))

                ViewThatFits(in: .horizontal) {
                    HStack(spacing: TonusMetrics.spaceSM) {
                        titleText
                        Spacer(minLength: TonusMetrics.spaceSM)
                        loadMenu
                        if atSlotCap {
                            Text(store.t("practice", "maxFourShort", fallback: "Max 4"))
                                .font(.caption2.weight(.medium).monospacedDigit())
                                .foregroundStyle(.tertiary)
                        }
                        addBtn
                    }
                    VStack(alignment: .leading, spacing: TonusMetrics.spaceXS) {
                        HStack(spacing: TonusMetrics.spaceSM) {
                            titleText
                            Spacer(minLength: TonusMetrics.spaceXS)
                            if atSlotCap {
                                Text(store.t("practice", "maxFourShort", fallback: "Max 4"))
                                    .font(.caption2.weight(.medium).monospacedDigit())
                                    .foregroundStyle(.tertiary)
                            }
                            addBtn
                        }
                        loadMenu
                    }
                }

                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: TonusMetrics.spaceSM) {
                        ForEach(Array(store.trainerCustomSlots.enumerated()), id: \.offset) { idx, pair in
                            let sym = TonusChordText.chordSymbol(rootPC: pair.0, quality: pair.1, flats: flats)
                            let isActive = store.trainerPlaying && idx == activeIdx
                            let slotPopoverBinding = Binding(
                                get: { editingSlotIndex == idx },
                                set: { if !$0 { editingSlotIndex = nil } }
                            )
                            HStack(spacing: TonusMetrics.spaceZero) {
                                Button {
                                    editingSlotIndex = idx
                                } label: {
                                    HStack(spacing: TonusMetrics.spaceXS) {
                                        Text(verbatim: "\(idx + 1)")
                                            .font(.caption2.monospacedDigit())
                                            .foregroundStyle(isActive ? store.palette.accentContrast.opacity(TonusMetrics.opacityStrong) : .secondary)
                                        Text(sym)
                                            .font(.subheadline.weight(.bold))
                                    }
                                    .padding(.horizontal, TonusMetrics.spaceMD)
                                    .frame(minHeight: TonusMetrics.controlHeightMac)
                                    .contentShape(Rectangle())
                                }
                                .buttonStyle(.plain)
                                .help(store.t("practice", "editSlotHelp", fallback: "Edit chord slot"))
                                .accessibilityLabel(String(format: store.t("practice", "editSlot", fallback: "Edit slot %d: %@"), idx + 1, sym))
                                .popover(isPresented: slotPopoverBinding) {
                                    #if os(macOS)
                                    slotPopover(idx: idx, pair: pair, flats: flats)
                                        .frame(width: TonusMetrics.chordEditorPopoverWidth, height: TonusMetrics.chordEditorPopoverHeight)
                                    #else
                                    ScrollView {
                                        slotPopover(idx: idx, pair: pair, flats: flats)
                                    }
                                    .frame(maxWidth: .infinity, minHeight: TonusMetrics.chordEditorPopoverHeight)
                                    #endif
                                }

                                if store.trainerCustomSlots.count > 2 {
                                    Rectangle()
                                        .fill(isActive ? store.palette.accentContrast.opacity(TonusMetrics.opacityMedium) : store.palette.borderStrong)
                                        .frame(width: TonusMetrics.hairline, height: TonusMetrics.spaceLG)

                                    Button {
                                        store.removeTrainerCustomSlot(at: idx)
                                    } label: {
                                        Image(systemName: "xmark")
                                            .font(.caption2.weight(.semibold))
                                            .foregroundStyle(isActive ? store.palette.accentContrast : .secondary)
                                            .frame(minWidth: TonusMetrics.controlHeightMac - TonusMetrics.spaceXS, minHeight: TonusMetrics.controlHeightMac)
                                            .contentShape(Rectangle())
                                    }
                                    .buttonStyle(.plain)
                                    .padding(.horizontal, TonusMetrics.spaceXXS)
                                    .help(store.t("practice", "removeSlotHelp", fallback: "Remove chord slot"))
                                    .accessibilityLabel(String(format: store.t("practice", "removeSlot", fallback: "Remove slot %d"), idx + 1))
                                }
                            }
                            .background(
                                RoundedRectangle(cornerRadius: TonusMetrics.radiusSM, style: .continuous)
                                    .fill(isActive ? store.palette.accent : Color.primary.opacity(TonusMetrics.opacitySubtle * 0.5))
                            )
                            .overlay(
                                RoundedRectangle(cornerRadius: TonusMetrics.radiusSM, style: .continuous)
                                    .strokeBorder(isActive ? store.palette.accentBright : store.palette.borderSubtle, lineWidth: TonusMetrics.hairline)
                            )
                            .foregroundStyle(isActive ? store.palette.accentContrast : .primary)
                        }
                    }
                }
                .tonusHorizontalScrollFade()
            }
            .padding(TonusMetrics.spaceMD)
        }
    }

    private func slotPopover(idx: Int, pair: (UInt8, UInt8), flats: Bool) -> some View {
        ChordSlotPickerPopover(
            title: String(format: store.t("practice", "slotTitle", fallback: "Slot %d"), idx + 1),
            rootPC: pair.0,
            quality: pair.1,
            flats: flats,
            palette: store.palette,
            rootLabel: store.t("practice", "rootLabel", fallback: "Root"),
            qualityLabel: store.t("practice", "qualityLabel", fallback: "Quality"),
            removeLabel: store.t("practice", "removeLabel", fallback: "Remove"),
            doneLabel: store.t("practice", "doneLabel", fallback: "Done"),
            qualityTitleProvider: { store.chordQualityTitle(UInt8($0)) },
            canRemove: store.trainerCustomSlots.count > 2,
            onSelect: { r, q in
                store.updateTrainerCustomSlot(at: idx, rootPC: r, quality: q)
            },
            onRemove: {
                editingSlotIndex = nil
                store.removeTrainerCustomSlot(at: idx)
            },
            onClose: {
                editingSlotIndex = nil
            }
        )
    }
}

struct PracticeChordPreviews: View {
    static let previewCardWidth: CGFloat = TonusMetrics.chordMiniDiagramWidth + 2 * TonusMetrics.spaceSM

    let store: TonusStore
    let slots: [TrainerSlotDisplay]
    let upcoming: [Int]
    var inspectedSlotIndex: Int? = nil
    var pausedSlotIndex: Int? = nil
    var onSelectSlot: ((Int) -> Void)? = nil

    // Match the sequencer's cyclic order, including during count-in and live slot edits.
    static func upcomingIndices(count: Int, active: Int) -> [Int] {
        guard count > 1 else { return [] }
        return (1..<min(count, 4)).map { (active + $0) % count }
    }

    var body: some View {
        let previews = ForEach(upcoming, id: \.self) { index in
            previewCard(slots[index], index: index, isNext: index == upcoming.first)
        }
        if upcoming.count == 3 {
            ViewThatFits(in: .horizontal) {
                HStack(spacing: TonusMetrics.spaceMD) { previews }
                VStack(spacing: TonusMetrics.spaceSM) {
                    previewCard(slots[upcoming[0]], index: upcoming[0], isNext: true)
                    HStack(spacing: TonusMetrics.spaceSM) {
                        ForEach(upcoming.dropFirst(), id: \.self) { index in
                            previewCard(slots[index], index: index, isNext: false)
                        }
                    }
                }
                VStack(spacing: TonusMetrics.spaceSM) { previews }
            }
        } else {
            ViewThatFits(in: .horizontal) {
                HStack(spacing: TonusMetrics.spaceMD) { previews }
                VStack(spacing: TonusMetrics.spaceSM) { previews }
            }
        }
    }

    @ViewBuilder
    private func previewCard(_ slot: TrainerSlotDisplay, index: Int, isNext: Bool) -> some View {
        let label = "\(index + 1) · \(slot.symbol)"
        let next = store.t("practice", "nextChord", fallback: "Next")
        let fullLabel = isNext ? "\(next): \(label)" : label
        let isInspected = inspectedSlotIndex == index
        let isPausedHeld = pausedSlotIndex == index
        let cardContent = VStack(spacing: TonusMetrics.spaceXS) {
            Text(verbatim: fullLabel)
                .font(.caption.weight(.semibold))
                .foregroundStyle((isNext || isInspected) ? store.palette.accentBright : Color.secondary)
                .multilineTextAlignment(.center)
                .fixedSize(horizontal: false, vertical: true)
                .frame(width: TonusMetrics.chordMiniDiagramWidth)
            FretboardDiagramView(
                voicing: slot.voicing,
                palette: store.palette,
                displayMode: store.chordDisplayMode,
                leftHanded: store.leftHanded,
                mini: true
            )
        }
        .padding(TonusMetrics.spaceSM)
        .background(
            RoundedRectangle(cornerRadius: TonusMetrics.radiusMD, style: .continuous)
                .fill((isNext || isInspected) ? store.palette.accentSoft : Color.primary.opacity(TonusMetrics.opacitySubtle * 0.35))
        )
        .overlay(
            RoundedRectangle(cornerRadius: TonusMetrics.radiusMD, style: .continuous)
                .strokeBorder(
                    (isPausedHeld || isInspected) ? store.palette.accentBright : Color.clear,
                    lineWidth: isPausedHeld ? TonusMetrics.strokeMed : TonusMetrics.strokeThin
                )
        )

        if let onSelectSlot {
            Button {
                onSelectSlot(index)
            } label: {
                cardContent
                    #if os(iOS)
                    .frame(minWidth: TonusMetrics.touchMin, minHeight: TonusMetrics.touchMin)
                    #endif
                    .contentShape(RoundedRectangle(cornerRadius: TonusMetrics.radiusMD, style: .continuous))
            }
            .buttonStyle(.plain)
            .accessibilityLabel(fullLabel)
            .accessibilityHint(store.t("chords", "tapToHear", fallback: "Tap to hear"))
        } else {
            cardContent
                .accessibilityElement(children: .combine)
                .accessibilityLabel(fullLabel)
        }
    }
}

struct ChordSlotPickerPopover: View {
    let title: String
    let rootPC: UInt8
    let quality: UInt8
    let flats: Bool
    let palette: TonusPalette
    var rootLabel: String = "Root"
    var qualityLabel: String = "Quality"
    var removeLabel: String = "Remove"
    var doneLabel: String = "Done"
    var qualityTitleProvider: (Int) -> String = { TonusChordText.qualityNames[$0] }
    var canRemove: Bool = false
    let onSelect: (UInt8, UInt8) -> Void
    var onRemove: (() -> Void)?
    let onClose: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: TonusMetrics.spaceMD) {
            HStack {
                Text(title)
                    .font(.headline)
                Spacer()
                Text(TonusChordText.chordSymbol(rootPC: rootPC, quality: quality, flats: flats))
                    .font(.headline.weight(.bold))
                    .foregroundStyle(palette.accentBright)
            }

            VStack(alignment: .leading, spacing: TonusMetrics.spaceXS) {
                Text(rootLabel)
                    .font(.caption.weight(.semibold))
                    .foregroundStyle(.secondary)
                LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: TonusMetrics.spaceXS), count: 6), spacing: TonusMetrics.spaceXS) {
                    ForEach(0..<12, id: \.self) { pc in
                        let active = Int(rootPC) == pc
                        Button {
                            onSelect(UInt8(pc), quality)
                        } label: {
                            Text(TonusChordText.rootName(UInt8(pc), flats: flats))
                                .font(.caption.weight(active ? .bold : .medium))
                                .frame(maxWidth: .infinity, minHeight: TonusMetrics.controlHeightMac - TonusMetrics.spaceXS)
                                .background(RoundedRectangle(cornerRadius: TonusMetrics.radiusXS, style: .continuous).fill(active ? palette.accent : Color.primary.opacity(TonusMetrics.opacitySubtle * 0.45)))
                                .foregroundStyle(active ? palette.accentContrast : .primary)
                        }
                        .buttonStyle(.plain)
                    }
                }
            }

            VStack(alignment: .leading, spacing: TonusMetrics.spaceXS) {
                Text(qualityLabel)
                    .font(.caption.weight(.semibold))
                    .foregroundStyle(.secondary)
                LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: TonusMetrics.spaceXS), count: 4), spacing: TonusMetrics.spaceXS) {
                    ForEach(0..<TonusChordText.qualityNames.count, id: \.self) { q in
                        let active = Int(quality) == q
                        Button {
                            onSelect(rootPC, UInt8(q))
                        } label: {
                            Text(qualityTitleProvider(q))
                                .font(.caption2.weight(active ? .bold : .medium))
                                .lineLimit(1)
                                .frame(maxWidth: .infinity, minHeight: TonusMetrics.controlHeightMac - TonusMetrics.spaceXS)
                                .background(RoundedRectangle(cornerRadius: TonusMetrics.radiusXS, style: .continuous).fill(active ? palette.accent : Color.primary.opacity(TonusMetrics.opacitySubtle * 0.45)))
                                .foregroundStyle(active ? palette.accentContrast : .primary)
                        }
                        .buttonStyle(.plain)
                    }
                }
            }

            HStack {
                if canRemove, let onRemove {
                    Button(role: .destructive, action: onRemove) {
                        Label(removeLabel, systemImage: "trash")
                    }
                    .controlSize(.small)
                }
                Spacer()
                Button(doneLabel, action: onClose)
                    .tonusGlassButtonStyle(prominent: true)
                    .tint(palette.usesSystemAccent ? Color.accentColor : palette.accent)
                    .controlSize(.small)
            }
        }
        .tint(palette.usesSystemAccent ? nil : palette.accentBright)
        .padding(TonusMetrics.spaceLG)
        #if os(macOS)
        .frame(width: TonusMetrics.chordEditorPopoverWidth, height: TonusMetrics.chordEditorPopoverHeight)
        #else
        .frame(maxWidth: .infinity, minHeight: TonusMetrics.chordEditorPopoverHeight)
        #endif
    }
}
