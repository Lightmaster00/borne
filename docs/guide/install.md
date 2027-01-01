# Install

Downloads are on the [releases page](https://github.com/Lightmaster00/borne/releases/latest). What
has really been tried on each system is said in [Where Borne runs](../COMPATIBILITY.md).

| | You need |
|---|---|
| Linux | x86_64, glibc 2.35 or later (Bazzite, Fedora 36, Ubuntu 22.04 or later), OpenGL or Vulkan drivers |
| macOS | A Mac with Apple Silicon. Intel Macs are not supported |
| Windows | Windows 10 or 11, 64-bit |
| RomM | A server you can reach from this computer. Borne is tested against RomM 5.4 and 5.5 |

## Linux

```bash
tar xzf Borne-linux-x86_64.tar.gz
./Borne/install.sh
```

Borne goes to `~/.local/opt/Borne`, with an entry in your menu and a `borne` command. Nothing needs
root.

The installer also **adds Borne to Steam**, with its artwork, so that it starts from game mode. On
ChimeraOS it shows at the next Steam session. Elsewhere Steam must be closed at that moment; if it was
open, do it later from **Settings → Help → Add to Steam**, from the desktop.

To remove it: `~/.local/opt/Borne/install.sh --uninstall`. Your games, saves and settings stay.

### Flatpak or AppImage

| | Archive | Flatpak | AppImage |
|---|---|---|---|
| Updates | By itself, only what changed | With Flatpak | With AppImageUpdate, or download the next one |
| Added to Steam | Yes | No | Yes |
| Playing without downloading | Yes | No | Yes |

```bash
flatpak install --user Borne-linux-x86_64.flatpak
flatpak run io.github.lightmaster00.Borne
```

The archive is the one that does everything: prefer it unless you have a reason not to.

## macOS

1. Unzip `Borne-macos-arm64.zip`.
2. Move `Borne.app` to **Applications**. Started from Downloads, macOS runs it from a read-only copy
   and Borne cannot update itself.
3. The app is not notarized yet, so macOS stops it the first time. Right-click it and choose **Open**.
   If macOS still refuses, open **System Settings → Privacy & Security** and choose **Open Anyway**, or run
   `xattr -dr com.apple.quarantine /Applications/Borne.app`.

## Windows

1. Unzip `Borne-windows-x86_64.zip` in a folder of yours, in your user folder rather than in Program
   Files: Borne updates itself in place.
2. Start `Borne\bin\borne.exe`. There is no installer; pin a shortcut if you like.
3. The program is not signed yet, so Windows says it protected your PC the first time. Choose **More
   info**, then **Run anyway**.

## Steam Deck and other handhelds

Install the Linux archive from the desktop mode, with Steam closed, then go back to game mode: Borne is
in your library, under non-Steam games. When the handheld wakes up, Borne waits for the Wi-Fi, catches
up with RomM and goes on with the downloads that sleep had cut.

This has not been tried on a real Steam Deck yet: [tell us how it goes](https://github.com/Lightmaster00/borne/issues/new/choose).

## Check a download

Every published file has its hash in `SHA256SUMS` and a proof of where it was built:

```bash
gh attestation verify Borne-linux-x86_64.tar.gz --repo Lightmaster00/borne
```

## Where things are kept

| System | Games, saves and settings |
|---|---|
| Linux | `~/.local/share/borne` |
| macOS | `~/Library/Application Support/borne` |
| Windows | `%LOCALAPPDATA%\borne` |

In that folder, `library` holds the games, `profiles` each player's saves, `system` the BIOS and keys
you gave, `backups` the weekly copies of your settings, and `secrets` the access to RomM, readable only by you.
Removing the folder removes everything Borne knows, including saves that never reached RomM.
