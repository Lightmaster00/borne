# Contributing to Borne

Thank you for helping. Borne is a launcher you drive with a controller from the couch: every
change keeps that in mind (no screen that needs a mouse, nothing that asks the player to edit a
configuration file).

## Reporting a problem

Open an issue with the **Bug report** form. The most useful thing you can attach is Borne's
diagnostic report (Settings › Help › Diagnostic report): it holds the logs and settings, never your
passwords or tokens. Say which system you use (ChimeraOS, SteamOS, another Linux, macOS, Windows),
how Borne was installed (archive, Flatpak, AppImage) and, for a game, its console and emulator.

A game that works, or does not, on your machine can be told in Borne itself (the game's settings ›
Emulator › How it runs here); a known issue worth a rule for everyone is welcome as an issue, with
its source (see [`core/src/compat.json`](core/src/compat.json)).

Security problems: see [`SECURITY.md`](SECURITY.md), not a public issue.

## Changing the code

[`docs/DEVELOPMENT.md`](docs/DEVELOPMENT.md) explains the layout, how to build and run Borne, and
the tests. In short, before a pull request:

```bash
cargo fmt --manifest-path core/Cargo.toml
cargo clippy --manifest-path core/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path core/Cargo.toml
scripts/check-qml.sh <Qt prefix>
scripts/i18n/update.sh <lupdate>          # after changing the interface's text
python3 scripts/ci/core_texts.py          # after changing a message of the core
```

- Everything in the repository is written in English: code, comments, documentation, commits.
- The interface's text is translated in `ui/i18n/<language>.json` (the `.ts` files are generated).
  A message of the core shown to the player is listed in `ui/components/CoreText.js`.
- Every screen works with a controller and the keyboard; no mouse areas.
- For the library, Borne talks to RomM and ScreenScraper only; otherwise only to where it and the
  emulators are published (GitHub, libretro's buildbot, Flathub). Emulators talk to their own
  services themselves (RetroAchievements through RetroArch, for example).
- The specification ([`docs/SPEC.md`](docs/SPEC.md)) describes what Borne does: a change of
  behaviour updates it, and the guide ([`docs/guide`](docs/guide/README.md)) when it shows to the player.
- Commit messages: a short first line saying what changed for the player or the code
  (`area: what`), then why, in plain sentences.

## Translations

Each language is one file, `ui/i18n/<code>.json`: the English text, then its translation. The French
interface speaks to the player with "tu". A new language is added in `ui/i18n/` and in the settings'
language list.
