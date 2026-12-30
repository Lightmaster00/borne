# Settings

**Start** opens them from anywhere. Every line says what it does; this page is the map. The most technical
settings stay hidden until you turn on **Developer mode** in **Help**.

![Settings](../../website/assets/shots/settings.webp)

| Section | What is there |
|---|---|
| **Overview** | What needs your attention: a missing BIOS, an emulator, the server. A takes you there |
| **Consoles** | The consoles shown; for each, its emulator, options, controller, picture and system files |
| **Library** | The home's order, background and clock; the videos |
| **Controllers** | The controllers connected, the layout, the PlayStation buttons |
| **Language** | Borne's, and the games' |
| **Games and saves** | Download or mount, downloads, storage, saves on RomM, the picture of every game |
| **Screen and sound** | Size of the interface, animations, sounds |
| **RomM & images** | Server, profile, child profile, friends, RetroAchievements, ScreenScraper |
| **Updates** | Borne and its emulators |
| **Help** | Check of this device, diagnostic report, backup, Steam, developer mode, quit |

## Worth knowing

### Language of the games

**Settings → Language → Games**: as the interface, or one of its own. Borne then launches the version in that
language and tells the emulator. Some games ignore it, because their edition does not hold that language or
refuses it: try another version of the game. For one game only: its page, **Y**, **Version and language**.

On PlayStation Vita, Xbox 360 and 3DS, the language applies from the second time the emulator starts.

### Picture in the games

**Settings → Games and saves → Picture in every game**: shape (original or stretched), resolution (automatic: what your graphics card can take), sharp or smooth
pixels, CRT look, and a frame that fills the black bars. A console can have its own, and so can a game.

### Videos

**Settings → Library → Videos**. By default a game's page shows its video, then fades to full screen when left
alone. The home stays still unless you turn its video on.

**Videos in HD** takes the trailer from YouTube when the usual one is coarse. It is off by default: YouTube's
terms do not allow downloading its videos, so the choice is yours.

### Updates

Borne looks for new versions when it starts and every six hours. It **never installs without asking**, nor
during a game, downloads only what changed, and keeps the version before. The emulators update by themselves;
you can turn that off.

With developer mode on, **Update channel** offers **Development**: every change as it is made, with less testing.

### Backup

**Settings → Help → Your settings, in one file** exports everything you set: settings, buttons, profiles, each
game's choices. It holds no game, save, BIOS or password. After restoring it, each profile is paired with RomM
again; the saves on this computer are not touched. Borne also keeps a weekly copy, the last four, in its `backups` folder.

### Your own emulators

For a console Borne has no emulator for, its page in **Settings → Consoles** adds any program installed on the
computer. `{rom}` in its arguments stands for the game's file.

### Lines of your own in an emulator's settings

For what Borne has no choice for. Turn on **Developer mode** in **Help**, then:

- for one game: its page, **Y**, **Emulator**, **Add a line**;
- for every game of an emulator: **Settings → Consoles**, the console, **Add a line**.

A line is written as in the emulator's own file: the file when it has several, the section, the setting.

| Emulator | For example |
|---|---|
| RetroArch | `video_frame_delay = 4` |
| Dolphin | `Dolphin.ini [Core] MMU = True` (also `GFX.ini`, `GCPadNew.ini`, `WiimoteNew.ini`) |
| PCSX2 | `[EmuCore/Speedhacks] EECycleRate = 1` |
| DuckStation | `[CPU] OverclockEnable = true` |
| Eden, Citron | `[Renderer] use_vsync = 0` |
| Azahar | `[Core] cpu_clock_percentage = 200` |

Your lines go over Borne's settings each time a game starts; a game's go over the emulator's. Once removed, or
with developer mode off, what they replaced comes back. Folders, memory cards and accounts stay Borne's: your
saves depend on them. If a game no longer starts, remove its lines first.

## From a terminal

| | |
|---|---|
| `borne --version` | The version installed |
| `borne --add-to-steam` | Adds Borne to Steam (Steam closed) |
| `BORNE_LANG=fr borne` | Starts in a language: `en`, `fr`, `es`, `it`, `de`, `pt`, `ja`, `zh` |
| `BORNE_DATA_DIR=/path borne` | Keeps everything in another folder |
