#if os(macOS)
import AppKit
import SwiftUI

/// Lightweight macOS MenuBarExtra popover hosting a mini chromatic pitch readout,
/// quick metronome / Tap Tempo controls, and "Open Tonus" window activator.
/// Reads live `@Observable` `TonusStore` properties with zero extra timers or polling when closed.
public struct TonusMenuBarView: View {
    @Bindable var store: TonusStore
    @Environment(\.openWindow) private var openWindow
    @Environment(\.colorScheme) private var colorScheme

    public init(store: TonusStore) {
        self.store = store
    }

    private var summary: MenuBarPitchSummary {
        store.menuBarPitchSummary()
    }

    private var statusColor: Color {
        if summary.hasSignal {
            return store.palette.pitchColor(
                cents: summary.cents,
                toleranceCents: store.toleranceCents,
                inTune: summary.inTune
            )
        }
        return store.micActive ? store.palette.accentBright : .secondary
    }

    private var groupedFill: Color {
        store.palette.cardSurface.opacity(store.palette.cardOpacity)
    }

    public var body: some View {
        VStack(alignment: .leading, spacing: TonusMetrics.spaceMD) {
            if let errorMessage = store.audioErrorMessage {
                menuBarErrorBanner(errorMessage)
            }
            quickTunerSection
            quickTempoSection
            footerRow
        }
        .padding(TonusMetrics.spaceMD)
        .frame(width: TonusMetrics.menuBarPopoverWidth)
        .background(store.palette.surfaceTint)
        .environment(\.colorScheme, store.effectivePreferredColorScheme ?? colorScheme)
        .preferredColorScheme(store.effectivePreferredColorScheme)
        .tint(store.uiTint)
        .onAppear {
            store.syncMacAppearance()
            store.updateSystemColorScheme(isDark: colorScheme == .dark)
        }
        .onChange(of: store.effectivePreferredColorScheme) { _, _ in
            store.syncMacAppearance()
        }
        .onChange(of: colorScheme) { _, scheme in
            store.updateSystemColorScheme(isDark: scheme == .dark)
        }
    }

    private var quickTunerSection: some View {
        VStack(alignment: .leading, spacing: TonusMetrics.spaceSM) {
            HStack(spacing: TonusMetrics.spaceXS) {
                Circle()
                    .fill(statusColor)
                    .frame(width: TonusMetrics.gaugeStatusDotSize, height: TonusMetrics.gaugeStatusDotSize)
                    .opacity(store.micActive || summary.hasSignal ? 1 : TonusMetrics.opacityMedium)
                Text(store.t("menuBar", "tunerTitle", fallback: "Quick Tuner"))
                    .font(.caption.weight(.semibold))
                    .foregroundStyle(.secondary)
                Spacer(minLength: TonusMetrics.spaceXS)
                Button {
                    store.toggleMic()
                } label: {
                    Label(
                        store.micActive
                            ? store.t("menuBar", "stop", fallback: "Stop")
                            : store.t("menuBar", "listen", fallback: "Listen"),
                        systemImage: store.micActive ? "mic.fill" : "mic"
                    )
                    .font(.caption.weight(.semibold))
                }
                .tonusGlassButtonStyle(prominent: store.micActive)
                .tint(store.micActive ? store.uiTint : nil)
                .controlSize(.small)
            }

            HStack(alignment: .center, spacing: TonusMetrics.spaceMD) {
                Text(verbatim: summary.noteLabel)
                    .font(.system(size: TonusMetrics.menuBarNoteSize, weight: .heavy, design: .rounded))
                    .foregroundStyle(summary.inTune ? store.palette.accentBright : .primary)
                    .monospacedDigit()
                    .lineLimit(1)
                    .minimumScaleFactor(0.8)
                    .frame(width: TonusMetrics.menuBarNoteWidth, alignment: .leading)
                VStack(alignment: .leading, spacing: TonusMetrics.spaceXXS) {
                    Text(verbatim: summary.centsLabel)
                        .font(.callout.weight(.semibold).monospacedDigit())
                        .foregroundStyle(summary.hasSignal ? statusColor : .secondary)
                        .lineLimit(1)
                    Text(verbatim: summary.hzLabel)
                        .font(.caption2.monospacedDigit())
                        .foregroundStyle(.secondary)
                        .lineLimit(1)
                }
                Spacer(minLength: TonusMetrics.spaceZero)
            }

            HStack(spacing: TonusMetrics.spaceXS) {
                Text(verbatim: "♭")
                    .font(.caption2.weight(.semibold))
                    .foregroundStyle(.secondary)
                chromaticCentsBar
                Text(verbatim: "♯")
                    .font(.caption2.weight(.semibold))
                    .foregroundStyle(.secondary)
            }
        }
        .padding(TonusMetrics.spaceSM)
        .background(
            RoundedRectangle(cornerRadius: TonusMetrics.radiusMD, style: .continuous)
                .fill(groupedFill)
        )
        .overlay(
            RoundedRectangle(cornerRadius: TonusMetrics.radiusMD, style: .continuous)
                .strokeBorder(store.palette.borderSubtle, lineWidth: TonusMetrics.hairline)
        )
    }

    private var chromaticCentsBar: some View {
        GeometryReader { geo in
            let w = geo.size.width
            let thumb = TonusMetrics.menuBarCentsThumbSize
            let travel = max(TonusMetrics.spaceZero, w - thumb)
            let norm = (summary.centsNorm + 1) * 0.5
            let thumbX = travel * norm

            ZStack(alignment: .leading) {
                Capsule()
                    .fill(Color.primary.opacity(TonusMetrics.opacitySubtle))
                    .frame(height: TonusMetrics.menuBarCentsBarHeight)
                Rectangle()
                    .fill(store.palette.accentBright.opacity(TonusMetrics.opacityStrong))
                    .frame(width: TonusMetrics.strokeMed, height: TonusMetrics.menuBarCentsBarHeight)
                    .position(x: w * 0.5, y: TonusMetrics.menuBarCentsThumbSize * 0.5)
                Circle()
                    .fill(summary.hasSignal ? statusColor : .secondary.opacity(TonusMetrics.opacityMedium))
                    .frame(width: thumb, height: thumb)
                    .offset(x: thumbX)
            }
        }
        .frame(height: TonusMetrics.menuBarCentsThumbSize)
        .accessibilityLabel(store.t("tuner", "pitchGauge", fallback: "Pitch gauge"))
        .accessibilityValue(summary.hasSignal ? summary.centsLabel : store.t("tuner", "noSignal", fallback: "No signal"))
    }

    private var quickTempoSection: some View {
        VStack(alignment: .leading, spacing: TonusMetrics.spaceSM) {
            HStack {
                Text(store.t("menuBar", "tempoTitle", fallback: "Quick Tempo"))
                    .font(.caption.weight(.semibold))
                    .foregroundStyle(.secondary)
                Spacer(minLength: TonusMetrics.spaceXS)
                Text(verbatim: "\(store.timeSigNum)/\(store.timeSigDen)")
                    .font(.caption2.weight(.semibold).monospaced())
                    .monospacedDigit()
                    .foregroundStyle(.tertiary)
            }

            HStack(spacing: TonusMetrics.spaceSM) {
                Button {
                    store.bpm = max(20, store.bpm - 1)
                    store.syncEngine()
                } label: {
                    Image(systemName: "minus")
                        .frame(width: TonusMetrics.menuBarStepperSize, height: TonusMetrics.menuBarStepperSize)
                }
                .tonusGlassButtonStyle(prominent: false)
                .controlSize(.small)
                .help(store.t("metronome", "decreaseBpm", fallback: "Decrease BPM"))
                .accessibilityLabel(store.t("metronome", "decreaseBpm", fallback: "Decrease BPM"))

                HStack(alignment: .firstTextBaseline, spacing: TonusMetrics.spaceXS) {
                    Text(verbatim: "\(Int(store.bpm.rounded()))")
                        .font(.system(size: TonusMetrics.menuBarBpmSize, weight: .bold, design: .rounded).monospacedDigit())
                        .foregroundStyle(.primary)
                    Text(store.t("rhythms", "bpmLabel", fallback: "BPM"))
                        .font(.caption2.weight(.semibold))
                        .foregroundStyle(.secondary)
                }
                .frame(maxWidth: .infinity)

                Button {
                    store.bpm = min(300, store.bpm + 1)
                    store.syncEngine()
                } label: {
                    Image(systemName: "plus")
                        .frame(width: TonusMetrics.menuBarStepperSize, height: TonusMetrics.menuBarStepperSize)
                }
                .tonusGlassButtonStyle(prominent: false)
                .controlSize(.small)
                .help(store.t("metronome", "increaseBpm", fallback: "Increase BPM"))
                .accessibilityLabel(store.t("metronome", "increaseBpm", fallback: "Increase BPM"))
            }

            HStack(spacing: TonusMetrics.spaceSM) {
                Button {
                    store.toggleMetronome()
                } label: {
                    Label(
                        store.metroRunning
                            ? store.t("metronome", "stop", fallback: "Stop")
                            : store.t("metronome", "start", fallback: "Start"),
                        systemImage: store.metroRunning ? "stop.fill" : "play.fill"
                    )
                    .foregroundStyle(store.metroRunning ? store.palette.onFlatIndicator : store.palette.accentContrast)
                    .frame(maxWidth: .infinity)
                }
                .tonusSolidProminentButtonStyle(
                    fill: store.metroRunning ? store.palette.flatIndicator : (store.usesSystemAccent ? Color.accentColor : store.palette.accent),
                    foreground: store.metroRunning ? store.palette.onFlatIndicator : store.palette.accentContrast,
                    compact: true,
                    fullWidth: true
                )

                Button {
                    store.tapTempo()
                } label: {
                    Text(store.t("metronome", "tap", fallback: "Tap"))
                        .frame(maxWidth: .infinity)
                }
                .tonusGlassButtonStyle(prominent: false)
                .controlSize(.small)
            }
        }
        .padding(TonusMetrics.spaceSM)
        .background(
            RoundedRectangle(cornerRadius: TonusMetrics.radiusMD, style: .continuous)
                .fill(groupedFill)
        )
        .overlay(
            RoundedRectangle(cornerRadius: TonusMetrics.radiusMD, style: .continuous)
                .strokeBorder(store.palette.borderSubtle, lineWidth: TonusMetrics.hairline)
        )
    }

    private var footerRow: some View {
        HStack(spacing: TonusMetrics.spaceSM) {
            Button {
                openMainWindow()
            } label: {
                Label(store.t("menuBar", "openTonus", fallback: "Open Tonus"), systemImage: "macwindow")
                    .font(.subheadline.weight(.semibold))
            }
            .tonusGlassButtonStyle(prominent: false)
            .controlSize(.small)

            Spacer(minLength: TonusMetrics.spaceXS)

            SettingsLink {
                Image(systemName: "gearshape")
                    .font(.subheadline)
                    .foregroundStyle(.primary.opacity(TonusMetrics.opacityStrong))
                    .frame(width: TonusMetrics.menuBarStepperSize, height: TonusMetrics.menuBarStepperSize)
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .help(store.t("nav", "settings", fallback: "Settings"))
            .accessibilityLabel(store.t("nav", "settings", fallback: "Settings"))

            Button {
                NSApp.terminate(nil)
            } label: {
                Text(store.t("menuBar", "quit", fallback: "Quit"))
                    .font(.caption.weight(.medium))
                    .foregroundStyle(.primary.opacity(TonusMetrics.opacityStrong))
            }
            .buttonStyle(.plain)
            .help(store.t("menuBar", "quit", fallback: "Quit"))
        }
    }

    private func menuBarErrorBanner(_ message: String) -> some View {
        VStack(alignment: .leading, spacing: TonusMetrics.spaceXS) {
            HStack(alignment: .top, spacing: TonusMetrics.spaceXS) {
                Image(systemName: "exclamationmark.triangle.fill")
                    .font(.caption)
                    .foregroundStyle(TonusStudioColor.meterClipRose)
                Text(message)
                    .font(.caption2)
                    .foregroundStyle(.primary)
                    .fixedSize(horizontal: false, vertical: true)
                Spacer(minLength: TonusMetrics.spaceXXS)
                Button {
                    store.dismissAudioError()
                } label: {
                    Image(systemName: "xmark")
                        .font(.caption2.weight(.semibold))
                        .foregroundStyle(.primary.opacity(TonusMetrics.opacityStrong))
                }
                .buttonStyle(.borderless)
                .help(store.t("errors", "dismissError", fallback: "Dismiss audio error"))
                .accessibilityLabel(store.t("errors", "dismissError", fallback: "Dismiss audio error"))
            }
            if store.audioErrorNeedsMicSettings {
                Button(store.t("errors", "openMicSettings", fallback: "Open Microphone Settings")) {
                    if let url = URL(string: "x-apple.systempreferences:com.apple.preference.security?Privacy_Microphone") {
                        NSWorkspace.shared.open(url)
                    }
                }
                .controlSize(.mini)
                .tonusGlassButtonStyle(prominent: false)
            }
        }
        .padding(TonusMetrics.spaceSM)
        .background(
            RoundedRectangle(cornerRadius: TonusMetrics.radiusSM, style: .continuous)
                .fill(TonusStudioColor.meterClipRose.opacity(TonusMetrics.opacitySubtle))
        )
        .overlay(
            RoundedRectangle(cornerRadius: TonusMetrics.radiusSM, style: .continuous)
                .strokeBorder(TonusStudioColor.meterClipRose.opacity(TonusMetrics.opacityMedium), lineWidth: TonusMetrics.hairline)
        )
    }

    private func openMainWindow() {
        NSApp.activate(ignoringOtherApps: true)
        if let existing = NSApp.windows.first(where: TonusAppDelegate.isMainWindow) {
            if existing.isMiniaturized {
                existing.deminiaturize(nil)
            }
            existing.makeKeyAndOrderFront(nil)
            return
        }
        openWindow(id: "main")
    }
}
#endif
