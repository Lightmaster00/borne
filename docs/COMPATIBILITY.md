# Where Borne runs

What has been checked, and how. "Checked in CI" means each change of `main` builds Borne there and
starts it (a first screen drawn with OpenGL, read back and compared); "to confirm" means expected
to work, not yet reported. Reports from your own machine are welcome: open an issue with the
diagnostic report (Settings › Help › Diagnostic report).

## Linux

| System | Install | Status |
|---|---|---|
| Ubuntu 24.04 (x86_64) | Archive (`install.sh`) | Checked in CI: build, startup in English and French, in-app update by parts |
| Any desktop with Flatpak (x86_64) | Flatpak bundle (KDE 6.10 runtime) | Checked in CI: built from the sources in Flathub's KDE image; to confirm on a desktop |
| Any desktop (x86_64) | AppImage | Checked in CI: built, its content checked; to confirm on a desktop |
| Bazzite (x86_64) | Archive (`install.sh`) | Daily use, the reference machine |
| ChimeraOS (x86_64) | Archive (`install.sh`) | Used daily before Bazzite; Steam game mode entry through Chimera |
| SteamOS 3 (Steam Deck) | Archive, or Flatpak | To confirm (the archive's Steam entry is written while Steam is closed) |
| Fedora, Arch, Debian 12+ | Archive, Flatpak or AppImage | To confirm |
| ARM64 (aarch64) | — | Not built |

What Borne needs from a Linux system: glibc 2.35 or later (it is built on Ubuntu 24.04; the archive
and the AppImage bring their own Qt), OpenGL or Vulkan drivers, PulseAudio or PipeWire, and access to the controllers (`/dev/input`,
`/dev/hidraw*` for the pads' motion and lights). Playing from the network (without downloading)
needs FUSE 3; it is not available in the Flatpak.

| What | Archive | Flatpak | AppImage |
|---|---|---|---|
| Updates | By itself, by parts | With Flatpak | With AppImageUpdate, or download the next one |
| Emulators from Flathub | Yes | Yes, on the host (`flatpak-spawn`) | Yes |
| Emulators Borne installs from their releases | Yes | Yes, in its sandbox | Yes |
| Playing from the network (FUSE) | Yes | No | Yes |
| Steam entry and artwork | Yes | No (Steam's files are out of its sandbox) | Yes (the AppImage file) |

## macOS

| System | Status |
|---|---|
| macOS on Apple Silicon (CI: the latest macOS) | Checked in CI: build and startup; daily use on the reference Mac |
| Intel Macs | Not built |

## Windows

| System | Status |
|---|---|
| Windows 11 (x86_64) | Checked in CI: build and startup |
| Windows 10 (x86_64) | To confirm |

## Emulators

Which emulator plays which console, and what Borne sets up for each, is in the
[specification](SPEC.md) (§4 and the emulator adapters). A game's own status on your machine
(requirements met, works here, known issue, something missing, cannot be played here) is on its
page; Borne's rules for known issues are in [`core/src/compat.json`](../core/src/compat.json), each
with its source.
