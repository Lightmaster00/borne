#!/usr/bin/env bash
# Startup test of a Borne package:
# the core starts, answers on its API and launches the UI, which loads all its QML views without errors.
#
#   scripts/smoke-test.sh <core executable>     (out/Borne/bin/borne or Borne.app/Contents/MacOS/borne)
#
# BORNE_LANG (e.g. fr) runs the UI in another language, to check the translations load.
# It also times the start (core started → first frame of the UI; fails beyond BORNE_START_MAX_MS,
# 15 000 by default) and takes a picture of the first screen, checked not to be blank; with
# BORNE_SHOTS_DIR set, the picture is copied there (CI keeps it with the run).
set -uo pipefail
CORE="$1"
DATA="$(mktemp -d)"
LOG="$DATA/borne.log"
export BORNE_DATA_DIR="$DATA/data"
export BORNE_DEBUG_INPUT=1
# Linux: the display given (CI: xvfb-run, drawn with OpenGL by Mesa as on a desktop), else
# offscreen (Qt's software renderer: no shader effect drawn, so pictures miss parts of the
# screens). macOS: native display (CI machines have a graphical session).
# Windows: its own display (CI runners have a desktop, drawn by Direct3D's software renderer).
if [ "$(uname)" = "Linux" ]; then
  if [ -n "${DISPLAY:-}" ]; then export QT_QPA_PLATFORM=xcb; else export QT_QPA_PLATFORM=offscreen; fi
fi
PY="$(command -v python3 || command -v python)"
# The package alone, as on a player's machine: no Qt plugins or QML modules from the CI's Qt
# (install-qt-action sets these), which would hide one missing from the package.
unset QT_PLUGIN_PATH QML_IMPORT_PATH QML2_IMPORT_PATH

"$CORE" > "$LOG" 2>&1 &
PID=$!
API=""
for _ in $(seq 1 40); do
  API=$(grep -ao 'API http://[^ ]*' "$LOG" | head -1 | cut -d' ' -f2)
  [ -n "$API" ] && break
  sleep 0.25
done
fail() { echo "FAILED: $1"; echo "--- log ---"; cat "$LOG"; kill "$PID" 2>/dev/null; exit 1; }
[ -n "$API" ] || fail "the core did not start"
curl -sf "$API/api/v1/hello" | grep -q '"api":1' || fail "the API does not answer"
curl -sf "$API/api/v1/settings" | grep -q install_mode || fail "settings unavailable"

# The first frame: timed by the core, from its own start.
for _ in $(seq 1 120); do grep -aq "frame shown" "$LOG" && break; sleep 0.25; done
FRAME_MS=$(grep -ao 'frame shown [0-9]* ms' "$LOG" | head -1 | awk '{print $3}')
[ -n "$FRAME_MS" ] || fail "the UI never showed a frame"
sleep 6   # let the UI start and load its views
kill -0 "$PID" 2>/dev/null || fail "the core stopped"
LIB_MS=$(grep -ao 'library shown [0-9]* ms' "$LOG" | head -1 | awk '{print $3}')
echo "Startup: first frame ${FRAME_MS} ms, first screen ready ${LIB_MS:-?} ms after the core started"
[ -n "${GITHUB_STEP_SUMMARY:-}" ] && echo "Startup${BORNE_LANG:+ ($BORNE_LANG)}: first frame **${FRAME_MS} ms**, first screen ready **${LIB_MS:-?} ms**" >> "$GITHUB_STEP_SUMMARY"
[ "$FRAME_MS" -le "${BORNE_START_MAX_MS:-15000}" ] || fail "the first frame took ${FRAME_MS} ms (limit ${BORNE_START_MAX_MS:-15000})"
# A picture of the first screen: something is drawn on it.
SHOT=$(curl -sf -X POST "$API/api/v1/debug/shot?name=start${BORNE_LANG:+-$BORNE_LANG}" | "$PY" -c 'import json, sys; print(json.load(sys.stdin)["path"])')
[ -n "$SHOT" ] || fail "no picture asked"
command -v cygpath >/dev/null && SHOT="$(cygpath -u "$SHOT")"   # Windows (Git Bash)
for _ in $(seq 1 40); do [ -s "$SHOT" ] && break; sleep 0.25; done
sleep 0.5
"$PY" "$(dirname "$0")/../tests/shot_check.py" "$SHOT" || fail "the first screen looks blank"
[ -n "${BORNE_SHOTS_DIR:-}" ] && mkdir -p "$BORNE_SHOTS_DIR" && cp "$SHOT" "$BORNE_SHOTS_DIR/"
if grep -aE "qml: |\.qml:[0-9]+|module .* is not installed|TypeError|ReferenceError|cannot launch the UI|the UI stopped" "$LOG"; then
  fail "errors in the UI"
fi
kill "$PID" 2>/dev/null
wait "$PID" 2>/dev/null
echo "Startup test passed: core, API and QML UI${BORNE_LANG:+ (language: $BORNE_LANG)}"
