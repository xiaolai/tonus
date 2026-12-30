# Tonus

Offline-first instrument tuner, metronome, chord library, and practice studio built on a shared Rust DSP/theory core with pure-native UIs across desktop and mobile.

Localized in 22 languages (including English, Simplified & Traditional Chinese, Japanese, Korean, Spanish, French, German, Portuguese, Arabic, Hebrew, and more).

## Install

### macOS (Homebrew)

```sh
brew install --cask xiaolai/tap/tonus
```

### Platforms & Release Channels

*(Artifacts are published with each release on GitHub Releases and store listings.)*

| Platform | Channel / Artifact | Notes |
| --- | --- | --- |
| **macOS** (15+, Apple Silicon) | `Tonus-1.0.4.dmg` · Homebrew · Mac App Store | Signed & notarized DMG with Sparkle 2 (`updates/appcast.xml`); MAS build ships sandboxed with zero network access |
| **iOS / iPadOS** (18+) | App Store | Adaptive iPhone & iPad layout |
| **Android** (API 28+) | `Tonus-1.0.4-android-arm64.apk` / `Tonus-1.0.4-android.aab` | R8-minified, Oboe low-latency audio (`arm64-v8a` sideload APK; universal AAB) |
| **Windows** (10/11) | `Tonus-1.0.4-win-x64.zip` / `Tonus-1.0.4-win-arm64.zip` | .NET 9 WinUI 3; Authenticode self-signed |
| **Linux** (Wayland/X11) | `tonus_1.0.4_amd64.deb` | GTK 4 / Libadwaita + PipeWire RT audio (`amd64`) |
| **Checksums** | `SHA256SUMS.txt` | SHA-256 verification for all published artifacts |
| **HarmonyOS NEXT** | Planned (v1.1 / Phase 2) | Not included in v1.0.4 |

## Features

- **Tuner:** Real-time pitch detection, strobe display, interactive headstock pegs, custom A4 calibration (432 / 440 / 442 / continuous), equal & sweetened temperaments, acoustic/electric/classical/bass/ukulele presets, and reference tone playback.
- **Tempo / Metronome:** High-precision click engine with multiple voices, swing, compound 6/8, tap tempo, and BPM ramp trainer.
- **Chords & Practice:** Curated and movable voicing library with capo view (shape vs. sounding), arpeggio/strum audition, rhythm patterns, and chord-change drills.
- **Privacy First:** All microphone audio is processed locally on-device. No telemetry, no accounts, and no audio ever leaves your device. Mac App Store builds carry no network entitlement at all.

## Architecture

- `core/` — Shared Rust workspace (`tonus-dsp`, `tonus-theory`, `tonus-store`, `tonus-app`, `tonus-ffi`, `tonus-wasm`, `tonus-cli`).
- `core-rt/` — Lock-free real-time ring buffers and mailboxes.
- `contracts/` — Single source of truth for tunings, chords, rhythms, tokens, and i18n, synced across all targets via Spina v0.5.0.
- `apple/`, `android/`, `windows/`, `linux/` — Pure-native platform frontends.

## Building from Source

The six-string Web tuner uses [Chorda](https://github.com/xiaolai/chorda), pinned by Git revision.
Building the shared Rust workspace requires read access to that private repository.
Before running offline build scripts, populate Cargo's cache with an authenticated Git client:

```sh
CARGO_NET_GIT_FETCH_WITH_CLI=true cargo fetch --manifest-path core/Cargo.toml --locked

# Rust core tests
cargo test --manifest-path core/Cargo.toml --workspace --locked

# Apple (macOS Direct arm64 + Mac App Store arm64 + iOS)
xcodegen generate --spec apple/project.yml --project apple
./scripts/build_xcframework.sh
xcodebuild -project apple/Tonus.xcodeproj -scheme Tonus -configuration Debug -destination 'platform=macOS,arch=arm64' build
xcodebuild -project apple/Tonus.xcodeproj -scheme TonusAppStore -configuration Release -destination 'generic/platform=macOS' build
xcodebuild -project apple/Tonus.xcodeproj -scheme TonusIOS -configuration Release -destination 'generic/platform=iOS' build

# Release packaging
./scripts/release-macos-direct.sh --help
./scripts/release-apple-mas.sh --help
```

## License

Dual-licensed under [MIT OR Apache-2.0](LICENSE).
