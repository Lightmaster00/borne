<p>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/logo-dark.svg">
    <img src="docs/assets/logo-light.svg" alt="Borne" height="56">
  </picture>
</p>

# Borne: your RomM library, from the couch

A couch-friendly, controller-driven launcher for your [RomM](https://github.com/rommapp/romm) game
library, on Linux (ChimeraOS, SteamOS or any desktop), macOS and Windows. Pick a game with the gamepad, and
Borne downloads it (or plays it straight from the network), installs and configures the right
emulator, keeps each player's saves on RomM, and gets out of the way.

[![CI](https://github.com/Lightmaster00/borne/actions/workflows/ci.yml/badge.svg)](https://github.com/Lightmaster00/borne/actions/workflows/ci.yml)
[![Website](https://img.shields.io/badge/website-lightmaster00.github.io%2Fborne-E60012)](https://lightmaster00.github.io/borne/)
[![Release](https://github.com/Lightmaster00/borne/actions/workflows/release.yml/badge.svg)](https://github.com/Lightmaster00/borne/actions/workflows/release.yml)
[![Latest release](https://img.shields.io/github/v/release/Lightmaster00/borne?label=release)](https://github.com/Lightmaster00/borne/releases/latest)
[![License: GPL-3.0-or-later](https://img.shields.io/badge/license-GPL--3.0--or--later-blue)](LICENSE)

<p align="center">
  <img src="website/assets/shots/home.webp" alt="Borne's home: the games played lately, the one selected large with its name, framed in the console's colour" width="860">
</p>

> **Public beta.** Borne is used every day on two machines, its author's: a Bazzite PC on a TV and a
> Mac. Other systems are built and started by the CI, not yet played on: see
> [where Borne runs](docs/COMPATIBILITY.md). Keep a copy of the saves you care about, and please
> [report what goes wrong](https://github.com/Lightmaster00/borne/issues/new/choose).

**You need** your own [RomM](https://github.com/rommapp/romm) server and your own games. Borne holds no
game, BIOS or key, and links to none: use copies of games you own. It is not affiliated with RomM, any
emulator or any console maker. The names and covers in the picture above belong to their publishers.

## Install

| | |
|---|---|
| **Linux** (x86_64) | [`Borne-linux-x86_64.tar.gz`](https://github.com/Lightmaster00/borne/releases/latest/download/Borne-linux-x86_64.tar.gz), then `tar xzf Borne-linux-x86_64.tar.gz && ./Borne/install.sh` |
| **macOS** (Apple Silicon) | [`Borne-macos-arm64.zip`](https://github.com/Lightmaster00/borne/releases/latest/download/Borne-macos-arm64.zip): move `Borne.app` to Applications, then right-click it → **Open** the first time |
| **Windows** (10 or 11) | [`Borne-windows-x86_64.zip`](https://github.com/Lightmaster00/borne/releases/latest/download/Borne-windows-x86_64.zip): unzip it in your user folder and start `Borne\bin\borne.exe` |

There is a Flatpak and an AppImage too. [The install page](docs/guide/install.md) has the details, the
warnings each system shows, and how to remove Borne. It then updates itself, only when you confirm.

## What it does

- **A console's home for your RomM library**, offline too: the games played lately, collections, search by
  title or by what you feel like playing, and each game as a box in 3D you turn with the stick.
- **Emulators managed for you**: RetroArch, Dolphin, PCSX2, DuckStation, Azahar, Cemu, Eden, Ryubing, RPCS3,
  shadPS4, Xenia Canary, Vita3K. [70 systems](docs/guide/consoles.md), each emulator downloaded from its official
  source, configured, and kept up to date.
- **Saves on RomM**, per profile: fetched before a game, sent after it. When two devices differ, Borne asks
  which to keep and archives the other.
- **Profiles**, each with its RomM account, and child profiles with an age limit and a play time a day.
- **Controllers set for every emulator**, with the console's own buttons, up to eight players.
- **Download or play from the network**, versions and languages, cheats, manuals, hack-ROMs, play time,
  screenshots, RetroAchievements, and [online play](docs/guide/together.md) on some consoles.
- **In eight languages**: English, French, Spanish, Italian, German, Portuguese, Japanese, Simplified Chinese.

No account, no telemetry: [what Borne connects to](docs/guide/privacy.md).

## Documentation

**[The guide](https://lightmaster00.github.io/borne/docs/)** explains every screen, with a search. It is also
readable here, in [`docs/guide`](docs/guide/README.md).

For contributors:

- [`docs/SPEC.md`](docs/SPEC.md) — functional and technical specification.
- [`docs/DEVELOPMENT.md`](docs/DEVELOPMENT.md) — building, testing, translating, releasing.
- [`docs/COMPATIBILITY.md`](docs/COMPATIBILITY.md) — where Borne runs, and what each way of installing can do.
- [`docs/ROADMAP.md`](docs/ROADMAP.md) — what is left to do and to check.
- [`CHANGELOG.md`](CHANGELOG.md) — what changed in each release.
- [`CONTRIBUTING.md`](CONTRIBUTING.md) — reporting a problem, changing the code, translating.
- [`SECURITY.md`](SECURITY.md) — reporting a vulnerability privately.
- [Code signing policy](CODE_SIGNING_POLICY.md) — who signs the releases, how, and what Borne
  connects to; [`docs/SIGNING.md`](docs/SIGNING.md) — checking a download, turning signing on.

## License

GPL-3.0-or-later. The Borne name, logo and pictogram (`ui/brand`) identify this project. Qt is used under the LGPL (dynamic linking, replaceable libraries). Fonts:
Bricolage Grotesque and Manrope (SIL Open Font License, `ui/fonts/licenses`).
