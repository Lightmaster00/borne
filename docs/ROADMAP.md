# Roadmap

What is left to build or to check. Done work is described in [`SPEC.md`](SPEC.md).

## To check on the real machines (Bazzite PC, Mac)

- Emulators: that each one picks up the configuration Borne writes (display settings, per-game
  options, controllers, cheats; Ryujinx's `enabled.txt`), and the Eden and Ryubing release file
  names on a first real install.
- Saves: a round trip per emulator against RomM; a game that goes on, in another of its versions,
  from the one save they share (PlayStation 2 above all, whose memory card is rewritten).
- A Switch controller through Steam in PlayStation games: ✕ on A, ○ on B, □ on Y, △ on X, and
  Steam's pad found whatever its number.
- A RomM behind a home certificate, on a computer that is not the CI's (#57).
- The controller the console sees: a Let's Go game on Joy-Con (Eden and Ryubing), a Switch game in
  hand (Eden's handheld slot), a Wii game sideways and one with the Classic Controller (Dolphin), a
  Wii U game with the Pro Controller (Cemu).
- The library on real covers: the PlayStation hinge cut, regional N64 / Super Nintendo boxes, console
  logos from ScreenScraper on every console.
- A 1 800-game library: 60 frames per second at 4K, library requests under 150 ms.
- The new home on real art: the blurred fan art behind the home and the game's page (its cost on
  the GPU), the Store's console logos on the slanted cards, the trailer in the game's window.
- The new features on real data: a save conflict between two devices, the Guide menu's save and
  load in a RetroArch game (stdin on Linux and macOS, F2 and F4 on Windows), RetroAchievements
  with a RomM that has its API key, the Flatpak and the AppImage on a real desktop.
- On a Steam Deck: sleep and wake during a download and during a game, Game Mode's full screen,
  and the screenshots each emulator writes reaching RomM's gallery (their folders are known, not
  yet seen on every emulator).

## To build

- More compatibility rules (`core/src/compat.json`), each with its source, as issues are found.
- Publishing the Flatpak on Flathub (a submission to Flathub's own repository).
- Turning signing on ([`SIGNING.md`](SIGNING.md)): the Apple Developer ID and notary key as
  secrets (macOS), and SignPath Foundation's acceptance (Windows). The workflow is ready for both.

## Tests to add

- The ScreenScraper run in CI is in place (`screenscraper.yml`): it waits for a ScreenScraper
  account in the secrets `SCREENSCRAPER_TEST_USER` and `SCREENSCRAPER_TEST_PASSWORD`.
