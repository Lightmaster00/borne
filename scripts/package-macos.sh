#!/usr/bin/env bash
# Builds Borne.app for macOS (Apple Silicon or Intel), with Qt bundled.
#
#   scripts/package-macos.sh <output>
#
# Requirements: Rust, CMake, Qt ≥ 6.9 — official Qt (QT_PREFIX=<Qt dir>/6.9.3/macos) or Homebrew (`brew install qt`).
#
# Resulting layout:
#   Borne.app/Contents/MacOS/borne        core (main executable, launches and supervises the UI)
#   Borne.app/Contents/MacOS/borne-ui     QML UI
#   Borne.app/Contents/Resources/ui       views, Borne.Theme module, translations
#   Borne.app/Contents/Frameworks, PlugIns, Resources/qml   Qt (macdeployqt)
set -euo pipefail
OUT="$1"
HERE="$(cd "$(dirname "$0")/.." && pwd)"
QT_PREFIX="${QT_PREFIX:-${QT_ROOT_DIR:-$(brew --prefix qt)}}"

cargo build --release --manifest-path "$HERE/core/Cargo.toml"
cmake -S "$HERE/ui/launcher" -B "$HERE/build-macos" -DCMAKE_BUILD_TYPE=Release -DCMAKE_PREFIX_PATH="$QT_PREFIX"
cmake --build "$HERE/build-macos" -j

APP="$OUT/Borne.app"
rm -rf "$OUT"
mkdir -p "$OUT"
cp -R "$HERE/build-macos/Borne.app" "$APP"

UI="$APP/Contents/Resources/ui"
mkdir -p "$UI/i18n" "$APP/Contents/Resources/resources"
cp -R "$HERE/ui/Main.qml" "$HERE/ui/components" "$HERE/ui/imports" "$HERE/ui/fonts" "$HERE/ui/sounds" "$HERE/ui/brand" "$HERE/ui/consoles" "$UI/"
for ts in "$HERE"/ui/i18n/*.ts; do "$QT_PREFIX/bin/lrelease" -silent "$ts" -qm "$UI/i18n/$(basename "${ts%.ts}").qm"; done
cp -R "$HERE/resources/." "$APP/Contents/Resources/resources/"

# App icon, from resources/borne-macos.png: the pictogram on a dark plate filling macOS's rounded
# square, so the system shows it as is rather than on a grey plate.
ICONSET="$OUT/Borne.iconset"
mkdir -p "$ICONSET"
for s in 16 32 128 256 512; do
  sips -z $s $s "$HERE/resources/borne-macos.png" --out "$ICONSET/icon_${s}x${s}.png" >/dev/null
  sips -z $((s * 2)) $((s * 2)) "$HERE/resources/borne-macos.png" --out "$ICONSET/icon_${s}x${s}@2x.png" >/dev/null
done
iconutil -c icns "$ICONSET" -o "$APP/Contents/Resources/borne.icns"
rm -rf "$ICONSET"

# Qt: frameworks, plugins and QML modules used by the views (import scan).
# Homebrew splits Qt into several packages (qtbase, qtmultimedia…): all their folders are given
# to macdeployqt so it finds every framework. Not needed with the official Qt (single prefix).
LIBPATHS=()
for d in "$QT_PREFIX/lib" /opt/homebrew/opt/qt*/lib /usr/local/opt/qt*/lib; do
  [ -d "$d" ] && LIBPATHS+=("-libpath=$d")
done
"$QT_PREFIX/bin/macdeployqt" "$APP" -qmldir="$UI" -qmlimport="$UI/imports" -always-overwrite "${LIBPATHS[@]}"
# The player's own console models (Qt Quick 3D's RuntimeLoader) need the asset importer, should
# macdeployqt leave it out.
if [ ! -d "$APP/Contents/PlugIns/assetimporters" ] && [ -d "$QT_PREFIX/plugins/assetimporters" ]; then
  cp -R "$QT_PREFIX/plugins/assetimporters" "$APP/Contents/PlugIns/"
fi
# Check: the required frameworks are bundled.
for fw in QtCore QtGui QtQml QtQuick QtMultimedia QtWebSockets; do
  [ -d "$APP/Contents/Frameworks/$fw.framework" ] || { echo "Framework missing from the app: $fw"; exit 1; }
done

# The core becomes the app's main executable; the UI keeps its own binary.
mv "$APP/Contents/MacOS/Borne" "$APP/Contents/MacOS/borne-ui"
cp "$HERE/core/target/release/borne" "$APP/Contents/MacOS/borne"
/usr/libexec/PlistBuddy -c "Set :CFBundleExecutable borne" "$APP/Contents/Info.plist"
/usr/libexec/PlistBuddy -c "Add :CFBundleIconFile string borne.icns" "$APP/Contents/Info.plist" 2>/dev/null \
  || /usr/libexec/PlistBuddy -c "Set :CFBundleIconFile borne.icns" "$APP/Contents/Info.plist"
if [ -n "${BORNE_VERSION:-}" ]; then
  /usr/libexec/PlistBuddy -c "Set :CFBundleShortVersionString ${BORNE_VERSION%%-*}" "$APP/Contents/Info.plist"
  /usr/libexec/PlistBuddy -c "Set :CFBundleVersion ${BORNE_BUILD:-0}" "$APP/Contents/Info.plist"
fi
/usr/libexec/PlistBuddy -c "Add :LSApplicationCategoryType string public.app-category.games" "$APP/Contents/Info.plist" 2>/dev/null || true
/usr/libexec/PlistBuddy -c "Add :NSHighResolutionCapable bool true" "$APP/Contents/Info.plist" 2>/dev/null || true
# No App Nap: behind the emulator Borne still reads the pad (quit chord), follows the game and
# downloads at full speed.
/usr/libexec/PlistBuddy -c "Add :NSAppSleepDisabled bool true" "$APP/Contents/Info.plist" 2>/dev/null || true

# Signature. With MACOS_SIGN_IDENTITY (a "Developer ID Application" certificate in the keychain):
# the hardened runtime, a secure timestamp and Borne's entitlements, signed from the inside out
# (QML and Qt plugins' libraries, the frameworks, the two executables, then the app), ready to be
# notarized. Without it, an ad hoc signature, which Apple Silicon needs after the binaries were
# changed: macOS then asks to open the app once with right-click › Open.
if [ -n "${MACOS_SIGN_IDENTITY:-}" ]; then
  ENT="$HERE/packaging/macos/Borne.entitlements"
  sign() { codesign --force --timestamp --options runtime --sign "$MACOS_SIGN_IDENTITY" "$@"; }
  find "$APP/Contents" -type f \( -name '*.dylib' -o -name '*.so' \) -not -path '*.framework/*' -print0 \
    | while IFS= read -r -d '' lib; do sign "$lib"; done
  for fw in "$APP"/Contents/Frameworks/*.framework; do sign "$fw"; done
  sign --entitlements "$ENT" "$APP/Contents/MacOS/borne-ui"
  sign --entitlements "$ENT" "$APP/Contents/MacOS/borne"
  sign --entitlements "$ENT" "$APP"
  codesign --verify --strict --deep --verbose=2 "$APP"
else
  codesign --force --deep --sign - "$APP"
fi

ditto -c -k --keepParent "$APP" "$OUT/Borne-macos-$(uname -m).zip"
echo "App ready: $APP"
