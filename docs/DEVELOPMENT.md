# Developing Borne

Everything in the repository (code, comments, documentation, commit messages) is written in
English. The interface's source language is English too; French comes from `ui/i18n`.

## Layout

```
core/                 Rust core: local HTTP + WebSocket API (api/mod.rs documents every route, one
                      module per domain), RomM, SQLite, downloads, sync, emulators, saves, cheats,
                      media, updates, profiles (kids.rs), achievements, compatibility (compat.rs)
  src/compat.json     Borne's compatibility rules: versioned, each with its source and date
  src/emulators.json  emulators and RetroArch cores: sources, arguments, consoles
  src/emulators/      the catalog (mod.rs), finding a program (find.rs), its data (data.rs), game
                      formats to prepare (formats.rs), starting (launch.rs), the session (session.rs)
  src/gamesettings/   a game's own settings, one module per kind (options, pads, players, Cemu…)
  src/sys/            the system's calls: unix.rs and windows.rs, the same functions
  src/systemfiles.json  BIOS, keys and firmware Borne recognizes
ui/
  Main.qml            the application: screens, input, calls to the core; its actions in
                      components/SettingsActions.qml and GameActions.qml, the screens before the
                      library in components/StartScreens.qml
  components/         views and pieces (library shelf, game page, settings, filter, border…)
  imports/Borne/Theme the look: colours, type, sizes, motion
  launcher/           minimal C++ launcher of the QML UI (borne-ui)
  i18n/               translations (.ts generated; edit the <code>.json files)
  brand/              the logo, the pictogram and the lettering (Logo.qml, Brand.qml draw them)
  fonts/ sounds/      bundled assets
resources/            bundled with the package (app icon: the pictogram, cut-outs transparent, borne.svg → borne.png)
website/              the project's site (GitHub Pages), static HTML and CSS
scripts/
  package.sh          self-contained Linux package (core + UI + Qt)
  package-macos.sh    Borne.app
  install-linux.sh    shipped as Borne/install.sh in the Linux archive
  release/            parts.py (package split for updates), manifest.py (latest.json, notes)
  check-qml.sh        qmllint on every view
  smoke-test.sh       a package starts and loads every view, timed, with a picture of its first screen
  i18n/               translation refresh and fill
  ci/                 CI helpers
  romm-dev/           a development RomM with a generated test library
  flatpak/            the crates of Cargo.lock as flatpak-builder sources
  assets/             UI sounds generator
  website/            builds the site from website/ and docs/guide, and the guide's table of consoles
  brand/make-font.py  Borne Blocks, the logo's lettering as a font (the website's titles)
tests/
  integration_romm.py end-to-end against a real RomM (pairing, sync, downloads, mount, settings…)
  ui_tour.sh          walks every screen of a running Borne, fails on any QML error
  ui_shots.py         a paired Borne with its interface: a picture per main screen, checked, then ui_tour.sh
  shot_check.py       a picture of the window is the right size and not blank
  api_fuzz.py         every API route with odd ids and bodies: no crash, no 5xx/409, no panic
  update_test.sh      in-app updates: full archive, then by parts
packaging/flatpak/    the Flatpak manifest, desktop entry and metainfo (also used for the AppImage)
docs/                 specification, this guide, roadmap, where Borne runs (COMPATIBILITY.md), the
                      releases' notes (releases/); assets/ holds the README logos
```

The UI never holds business logic: it talks to the core only through the local API, so a UI crash
interrupts neither downloads nor sync, and the core restarts the UI.

## Building

Linux (Ubuntu 24.04): stable Rust and
`cmake g++ qt6-base-dev qt6-declarative-dev qt6-l10n-tools libudev-dev libxcb-cursor0`.

```bash
# Qt 6.8 to bundle, from the PySide6 wheels
pip download --no-deps -d qt-wheels "pyside6-essentials==6.8.3" "pyside6-addons==6.8.3"
mkdir -p qt-ess qt-add qt
python3 -m zipfile -e qt-wheels/PySide6_Essentials-*.whl qt-ess
python3 -m zipfile -e qt-wheels/PySide6_Addons-*.whl qt-add
cp -a qt-ess/PySide6/Qt/. qt/ && cp -a qt-add/PySide6/Qt/. qt/

LRELEASE=/usr/lib/qt6/bin/lrelease scripts/package.sh "$PWD/qt" "$PWD/out/Borne"
./out/Borne/borne
```

macOS: `scripts/package-macos.sh out-macos`, with the official Qt ≥ 6.9 (`QT_PREFIX=<Qt>/6.9.3/macos`)
or Homebrew's.

Windows (MSVC): `scripts/package-windows.sh <Qt> out-windows`, with the official Qt ≥ 6.9 for
Windows and Git Bash for the script. The result is a `Borne` folder and
`Borne-windows-x86_64.zip`. The core's Windows code is in `core/src/sys/windows.rs` (and the few
`cfg(windows)` places that are Windows features: hardware, Steam, Escape during a game, the
update's folder swap after exit); the Linux CI job cannot compile it, the `windows-latest` one does.

A local build reports itself as build 0 and never updates itself.

## Checks and tests

```bash
cargo fmt --manifest-path core/Cargo.toml --check
cargo clippy --release --manifest-path core/Cargo.toml -- -D warnings
cargo test --release --manifest-path core/Cargo.toml
scripts/check-qml.sh qt-ess/PySide6
scripts/i18n/update.sh qt-ess/PySide6/lupdate        # fails if a string is untranslated
scripts/smoke-test.sh out/Borne/bin/borne            # BORNE_LANG=fr for French
python3 scripts/assets/make_sounds.py ui/sounds         # the interface's sounds, made again
tests/update_test.sh out/Borne
```

On Linux, run the interface's tests under a display (`xvfb-run`, drawn with OpenGL by Mesa):
offscreen, Qt's software renderer draws no shader effect, so pictures miss whole screens (the
home is behind one).

End to end, against the development RomM ([`scripts/romm-dev/`](../scripts/romm-dev/README.md)):

```bash
python3 tests/integration_romm.py core/target/release/borne http://127.0.0.1:8080 <admin> <password> <user> <password>
xvfb-run -a -s "-screen 0 1920x1080x24" python3 tests/ui_shots.py out/Borne/bin/borne http://127.0.0.1:8080 <admin> <password> <pictures dir>
tests/ui_tour.sh <log of a running Borne started with BORNE_DEBUG_INPUT=1>
python3 tests/api_fuzz.py core/target/release/borne http://127.0.0.1:8080 <user> <password>
```

Useful variables: `BORNE_DATA_DIR` (data folder), `BORNE_LANG` (UI language),
`BORNE_DEBUG_INPUT=1` (`POST /api/v1/debug/pad?action=` (`&repeat=1` as a held button repeats) and `/debug/stick?x=&y=` drive the UI,
`/debug/shot?name=` saves a picture of the window in `reports/shots/`),
`BORNE_DEBUG_DL_KBPS` (download rate limit), `BORNE_UPDATE_URL` (another release server),
`BORNE_DISCOVER_NET=a.b.c` (the network searched for RomM, e.g. `127.0.0` in tests).

## Translations

Wrap every visible string in `qsTr("…")`, run `scripts/i18n/update.sh`, add the text to each
`ui/i18n/<code>.json` (fr, es, it, de, pt, ja, zh; plural forms as `[singular, plural]`, one form for
ja and zh; `en.json` holds English plurals only), run it again. A new language is a new
`<code>.json` plus its entry in SettingsPage's `uiLanguages`.
CI fails when a translation is missing or `ui/i18n` is stale. Core messages shown to the user are
translated by `ui/components/CoreText.js`.

## Continuous integration and releases

- **CI** (`.github/workflows/ci.yml`), on every pull request and branch: formatting, clippy, unit
  tests, QML syntax, translations, script syntax — and a native `windows-latest` job for the Rust
  code, which the Linux job cannot see (`cfg(windows)`, the windows-sys surface).
- **Release** (`.github/workflows/release.yml`): on every push to `main`, after the same checks,
  builds the Linux package (and its AppImage), the Flatpak bundle, Borne.app and the Windows
  package, runs the startup tests (English, French) and the update test on each, splits each
  package into parts, and replaces the **`dev`** pre-release. A tag `vX.Y.Z` publishes a **stable** release instead.
- **Website** (`.github/workflows/pages.yml`): builds the site with `scripts/website/build.py` and publishes
  it to GitHub Pages (https://lightmaster00.github.io/borne/) when it changes on `main`. The home is
  `website/home.html`; the rest is the guide, written once in `docs/guide` and readable on GitHub as it is.
  To see it: `pip install markdown==3.11`, `python3 scripts/website/build.py`, then
  `python3 -m http.server -d website/_site`. A broken link stops the build. The table of consoles is made from
  `core/src/emulators.json` and `systemfiles.json`: after changing them, `python3
  scripts/website/consoles.py --write` (CI checks it). A change the player sees updates the guide. The screenshots in
  `website/assets/shots` are captures of the app in English on a library of invented games: no real
  cover there. Regenerate the icon PNG with `rsvg-convert -w 1024 -h 1024 resources/borne.svg
  -o resources/borne.png`.

To publish a stable version: set `version` in `core/Cargo.toml` (the tag must match), optionally
write its notes in `docs/releases/vX.Y.Z.md` (a first paragraph, then `- ` points; otherwise the
commit subjects since the previous tag), commit, then

```bash
git tag v0.3.0 && git push origin v0.3.0
```

or, without a computer, run the **Stable version** workflow from GitHub's Actions page
(`.github/workflows/stable.yml`): it puts that tag on `main` and starts the release. It asks for the
notes to be written.

Each release holds:

| File | Use |
|---|---|
| `Borne-linux-x86_64.tar.gz`, `Borne-macos-arm64.zip`, `Borne-windows-x86_64.zip` | first install (`./Borne/install.sh` on Linux) |
| `Borne-linux-x86_64.AppImage`, `Borne-linux-x86_64.flatpak` | other ways to install on Linux (outside the in-app updates) |
| `Borne-linux-x86_64.AppImage.zsync` | what AppImageUpdate reads to download only what changed in the AppImage |
| `Borne-<platform>-<build>-core.tar.gz` | the programs and the package's root files |
| `Borne-<platform>-<build>-ui.tar.gz` | views, fonts, sounds, translations, icon |
| `Borne-<platform>-<build>-runtime.tar.gz` | Qt libraries, plugins and QML modules |
| `latest.json` | read by the updater: version, build, notes, and per platform the full archive and each part (URL, size, SHA-256, `tree`) |
| `SHA256SUMS` | every file |

The updater (`core/src/update.rs`) hashes the installed package part by part (`tree`: SHA-256 over
the part's files sorted by path, with each file's SHA-256 and executable bit, or a link's target),
downloads only the parts whose hash differs, lays them over a copy of the installed package and
requires every part to match before swapping; anything unexpected falls back to the full archive.
`scripts/release/parts.py` computes the same hashes (CI checks both agree; `borne --part-hashes
<package>` prints the core's). Change the part rules in both places together.

Part files carry the build number and the dev release is published new files first, then
`latest.json`, then the stale files removed: a client reading the previous manifest during the upload
still finds its files. CI checks that a fresh install from the full archive has exactly the published
parts (so its first update is by parts), and the release notes state what updating from the
previous published build downloads. Before downloading, Settings → Updates shows that size.

The ScreenScraper workflow (`.github/workflows/screenscraper.yml`) checks Borne against the real
ScreenScraper each week and when `core/src/screenscraper.rs` changes: a few known games searched on
their consoles, one record read, its box art downloaded (`live_screenscraper`, about fifteen
requests). It needs, besides the developer credentials below, a ScreenScraper account in the
secrets `SCREENSCRAPER_TEST_USER` and `SCREENSCRAPER_TEST_PASSWORD`; without them it passes with a
notice. Locally: `BORNE_SS_DEV_ID=… BORNE_SS_DEV_PASSWORD=… BORNE_SS_TEST_USER=…
BORNE_SS_TEST_PASSWORD=… cargo test --release -- --ignored live_screenscraper --nocapture`.

ScreenScraper developer credentials come from the repository secrets `SCREENSCRAPER_DEV_ID` and
`SCREENSCRAPER_DEV_PASSWORD`, compiled masked into official builds (`core/build.rs`); they never
appear in the code or the logs.

### Signed updates

Update manifests can be signed with an Ed25519 key, which official builds then require. To turn it
on, make a key pair once, on your own computer:

```sh
openssl genpkey -algorithm ed25519 -out borne-release.pem
openssl pkey -in borne-release.pem -pubout -outform DER | tail -c 32 | od -An -tx1 | tr -d ' \n'
```

Then, in the repository settings, add the content of `borne-release.pem` as the secret
`UPDATE_SIGNING_KEY` and the 64 hex digits printed as the variable `UPDATE_PUBLIC_KEY`, and keep
the file somewhere safe. The release workflow builds the public key into Borne
(`BORNE_UPDATE_PUBKEY`) and signs `latest.json` (`scripts/release/sign.py`); a build with the key
refuses a manifest that is not signed with it. Setting only one of the two stops the release.
Builds made before the key do not check signatures; the first build with it does from then on.

### Signed packages

Every published file gets a build provenance attestation in the publish job
(`actions/attest-build-provenance`). The macOS app is signed and notarized once the Apple secrets
are set, and the Windows programs of tagged releases are signed through SignPath Foundation once
its token is: [`SIGNING.md`](SIGNING.md) gives the steps. Both programs carry Borne's product name
and version on Windows (`core/build.rs`, `ui/launcher/borne-ui.rc.in`), from `core/Cargo.toml`.

## Conventions

- Rust: `cargo fmt` (`core/rustfmt.toml`) and clippy without warnings.
- QML: one component per file, no business logic, every string through `qsTr`, sizes and colours
  from `Borne.Theme`.
- Commits: an imperative summary line, then what changed and why.
