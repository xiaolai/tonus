import SwiftUI
import TonusCore
#if os(macOS)
import AppKit
#endif

public struct SettingsView: View {
    let store: TonusStore
    @Environment(\.dynamicTypeSize) private var dynamicTypeSize
    @Environment(\.tonusAdaptive) private var adaptive
    @State private var versionTapCount = 0
    @State private var lastVersionTap = Date.distantPast

    public init(store: TonusStore) {
        self.store = store
    }

    private var prefersMenuPickers: Bool {
        dynamicTypeSize.isAccessibilitySize || adaptive.sizeClass <= .compact
    }

    private var appVersionText: String {
        let info = Bundle.main.infoDictionary
        let short = (info?["CFBundleShortVersionString"] as? String) ?? "1.2.0"
        let build = (info?["CFBundleVersion"] as? String) ?? "7"
        return "\(short) (\(build))"
    }

    private var noiseGateDbText: String {
        let rms = max(store.noiseGateRms, 1e-5)
        let db = 20.0 * log10(rms)
        if store.debugModeEnabled {
            return String(format: "%.0f dB (%.4f)", db, store.noiseGateRms)
        }
        return String(format: "%.0f dB", db)
    }

    public var body: some View {
        Form {
            Section(store.t("settings", "appearanceSection", fallback: "Appearance")) {
                Picker(store.t("settings", "language", fallback: "Language"), selection: Binding(
                    get: { store.lang },
                    set: { val in store.lang = val; store.saveState() }
                )) {
                    ForEach(TonusLang.allCases) { lg in
                        Text(lg.nativeName).tag(lg)
                    }
                }
                .pickerStyle(.menu)

                Picker(store.t("settings", "theme", fallback: "Theme"), selection: Binding(
                    get: { store.theme },
                    set: { val in store.theme = val; store.saveState() }
                )) {
                    ForEach(TonusThemeID.allCases) { th in
                        let modeSuffix: String = switch th {
                        case .auto: store.t("themes", "modeAuto", fallback: "Auto")
                        case .paper: store.t("themes", "modeLight", fallback: "Light")
                        case .emerald, .amber, .cobalt: store.t("themes", "modeDark", fallback: "Dark")
                        }
                        let title = store.t("themes", th.rawValue, fallback: th.rawValue.capitalized)
                        HStack(spacing: TonusMetrics.spaceSM) {
                            if th == .auto {
                                ZStack {
                                    Circle()
                                        .fill(Color.white)
                                    Circle()
                                        .fill(Color.black.opacity(TonusMetrics.opacityStrong))
                                        .mask(
                                            HStack(spacing: TonusMetrics.spaceZero) {
                                                Color.clear
                                                Color.black
                                            }
                                        )
                                    Circle()
                                        .strokeBorder(Color.accentColor, lineWidth: TonusMetrics.strokeMed)
                                }
                                .frame(width: TonusMetrics.iconSmall, height: TonusMetrics.iconSmall)
                            } else {
                                Circle()
                                    .fill(th.palette.surfaceTint)
                                    .overlay(
                                        Circle()
                                            .strokeBorder(th.palette.accentBright, lineWidth: TonusMetrics.strokeMed)
                                    )
                                    .frame(width: TonusMetrics.iconSmall, height: TonusMetrics.iconSmall)
                            }
                            Text(verbatim: "\(title) · \(modeSuffix)")
                        }
                        .tag(th)
                    }
                }
            }

            Section(store.t("settings", "instrumentSection", fallback: "Instrument")) {
                Picker(store.t("settings", "headstockStyle", fallback: "Headstock Style"), selection: Binding(
                    get: { store.headstockStyle },
                    set: { val in store.headstockStyle = val; store.saveState() }
                )) {
                    ForEach(TonusHeadstockStyle.allCases) { hs in
                        Text(store.t("headstock", hs.rawValue, fallback: hs.rawValue.capitalized)).tag(hs)
                    }
                }
                .modifier(AdaptiveSegmentedPickerStyleModifier(useMenu: prefersMenuPickers))
                .disabled(store.currentPreset?.instrument != "guitar" || (store.currentPreset?.stringCount ?? 6) != 6 || (store.currentPreset?.pairedCourses ?? false))

                Picker(store.t("settings", "stringMaterial", fallback: "String Type"), selection: Binding(
                    get: { store.stringMaterial },
                    set: { val in store.stringMaterial = val; store.syncEngine() }
                )) {
                    Text(store.t("settings", "stringSteel", fallback: "Steel")).tag(TonusMaterialKind.steel)
                    Text(store.t("settings", "stringNylon", fallback: "Nylon")).tag(TonusMaterialKind.nylon)
                }
                .modifier(AdaptiveSegmentedPickerStyleModifier(useMenu: dynamicTypeSize.isAccessibilitySize))

                Toggle(store.t("settings", "leftHandedTitle", fallback: "Left-Handed"), isOn: Binding(
                    get: { store.leftHanded },
                    set: { val in store.leftHanded = val; store.saveState() }
                ))
                .tonusSwitchToggle(tint: store.uiTint)
            }

            Section {
                if store.availableInputs.isEmpty {
                    LabeledContent(store.t("settings", "inputDevice", fallback: "Input Device")) {
                        Text(store.t("settings", "noInputDevices", fallback: "No input devices found"))
                            .foregroundStyle(.secondary)
                    }
                } else {
                    Picker(store.t("settings", "inputDevice", fallback: "Input Device"), selection: Binding(
                        get: { store.selectedInputId },
                        set: { id in store.selectInputDevice(id) }
                    )) {
                        ForEach(store.availableInputs) { dev in
                            Text(store.localizedInputDeviceName(dev.name)).tag(dev.id)
                        }
                    }
                }

                LabeledContent {
                    HStack(spacing: TonusMetrics.spaceMD) {
                        Slider(
                            value: Binding(
                                get: { min(TonusMetrics.noiseGateMaxRms, max(TonusMetrics.noiseGateMinRms, store.noiseGateRms)) },
                                set: { val in
                                    let snapped = (val / TonusMetrics.noiseGateStepRms).rounded() * TonusMetrics.noiseGateStepRms
                                    store.setNoiseGateRms(snapped)
                                }
                            ),
                            in: TonusMetrics.noiseGateMinRms...TonusMetrics.noiseGateMaxRms
                        )
                        .tint(store.uiTint)
                        Text(verbatim: noiseGateDbText)
                            .font(.callout.monospacedDigit())
                            .foregroundStyle(.secondary)
                            .lineLimit(1)
                            .frame(
                                minWidth: store.debugModeEnabled ? TonusMetrics.settingsReadoutWideMinWidth : TonusMetrics.settingsReadoutMinWidth,
                                alignment: .trailing
                            )
                        if abs(store.noiseGateRms - TonusMetrics.noiseGateDefaultRms) > 1e-5 {
                            Button {
                                store.setNoiseGateRms(TonusMetrics.noiseGateDefaultRms)
                            } label: {
                                Image(systemName: "arrow.counterclockwise")
                                    .frame(minWidth: TonusMetrics.controlHeightMac - TonusMetrics.spaceXS, minHeight: TonusMetrics.controlHeightMac - TonusMetrics.spaceXS)
                                    .contentShape(Rectangle())
                            }
                            .controlSize(.small)
                            .buttonStyle(.bordered)
                            .help(store.t("settings", "resetGateHelp", fallback: "Reset noise gate to default"))
                            .accessibilityLabel(store.t("settings", "resetGateHelp", fallback: "Reset noise gate to default"))
                        }
                    }
                } label: {
                    Text(store.t("settings", "sensitivityTitle", fallback: "Mic Sensitivity"))
                }
            } header: {
                Text(store.t("settings", "audioSection", fallback: "Audio & Input"))
            } footer: {
                Text(store.t("settings", "sensitivityDesc", fallback: "Noise gate threshold — lower picks up quiet nylon guitars; higher ignores room noise."))
                    .font(.caption)
                    .foregroundStyle(.secondary)
            }

            Section(store.t("settings", "a4Title", fallback: "A4 Reference")) {
                VStack(alignment: .leading, spacing: TonusMetrics.spaceSM) {
                    LabeledContent {
                        HStack(spacing: TonusMetrics.spaceMD) {
                            Slider(
                                value: Binding(
                                    get: { store.a4Hz },
                                    set: { val in store.a4Hz = val.rounded(); store.syncEngine() }
                                ),
                                in: 415...466
                            )
                            .tint(store.uiTint)
                            Text(verbatim: "\(Int(store.a4Hz)) Hz")
                                .monospacedDigit()
                                .foregroundStyle(.secondary)
                                .lineLimit(1)
                                .frame(minWidth: TonusMetrics.settingsReadoutMinWidth, alignment: .trailing)
                        }
                    } label: {
                        Text(verbatim: "A4")
                    }

                    TonusFlowLayout(
                        spacing: TonusMetrics.spaceSM,
                        lineSpacing: TonusMetrics.spaceXS,
                        alignment: dynamicTypeSize.isAccessibilitySize ? .leading : .trailing
                    ) {
                        ForEach(TonusMetrics.a4QuickPresets, id: \.self) { hz in
                            let active = Int(store.a4Hz.rounded()) == Int(hz)
                            Button {
                                store.a4Hz = hz
                                store.syncEngine()
                            } label: {
                                Text(verbatim: "\(Int(hz)) Hz")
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
                            .accessibilityAddTraits(active ? .isSelected : [])
                        }
                    }
                    .frame(maxWidth: .infinity, alignment: dynamicTypeSize.isAccessibilitySize ? .leading : .trailing)
                }

                Picker(store.t("settings", "temperamentTitle", fallback: "Temperament"), selection: Binding(
                    get: { store.temperament },
                    set: { val in store.temperament = val; store.syncEngine() }
                )) {
                    Text(store.t("settings", "tempEqual", fallback: "Equal (ET)")).tag(TonusTemperamentKind.equal)
                    Text(store.t("settings", "tempJust", fallback: "Just")).tag(TonusTemperamentKind.just)
                    Text(store.t("settings", "tempPythagorean", fallback: "Pythagorean")).tag(TonusTemperamentKind.pythagorean)
                    Text(store.t("settings", "tempMeantone", fallback: "Meantone")).tag(TonusTemperamentKind.meantone)
                    Text(store.t("settings", "tempSweetened", fallback: "Sweetened")).tag(TonusTemperamentKind.sweetened)
                }

                Picker(store.t("settings", "accidentalTitle", fallback: "Accidentals"), selection: Binding(
                    get: { store.accidentalPref },
                    set: { val in store.accidentalPref = val; store.syncEngine() }
                )) {
                    Text(store.t("settings", "accAuto", fallback: "Auto")).tag(TonusAccidentalKind.auto)
                    Text(store.t("settings", "accSharps", fallback: "Sharps (#)")).tag(TonusAccidentalKind.sharps)
                    Text(store.t("settings", "accFlats", fallback: "Flats (b)")).tag(TonusAccidentalKind.flats)
                }
                .modifier(AdaptiveSegmentedPickerStyleModifier(useMenu: prefersMenuPickers))
            }

            Section {
                Picker(store.t("settings", "toleranceTitle", fallback: "Accuracy"), selection: Binding(
                    get: { store.toleranceCents },
                    set: { val in store.toleranceCents = val; store.syncEngine() }
                )) {
                    Text(store.t("settings", "tolTight", fallback: "±2 Pro")).tag(2.0)
                    Text(store.t("settings", "tolNormal", fallback: "±4 Std")).tag(4.0)
                    Text(store.t("settings", "tolWide", fallback: "±6 Easy")).tag(6.0)
                }
                .modifier(AdaptiveSegmentedPickerStyleModifier(useMenu: prefersMenuPickers))

                Toggle(store.t("settings", "chimeTitle", fallback: "In-Tune Chime"), isOn: Binding(
                    get: { store.soundEnabled },
                    set: { val in store.soundEnabled = val; store.syncEngine() }
                ))
                .tonusSwitchToggle(tint: store.uiTint)

                LabeledContent {
                    HStack(spacing: TonusMetrics.spaceMD) {
                        Slider(
                            value: Binding(
                                get: { Double(store.chimeBlankMs) },
                                set: { val in store.chimeBlankMs = UInt32((val / 100.0).rounded() * 100.0); store.syncEngine() }
                            ),
                            in: 0...1800
                        )
                        .tint(store.uiTint)
                        Text(verbatim: "\(store.chimeBlankMs) ms")
                            .monospacedDigit()
                            .foregroundStyle(.secondary)
                            .lineLimit(1)
                            .frame(minWidth: TonusMetrics.settingsReadoutMinWidth, alignment: .trailing)
                    }
                } label: {
                    Text(store.t("settings", "chimeBlankTitle", fallback: "Chime Blank Window"))
                }
                .disabled(!store.soundEnabled)

                Toggle(store.t("settings", "hapticsTitle", fallback: "Haptic Pulse"), isOn: Binding(
                    get: { store.hapticsEnabled },
                    set: { val in store.hapticsEnabled = val; store.saveState() }
                ))
                .tonusSwitchToggle(tint: store.uiTint)

                LabeledContent {
                    Button(store.t("settings", "resetTuned", fallback: "Reset tuned markers")) {
                        store.resetTunedStrings()
                    }
                    .buttonStyle(.bordered)
                    .disabled(store.tunedStrings.isEmpty)
                } label: {
                    Text(store.t("settings", "tunedStringsLabel", fallback: "Tuned strings"))
                }
            } header: {
                Text(store.t("settings", "feedbackSection", fallback: "Detection & Feedback"))
            } footer: {
                #if os(macOS)
                Text(store.t("settings", "hapticsDescMac", fallback: "Uses Force Touch trackpad feedback on supported Macs."))
                    .font(.caption)
                    .foregroundStyle(.secondary)
                #endif
            }

            if store.developerModeUnlocked || store.debugModeEnabled {
                Section {
                    Toggle(store.t("settings", "debugMode", fallback: "Debug Mode"), isOn: Binding(
                        get: { store.debugModeEnabled },
                        set: { val in
                            if val != store.debugModeEnabled {
                                store.toggleDebugMode()
                            }
                        }
                    ))
                    .tonusSwitchToggle(tint: store.palette.flatIndicator)
                } header: {
                    Text(store.t("settings", "developerSection", fallback: "Developer"))
                } footer: {
                    Text(store.t("settings", "developerFooter", fallback: "Shortcut: ⌘⇧D · Shows live DSP telemetry and records local WAV + JSONL sessions while enabled."))
                        .font(.caption)
                        .foregroundStyle(.secondary)
                }
            }

            #if os(macOS) && !APP_STORE && canImport(Sparkle)
            if TonusUpdater.shared.isConfigured {
                Section {
                    Toggle(
                        store.t("settings", "autoCheckUpdates", fallback: "Check for updates automatically"),
                        isOn: Binding(
                            get: { TonusUpdater.shared.automaticallyChecksForUpdates },
                            set: { TonusUpdater.shared.setAutomaticallyChecksForUpdates($0) }
                        )
                    )
                    .tonusSwitchToggle(tint: store.uiTint)

                    Button(store.t("settings", "checkForUpdates", fallback: "Check for Updates…")) {
                        TonusUpdater.shared.checkForUpdates()
                    }
                    .disabled(!TonusUpdater.shared.canCheckForUpdates)
                } header: {
                    Text(store.t("settings", "updatesSection", fallback: "Updates"))
                } footer: {
                    Text(store.t("settings", "autoCheckUpdatesFooter", fallback: "Checks signed Sparkle 2 updates from GitHub Releases. Mac App Store builds handle updates via the App Store."))
                        .font(.caption)
                        .foregroundStyle(.secondary)
                }
            }
            #endif

            Section(store.t("settings", "aboutSection", fallback: "About")) {
                Button {
                    handleVersionRowClick()
                } label: {
                    LabeledContent(store.t("settings", "version", fallback: "Version")) {
                        Text(verbatim: appVersionText)
                            .monospacedDigit()
                            .foregroundStyle(.secondary)
                    }
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel("\(store.t("settings", "version", fallback: "Version")) \(appVersionText)")
                .accessibilityHint(store.t("settings", "versionHint", fallback: "Option-click or click five times to reveal Developer options"))
            }
        }
        .formStyle(.grouped)
        .tonusScrollEdgeEffect()
        .modifier(SettingsFormBackdropModifier(useNativeBackdrop: store.usesSystemAccent, background: store.palette.surfaceTint))
        .frame(maxWidth: TonusMetrics.settingsMaxWidth)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .onAppear {
            store.refreshAvailableInputs()
        }
    }

    private func handleVersionRowClick() {
        #if os(macOS)
        if NSEvent.modifierFlags.contains(.option) {
            store.unlockDeveloperMode()
            versionTapCount = 0
            return
        }
        #endif
        let now = Date()
        if now.timeIntervalSince(lastVersionTap) > 2.0 {
            versionTapCount = 1
        } else {
            versionTapCount += 1
        }
        lastVersionTap = now
        if versionTapCount >= 5 {
            store.unlockDeveloperMode()
            versionTapCount = 0
        }
    }
}

private struct SettingsFormBackdropModifier: ViewModifier {
    let useNativeBackdrop: Bool
    let background: Color

    @ViewBuilder
    func body(content: Content) -> some View {
        if useNativeBackdrop {
            content
        } else {
            content
                .scrollContentBackground(.hidden)
                .background(background)
        }
    }
}

private struct AdaptiveSegmentedPickerStyleModifier: ViewModifier {
    let useMenu: Bool

    @ViewBuilder
    func body(content: Content) -> some View {
        if useMenu {
            content.pickerStyle(.menu)
        } else {
            content.pickerStyle(.segmented)
        }
    }
}
