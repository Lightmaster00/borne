# When something goes wrong

Start with **Settings → Overview**: it lists what Borne knows is missing.

## Connecting to RomM

| What you see | What to do |
|---|---|
| RomM server unreachable | Open the same address in a browser on this computer. Check that both are on the same network, and `http` or `https` |
| The server's HTTPS certificate is not trusted | Copy your authority's file (with Caddy: `root.crt`) to this computer's Downloads folder and choose it when Borne asks, or add it to the computer |
| This server does not look like RomM | Give the address you type in a browser to see RomM, port included |
| This RomM version does not support device pairing | Update RomM, or sign in with the password |
| Access denied by RomM: pair again | **Settings → RomM & images → Pair again** |
| No place to enter the code in RomM | Update RomM: pairing by code needs a recent one |

## A game does not start

| What you see | What to do |
|---|---|
| … is missing: add it in Settings → Consoles | A BIOS, keys or firmware: see [Consoles and system files](consoles.md) |
| Switch: this game needs newer keys | Take `prod.keys` and the firmware again from your console, once updated |
| Switch: this file holds an update, or a DLC | The base game is missing on RomM: add it |
| 3DS: this game file is encrypted | Azahar plays decrypted copies only |
| PS Vita: this dump has no license | It needs its `work.bin`, or the `.pkg` with its zRIF key |
| Arcade: a ROM is missing or different | The set must be the one made for FinalBurn Neo |
| It stops at once, or crashes | Try the console's other emulator: the game's page, **Y**, **Emulator** |

## It is slow, or the sound cuts

- Look at the game's fact sheet: it says whether this computer is strong enough.
- **Y** on the game's page, **Emulator**, then **Speed first**: a lower resolution and the emulator's faster
  settings, for this game only. Turn it off and your own settings come back.
- The first minutes of a Switch, PS3 or Wii U game stutter while the emulator prepares its graphics. It gets better.
- Sound that cuts in every game and in Borne too comes from the system. On Linux with PipeWire, try
  `pw-metadata -n settings 0 clock.force-quantum 2048`; if it helps, make it permanent in PipeWire's settings.

## Controllers

| What you see | What to do |
|---|---|
| Buttons swapped | See [Buttons in games](controllers.md#buttons-in-games) |
| One controller plays for two | Turn off Steam's handling of that controller for Borne, or update Borne |
| Button presses arrive late | Try a cable. If that cures it, Bluetooth is the cause: move closer, or use a USB Bluetooth adapter on an extension cord |

## Downloads

| What you see | What to do |
|---|---|
| RomM lists no game file for this title | RomM 5.4 can leave a game without its files when it finds only a cover for it (`Error scanning ROM … 'name'` in its log): update RomM to 5.5 or later, then scan the console again |
| Not enough disk space | **Settings → Games and saves → Storage** |
| Corrupted file, twice | The file on RomM is damaged: replace it there, scan, then **retry from scratch** |
| RomM cannot find the file on its disk | Scan the library in RomM |

## Wrong cover, or none

The game's page, **Y**, **Cover and video**: choose another region's box, or search ScreenScraper for the right game.

## Borne itself

- **It does not update.** The version shown in **Settings → Updates** may already be the latest of its channel. On
  macOS, Borne must be in Applications.
- **Steam does not show it.** Close Steam, then **Settings → Help → Add to Steam** from the desktop.
- **A test of everything at once.** **Settings → Help → Check this device** tries the sound, the picture and every button.

## Ask for help

1. **Settings → Help → Diagnostic report** writes a file with Borne's log and settings, without your passwords or access tokens.
2. [Open an issue](https://github.com/Lightmaster00/borne/issues/new/choose) and attach it. Say what you did, what
   you expected and what you saw; for a game, its console and emulator.

A security problem goes through [a private report](../../SECURITY.md) instead.
