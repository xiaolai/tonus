import SwiftUI
import TonusCore

public struct TunerView: View {
    let store: TonusStore
    @Environment(\.dynamicTypeSize) private var dynamicTypeSize
    @State private var showPicker = false
    @State private var showCapoPopover = false

    public init(store: TonusStore) {
        self.store = store
    }

    public var body: some View {
        ScrollView {
            #if os(macOS)
            let showHint = store.shouldShowTunerHint
            #else
            let showHint = false
            #endif
            VStack(spacing: TonusMetrics.spaceMD) {
                topBarRow
                ViewThatFits(in: .horizontal) {
                    TunerSplitLayout(
                        gap: TonusMetrics.spaceLG,
                        primaryFraction: TonusMetrics.tunerPrimaryFraction,
                        idealWidth: TonusMetrics.tunerSplitMinWidth
                    ) {
                        TunerGaugeView(store: store)
                        HeadstockView(store: store)
                    }
                    .frame(minWidth: TonusMetrics.tunerSplitMinWidth)

                    VStack(spacing: TonusMetrics.spaceMD) {
                        TunerGaugeView(store: store)
                        HeadstockView(store: store)
                    }
                }
                #if os(macOS)
                if showHint {
                    firstRunHintBanner
                }
                #endif
            }
            .padding(.horizontal, TonusMetrics.spaceXL)
            .padding(.vertical, TonusMetrics.spaceMD)
        }
        .tonusScrollEdgeEffect()
        .sheet(isPresented: $showPicker) {
            TuningPickerSheet(store: store)
                #if os(macOS)
                .frame(
                    minWidth: TonusMetrics.tuningPickerMinWidth,
                    idealWidth: TonusMetrics.tuningPickerIdealWidth,
                    minHeight: TonusMetrics.tuningPickerMinHeight,
                    idealHeight: TonusMetrics.tuningPickerIdealHeight
                )
                #endif
        }
        .onAppear {
            if store.fixtureShowCapoPopover {
                showCapoPopover = true
            }
        }
    }

    #if os(macOS)
    private var firstRunHintText: String {
        store.t("tuner", "firstRunHint", fallback: "Pluck any string or press ⌘L to listen · Press ⌘/ for shortcuts")
    }

    private var firstRunHintBanner: some View {
        HStack(spacing: TonusMetrics.spaceSM) {
            Image(systemName: "sparkles")
                .font(.caption)
                .foregroundStyle(store.palette.accentBright)
            Text(firstRunHintText)
                .font(.caption)
                .foregroundStyle(.secondary)
                .lineLimit(1)
                .minimumScaleFactor(0.85)
            Spacer(minLength: TonusMetrics.spaceXS)
            Button {
                store.dismissTunerHint()
            } label: {
                Image(systemName: "xmark")
                    .font(.caption2.weight(.semibold))
                    .foregroundStyle(.secondary)
                    .frame(width: TonusMetrics.menuBarStepperSize, height: TonusMetrics.tunerHintMinHeight)
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel(store.t("tuner", "dismissHint", fallback: "Dismiss hint"))
            .help(store.t("tuner", "dismissHint", fallback: "Dismiss hint"))
        }
        .padding(.horizontal, TonusMetrics.spaceMD)
        .frame(minHeight: TonusMetrics.tunerHintMinHeight)
        .background(
            RoundedRectangle(cornerRadius: TonusMetrics.radiusSM, style: .continuous)
                .fill(store.palette.wellTop.opacity(store.palette.cardOpacity))
        )
        .accessibilityIdentifier("tuner-first-run-hint")
    }
    #endif

    private var topBarRow: some View {
        let showCapo = store.currentPreset?.headstockType != "none"
        return ViewThatFits(in: .horizontal) {
            HStack(spacing: TonusMetrics.spaceMD) {
                presetPickerButton
                    .fixedSize(horizontal: true, vertical: false)
                if showCapo {
                    capoControlButton
                        .fixedSize(horizontal: true, vertical: false)
                }
                Spacer(minLength: TonusMetrics.spaceSM)
                materialPicker
                    .fixedSize(horizontal: true, vertical: false)
            }
            VStack(alignment: .leading, spacing: TonusMetrics.spaceSM) {
                HStack(spacing: TonusMetrics.spaceSM) {
                    presetPickerButton
                        .fixedSize(horizontal: true, vertical: false)
                    if showCapo {
                        capoControlButton
                            .fixedSize(horizontal: true, vertical: false)
                    }
                }
                materialPicker
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            VStack(alignment: .leading, spacing: TonusMetrics.spaceSM) {
                presetPickerButton
                if showCapo {
                    capoControlButton
                }
                materialPicker
            }
            .frame(maxWidth: .infinity, alignment: .leading)
        }
    }

    private var capoButtonTitle: String {
        if store.tunerCapoFret > 0 {
            return String(format: store.t("tuner", "capoActivePill", fallback: "Capo +%d"), Int(store.tunerCapoFret))
        }
        if store.capoDetectMode {
            if store.capoEstimate.state == .detected && store.capoEstimate.estimatedCapo > 0 {
                return String(format: store.t("tuner", "capoSuggestedPill", fallback: "Capo +%d?"), Int(store.capoEstimate.estimatedCapo))
            }
            return store.t("tuner", "capoDetectingShort", fallback: "Detecting…")
        }
        if store.capoEstimate.state == .detected && store.capoEstimate.estimatedCapo > 0 {
            return String(format: store.t("tuner", "capoSuggestedPill", fallback: "Capo +%d?"), Int(store.capoEstimate.estimatedCapo))
        }
        if store.capoFret > 0 {
            return String(format: store.t("tuner", "capoChordsPill", fallback: "Capo %d (Chords)"), Int(store.capoFret))
        }
        return store.t("tuner", "capoLabel", fallback: "Capo")
    }

    private var capoButtonForeground: Color {
        if store.tunerCapoFret > 0 || store.capoDetectMode || (store.capoEstimate.state == .detected && store.capoEstimate.estimatedCapo > 0) {
            return store.palette.accentBright
        }
        if store.capoFret > 0 {
            return TonusStudioColor.rootRingAmber
        }
        return .secondary
    }

    private var capoButtonFill: Color {
        if store.tunerCapoFret > 0 {
            return store.palette.accentSoft
        }
        if store.capoDetectMode || (store.capoEstimate.state == .detected && store.capoEstimate.estimatedCapo > 0) {
            return store.palette.accentSoft.opacity(TonusMetrics.opacityStrong)
        }
        if store.capoFret > 0 {
            return TonusStudioColor.rootRingAmber.opacity(TonusMetrics.opacitySoft)
        }
        return store.palette.cardSurface
    }

    private var capoButtonBorder: Color {
        if store.tunerCapoFret > 0 {
            return store.palette.accentBright.opacity(TonusMetrics.opacityMedium)
        }
        if store.capoDetectMode || (store.capoEstimate.state == .detected && store.capoEstimate.estimatedCapo > 0) {
            return store.palette.accentBright.opacity(TonusMetrics.opacitySoft)
        }
        if store.capoFret > 0 {
            return TonusStudioColor.rootRingAmber.opacity(TonusMetrics.opacityMedium)
        }
        return store.palette.borderStrong
    }

    private var capoControlButton: some View {
        Button {
            showCapoPopover.toggle()
        } label: {
            HStack(spacing: TonusMetrics.spaceXS) {
                if store.capoDetectMode && store.tunerCapoFret == 0 && store.capoEstimate.state != .detected {
                    Circle()
                        .fill(store.palette.accentBright)
                        .frame(width: TonusMetrics.gaugeStatusDotSize, height: TonusMetrics.gaugeStatusDotSize)
                } else {
                    Image(systemName: store.tunerCapoFret > 0 || store.capoFret > 0 ? "line.3.horizontal.decrease.circle.fill" : "line.3.horizontal.decrease.circle")
                }
                Text(verbatim: capoButtonTitle)
                    .lineLimit(1)
                    .minimumScaleFactor(0.85)
            }
            .font(.subheadline.weight(.semibold).monospacedDigit())
            .foregroundStyle(capoButtonForeground)
            .padding(.horizontal, TonusMetrics.spaceSM)
            .padding(.vertical, TonusMetrics.spaceXS)
            .frame(minHeight: TonusMetrics.controlHeightMac)
            .background(
                Capsule(style: .continuous)
                    .fill(capoButtonFill)
            )
            .overlay(
                Capsule(style: .continuous)
                    .strokeBorder(capoButtonBorder, lineWidth: TonusMetrics.hairline)
            )
            .contentShape(Capsule(style: .continuous))
        }
        .buttonStyle(.plain)
        .popover(isPresented: $showCapoPopover, arrowEdge: .bottom) {
            #if os(macOS)
            CapoPopoverView(store: store) {
                showCapoPopover = false
            }
            .frame(width: TonusMetrics.capoPopoverWidth, height: TonusMetrics.capoPopoverHeight)
            #else
            ScrollView {
                CapoPopoverView(store: store) {
                    showCapoPopover = false
                }
            }
            .frame(minWidth: TonusMetrics.capoPopoverWidth, idealWidth: TonusMetrics.capoPopoverWidth, minHeight: TonusMetrics.capoPopoverHeight)
            #endif
        }
        .help(store.t("tuner", "capoPopoverHelp", fallback: "Detect capo position or tune with a capo (0–12)"))
        .accessibilityLabel(capoButtonTitle)
        .accessibilityIdentifier("tuner-capo-button")
    }

    private var presetPickerButton: some View {
        Button {
            showPicker = true
        } label: {
            HStack(spacing: TonusMetrics.spaceSM) {
                let active = store.currentPreset
                let familyId = active?.resolvedFamily ?? "guitar"
                let presetTitle = active.map { store.localizedPresetName($0) } ?? "Standard"
                let familyTitle = store.localizedFamilyName(familyId)
                let displayName: String = {
                    guard let active else { return presetTitle }
                    if active.isCustomPreset || active.id == "chromatic" {
                        return presetTitle
                    }
                    if active.instrument == "violin" || active.instrument == "viola" || active.instrument == "cello" || active.instrument == "double_bass" {
                        let instName = store.localizedInstrumentName(active.instrument)
                        if presetTitle.lowercased().hasPrefix(instName.lowercased()) {
                            return presetTitle
                        }
                        return "\(instName) · \(presetTitle)"
                    }
                    return "\(familyTitle) · \(presetTitle)"
                }()
                let badge = active.flatMap { TuningCatalogHelper.compactBadge(for: $0) }
                Image(systemName: TuningCatalogHelper.familyIcon(for: familyId))
                    .foregroundStyle(store.palette.accentBright)
                Text(displayName)
                    .font(.headline)
                    .foregroundStyle(.primary)
                    .lineLimit(dynamicTypeSize.isAccessibilitySize ? 2 : 1)
                    .minimumScaleFactor(0.85)
                if let badge {
                    Text(badge)
                        .font(.system(size: TonusMetrics.tuningBadgeFontSize, weight: .semibold, design: .rounded))
                        .foregroundStyle(store.palette.accentBright)
                        .padding(.horizontal, TonusMetrics.spaceXS + TonusMetrics.spaceXXS)
                        .padding(.vertical, TonusMetrics.spaceXXS)
                        .background(
                            Capsule(style: .continuous)
                                .fill(store.palette.accentSoft)
                        )
                        .lineLimit(1)
                }
                Image(systemName: "chevron.down")
                    .font(.caption)
                    .foregroundStyle(.secondary)
            }
            .padding(.horizontal, TonusMetrics.spaceMD)
            .padding(.vertical, TonusMetrics.spaceXS)
            .frame(minHeight: TonusMetrics.controlHeightMac)
            .background(
                RoundedRectangle(cornerRadius: TonusMetrics.radiusSM, style: .continuous)
                    .fill(store.palette.cardSurface)
            )
            .overlay(
                RoundedRectangle(cornerRadius: TonusMetrics.radiusSM, style: .continuous)
                    .strokeBorder(store.palette.borderStrong, lineWidth: TonusMetrics.hairline)
            )
            .contentShape(RoundedRectangle(cornerRadius: TonusMetrics.radiusSM, style: .continuous))
        }
        .buttonStyle(.plain)
        .help(store.t("tuner", "presetPickerHelp", fallback: "Choose instrument and tuning preset"))
        .accessibilityIdentifier("tuner-preset-picker-button")
    }

    @ViewBuilder
    private var materialPicker: some View {
        if store.currentPreset?.instrument == "guitar" {
            Picker("Material", selection: Binding(
                get: { store.stringMaterial },
                set: { val in
                    store.stringMaterial = val
                    store.syncEngine()
                }
            )) {
                Text(store.t("settings", "stringSteel", fallback: "Steel")).tag(TonusMaterialKind.steel)
                Text(store.t("settings", "stringNylon", fallback: "Nylon")).tag(TonusMaterialKind.nylon)
            }
            .pickerStyle(.segmented)
            .labelsHidden()
            .frame(maxWidth: TonusMetrics.sidebarMinWidth)
        }
    }
}

/// Proportional 7:5 split layout matching `archive/spike-pwa` (`lg:col-span-7` / `lg:col-span-5`)
/// while sizing both cards cleanly to the taller natural height with zero clipping.
private struct TunerSplitLayout: Layout {
    let gap: CGFloat
    let primaryFraction: CGFloat
    let idealWidth: CGFloat

    private func columnWidths(for totalWidth: CGFloat) -> (CGFloat, CGFloat) {
        let usable = max(0, totalWidth - gap)
        let preferredSecondary = usable * (1.0 - primaryFraction)
        let w1 = max(min(TonusMetrics.headstockMinColumnWidth, usable * 0.5), preferredSecondary)
        let w0 = max(0, usable - w1)
        return (w0, w1)
    }

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let totalW: CGFloat
        if let pw = proposal.width, pw.isFinite {
            totalW = max(idealWidth, pw)
        } else {
            totalW = idealWidth
        }
        guard subviews.count == 2 else {
            return subviews.first?.sizeThatFits(proposal) ?? .zero
        }
        let (w0, w1) = columnWidths(for: totalW)
        let s0 = subviews[0].sizeThatFits(ProposedViewSize(width: w0, height: nil))
        let s1 = subviews[1].sizeThatFits(ProposedViewSize(width: w1, height: nil))
        return CGSize(width: totalW, height: max(s0.height, s1.height))
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        guard subviews.count == 2 else { return }
        let (w0, w1) = columnWidths(for: bounds.width)
        subviews[0].place(
            at: CGPoint(x: bounds.minX, y: bounds.minY),
            anchor: .topLeading,
            proposal: ProposedViewSize(width: w0, height: bounds.height)
        )
        subviews[1].place(
            at: CGPoint(x: bounds.minX + w0 + gap, y: bounds.minY),
            anchor: .topLeading,
            proposal: ProposedViewSize(width: w1, height: bounds.height)
        )
    }
}

public struct CapoPopoverView: View {
    let store: TonusStore
    let onDismiss: () -> Void
    @State private var manualFret: UInt8 = 0

    public init(store: TonusStore, onDismiss: @escaping () -> Void) {
        self.store = store
        self.onDismiss = onDismiss
    }

    private var isChromatic: Bool {
        store.currentPreset?.headstockType == "none"
    }

    private var stringCount: Int {
        max(1, store.currentPreset?.strings.count ?? 6)
    }

    private var supportsAutoCapo: Bool {
        guard let preset = store.currentPreset, preset.headstockType != "none" else { return false }
        let n = preset.strings.count
        return n >= 3 && n <= 12 && Set(preset.strings.map(\.midi)).count >= 3
    }

    private var estimate: TonusCapoEstimateSnapshot {
        store.capoEstimate
    }

    public var body: some View {
        VStack(alignment: .leading, spacing: TonusMetrics.spaceSM) {
            HStack(spacing: TonusMetrics.spaceSM) {
                Text(store.t("tuner", "capoLabel", fallback: "Capo"))
                    .font(.headline)
                Spacer(minLength: TonusMetrics.spaceXS)
                if supportsAutoCapo {
                    Toggle(store.t("tuner", "capoDetectToggle", fallback: "Detect"), isOn: Binding(
                        get: { store.capoDetectMode },
                        set: { store.setCapoDetectMode($0) }
                    ))
                    .tonusSwitchToggle(tint: store.palette.accent, expands: false, compact: true)
                    .controlSize(.small)
                    .font(.subheadline.weight(.medium))
                    .accessibilityIdentifier("capo-detect-toggle")
                }
            }

            statusCard

            HStack(spacing: TonusMetrics.spaceSM) {
                Text(store.t("tuner", "capoLabel", fallback: "Capo"))
                    .font(.subheadline.weight(.medium))
                    .foregroundStyle(.secondary)
                Spacer(minLength: TonusMetrics.spaceXS)
                Text(verbatim: String(format: store.t("tuner", "capoFretValue", fallback: "Fret %d"), Int(manualFret)))
                    .font(.subheadline.weight(.semibold).monospacedDigit())
                    .lineLimit(1)
                Stepper(
                    store.t("tuner", "capoLabel", fallback: "Capo"),
                    value: Binding(
                        get: { Int(manualFret) },
                        set: { manualFret = UInt8(max(0, min(12, $0))) }
                    ),
                    in: 0...12
                )
                .labelsHidden()
                .controlSize(.small)
            }

            HStack(spacing: TonusMetrics.spaceSM) {
                if !isChromatic {
                    capoActionButton(store.t("tuner", "capoTuneAction", fallback: "Tune at Capo"), prominent: true, fullWidth: true, disabled: manualFret == 0 && store.tunerCapoFret == 0) {
                        store.applyTunerCapo(manualFret, syncChords: false); onDismiss()
                    }
                }
                capoActionButton(store.t("tuner", "capoChordsOnlyAction", fallback: "Chords only"), prominent: false, fullWidth: true) {
                    store.setCapoFret(manualFret); onDismiss()
                }
            }

            HStack(spacing: TonusMetrics.spaceSM) {
                Button(role: .destructive) {
                    store.applyTunerCapo(0, syncChords: true)
                    manualFret = 0
                } label: {
                    Text(store.t("tuner", "removeCapo", fallback: "Remove Capo"))
                }
                .buttonStyle(.plain)
                .font(.caption.weight(.medium))
                .foregroundStyle((store.tunerCapoFret > 0 || store.capoFret > 0) ? store.palette.flatIndicator : .secondary)
                .disabled(store.tunerCapoFret == 0 && store.capoFret == 0)

                Spacer(minLength: TonusMetrics.spaceXS)

                Button(store.t("shortcuts", "done", fallback: "Done")) {
                    onDismiss()
                }
                .buttonStyle(.bordered)
                .controlSize(.small)
            }
        }
        .padding(TonusMetrics.spaceMD)
        #if os(macOS)
        .frame(width: TonusMetrics.capoPopoverWidth, height: TonusMetrics.capoPopoverHeight, alignment: .topLeading)
        #else
        .frame(minWidth: TonusMetrics.capoPopoverWidth, alignment: .topLeading)
        #endif
        .background(store.palette.cardSurface)
        .tint(store.uiTint)
        .onAppear {
            let initial = store.tunerCapoFret > 0 ? store.tunerCapoFret : store.capoFret
            manualFret = min(12, initial)
        }
        .accessibilityIdentifier("capo-popover")
    }

    private var statusCard: some View {
        ZStack(alignment: .topLeading) {
            RoundedRectangle(cornerRadius: TonusMetrics.radiusSM, style: .continuous)
                .fill(store.palette.wellTop.opacity(store.palette.cardOpacity))
            RoundedRectangle(cornerRadius: TonusMetrics.radiusSM, style: .continuous)
                .strokeBorder(store.palette.borderSubtle, lineWidth: TonusMetrics.hairline)
            VStack(alignment: .leading, spacing: TonusMetrics.spaceXS) {
                if supportsAutoCapo {
                    progressDotsRow
                }
                statusBody
            }
            .padding(TonusMetrics.spaceSM)
        }
        .frame(height: TonusMetrics.capoStatusCardMinHeight)
        .frame(maxWidth: .infinity, alignment: .topLeading)
    }

    private var progressDotsRow: some View {
        let count = min(12, stringCount)
        let activeMatchedMask: UInt16 = store.tunerCapoFret > 0
            ? UInt16((1 << count) - 1)
            : estimate.matchedStringMask
        let distinguishingMask: UInt16 = estimate.state == .ambiguous ? estimate.distinguishingStringMask : 0
        return HStack(spacing: TonusMetrics.spaceXS) {
            ForEach(0..<count, id: \.self) { idx in
                let matched = (activeMatchedMask & (UInt16(1) << idx)) != 0
                let distinguish = (distinguishingMask & (UInt16(1) << idx)) != 0
                Circle()
                    .fill(matched ? store.palette.accentBright : Color.primary.opacity(TonusMetrics.opacitySubtle))
                    .overlay(
                        Circle()
                            .strokeBorder(
                                distinguish ? TonusStudioColor.rootRingAmber : (matched ? .clear : store.palette.borderStrong),
                                lineWidth: distinguish ? TonusMetrics.strokeThin : TonusMetrics.hairline
                            )
                    )
                    .frame(width: TonusMetrics.capoProgressDotSize, height: TonusMetrics.capoProgressDotSize)
            }
            Spacer(minLength: TonusMetrics.spaceXS)
            Text(verbatim: store.tunerCapoFret > 0
                ? "+\(store.tunerCapoFret)"
                : "\(Int(estimate.observationCount))/\(count)")
                .font(.caption.monospacedDigit().weight(.semibold))
                .foregroundStyle(.secondary)
        }
    }

    @ViewBuilder
    private var statusBody: some View {
        if isChromatic {
            Text(store.t("tuner", "capoChromaticHint", fallback: "Auto detection requires a stringed instrument preset."))
                .font(.caption)
                .foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
        } else if !supportsAutoCapo {
            Text(store.t("tuner", "capoDistinctPitchesHint", fallback: "Auto detection requires at least 3 distinct string pitches."))
                .font(.caption)
                .foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
        } else if store.tunerCapoFret > 0 && !store.capoDetectMode {
            VStack(alignment: .leading, spacing: TonusMetrics.spaceXXS) {
                Text(verbatim: String(format: store.t("tuner", "capoTunedAt", fallback: "Tuner shifted +%d"), Int(store.tunerCapoFret)))
                    .font(.subheadline.weight(.semibold))
                    .foregroundStyle(store.palette.accentBright)
                Text(verbatim: store.activeTuningSummaryText())
                    .font(.caption.monospaced())
                    .foregroundStyle(.secondary)
                    .lineLimit(1)
            }
        } else {
            switch estimate.state {
            case .detected where estimate.estimatedCapo > 0:
                HStack(spacing: TonusMetrics.spaceSM) {
                    VStack(alignment: .leading, spacing: TonusMetrics.spaceXXS) {
                        Text(verbatim: String(format: store.t("tuner", "capoDetectedTitle", fallback: "Capo +%d detected"), Int(estimate.estimatedCapo)))
                            .font(.subheadline.weight(.semibold))
                            .foregroundStyle(store.palette.accentBright)
                            .lineLimit(1)
                        Text(verbatim: String(format: store.t("tuner", "capoMatchedCount", fallback: "%d/%d matched"), Int(estimate.matchedCount), stringCount))
                            .font(.caption.monospacedDigit())
                            .foregroundStyle(.secondary)
                    }
                    Spacer(minLength: TonusMetrics.spaceXS)
                    capoActionButton(String(format: store.t("tuner", "capoApplyShort", fallback: "Apply +%d"), Int(estimate.estimatedCapo)), prominent: true, compact: true) {
                        store.applyTunerCapo(estimate.estimatedCapo, syncChords: true); onDismiss()
                    }
                }
            case .ambiguous:
                let hintStrings = store.capoMaskStringNames(estimate.distinguishingStringMask)
                HStack(spacing: TonusMetrics.spaceSM) {
                    VStack(alignment: .leading, spacing: TonusMetrics.spaceXXS) {
                        Text(verbatim: String(format: store.t("tuner", "capoAmbiguousTitle", fallback: "Capo +%d or +%d?"), Int(estimate.estimatedCapo), Int(estimate.runnerUpCapo)))
                            .font(.subheadline.weight(.semibold))
                            .foregroundStyle(TonusStudioColor.rootRingAmber)
                            .lineLimit(1)
                        if !hintStrings.isEmpty {
                            Text(verbatim: String(format: store.t("tuner", "capoPluckHint", fallback: "Pluck %@"), hintStrings))
                                .font(.caption)
                                .foregroundStyle(.secondary)
                                .lineLimit(1)
                                .minimumScaleFactor(0.8)
                        }
                    }
                    Spacer(minLength: TonusMetrics.spaceXS)
                    HStack(spacing: TonusMetrics.spaceXS) {
                        capoActionButton("+\(estimate.estimatedCapo)", prominent: true, compact: true) {
                            store.applyTunerCapo(estimate.estimatedCapo, syncChords: true); onDismiss()
                        }
                        capoActionButton("+\(estimate.runnerUpCapo)", prominent: false, compact: true) {
                            store.applyTunerCapo(estimate.runnerUpCapo, syncChords: true); onDismiss()
                        }
                    }
                }
            case .noCapo:
                VStack(alignment: .leading, spacing: TonusMetrics.spaceXXS) {
                    Text(store.t("tuner", "capoNoCapoTitle", fallback: "No capo detected"))
                        .font(.subheadline.weight(.semibold))
                        .foregroundStyle(.secondary)
                    Text(store.t("tuner", "capoNoCapoHint", fallback: "Strings match open tuning."))
                        .font(.caption)
                        .foregroundStyle(.tertiary)
                }
            case .needMore:
                VStack(alignment: .leading, spacing: TonusMetrics.spaceXXS) {
                    Text(store.t("tuner", "capoNeedMoreTitle", fallback: "Need more strings"))
                        .font(.subheadline.weight(.semibold))
                    Text(store.t("tuner", "capoNeedMoreHint", fallback: "Pluck each open string one by one."))
                        .font(.caption)
                        .foregroundStyle(.secondary)
                        .lineLimit(2)
                }
            default:
                Text(store.t("tuner", "capoIdleHint", fallback: "Turn on Detect and pluck open strings, or pick a fret below."))
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
    }

    private func capoActionButton(_ title: String, prominent: Bool, fullWidth: Bool = false, compact: Bool = false, disabled: Bool = false, action: @escaping () -> Void) -> some View {
        let shape = RoundedRectangle(cornerRadius: TonusMetrics.radiusXS, style: .continuous)
        return Button(action: action) {
            Text(verbatim: title)
                .font((compact ? Font.caption : Font.subheadline).weight(prominent ? .bold : .medium).monospacedDigit())
                .lineLimit(1)
                .padding(.horizontal, compact ? TonusMetrics.spaceSM : TonusMetrics.spaceZero)
                .padding(.vertical, compact ? TonusMetrics.spaceXS : TonusMetrics.spaceZero)
                .frame(maxWidth: fullWidth ? .infinity : nil)
                .frame(height: compact ? nil : TonusMetrics.controlHeightMac - TonusMetrics.spaceXS)
                .foregroundStyle(disabled ? Color.secondary : (prominent ? store.palette.accentContrast : Color.primary))
                .background(shape.fill(disabled ? Color.primary.opacity(TonusMetrics.opacitySubtle * 0.6) : (prominent ? store.palette.accent : Color.primary.opacity(TonusMetrics.opacitySubtle))))
                .overlay(shape.strokeBorder(prominent ? .clear : store.palette.borderStrong, lineWidth: TonusMetrics.hairline))
                .contentShape(shape)
        }
        .buttonStyle(.plain)
        .disabled(disabled)
    }
}
