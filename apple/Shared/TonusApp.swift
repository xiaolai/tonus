import SwiftUI
#if os(macOS)
import AppKit
#endif

@main
struct TonusApp: App {
    #if os(macOS)
    @NSApplicationDelegateAdaptor(TonusAppDelegate.self) private var appDelegate
    #endif
    @State private var store = TonusStore()
    @FocusedBinding(\.showShortcutsSheet) private var focusedShowShortcutsSheet: Bool?

    var body: some Scene {
        WindowGroup(id: "main") {
            TonusRootView(store: store)
        }
        #if os(macOS)
        .defaultSize(width: TonusMetrics.windowIdealWidth, height: TonusMetrics.windowIdealHeight)
        .commands {
            #if os(macOS) && !APP_STORE && canImport(Sparkle)
            CommandGroup(after: .appInfo) {
                Button(store.t("settings", "checkForUpdates", fallback: "Check for Updates…")) {
                    TonusUpdater.shared.checkForUpdates()
                }
                .disabled(!TonusUpdater.shared.canCheckForUpdates)
            }
            #endif
            CommandMenu(store.t("nav", "navigate", fallback: "Navigate")) {
                Section {
                    Button(store.t("nav", "tuner", fallback: "Tuner")) { store.selectedTab = .tuner }
                        .keyboardShortcut("1", modifiers: [.command])
                    Button(store.t("nav", "metronome", fallback: "Tempo")) { store.selectedTab = .metronome }
                        .keyboardShortcut("2", modifiers: [.command])
                    Button(store.t("nav", "chords", fallback: "Chords")) { store.selectedTab = .chords }
                        .keyboardShortcut("3", modifiers: [.command])
                    Button(store.t("nav", "rhythms", fallback: "Practice")) { store.selectedTab = .rhythms }
                        .keyboardShortcut("4", modifiers: [.command])
                }
                Section {
                    Button(
                        store.micActive
                            ? store.t("nav", "stopListening", fallback: "Stop Listening")
                            : store.t("nav", "startListening", fallback: "Start Listening")
                    ) {
                        store.toggleMic()
                    }
                    .keyboardShortcut("l", modifiers: [.command])

                    Button(store.spaceShortcutTitle) {
                        store.handleSpaceShortcut()
                    }
                    .keyboardShortcut(.space, modifiers: [])
                    .disabled(!store.canHandleSpaceShortcut)

                    Button(store.t("metronome", "tapTempoShortcut", fallback: "Tap Tempo")) {
                        store.tapTempo()
                    }
                    .keyboardShortcut("t", modifiers: [])
                    .disabled(!store.canHandleTapTempoShortcut)
                }
            }
            SidebarCommands()
            CommandGroup(after: .sidebar) {
                Toggle(
                    store.t("settings", "leftHandedTitle", fallback: "Left-Handed"),
                    isOn: Binding(
                        get: { store.leftHanded },
                        set: { val in
                            store.leftHanded = val
                            store.saveState()
                        }
                    )
                )
            }
            CommandGroup(after: .toolbar) {
                Button(
                    store.debugModeEnabled
                        ? store.t("nav", "hideDebug", fallback: "Hide Debug Mode")
                        : store.t("nav", "showDebug", fallback: "Show Debug Mode")
                ) {
                    store.toggleDebugMode()
                }
                .keyboardShortcut("d", modifiers: [.command, .shift])

                if store.developerModeUnlocked || store.debugModeEnabled || store.debugSessionStatus.isRecording {
                    Button(
                        store.debugSessionStatus.isRecording
                            ? store.t("nav", "stopDebugSession", fallback: "Stop Debug Session")
                            : store.t("nav", "startDebugSession", fallback: "Start Debug Session")
                    ) {
                        store.toggleDebugRecording()
                    }
                    .disabled(!store.debugModeEnabled && !store.debugSessionStatus.isRecording)
                }
            }
            CommandGroup(after: .help) {
                Button(store.t("shortcuts", "menuTitle", fallback: "Keyboard Shortcuts")) {
                    focusedShowShortcutsSheet = true
                }
                .keyboardShortcut("/", modifiers: [.command])
                .disabled(focusedShowShortcutsSheet == nil)
            }
        }
        #endif
        #if os(macOS)
        MenuBarExtra {
            TonusMenuBarView(store: store)
                .environment(\.layoutDirection, store.lang.isRTL ? .rightToLeft : .leftToRight)
        } label: {
            TonusMenuBarLabelView(appName: store.appName, appDelegate: appDelegate)
        }
        .menuBarExtraStyle(.window)
        Settings {
            TonusSettingsSceneView(store: store)
        }
        #endif
    }
}

#if os(macOS)
@MainActor
final class TonusAppDelegate: NSObject, NSApplicationDelegate {
    private var openMainWindowAction: (() -> Void)?
    private var didRunLaunchWindowCheck = false
    private var pendingOpenMainWindow = false

    static func isMainWindow(_ window: NSWindow) -> Bool {
        guard window.canBecomeMain && window.level == .normal,
              let id = window.identifier?.rawValue else {
            return false
        }
        return id == "main" || id.hasPrefix("main-")
    }

    private static var isRunningUnderXCTest: Bool {
        ProcessInfo.processInfo.environment["XCTestConfigurationFilePath"] != nil
    }

    func registerOpenMainWindowAction(_ action: @escaping () -> Void) {
        openMainWindowAction = action
        if pendingOpenMainWindow {
            pendingOpenMainWindow = false
            ensureMainWindowVisible()
        }
    }

    func applicationDidFinishLaunching(_ notification: Notification) {
        guard !Self.isRunningUnderXCTest, !didRunLaunchWindowCheck else { return }
        didRunLaunchWindowCheck = true
        DispatchQueue.main.async { [weak self] in
            self?.ensureMainWindowVisible()
        }
    }

    func applicationShouldHandleReopen(_ sender: NSApplication, hasVisibleWindows flag: Bool) -> Bool {
        guard !Self.isRunningUnderXCTest else { return true }
        if !flag {
            ensureMainWindowVisible()
            return false
        }
        return true
    }

    func ensureMainWindowVisible() {
        NSApp.activate(ignoringOtherApps: true)
        if let existing = NSApp.windows.first(where: Self.isMainWindow) {
            if existing.isMiniaturized {
                existing.deminiaturize(nil)
            }
            existing.makeKeyAndOrderFront(nil)
            return
        }
        if let action = openMainWindowAction {
            action()
        } else {
            pendingOpenMainWindow = true
        }
    }
}

private struct TonusMenuBarLabelView: View {
    let appName: String
    let appDelegate: TonusAppDelegate
    @Environment(\.openWindow) private var openWindow

    var body: some View {
        Image("MenuBarIcon")
            .accessibilityLabel(appName)
            .onAppear {
                appDelegate.registerOpenMainWindowAction {
                    openWindow(id: "main")
                }
            }
    }
}

private struct TonusSettingsSceneView: View {
    @Bindable var store: TonusStore
    @Environment(\.colorScheme) private var colorScheme

    var body: some View {
        SettingsView(store: store)
            .frame(
                minWidth: TonusMetrics.sheetMinWidth,
                idealWidth: TonusMetrics.settingsMaxWidth,
                maxWidth: TonusMetrics.settingsMaxWidth,
                minHeight: TonusMetrics.settingsMinHeight,
                idealHeight: TonusMetrics.settingsIdealHeight
            )
            .preferredColorScheme(store.effectivePreferredColorScheme)
            .environment(\.layoutDirection, store.lang.isRTL ? .rightToLeft : .leftToRight)
            .tint(store.uiTint)
            .onAppear {
                store.isSettingsWindowFocused = true
                store.updateSystemColorScheme(isDark: colorScheme == .dark)
            }
            .onDisappear {
                store.isSettingsWindowFocused = false
            }
            .onChange(of: colorScheme) { _, scheme in
                store.updateSystemColorScheme(isDark: scheme == .dark)
            }
    }
}
#endif
