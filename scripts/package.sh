#!/usr/bin/env bash
# Builds the self-contained Borne package (Rust core + QML UI + bundled Qt 6.8).
#
#   scripts/package.sh <qt_dir> <output>
#
# <qt_dir>: a Qt 6.8 containing lib/, plugins/, qml/ (for instance the PySide6/Qt folders
# extracted from the pyside6-essentials and pyside6-addons wheels, merged).
# LRELEASE: path to Qt's lrelease (default: lrelease from PATH) to compile the translations.
set -euo pipefail
QT="$1"; OUT="$2"
HERE="$(cd "$(dirname "$0")/.." && pwd)"

# $OLDER_LIBC: a folder whose libc.so is an older system's, to link the core against (release.yml).
# Rust tries a few functions newer than Borne's oldest glibc: linked here they ask for that version,
# and the older system complains at each start, though it does without them.
RUSTFLAGS="${OLDER_LIBC:+-L native=$OLDER_LIBC }${RUSTFLAGS:-}" \
  cargo build --release --manifest-path "$HERE/core/Cargo.toml"
cmake -S "$HERE/ui/launcher" -B "$HERE/build" -DCMAKE_BUILD_TYPE=Release >/dev/null
cmake --build "$HERE/build" -j

rm -rf "$OUT"; mkdir -p "$OUT"/{bin,lib,plugins,qml,resources}

# Qt libraries: everything except unused modules (WebEngine, Qt 3D, charts…). Qt Quick 3D stays.
# Qt PDF stays: it shows the games' manuals.
cp -a "$QT/lib/." "$OUT/lib/"
( cd "$OUT/lib" && rm -rf cmake pkgconfig metatypes ./*.prl \
  libQt6WebEngine* libQt63D* libQt6Quick3DXr* libQt6Quick3DPhysics* libQt6Quick3DParticle* libQt6Quick3DSpatialAudio* libQt6Charts* libQt6DataVisualization* libQt6Graphs* \
  libQt6Location* libQt6PdfWidgets* libQt6Designer* libQt6Bluetooth* libQt6Nfc* libQt6Sensors* libQt6Serial* \
  libQt6Scxml* libQt6StateMachine* libQt6RemoteObjects* libQt6TextToSpeech* libQt6WebView* libQt6Positioning* \
  libQt6Help* libQt6UiTools* libQt6HttpServer* libQt6SpatialAudio* libQt6Sql* libQt6Test* libQt6PrintSupport* \
  libQt6Widgets* libQt6QuickControls2* libQt6QuickDialogs2* libQt6QuickTemplates2* libQt6Labs* \
  libQt6WebChannel* libQt6Xml* libQt6QuickTest* libQt6VirtualKeyboard* libQt6MultimediaWidgets* \
  libQt6OpenGLWidgets* libQt6QuickWidgets* 2>/dev/null || true )

for p in platforms xcbglintegrations wayland-decoration-client wayland-graphics-integration-client \
         wayland-shell-integration multimedia imageformats tls networkinformation egldeviceintegrations assetimporters; do
  [ -d "$QT/plugins/$p" ] && cp -a "$QT/plugins/$p" "$OUT/plugins/"
done

for m in QtQuick QtQml QtCore QtMultimedia QtWebSockets QtQuick3D; do cp -a "$QT/qml/$m" "$OUT/qml/"; done
# Qt Quick 3D: the case on a game's page, the consoles in the Store (AssetUtils and the
# assetimporters plugin load the player's own models). Not its XR, physics, particles or spatial audio.
rm -rf "$OUT"/qml/QtQuick3D/{Xr,Physics,Particles3D,ParticleEffects,SpatialAudio}
rm -rf "$OUT"/qml/QtQuick/{Controls,Dialogs,Templates,VirtualKeyboard,Scene2D,Scene3D,NativeStyle} \
       "$OUT"/qml/QtQuick/Timeline* "$OUT/qml/QtQml/StateMachine"

# Small libraries Qt needs and some distributions do not install: without libatomic (the PDF
# viewer) or libxcb-cursor (X11, Qt ≥ 6.5) the interface does not start. $OLDER_LIBS: where to take
# those of an older system from, when this one's ask for a newer glibc than Borne (release.yml).
for l in libatomic.so.1 libxcb-icccm.so.4 libxcb-image.so.0 libxcb-keysyms.so.1 libxcb-render-util.so.0; do
  for f in /usr/lib/x86_64-linux-gnu/$l /usr/lib64/$l /usr/lib/$l; do
    if [ -e "$f" ]; then cp -L "$f" "$OUT/lib/$l"; break; fi
  done
done
for f in "${OLDER_LIBS:-/usr/lib/x86_64-linux-gnu}"/libxcb-cursor.so.0* /usr/lib/libxcb-cursor.so.0*; do
  if [ -e "$f" ] && [ ! -e "$OUT/lib/$(basename "$f")" ]; then cp -a "$f" "$OUT/lib/"; fi
done
# Those most systems have, but not all (Ubuntu's server image, a minimal install): kept apart, the
# core gives them to the interface only when one is missing (`spare_libraries` in main.rs).
# libxkbcommon and its X11 half share their insides: both, of the same version. libxcb-util is here
# too: libxcb-image alone asks for it, and does not look in the package's lib/.
mkdir -p "$OUT/lib/spare"
for l in libxkbcommon.so.0 libxkbcommon-x11.so.0 libxcb-xkb.so.1 libxcb-shape.so.0 libxcb-sync.so.1 \
         libxcb-randr.so.0 libxcb-render.so.0 libxcb-shm.so.0 libxcb-xfixes.so.0 libxcb-glx.so.0 \
         libxcb-util.so.1; do
  for f in ${OLDER_LIBS:+"$OLDER_LIBS/$l"} /usr/lib/x86_64-linux-gnu/$l /usr/lib64/$l /usr/lib/$l; do
    if [ -e "$f" ]; then cp -L "$f" "$OUT/lib/spare/$l"; break; fi
  done
done

cp "$HERE/core/target/release/borne" "$HERE/build/borne-ui" "$OUT/bin/"
printf '[Paths]\nPrefix=..\nLibraries=lib\nPlugins=plugins\nQmlImports=qml\n' > "$OUT/bin/qt.conf"
mkdir -p "$OUT/ui/i18n" && cp -a "$HERE/ui/Main.qml" "$HERE/ui/components" "$HERE/ui/imports" "$HERE/ui/fonts" "$HERE/ui/sounds" "$HERE/ui/brand" "$HERE/ui/consoles" "$OUT/ui/"
for ts in "$HERE"/ui/i18n/*.ts; do "${LRELEASE:-lrelease}" -silent "$ts" -qm "$OUT/ui/i18n/$(basename "${ts%.ts}").qm"; done
cp -a "$HERE/resources/." "$OUT/resources/"
cp "$HERE/README.md" "$HERE/LICENSE" "$OUT/"
cp "$HERE/scripts/install-linux.sh" "$OUT/install.sh"

cat > "$OUT/borne" <<'SH'
#!/usr/bin/env bash
# Borne — entry point: the core starts its local API, then launches and supervises the QML UI.
here="$(dirname "$(readlink -f "$0")")"
export QT_QPA_PLATFORM="${QT_QPA_PLATFORM:-wayland;xcb}"
exec "$here/bin/borne" "$@"
SH
chmod +x "$OUT/borne"

# Check: no missing dependency in the package.
# Libraries provided by any Linux graphical session (audio, GPU, X11/Wayland, fonts)
# are not bundled: they are only reported if missing on the build machine.
SYSTEM_LIBS='^(libpulse|libasound|libGL|libEGL|libGLX|libOpenGL|libvulkan|libva|libdrm|libgbm|libwayland|libxkbcommon|libX|libxcb|libfontconfig|libfreetype|libdbus-1|libglib-2|libgthread|libgobject|libgio)'
missing=$(find "$OUT/bin" "$OUT/lib" "$OUT/plugins" "$OUT/qml" -type f \( -name '*.so*' -o -name 'borne-*' -o -name 'borne' \) \
  -exec env LD_LIBRARY_PATH="$OUT/lib" ldd {} \; 2>/dev/null | grep 'not found' | awk '{print $1}' | sort -u || true)
system=$(echo "$missing" | grep -E "$SYSTEM_LIBS" || true)
real=$(echo "$missing" | grep -vE "$SYSTEM_LIBS" | grep . || true)
[ -n "$system" ] && echo "System libraries missing on the build machine (expected on the target): $(echo $system)"
if [ -n "$real" ]; then echo "Missing dependencies:"; echo "$real"; exit 1; fi
echo "Package ready: $OUT ($(du -sh "$OUT" | cut -f1))"
