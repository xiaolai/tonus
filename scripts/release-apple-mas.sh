#!/usr/bin/env bash
set -euo pipefail

# Archive (and optionally export) Mac App Store (`TonusAppStore`) and iOS/iPadOS App Store (`TonusIOS`).
# Enforces fail-closed checks proving:
#   - zero Sparkle.framework, zero linked/referenced Sparkle symbols
#   - zero SU* Info.plist keys
#   - zero com.apple.security.network.* entitlements
#   - LSApplicationCategoryType == public.app-category.music (macOS)
#   - PrivacyInfo.xcprivacy present (macOS & iOS)
#
# Usage:
#   APPLE_TEAM_ID=G5AR6VCNMA scripts/release-apple-mas.sh [options]
#
# Options:
#   --team-id <id>       Apple Developer Team ID (defaults to $APPLE_TEAM_ID)
#   --version <ver>      MARKETING_VERSION (default: 1.1.0)
#   --build-number <n>   CURRENT_PROJECT_VERSION (default: 6)
#   --platform <p>       macos | ios | both (default: both)
#   --output <dir>       Output directory (default: dist/apple-mas)
#   --archive-only       Stop after creating & verifying .xcarchive(s) (preserves existing exports)
#   --upload             Upload via xcodebuild -exportArchive with destination=upload
#   --unsigned           Unsigned .xcarchive dry-run (implies --archive-only, preserves existing exports)
#   -h, --help           Show this help

ROOT_DIR="$(cd -- "$(dirname -- "$0")/.." && pwd)"
TEAM_ID="${APPLE_TEAM_ID:-}"
VERSION="1.1.0"
BUILD_NUMBER="6"
PLATFORM="both"
OUT_DIR="$ROOT_DIR/dist/apple-mas"
ARCHIVE_ONLY=0
UPLOAD=0
UNSIGNED=0

usage() {
  sed -n '3,25p' "$0" | sed 's/^# \{0,1\}//' >&2
  exit "${1:-2}"
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --team-id) TEAM_ID="${2:?Missing value for --team-id}"; shift 2 ;;
    --version) VERSION="${2:?Missing value for --version}"; shift 2 ;;
    --build-number) BUILD_NUMBER="${2:?Missing value for --build-number}"; shift 2 ;;
    --platform) PLATFORM="${2:?Missing value for --platform}"; shift 2 ;;
    --output) OUT_DIR="${2:?Missing value for --output}"; shift 2 ;;
    --archive-only) ARCHIVE_ONLY=1; shift ;;
    --upload) UPLOAD=1; shift ;;
    --unsigned) UNSIGNED=1; ARCHIVE_ONLY=1; UPLOAD=0; shift ;;
    -h|--help) usage 0 ;;
    *) echo "Unknown option: $1" >&2; usage 2 ;;
  esac
done

if [[ "$PLATFORM" != "macos" && "$PLATFORM" != "ios" && "$PLATFORM" != "both" ]]; then
  echo "FAIL: --platform must be macos, ios, or both" >&2
  exit 2
fi

if [[ "$UNSIGNED" -eq 0 ]]; then
  if [[ ! "$TEAM_ID" =~ ^[A-Z0-9]{10}$ ]]; then
    echo "FAIL: set valid 10-char APPLE_TEAM_ID or pass --team-id (or use --unsigned for dry-run)." >&2
    exit 2
  fi
fi

command -v xcodegen >/dev/null 2>&1 || { echo "FAIL: xcodegen not found" >&2; exit 1; }
command -v xcodebuild >/dev/null 2>&1 || { echo "FAIL: xcodebuild not found" >&2; exit 1; }

mkdir -p "$OUT_DIR"
OUT_DIR="$(cd "$OUT_DIR" && pwd)"

echo "==> [1/3] Building TonusCore.xcframework..."
"$ROOT_DIR/scripts/build_xcframework.sh"

echo "==> [2/3] Generating Tonus.xcodeproj..."
xcodegen generate --quiet --spec "$ROOT_DIR/apple/project.yml" --project "$ROOT_DIR/apple"

assert_no_su_keys() {
  local plist="$1"
  local label="$2"
  local require_category="$3"
  local json
  json="$(plutil -convert json -o - "$plist")"
  python3 - "$json" "$label" "$require_category" <<'PY'
import json, sys
data = json.loads(sys.argv[1])
label = sys.argv[2]
require_cat = sys.argv[3] == "1"
su_keys = sorted(k for k in data.keys() if k.startswith("SU"))
if su_keys:
    sys.stderr.write(f"FAIL: {label} Info.plist contains forbidden SU* keys: {su_keys}\n")
    sys.exit(1)
if require_cat and data.get("LSApplicationCategoryType") != "public.app-category.music":
    sys.stderr.write(f"FAIL: {label} LSApplicationCategoryType must be public.app-category.music, got {data.get('LSApplicationCategoryType')!r}\n")
    sys.exit(1)
PY
}

assert_no_network_entitlements() {
  local json="$1"
  local label="$2"
  local require_sandbox="$3"
  python3 - "$json" "$label" "$require_sandbox" <<'PY'
import json, sys
data = json.loads(sys.argv[1])
label = sys.argv[2]
require_sandbox = sys.argv[3] == "1"
net_keys = sorted(k for k in data.keys() if k.startswith("com.apple.security.network.") and data[k])
if net_keys:
    sys.stderr.write(f"FAIL: {label} entitlements contain forbidden network keys: {net_keys}\n")
    sys.exit(1)
if require_sandbox:
    for req in ("com.apple.security.app-sandbox", "com.apple.security.device.audio-input"):
        if data.get(req) is not True:
            sys.stderr.write(f"FAIL: {label} missing required entitlement {req}=true\n")
            sys.exit(1)
PY
}

prepare_export_options() {
  local src="$1"
  local dst="$2"
  cp "$src" "$dst"
  /usr/libexec/PlistBuddy -c "Set :teamID $TEAM_ID" "$dst"
  if [[ "$UPLOAD" -eq 1 ]]; then
    /usr/libexec/PlistBuddy -c "Set :destination upload" "$dst"
  fi
}

verify_macos_mas() {
  local app="$1"
  local bin="$app/Contents/MacOS/Tonus"
  local plist="$app/Contents/Info.plist"
  test -d "$app" || { echo "FAIL: missing macOS MAS bundle $app" >&2; exit 1; }
  test -x "$bin" || { echo "FAIL: missing macOS MAS binary $bin" >&2; exit 1; }
  test -f "$plist" || { echo "FAIL: missing macOS MAS Info.plist $plist" >&2; exit 1; }
  test -f "$app/Contents/Resources/PrivacyInfo.xcprivacy" || { echo "FAIL: macOS MAS missing PrivacyInfo.xcprivacy" >&2; exit 1; }

  if [[ -d "$app/Contents/Frameworks/Sparkle.framework" ]]; then
    echo "FAIL: MAS bundle must NOT contain Sparkle.framework: $app" >&2
    exit 1
  fi
  local otool_out nm_out
  otool_out="$(otool -L "$bin")"
  if grep -qi "Sparkle" <<<"$otool_out"; then
    echo "FAIL: MAS binary links Sparkle!" >&2
    exit 1
  fi
  nm_out="$(nm -u "$bin")"
  if grep -qiE "SPUStandardUpdater|Sparkle" <<<"$nm_out"; then
    echo "FAIL: MAS binary references Sparkle symbols!" >&2
    exit 1
  fi

  assert_no_su_keys "$plist" "macOS MAS" "1"

  if [[ "$UNSIGNED" -eq 0 ]]; then
    codesign --verify --deep --strict "$app"
    local ent_xml ent_json
    ent_xml="$(codesign -d --entitlements :- "$app")"
    ent_json="$(printf '%s' "$ent_xml" | plutil -convert json -o - -)"
    assert_no_network_entitlements "$ent_json" "macOS MAS (signed)" "1"
  else
    local src_ent_json
    src_ent_json="$(plutil -convert json -o - "$ROOT_DIR/apple/macOS/Tonus.entitlements")"
    assert_no_network_entitlements "$src_ent_json" "macOS MAS (unsigned source entitlements)" "1"
  fi
  echo "OK: macOS MAS verified (no Sparkle framework/symbols, no SU* keys, app-sandbox + audio-input present, no com.apple.security.network.* entitlements, Music category + PrivacyInfo present)"
}

verify_ios_mas() {
  local app="$1"
  local bin="$app/Tonus"
  local plist="$app/Info.plist"
  test -d "$app" || { echo "FAIL: missing iOS bundle $app" >&2; exit 1; }
  test -x "$bin" || { echo "FAIL: missing iOS binary $bin" >&2; exit 1; }
  test -f "$plist" || { echo "FAIL: missing iOS Info.plist $plist" >&2; exit 1; }
  test -f "$app/PrivacyInfo.xcprivacy" || { echo "FAIL: iOS missing PrivacyInfo.xcprivacy" >&2; exit 1; }
  if [[ -d "$app/Frameworks/Sparkle.framework" ]]; then
    echo "FAIL: iOS bundle must NOT contain Sparkle.framework" >&2
    exit 1
  fi
  assert_no_su_keys "$plist" "iOS MAS" "0"
  if [[ "$UNSIGNED" -eq 0 ]]; then
    codesign --verify --deep --strict "$app"
  fi
  echo "OK: iOS MAS verified (no Sparkle framework, no SU* keys, PrivacyInfo present$(if [[ "$UNSIGNED" -eq 0 ]]; then echo ", signature strict-valid"; fi))"
}

if [[ "$PLATFORM" == "macos" || "$PLATFORM" == "both" ]]; then
  MAC_ARCHIVE="$OUT_DIR/TonusAppStore.xcarchive"
  MAC_EXPORT="$OUT_DIR/macos-export"
  rm -rf "$MAC_ARCHIVE"
  mac_args=(
    archive
    -project "$ROOT_DIR/apple/Tonus.xcodeproj"
    -scheme TonusAppStore
    -configuration Release
    -destination 'generic/platform=macOS'
    -archivePath "$MAC_ARCHIVE"
    MARKETING_VERSION="$VERSION"
    CURRENT_PROJECT_VERSION="$BUILD_NUMBER"
    'SWIFT_ACTIVE_COMPILATION_CONDITIONS=$(inherited) APP_STORE'
  )
  if [[ "$UNSIGNED" -eq 1 ]]; then
    mac_args+=(CODE_SIGNING_ALLOWED=NO CODE_SIGNING_REQUIRED=NO)
  else
    mac_args+=(DEVELOPMENT_TEAM="$TEAM_ID" CODE_SIGN_STYLE=Automatic -allowProvisioningUpdates)
  fi
  echo "==> [3/3] Archiving Mac App Store (TonusAppStore)..."
  xcodebuild "${mac_args[@]}"
  verify_macos_mas "$MAC_ARCHIVE/Products/Applications/Tonus.app"
  if [[ "$ARCHIVE_ONLY" -eq 0 ]]; then
    rm -rf "$MAC_EXPORT"
    MAC_OPTS="$OUT_DIR/.ExportOptions-macOS.plist"
    prepare_export_options "$ROOT_DIR/apple/macOS/ExportOptions-AppStore.plist" "$MAC_OPTS"
    # Put /usr/bin first so Apple openrsync never spawns Homebrew rsync as --server during IPA/PKG packaging.
    PATH="/usr/bin:/bin:/usr/sbin:/sbin:$PATH" xcodebuild -exportArchive \
      -archivePath "$MAC_ARCHIVE" \
      -exportOptionsPlist "$MAC_OPTS" \
      -exportPath "$MAC_EXPORT" \
      -allowProvisioningUpdates
    rm -f "$MAC_OPTS"
  fi
fi

if [[ "$PLATFORM" == "ios" || "$PLATFORM" == "both" ]]; then
  IOS_ARCHIVE="$OUT_DIR/TonusIOS.xcarchive"
  IOS_EXPORT="$OUT_DIR/ios-export"
  rm -rf "$IOS_ARCHIVE"
  ios_args=(
    archive
    -project "$ROOT_DIR/apple/Tonus.xcodeproj"
    -scheme TonusIOS
    -configuration Release
    -destination 'generic/platform=iOS'
    -archivePath "$IOS_ARCHIVE"
    MARKETING_VERSION="$VERSION"
    CURRENT_PROJECT_VERSION="$BUILD_NUMBER"
    'SWIFT_ACTIVE_COMPILATION_CONDITIONS=$(inherited) APP_STORE'
  )
  if [[ "$UNSIGNED" -eq 1 ]]; then
    ios_args+=(CODE_SIGNING_ALLOWED=NO CODE_SIGNING_REQUIRED=NO)
  else
    ios_args+=(DEVELOPMENT_TEAM="$TEAM_ID" CODE_SIGN_STYLE=Automatic -allowProvisioningUpdates)
  fi
  echo "==> [3/3] Archiving iOS/iPadOS App Store (TonusIOS)..."
  xcodebuild "${ios_args[@]}"
  verify_ios_mas "$IOS_ARCHIVE/Products/Applications/Tonus.app"
  if [[ "$ARCHIVE_ONLY" -eq 0 ]]; then
    rm -rf "$IOS_EXPORT"
    IOS_OPTS="$OUT_DIR/.ExportOptions-iOS.plist"
    prepare_export_options "$ROOT_DIR/apple/iOS/ExportOptions-AppStore.plist" "$IOS_OPTS"
    # Put /usr/bin first so Apple openrsync never spawns Homebrew rsync as --server during IPA/PKG packaging.
    PATH="/usr/bin:/bin:/usr/sbin:/sbin:$PATH" xcodebuild -exportArchive \
      -archivePath "$IOS_ARCHIVE" \
      -exportOptionsPlist "$IOS_OPTS" \
      -exportPath "$IOS_EXPORT" \
      -allowProvisioningUpdates
    rm -f "$IOS_OPTS"
  fi
fi

echo "OK: App Store archives verified in $OUT_DIR"
ls -lh "$OUT_DIR"
