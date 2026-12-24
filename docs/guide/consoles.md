# Consoles and system files

Borne installs the emulators by itself, from their official sites, and keeps them up to date. When a console
has several, the first is used; choose another in **Settings → Consoles**, or for one game from its page.

## Give a BIOS, keys or a firmware

Some consoles need a file taken from the real one: a BIOS, keys or a firmware. **Borne never downloads them**
and cannot tell you where to find them: they come from a console you own.

1. **The simplest: put them in RomM**, in the console's firmware. Borne takes them by itself at the next sync.
2. Or in Borne: **Settings → Consoles**, the console, **System files**, then **From RomM**, **Choose a file** or
   **From a link**.

Borne checks each file: a ✓ marks a copy it knows to be good, a **?** one it does not know, which may still work.
Those in **bold** below are needed to play; the others help some games.

## The list

<!-- consoles: written by scripts/website/consoles.py -->

### Nintendo

| Console | Emulator | System files |
|---|---|---|
| NES / Famicom | Mesen, Nestopia UE, FCEUmm | None |
| Famicom Disk System | Mesen, FCEUmm | **Famicom Disk System BIOS (disksys.rom)** |
| Super Nintendo | Snes9x, bsnes | None |
| Satellaview | Snes9x | **Satellaview BIOS (BS-X.bin)** |
| Sufami Turbo | Snes9x | **Sufami Turbo BIOS (STBIOS.bin)** |
| Nintendo 64 | Mupen64Plus-Next, ParaLLEl N64 | None |
| GameCube | Dolphin | None |
| Wii | Dolphin | None |
| Wii U | Cemu | Wii U keys (keys.txt), for .wud and .wux discs (optional) |
| Switch | Eden, Citron Neo, Ryubing (Ryujinx) | **Switch keys (prod.keys)**; **Switch firmware (archive of .nca files)**; Switch title keys (title.keys) (optional) |
| Game & Watch | Game & Watch | None |
| Game Boy | Gambatte, SameBoy, mGBA | None |
| Super Game Boy | mGBA | None |
| Game Boy Color | Gambatte, SameBoy, mGBA | None |
| Game Boy Advance | mGBA, VBA Next | Game Boy Advance BIOS (optional) |
| Virtual Boy | Beetle VB | None |
| Pokémon mini | PokeMini | None |
| Nintendo DS | melonDS DS, DeSmuME | DS ARM7 BIOS (optional); DS ARM9 BIOS (optional); DS firmware (optional) |
| Nintendo 3DS | Azahar | None |

### Sony

| Console | Emulator | System files |
|---|---|---|
| PlayStation | SwanStation, Beetle PSX HW, DuckStation (standalone) | **PlayStation BIOS** |
| PlayStation 2 | PCSX2 | **PlayStation 2 BIOS** |
| PlayStation 3 | RPCS3 | **PS3 firmware (PS3UPDAT.PUP)** |
| PlayStation 4 | shadPS4 | PS4 system modules (.sprx) (optional) |
| PSP | PPSSPP | None |
| PS Vita | Vita3K | **PS Vita firmware (PSVUPDAT.PUP) and fonts (PSP2UPDAT.PUP)** |

### Sega

| Console | Emulator | System files |
|---|---|---|
| SG-1000 | Genesis Plus GX | None |
| Master System | Genesis Plus GX, PicoDrive | None |
| Mega Drive / Genesis | Genesis Plus GX, PicoDrive | None |
| Mega-CD / Sega CD | Genesis Plus GX, PicoDrive | **Mega-CD / Sega CD BIOS** |
| 32X | PicoDrive | None |
| Saturn | Beetle Saturn, YabaSanshiro | **Saturn BIOS** |
| Dreamcast | Flycast | Dreamcast BIOS (optional) |
| Game Gear | Genesis Plus GX | None |

### Microsoft

| Console | Emulator | System files |
|---|---|---|
| Xbox 360 | Xenia Canary | None |

### SNK and arcade

| Console | Emulator | System files |
|---|---|---|
| Arcade | FinalBurn Neo, MAME | None |
| CPS-1, CPS-2, CPS-3 | FinalBurn Neo | None |
| Neo Geo | FinalBurn Neo | **Neo Geo BIOS (neogeo.zip)** |
| Neo Geo CD | NeoCD | Neo Geo CD BIOS (optional) |
| Neo Geo Pocket, Color | Beetle NeoPop | None |

### NEC, Bandai and others

| Console | Emulator | System files |
|---|---|---|
| PC Engine / TurboGrafx-16 | Beetle PCE Fast | None |
| PC Engine CD | Beetle PCE Fast | **PC Engine CD System Card (syscard3.pce)** |
| SuperGrafx | Beetle SuperGrafx | None |
| PC-FX | Beetle PC-FX | **PC-FX BIOS (pcfx.rom)** |
| WonderSwan, Color | Beetle Cygne | None |
| 3DO | Opera | **3DO BIOS** |
| ColecoVision | Gearcoleco | **ColecoVision BIOS (colecovision.rom)** |
| Intellivision | FreeIntv | **Intellivision Executive ROM (exec.bin)**; **Intellivision Graphics ROM (grom.bin)** |
| Odyssey² / Videopac | O2EM | **Odyssey² / Videopac BIOS (o2rom.bin)** |
| Vectrex | vecx | None |
| Channel F | FreeChaF | **Channel F BIOS (sl31253.bin, sl31254.bin)** |
| Supervision | Potator | None |
| Mega Duck | SameDuck | None |
| Arduboy | Arduous | None |
| TIC-80 | TIC-80 | None |

### Atari

| Console | Emulator | System files |
|---|---|---|
| Atari 2600 | Stella | None |
| Atari 5200 | a5200 | **Atari 5200 BIOS (5200.rom)** |
| Atari 7800 | ProSystem | None |
| Jaguar | Virtual Jaguar | None |
| Lynx | Handy | **Atari Lynx boot ROM (lynxboot.img)** |

### Computers

| Console | Emulator | System files |
|---|---|---|
| DOS | DOSBox Pure | None |
| Commodore 64 | VICE x64sc | None |
| Commodore 128 | VICE x128 | None |
| VIC-20 | VICE xvic | None |
| Amiga | PUAE | Amiga Kickstart (better compatibility than the built-in replacement) (optional) |
| Atari 8-bit | Atari800 | Atari 8-bit system ROMs (ATARIXL.ROM, ATARIBAS.ROM…), for games that need the real ones (optional) |
| Atari ST | Hatari | **Atari ST TOS (tos.img)** |
| Amstrad CPC | Caprice32 | None |
| ZX Spectrum | Fuse | None |
| ZX81 | EightyOne | None |
| MSX, MSX2 | blueMSX | None |

<!-- end of consoles -->

## Good to know

- **Switch**: Borne has Eden and Ryubing (Ryubing first on macOS), and tries the other by itself when a game does not start.
  Citron Neo is used only if you installed it. A game newer than your keys and firmware asks for newer ones.
- **Nintendo 3DS**: game files must be decrypted.
- **PS Vita**: games need their license (`work.bin`, or a zRIF key).
- **PlayStation 4**: very young emulation; few games run well.
- **Xbox 360**: not on macOS.
- **PlayStation 2**: a BIOS of the game's region (Europe, America, Japan) is best. Give several, Borne picks.
- **Arcade**: sets must be those of FinalBurn Neo.

## Heavy consoles

Switch, PlayStation 3 and 4, Xbox 360 and Wii U ask for a recent computer. Borne compares yours with what they
need and says so on each game's page.

## Consoles without an emulator

Switch 2, PlayStation 5, Xbox One and Series have none in Borne. Their games show, and you can add an emulator of your
own: see [Settings](settings.md#your-own-emulators).
