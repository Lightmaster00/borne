#!/usr/bin/env bash
# Installs Borne for the current user, from the folder this script is in (the extracted
# release archive). Nothing needs root.
#
#   ./install.sh             install or move Borne to ~/.local/opt/Borne, add it to the
#                            applications menu, to ~/.local/bin and to Steam (ChimeraOS through
#                            Chimera; elsewhere when Steam is closed)
#   ./install.sh --uninstall remove the program, its menu entry and command (your games, saves
#                            and settings in ~/.local/share/borne stay)
#
# Borne updates itself from there (Settings → Updates): only the parts that changed are
# downloaded.
set -euo pipefail
SRC="$(cd "$(dirname "$(readlink -f "$0")")" && pwd)"
DEST="${BORNE_INSTALL_DIR:-$HOME/.local/opt/Borne}"
# The folder is removed and replaced on every install: a BORNE_INSTALL_DIR pointing somewhere it
# should not (a system directory, the home itself, a relative path) would take it with it.
case "$DEST" in
  /|/home|/root|/usr|/etc|/var|/bin|/sbin|/lib|/boot|/dev|/proc|/sys|/tmp|/opt|"$HOME")
    echo "BORNE_INSTALL_DIR must not point at a system directory or the home itself."; exit 1 ;;
  /*) ;;
  *) echo "BORNE_INSTALL_DIR must be an absolute path."; exit 1 ;;
esac
APPS="${XDG_DATA_HOME:-$HOME/.local/share}/applications"
BIN="$HOME/.local/bin"

if [ "${1:-}" = "--uninstall" ]; then
  # The downloads with Borne closed (Settings → Games & saves).
  CONF="${XDG_CONFIG_HOME:-$HOME/.config}"
  systemctl --user disable --now borne-background.service 2>/dev/null || true
  rm -f "$CONF/systemd/user/borne-background.service" "$CONF/autostart/borne-background.desktop"
  rm -rf "$DEST" "$(dirname "$DEST")/.borne-previous" "$APPS/borne.desktop" "$BIN/borne" \
    "${XDG_DATA_HOME:-$HOME/.local/share}/chimera/shortcuts/borne.yaml"
  echo "Borne removed. Your data stays in ${XDG_DATA_HOME:-$HOME/.local/share}/borne."
  exit 0
fi

[ -x "$SRC/bin/borne" ] || { echo "Run this script from the extracted Borne folder."; exit 1; }
if [ "$SRC" != "$DEST" ]; then
  mkdir -p "$(dirname "$DEST")"
  rm -rf "$DEST.new"
  cp -a "$SRC" "$DEST.new"
  rm -rf "$DEST"
  mv "$DEST.new" "$DEST"
fi

mkdir -p "$APPS" "$BIN"
ln -sf "$DEST/borne" "$BIN/borne"
cat > "$APPS/borne.desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=Borne
Comment=Your RomM game library, played from the couch
Exec=$DEST/borne
Icon=$DEST/resources/borne.png
Terminal=false
StartupWMClass=Borne
Categories=Game;Emulator;
DESKTOP
command -v update-desktop-database >/dev/null && update-desktop-database "$APPS" >/dev/null 2>&1 || true

echo "Borne is installed in $DEST."
echo "Start it from your applications menu, or with: $BIN/borne"
# In Steam as a non-Steam game, with its artwork (core/src/steam.rs).
if ! "$DEST/bin/borne" --add-to-steam; then
  echo "To add it later: Borne → Settings → Help → Add to Steam, or in Steam: Add a Non-Steam Game → Borne."
fi
