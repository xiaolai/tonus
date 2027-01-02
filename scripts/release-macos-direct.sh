#!/usr/bin/env bash
set -euo pipefail

# Build, sign, optionally notarize, and package the Direct macOS DMG + Sparkle 2 ZIP/signature.
# Uses target `Tonus` (macOS/Info-Direct.plist + macOS/Tonus-Direct.entitlements + Sparkle 2).
# Never modifies the Mac App Store target (`TonusAppStore`).
#
# Usage:
#   scripts/release-macos-direct.sh [options]
#
# Options:
#   --version <ver>           MARKETING_VERSION (default: 1.2.0)
#   --build-number <n>        CURRENT_PROJECT_VERSION (default: 7)
#   --identity <name>         Codesigning identity (default: Developer ID Application: XIAOLAI LI (G5AR6VCNMA))
#   --notary-profile <prof>   xcrun notarytool keychain profile (default: legiod-pando-notary)
#   --skip-notary             Skip notarization and stapling even when signing
#   --sparkle-key <file>      EdDSA private key file for sign_update (default: ~/.config/tonus/signing/tonus-sparkle-eddsa.key)
#   --sparkle-bin <dir>       Path containing Sparkle bin/ tools (auto-detected if omitted)
#   --output <dir>            Output directory (default: dist/macos-direct)
#   --unsigned                Build ad-hoc unsigned artifacts for CI / dry-run verification (never runs sign_update)
#   --skip-dmg                Skip DMG creation (preserve Tonus.app + Tonus-<ver>.zip)
#   -h, --help                Show this help

ROOT_DIR="$(cd -- "$(dirname -- "$0")/.." && pwd)"
VERSION="1.2.0"
BUILD_NUMBER="7"
SIGN_IDENTITY="${TONUS_SIGN_IDENTITY:-Developer ID Application: XIAOLAI LI (G5AR6VCNMA)}"
NOTARY_PROFILE="${TONUS_NOTARY_PROFILE:-legiod-pando-notary}"
SKIP_NOTARY=0
SPARKLE_KEY="${TONUS_SPARKLE_KEY_FILE:-$HOME/.config/tonus/signing/tonus-sparkle-eddsa.key}"
SPARKLE_KEY_EXPLICIT=0
SPARKLE_BIN="${TONUS_SPARKLE_BIN:-}"
OUT_DIR="$ROOT_DIR/dist/macos-direct"
UNSIGNED=0
SKIP_DMG=0

usage() {
  sed -n '3,22p' "$0" | sed 's/^# \{0,1\}//' >&2
  exit "${1:-2}"
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --version) VERSION="${2:?Missing value for --version}"; shift 2 ;;
    --build-number) BUILD_NUMBER="${2:?Missing value for --build-number}"; shift 2 ;;
    --identity) SIGN_IDENTITY="${2:?Missing value for --identity}"; shift 2 ;;
    --notary-profile) NOTARY_PROFILE="${2:?Missing value for --notary-profile}"; shift 2 ;;
    --skip-notary) SKIP_NOTARY=1; shift ;;
    --sparkle-key) SPARKLE_KEY="${2:?Missing value for --sparkle-key}"; SPARKLE_KEY_EXPLICIT=1; shift 2 ;;
    --sparkle-bin) SPARKLE_BIN="${2:?Missing value for --sparkle-bin}"; shift 2 ;;
    --output) OUT_DIR="${2:?Missing value for --output}"; shift 2 ;;
    --unsigned) UNSIGNED=1; shift ;;
    --skip-dmg) SKIP_DMG=1; shift ;;
    -h|--help) usage 0 ;;
    *) echo "Unknown option: $1" >&2; usage 2 ;;
  esac
done

command -v xcodegen >/dev/null 2>&1 || { echo "FAIL: xcodegen not found" >&2; exit 1; }
command -v xcodebuild >/dev/null 2>&1 || { echo "FAIL: xcodebuild not found" >&2; exit 1; }

if [[ -z "$SPARKLE_BIN" ]]; then
  for cand in \
    "$HOME/Library/Caches/faber/sparkle/2.11.0/bin" \
    "$HOME/Library/Caches/amirror/sparkle/2.10.1/bin" \
    "/opt/homebrew/bin"; do
    if [[ -x "$cand/generate_appcast" || -x "$cand/sign_update" ]]; then
      SPARKLE_BIN="$cand"
      break
    fi
  done
fi

mkdir -p "$OUT_DIR"
OUT_DIR="$(cd "$OUT_DIR" && pwd)"
DERIVED="$OUT_DIR/.DerivedData"
STAGE="$OUT_DIR/.stage"
rm -rf "$DERIVED" "$STAGE"
mkdir -p "$STAGE"
trap 'rm -rf "$STAGE"' EXIT

# Clear stale signature/appcast/notarization metadata so outputs never reference an older ZIP.
rm -f "$OUT_DIR/sparkle-signature.txt" "$OUT_DIR/appcast.xml" "$OUT_DIR/notary-zip.json" "$OUT_DIR/notary-dmg.json"

echo "==> [1/5] Building TonusCore.xcframework..."
"$ROOT_DIR/scripts/build_xcframework.sh"

echo "==> [2/5] Generating Tonus.xcodeproj..."
xcodegen generate --quiet --spec "$ROOT_DIR/apple/project.yml" --project "$ROOT_DIR/apple"

xcode_args=(
  -project "$ROOT_DIR/apple/Tonus.xcodeproj"
  -scheme Tonus
  -configuration Release
  -destination 'platform=macOS,arch=arm64'
  -derivedDataPath "$DERIVED"
  MARKETING_VERSION="$VERSION"
  CURRENT_PROJECT_VERSION="$BUILD_NUMBER"
)

if [[ "$UNSIGNED" -eq 1 ]]; then
  xcode_args+=(CODE_SIGNING_ALLOWED=NO CODE_SIGNING_REQUIRED=NO)
  SIGN_ARGS=(--force --sign -)
else
  TEAM_ID="$(sed -nE 's/.*\(([A-Z0-9]{10})\).*/\1/p' <<<"$SIGN_IDENTITY")"
  if [[ -z "$TEAM_ID" ]]; then
    echo "FAIL: Could not extract Team ID from signing identity: $SIGN_IDENTITY" >&2
    exit 1
  fi
  xcode_args+=(
    CODE_SIGN_STYLE=Manual
    CODE_SIGN_IDENTITY="$SIGN_IDENTITY"
    DEVELOPMENT_TEAM="$TEAM_ID"
    ENABLE_HARDENED_RUNTIME=YES
  )
  SIGN_ARGS=(--force --sign "$SIGN_IDENTITY" --options runtime --timestamp)
fi

echo "==> [3/5] Building Tonus (Direct + Sparkle 2)..."
xcodebuild "${xcode_args[@]}" build

BUILT_APP="$DERIVED/Build/Products/Release/Tonus.app"
if [[ ! -d "$BUILT_APP" ]]; then
  echo "FAIL: Expected app bundle missing at $BUILT_APP" >&2
  exit 1
fi

APP="$STAGE/Tonus.app"
ditto "$BUILT_APP" "$APP"

echo "==> [4/5] Verifying Sparkle 2 sandbox contract & signing inside-out..."
FW="$APP/Contents/Frameworks/Sparkle.framework"
test -d "$FW" || { echo "FAIL: Direct build missing embedded Sparkle.framework" >&2; exit 1; }
test -f "$APP/Contents/Resources/PrivacyInfo.xcprivacy" || { echo "FAIL: Direct build missing PrivacyInfo.xcprivacy" >&2; exit 1; }

FW_VER="$FW/Versions/Current"
if [[ -d "$FW_VER/XPCServices/Downloader.xpc" ]]; then
  codesign "${SIGN_ARGS[@]}" --preserve-metadata=entitlements "$FW_VER/XPCServices/Downloader.xpc"
fi
for comp in XPCServices/Installer.xpc Autoupdate Updater.app; do
  if [[ -e "$FW_VER/$comp" ]]; then
    codesign "${SIGN_ARGS[@]}" "$FW_VER/$comp"
  fi
done
codesign "${SIGN_ARGS[@]}" "$FW"
codesign "${SIGN_ARGS[@]}" --entitlements "$ROOT_DIR/apple/macOS/Tonus-Direct.entitlements" "$APP"
codesign --verify --deep --strict --verbose=2 "$APP"

ENTS="$(codesign -d --entitlements :- "$APP")"
grep -q "com.apple.security.network.client" <<<"$ENTS" || { echo "FAIL: Direct build missing com.apple.security.network.client" >&2; exit 1; }
grep -q "com.apple.security.device.audio-input" <<<"$ENTS" || { echo "FAIL: Direct build missing com.apple.security.device.audio-input" >&2; exit 1; }
grep -q "com.lixiaolai.tonus-spks" <<<"$ENTS" || { echo "FAIL: Direct build missing com.lixiaolai.tonus-spks mach-lookup exception" >&2; exit 1; }
grep -q "com.lixiaolai.tonus-spki" <<<"$ENTS" || { echo "FAIL: Direct build missing com.lixiaolai.tonus-spki mach-lookup exception" >&2; exit 1; }

plutil -extract SUFeedURL raw "$APP/Contents/Info.plist" >/dev/null
plutil -extract SUPublicEDKey raw "$APP/Contents/Info.plist" >/dev/null
INST_SVC="$(plutil -extract SUEnableInstallerLauncherService raw "$APP/Contents/Info.plist")"
[[ "$INST_SVC" == "true" ]] || { echo "FAIL: SUEnableInstallerLauncherService must be true in Info-Direct.plist" >&2; exit 1; }
CAT_TYPE="$(plutil -extract LSApplicationCategoryType raw "$APP/Contents/Info.plist")"
[[ "$CAT_TYPE" == "public.app-category.music" ]] || { echo "FAIL: LSApplicationCategoryType must be public.app-category.music" >&2; exit 1; }

ZIP_PATH="$OUT_DIR/Tonus-$VERSION.zip"
rm -f "$ZIP_PATH"
ditto -c -k --sequesterRsrc --keepParent "$APP" "$ZIP_PATH"

if [[ "$SKIP_NOTARY" -eq 0 && -n "$NOTARY_PROFILE" && "$UNSIGNED" -eq 0 ]]; then
  echo "==> Notarizing $ZIP_PATH..."
  xcrun notarytool submit "$ZIP_PATH" --keychain-profile "$NOTARY_PROFILE" --wait --output-format json > "$OUT_DIR/notary-zip.json"
  [[ "$(plutil -extract status raw "$OUT_DIR/notary-zip.json")" == "Accepted" ]] || {
    echo "FAIL: Notarization rejected for ZIP" >&2
    exit 1
  }
  xcrun stapler staple "$APP"
  xcrun stapler validate "$APP"
  rm -f "$ZIP_PATH"
  ditto -c -k --sequesterRsrc --keepParent "$APP" "$ZIP_PATH"
fi

echo "==> [5/5] Packaging outputs..."
if [[ "$SKIP_DMG" -eq 1 ]]; then
  rm -rf "$OUT_DIR/Tonus.app"
  ditto "$APP" "$OUT_DIR/Tonus.app"
else
  DMG_PATH="$OUT_DIR/Tonus-$VERSION.dmg"
  rm -f "$DMG_PATH"
  DMG_STAGE="$STAGE/dmg"
  mkdir -p "$DMG_STAGE"
  ditto "$APP" "$DMG_STAGE/Tonus.app"
  ln -s /Applications "$DMG_STAGE/Applications"
  hdiutil create -volname "Tonus" -srcfolder "$DMG_STAGE" -ov -format UDZO "$DMG_PATH"
  if [[ "$UNSIGNED" -eq 0 ]]; then
    codesign "${SIGN_ARGS[@]}" "$DMG_PATH"
    if [[ "$SKIP_NOTARY" -eq 0 && -n "$NOTARY_PROFILE" ]]; then
      xcrun notarytool submit "$DMG_PATH" --keychain-profile "$NOTARY_PROFILE" --wait --output-format json > "$OUT_DIR/notary-dmg.json"
      [[ "$(plutil -extract status raw "$OUT_DIR/notary-dmg.json")" == "Accepted" ]] || {
        echo "FAIL: Notarization rejected for DMG" >&2
        exit 1
      }
      xcrun stapler staple "$DMG_PATH"
      xcrun stapler validate "$DMG_PATH"
    fi
  fi
fi

# Never sign ad-hoc unsigned dry-run ZIPs with the production Sparkle EdDSA key.
if [[ "$UNSIGNED" -eq 0 ]]; then
  if [[ -n "$SPARKLE_BIN" && -x "$SPARKLE_BIN/sign_update" && -f "$SPARKLE_KEY" ]]; then
    echo "==> Writing EdDSA signature metadata..."
    "$SPARKLE_BIN/sign_update" --ed-key-file "$SPARKLE_KEY" "$ZIP_PATH" > "$OUT_DIR/sparkle-signature.txt"
    echo "==> Generating & verifying appcast.xml..."
    python3 "$ROOT_DIR/scripts/generate_appcast.py" \
      --zip "$ZIP_PATH" \
      --version "$VERSION" \
      --build-number "$BUILD_NUMBER" \
      --signature-file "$OUT_DIR/sparkle-signature.txt" \
      --info-plist "$APP/Contents/Info.plist" \
      --output "$OUT_DIR/appcast.xml"
  elif [[ "$SPARKLE_KEY_EXPLICIT" -eq 1 ]]; then
    echo "FAIL: --sparkle-key requested, but sign_update or key file is missing." >&2
    exit 1
  else
    echo "WARN: Sparkle sign_update or key unavailable; sparkle-signature.txt was NOT emitted." >&2
  fi
else
  echo "INFO: --unsigned dry-run; skipping Sparkle EdDSA signing."
fi

rm -rf "$DERIVED"
echo "OK: Direct release artifacts written to $OUT_DIR"
ls -lh "$OUT_DIR"
