#!/usr/bin/env bash
# Checks the syntax and blocking errors of every QML file in the UI.
#   scripts/check-qml.sh <qt_dir>     (a Qt 6 folder containing qmllint or bin/qmllint; CI passes
#                                      qt-ess/PySide6, a system Qt works too)
set -uo pipefail
QT="$1"; HERE="$(cd "$(dirname "$0")/.." && pwd)"
LINT=""
for c in "$QT/qmllint" "$QT/bin/qmllint" "$QT/../qmllint"; do [ -f "$c" ] && chmod +x "$c" 2>/dev/null; [ -x "$c" ] && LINT="$c" && break; done
[ -z "$LINT" ] && { echo "qmllint not found in $QT"; exit 2; }
export LD_LIBRARY_PATH="$QT/lib:${LD_LIBRARY_PATH:-}"
status=0
while IFS= read -r f; do
  # Style warnings disabled: only syntax errors fail (non-zero exit code).
  if ! out=$(LC_ALL=C.UTF-8 "$LINT" -I "$HERE/ui/imports" -I "$QT/qml" --unqualified disable --missing-property disable \
        --unresolved-type disable --import disable --compiler disable "$f" 2>&1); then
    echo "✗ ${f#$HERE/}"; echo "$out" | grep -v "locale" | head -5; status=1
  fi
done < <(find "$HERE/ui" -name '*.qml' -not -path '*/launcher/*')
# Second pass: mistakes that parse but break a component (a property declared twice, two
# bindings on one property, alias or inheritance cycles) fail too. The categories qmllint does
# not know (renamed between Qt versions) are left out instead of failing every file.
PROBE=$(mktemp "${TMPDIR:-/tmp}/borne-qml-probe.XXXXXX").qml; printf 'import QtQuick\nItem {}\n' > "$PROBE"
OFF=""
for c in required unresolved-alias import with deprecated signal-handler-parameters missing-type unresolved-type \
         restricted-type prefixed-import-type incompatible-type missing-property non-list-property read-only-property \
         unqualified unused-imports multiline-strings var-used-before-declaration invalid-lint-directive \
         use-proper-function access-singleton-via-object top-level-component uncreatable-type compiler; do
  if ! probe_out=$("$LINT" --"$c" disable "$PROBE" 2>&1); then
    case "$probe_out" in *"Unknown option"*) continue ;; esac
  fi
  OFF="$OFF --$c disable"
done
rm -f "$PROBE" "${PROBE%.qml}"
while IFS= read -r f; do
  if ! out=$(LC_ALL=C.UTF-8 "$LINT" -I "$HERE/ui/imports" -I "$QT/qml" $OFF -W 0 "$f" 2>&1); then
    # Some qmllint versions exit non-zero saying nothing (a known quirk of -W 0 with many
    # checks disabled): the file is judged again without the promotion, and only a real
    # message fails it.
    if [ -z "$out" ]; then
      if out=$(LC_ALL=C.UTF-8 "$LINT" -I "$HERE/ui/imports" -I "$QT/qml" $OFF "$f" 2>&1); then continue; fi
    fi
    echo "✗ ${f#$HERE/}"; echo "$out" | grep -v "locale" | head -5; status=1
  fi
done < <(find "$HERE/ui" -name '*.qml' -not -path '*/launcher/*')
# Third pass: a property named like one of Item's own (data, children…) takes its place and the
# component's children go nowhere, with no error at load.
if shadow=$(grep -rnE '^\s*(readonly\s+)?property\s+\w+\s+(data|children|resources|parent|states|transitions|state|anchors|layer)\b' \
      "$HERE/ui" --include='*.qml' | grep -v '/launcher/'); then
  echo "✗ properties shadowing Item's own:"; echo "$shadow"; status=1
fi
[ $status -eq 0 ] && echo "QML: no syntax errors, no duplicated properties or bindings"
exit $status