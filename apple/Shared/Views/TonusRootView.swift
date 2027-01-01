import SwiftUI
#if os(macOS)
import AppKit
#else
import UIKit
#endif

private struct ShortcutsSheetBindingKey: FocusedValueKey {
    typealias Value = Binding<Bool>
}

extension FocusedValues {
    var showShortcutsSheet: Binding<Bool>? {
        get { self[ShortcutsSheetBindingKey.self] }
        set { self[ShortcutsSheetBindingKey.self] = newValue }
    }
}

public struct TonusRootView: View {
    @Bindable var store: TonusStore
    @Environment(\.colorScheme) private var colorScheme
    @Environment(\.dynamicTypeSize) private var dynamicTypeSize
    @State private var showShortcutsSheet: Bool = false
    @State private var iosDetailSize: CGSize = .zero
    @State private var columnVisibility: NavigationSplitViewVisibility = .all
    @State private var didEnsureInitialSidebar: Bool = false

    public init(store: TonusStore) {
        self.store = store
    }

    public var body: some View {
        Group {
            #if os(macOS)
            macShell
            #else
            iosShell
            #endif
        }
        .preferredColorScheme(store.effectivePreferredColorScheme)
        .environment(\.layoutDirection, store.lang.isRTL ? .rightToLeft : .leftToRight)
        .onAppear {
            #if os(macOS)
            store.syncMacAppearance()
            #endif
            store.updateSystemColorScheme(isDark: colorScheme == .dark)
        }
        .onChange(of: store.effectivePreferredColorScheme) { _, _ in
            #if os(macOS)
            store.syncMacAppearance()
            #endif
        }
        .onChange(of: colorScheme) { _, scheme in
            store.updateSystemColorScheme(isDark: scheme == .dark)
        }
        .focusedSceneValue(\.showShortcutsSheet, $showShortcutsSheet)
        .sheet(isPresented: $showShortcutsSheet) {
            KeyboardShortcutsView(store: store)
                #if os(macOS)
                .frame(
                    minWidth: TonusMetrics.shortcutsSheetWidth,
                    idealWidth: TonusMetrics.shortcutsSheetWidth,
                    minHeight: TonusMetrics.shortcutsSheetMinHeight,
                    idealHeight: TonusMetrics.shortcutsSheetIdealHeight
                )
                #endif
        }
        .background {
            if store.isAuditioningChord {
                Button(store.t("nav", "stopStrings", fallback: "Stop Strings")) {
                    store.stopChordAudition()
                }
                .keyboardShortcut(.escape, modifiers: [])
                .frame(width: TonusMetrics.spaceZero, height: TonusMetrics.spaceZero)
                .opacity(TonusMetrics.spaceZero)
                .accessibilityHidden(true)
            }
        }
    }

    #if os(macOS)
    private var titlebarAppIcon: some View {
        Image("TonusBrandMark")
            .resizable()
            .interpolation(.high)
            .aspectRatio(contentMode: .fit)
            .frame(width: TonusMetrics.titlebarAppIconSize, height: TonusMetrics.titlebarAppIconSize)
            .accessibilityHidden(true)
            .accessibilityIdentifier("titlebar-app-icon")
    }

    private var macShell: some View {
        NavigationSplitView(columnVisibility: $columnVisibility) {
            Group {
                if store.usesSystemAccent {
                    List(TonusTab.macSidebarTabs, selection: $store.selectedTab) { tab in
                        Label(tabLabel(tab), systemImage: tab.systemImage)
                            .tag(tab)
                    }
                } else {
                    List(TonusTab.macSidebarTabs) { tab in
                        let isSelected = store.selectedTab == tab
                        Button {
                            store.selectedTab = tab
                        } label: {
                            HStack(spacing: TonusMetrics.spaceZero) {
                                Label {
                                    Text(tabLabel(tab))
                                        .fontWeight(isSelected ? .semibold : .regular)
                                        .foregroundStyle(isSelected ? store.palette.accentBright : .primary)
                                } icon: {
                                    Image(systemName: tab.systemImage)
                                        .foregroundStyle(isSelected ? store.palette.accentBright : .secondary)
                                }
                                Spacer(minLength: TonusMetrics.spaceZero)
                            }
                            .padding(.vertical, TonusMetrics.spaceXS)
                            .padding(.horizontal, TonusMetrics.spaceSM)
                            .background(
                                RoundedRectangle(cornerRadius: TonusMetrics.radiusSM, style: .continuous)
                                    .fill(isSelected ? store.palette.accentSoft : .clear)
                            )
                            .overlay(
                                RoundedRectangle(cornerRadius: TonusMetrics.radiusSM, style: .continuous)
                                    .strokeBorder(
                                        isSelected ? store.palette.accentBright.opacity(TonusMetrics.opacitySoft) : .clear,
                                        lineWidth: TonusMetrics.hairline
                                    )
                            )
                            .contentShape(RoundedRectangle(cornerRadius: TonusMetrics.radiusSM, style: .continuous))
                        }
                        .buttonStyle(.plain)
                        .listRowInsets(EdgeInsets(top: TonusMetrics.spaceXXS, leading: TonusMetrics.spaceSM, bottom: TonusMetrics.spaceXXS, trailing: TonusMetrics.spaceSM))
                        .listRowSeparator(.hidden)
                        .accessibilityAddTraits(isSelected ? .isSelected : [])
                    }
                }
            }
            .listStyle(.sidebar)
            .tonusScrollEdgeEffect()
            .tint(store.uiTint)
            .navigationSplitViewColumnWidth(min: TonusMetrics.sidebarMinWidth, ideal: TonusMetrics.sidebarIdealWidth, max: TonusMetrics.sidebarMaxWidth)
            .navigationTitle(store.appName)
            .safeAreaInset(edge: .bottom, spacing: TonusMetrics.spaceZero) {
                if let badge = store.fixtureBadge {
                    Text(badge)
                        .font(.caption2.monospaced())
                        .foregroundStyle(.tertiary)
                        .padding(.vertical, TonusMetrics.spaceSM)
                        .padding(.horizontal, TonusMetrics.spaceMD)
                        .frame(maxWidth: .infinity, alignment: .leading)
                }
            }
        } detail: {
            VStack(spacing: TonusMetrics.spaceZero) {
                if store.debugModeEnabled {
                    DebugHudView(store: store)
                }
                if let errorMessage = store.audioErrorMessage {
                    AudioErrorBannerView(store: store, message: errorMessage)
                }
                tabContent(store.selectedTab)
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
            }
            .tint(store.uiTint)
            .background(store.palette.surfaceTint)
            .navigationTitle(tabLabel(store.selectedTab))
            .toolbar(id: "tonus.main.toolbar") {
                if #available(macOS 26.0, *) {
                    ToolbarItem(id: "tonus.title.icon", placement: .navigation) {
                        titlebarAppIcon
                    }
                    .sharedBackgroundVisibility(.hidden)
                    .customizationBehavior(.disabled)
                } else {
                    ToolbarItem(id: "tonus.title.icon", placement: .navigation) {
                        titlebarAppIcon
                    }
                    .customizationBehavior(.disabled)
                }
                if store.debugModeEnabled {
                    ToolbarItem(id: "tonus.debug", placement: .status) {
                        Button {
                            store.toggleDebugMode()
                        } label: {
                            Label(store.t("nav", "debugActive", fallback: "Debug"), systemImage: "ladybug.fill")
                        }
                        .tint(store.palette.flatIndicator)
                        .help(store.t("nav", "hideDebug", fallback: "Hide Debug Mode (⌘⇧D)"))
                        .accessibilityLabel(store.t("nav", "debugActive", fallback: "Debug Active"))
                    }
                }
            }
        }
        .frame(
            minWidth: TonusMetrics.windowMinWidth,
            idealWidth: TonusMetrics.windowIdealWidth,
            minHeight: TonusMetrics.windowMinHeight,
            idealHeight: TonusMetrics.windowIdealHeight
        )
        .tint(store.uiTint)
        .onAppear {
            if !didEnsureInitialSidebar {
                didEnsureInitialSidebar = true
                columnVisibility = .all
            }
        }
    }
    #else
    private var iosShell: some View {
        GeometryReader { proxy in
            let adaptive = TonusAdaptiveLayout.from(size: proxy.size)
            Group {
                if adaptive.isCompactHeightLandscapeDuo {
                    iosCompactLandscapeShell(adaptive: adaptive, width: proxy.size.width)
                } else if adaptive.useSplitView {
                    iosSplitShell(adaptive: adaptive)
                } else {
                    iosTabShell(adaptive: adaptive)
                }
            }
            .environment(\.tonusAdaptive, adaptive)
        }
        .tint(store.uiTint)
    }

    private func iosTabShell(adaptive: TonusAdaptiveLayout) -> some View {
        TabView(selection: $store.selectedTab) {
            ForEach(TonusTab.allCases) { tab in
                NavigationStack {
                    VStack(spacing: TonusMetrics.spaceZero) {
                        if let errorMessage = store.audioErrorMessage {
                            AudioErrorBannerView(store: store, message: errorMessage)
                        }
                        tabContent(tab)
                            .frame(maxWidth: .infinity, maxHeight: .infinity)
                    }
                    .background(store.palette.surfaceTint)
                    .navigationTitle(tabLabel(tab))
                }
                .tabItem {
                    Label(tabLabel(tab), systemImage: tab.systemImage)
                }
                .tag(tab)
            }
        }
        .modifier(TonusTabBarMinimizeModifier(enabled: !dynamicTypeSize.isAccessibilitySize))
        .tint(store.uiTint)
    }

    private func iosCompactLandscapeShell(adaptive: TonusAdaptiveLayout, width: CGFloat) -> some View {
        let iconOnlyTabs = dynamicTypeSize.isAccessibilitySize
            || width < TonusMetrics.iosCompactToolbarTitleMinWidth
            || store.selectedTab == .chords
        return NavigationStack {
            VStack(spacing: TonusMetrics.spaceZero) {
                if let errorMessage = store.audioErrorMessage {
                    AudioErrorBannerView(store: store, message: errorMessage)
                }
                tabContent(store.selectedTab)
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
            }
            .background(store.palette.surfaceTint)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItemGroup(placement: .topBarLeading) {
                    ForEach(TonusTab.allCases) { tab in
                        let isSelected = store.selectedTab == tab
                        Button {
                            store.selectedTab = tab
                        } label: {
                            Group {
                                if iconOnlyTabs {
                                    Image(systemName: tab.systemImage)
                                } else {
                                    Label(tabLabel(tab), systemImage: tab.systemImage)
                                        .labelStyle(.titleAndIcon) // faber-allow: toolbar-label-style iOS compact landscape Duo toolbar only
                                        .lineLimit(1)
                                }
                            }
                            .fontWeight(isSelected ? .semibold : .regular)
                            .symbolVariant(isSelected ? .fill : .none)
                        }
                        .tint(isSelected ? (store.uiTint ?? Color.accentColor) : .secondary)
                        .help(tabLabel(tab))
                        .accessibilityLabel(tabLabel(tab))
                        .accessibilityAddTraits(isSelected ? .isSelected : [])
                        .tonusMinTouchTarget(adaptive)
                    }
                }
                ToolbarItem(placement: .topBarTrailing) {
                    Spacer()
                        .frame(width: adaptive.trailingTopBarClearancePt)
                        .accessibilityHidden(true)
                }
            }
        }
    }

    private func iosSplitShell(adaptive: TonusAdaptiveLayout) -> some View {
        let detailAdaptive = iosDetailSize.width > TonusMetrics.spaceZero
            ? TonusAdaptiveLayout.from(size: iosDetailSize)
            : adaptive
        return NavigationSplitView(columnVisibility: $columnVisibility) {
            List(selection: Binding<TonusTab?>(
                get: { store.selectedTab },
                set: { if let tab = $0 { store.selectedTab = tab } }
            )) {
                ForEach(TonusTab.allCases) { tab in
                    Label(tabLabel(tab), systemImage: tab.systemImage)
                        .tag(tab)
                        .frame(minHeight: adaptive.minTouchTargetPt)
                }
            }
            .listStyle(.sidebar)
            .tonusScrollEdgeEffect()
            .tint(store.uiTint)
            .navigationSplitViewColumnWidth(
                min: TonusMetrics.sidebarMinWidth,
                ideal: TonusMetrics.sidebarIdealWidth,
                max: TonusMetrics.sidebarMaxWidth
            )
            .navigationTitle(store.appName)
        } detail: {
            VStack(spacing: TonusMetrics.spaceZero) {
                if let errorMessage = store.audioErrorMessage {
                    AudioErrorBannerView(store: store, message: errorMessage)
                }
                tabContent(store.selectedTab)
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
                    .environment(\.tonusAdaptive, detailAdaptive)
            }
            .onGeometryChange(for: CGSize.self) { geo in
                geo.size
            } action: { newSize in
                iosDetailSize = newSize
            }
            .background(store.palette.surfaceTint)
            .navigationTitle(tabLabel(store.selectedTab))
        }
    }
    #endif

    @ViewBuilder
    private func tabContent(_ tab: TonusTab) -> some View {
        switch tab {
        case .tuner: TunerView(store: store)
        case .metronome: MetronomeView(store: store)
        case .chords: ChordsView(store: store)
        case .rhythms: RhythmsView(store: store)
        case .settings: SettingsView(store: store)
        }
    }

    private func tabLabel(_ tab: TonusTab) -> String {
        switch tab {
        case .tuner: store.t("nav", "tuner", fallback: "Tuner")
        case .metronome: store.t("nav", "metronome", fallback: "Tempo")
        case .chords: store.t("nav", "chords", fallback: "Chords")
        case .rhythms: store.t("nav", "rhythms", fallback: "Practice")
        case .settings: store.t("nav", "settings", fallback: "Settings")
        }
    }
}

private struct AudioErrorBannerView: View {
    let store: TonusStore
    let message: String

    var body: some View {
        HStack(spacing: TonusMetrics.spaceMD) {
            Image(systemName: "exclamationmark.triangle.fill")
                .foregroundStyle(TonusStudioColor.meterClipRose)
            Text(message)
                .font(.subheadline)
                .foregroundStyle(.primary)
                .fixedSize(horizontal: false, vertical: true)
            Spacer(minLength: TonusMetrics.spaceSM)
            if store.audioErrorNeedsMicSettings {
                Button(store.t("errors", "openMicSettings", fallback: "Open Microphone Settings")) {
                    openMicSettings()
                }
                .tonusGlassButtonStyle(prominent: false)
                .controlSize(.small)
            }
            Button {
                store.dismissAudioError()
            } label: {
                Image(systemName: "xmark")
                    .font(.caption.weight(.semibold))
                    .frame(
                        minWidth: max(TonusMetrics.errorBannerDismissMinSize, TonusMetrics.controlHeightMac),
                        minHeight: max(TonusMetrics.errorBannerDismissMinSize, TonusMetrics.controlHeightMac)
                    )
                    .contentShape(Rectangle())
            }
            .buttonStyle(.borderless)
            .help(store.t("errors", "dismissError", fallback: "Dismiss audio error"))
            .accessibilityLabel(store.t("errors", "dismissError", fallback: "Dismiss audio error"))
        }
        .padding(.horizontal, TonusMetrics.spaceLG)
        .padding(.vertical, TonusMetrics.spaceSM)
        .background(TonusStudioColor.meterClipRose.opacity(TonusMetrics.opacitySubtle))
    }

    private func openMicSettings() {
        #if os(macOS)
        if let url = URL(string: "x-apple.systempreferences:com.apple.preference.security?Privacy_Microphone") {
            NSWorkspace.shared.open(url)
        }
        #else
        if let url = URL(string: UIApplication.openSettingsURLString) {
            UIApplication.shared.open(url)
        }
        #endif
    }
}

#if os(iOS)
private struct TonusTabBarMinimizeModifier: ViewModifier {
    let enabled: Bool

    @ViewBuilder
    func body(content: Content) -> some View {
        if enabled {
            if #available(iOS 26.0, *) {
                content.tabBarMinimizeBehavior(.onScrollDown)
            } else {
                content
            }
        } else {
            content
        }
    }
}
#endif
