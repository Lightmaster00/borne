# Borne — Functional and technical specification

Version 1.8 — November 2026

> This document describes the intended product. It is not proof of emulator compatibility, a legal
> review of licenses, or a promise that Borne works on every Linux machine.

## Scope at a glance

| Item | Decision |
|---|---|
| Platforms | Linux — any distribution meeting the documented dependencies; ChimeraOS is the reference platform. macOS (Apple Silicon) and Windows (x86_64, 10 and 11) builds. |
| Local core | Rust |
| UI | Dedicated Qt 6 / QML application, separate process, client of the core's local API; one built-in look with a living background and trailers |
| Library backend | RomM, latest stable release — accounts, games, metadata, Device Sync |
| Profiles | Several people, several devices: RomM accounts bound to local profiles usable offline |
| V1 scope | NES, Mega Drive, GameCube, PS2 and Nintendo Switch (reference game: Zelda Tears of the Kingdom) |
| Next | Game Boy, GBA, Dreamcast, Wii (V1.x); PS3 experimental |
| Use | Personal use first; living-room Linux PC, gamepad-first navigation |
| UI languages | English (source), French |

## 0. Version history

| Version | Changes |
|---|---|
| 1.0 | Initial scoping (working name "GameHub"). |
| 1.1 | Rust core, RomM latest + Device Sync, hybrid emulator strategy (isolated RetroArch + standalone emulators), Flatpak first, ChimeraOS integration as a non-Steam game, "newest wins + archive" conflict policy, multi-person and multi-device profiles. V1 narrowed to NES/MD and GC/PS2, Nintendo Switch added with Zelda TotK as reference. Reference hardware. |
| 1.2 | Theme system and media handling (posters, ES-DE-style background trailers). |
| 1.3 | Dedicated Qt 6 / QML UI, separate from the Rust core (two processes linked by a local HTTP + WebSocket API). ES-DE dropped. Tauri + Nuxt, Electron and a custom native engine rejected (see 5.2). QML themes with guardrails; plugin section. |
| 1.4 | Project renamed **Borne**. Specification moved to English. Stage plan aligned with the repository. UI translated (English source, French). |
| 1.5 | Game page before any download; versions of a game grouped, with per-profile version and emulator language; "play from the network" through the Borne virtual mount (FUSE, only chosen games, read from RomM); mouse control; console-inspired themes (home row, tile dashboard, bright home, cabinet carousel) with UI sounds. |
| 1.6 | Settings screen (install method with its trade-offs, network cache, updates, interface); in-app updates from GitHub releases with stable and development channels. |
| 1.7 | One built-in look, "Halo" (living background from the selected game's art, game boxes in space, glass panels, accent taken from the cover); user QML themes removed. Persistent log and shareable diagnostic report. Sturdier sync and downloads against slow or older RomM servers. |
| 1.8 | Emulators managed by Borne, saves on RomM, cheats, system files, display settings; 3D cel-shaded cases from ScreenScraper scans; gamepad or keyboard only (no mouse); a game settings page with per-game emulator options; interface preferences; downloads that pause; updates by parts (only what changed is downloaded) and releases ready to install; the Borne logo and pictogram, and a website. |
| 1.11 | A calmer, more even library: three layouts of large covers to choose from (a grid scrolling down, one large row with the selected game above it, two rows), no console badges on the covers and no large card; the Store opens on its consoles as large cards; the Consoles menu (X) orders the consoles (most played, most games, release date, name, maker, or your own order) and its button stands out; a larger logo in the border's tab; one kind of keycap everywhere; the library's video off by default. The game page airier, Y opens its settings, which start with Version and language and the Controller: the controller the game sees (Switch Pro Controller, Joy-Con pair or handheld; Wii Remote with Nunchuk, alone, sideways or Classic Controller; Wii U GamePad or Pro Controller), chosen per console or per game, with a map of what each of your buttons does. Settings regrouped (Library, Controllers, Language, Games and saves, Emulators, Screen and sound…). |
| 1.12 | A console's home: over the selected game's art, blurred, a glass rail (profile, Home, Store, Downloads, Settings, Quit), the games played lately in a row (the selected one large, its name under it), then collections as folders (Favourites, Two players, one per console); "See all", a collection or a console of the Store opens a glass folder with a grid of its games. The Store shows its consoles as slanted cards, the selected one wide on three of its games; LT / RT move it. The game page is a glass window: the game's art and trailer in large, its name and summary, Play / Install, the heart, its settings and its fact sheet, and a gallery (trailer, screenshots). A footer says where you are. Settings in a glass panel. The Consoles menu (X), the quick filters, the genres and the three layouts are gone. |
| 1.13 | Larger covers with tighter corners, a small tab for the console's logo, a sharp background (the game's art drifting under dark scrims, no blur). The Store's cards show a picture of the console, and a narrow card its logo along its length. A game's page: its case in 3D, swaying, turned with the arrows; its video behind the page, in full screen with its sound after a few seconds. Settings redrawn: one line per setting, its value between arrows changed with left and right. |
| 1.14 | Lights in the console's colour behind the home (the game's art as an option); selected covers cast their console's light and a band of light crosses them; the rail's items spring and a light bar follows the page shown; new icons. The game's case turned with the right stick or W A S D (30° at most, back when let go); its screenshots from RomM and ScreenScraper; the video at its original size, X for full screen and, there, for its sound. Front scans as covers (no PlayStation hinge, Switch cases whole). Folders' lines fill their width. The consoles' order by maker then release, or maker then name. |
| 1.15 | B on the home goes back to the rail (no more profile screen); search only from the rail or Select (typing no longer starts it). The rail without its light bar, a new gear icon, items lit by their own glow. The border without its island: the console's colour stays, Borne's lettering in the top-left corner. Collections as coloured folders with three fanned covers; the Store's consoles under a spotlight, with their year and a reflection, arriving from the side they come from. Downloads and Settings as glass pages beside the rail, their buttons in the foot bar (Settings › section); Downloads in progress and finished, with covers, percent, speed and time left. A launch screen: the logo, a running light, what is going on. |
| 1.16 | Games made for an accessory (guitar, turntable, Balance Board, Wii MotionPlus, Joy-Con motion, PlayStation Move / VR / camera, Kinect, Ring-Con, Labo, microphone, buzzers, bongos) found by name (`equipment.json`) and checked against what is plugged in (guitars and turntables by USB id or name, a microphone, motion pads, Wii Remotes): asked once per game before playing, never locked. Pokémon Let's Go runs as a handheld Switch, undocked. Update now says what came of it (updated, already the latest). More consoles: PC Engine CD, SuperGrafx, PC-FX, SG-1000, Atari 5200 / 8-bit / ST, Amiga, C64 / C128 / VIC-20, Amstrad CPC, ZX Spectrum / ZX81, Intellivision, Odyssey² / Videopac, DOS, Game & Watch, Supervision, Satellaview, Sufami Turbo, Super Game Boy, CPS 1-3, Channel F, TIC-80, Arduboy, Mega Duck; RomM's own slugs for Neo Geo Pocket and Mega Drive; system files for FDS, 3DO, Lynx, ColecoVision and the new consoles. Settings' focus ring no longer cut. |
| 1.17 | Developer mode (Settings → Help, off by default): a Developer section opens each emulator on its own interface with Borne's setup for the profile (no game), gives an emulator extra arguments, and adds emulators of one's own (any program, its arguments with {rom}, the consoles it plays). An emulator's settings are copied before it is opened (five copies) and Undo my changes puts them back; RetroArch's menu changes are kept apart (retroarch-user.cfg, never Borne's folders) and appended before each game. Turned off, Borne plays as without it, keeping what was done for next time. |
| 1.18 | The room lit from above: a lamp in the console's colour washed toward warm white over the console or game in front (it glides to the next one), shafts of light swaying through haze, dust drifting in them, a pool of light on the floor, a vignette and a fine grain; the three drifting glows and the sweeping beam are gone. Store cards: lacquered in their colour with the room's light on their top, a glaze, an edge catching the light and, on the chosen one, a light running round its edge; the console stands on a soft shadow. The spotlight, the year behind the console and the floor reflection are gone. |
| 1.19 | The lamp and its rays give way to a light taken from what is in front: the console's photo (or the game's cover) blurred until only its colours are left, spread wide and faint, with a vignette and a grain. Store cards in a studio by default: a grey backdrop warmed by the console's colour, bending from wall to floor under one soft light from the upper left, the console on its shadow; lacquer and glass remain as choices; no running edge light. Developer → Light and cards → Tune live: eight settings (background colour, softness, dark edges, grain; card style, light, floor, shadow) changed over the Store itself (prefs.look*). |
| 1.20 | Developer mode can be turned on from Settings → Help (its switch did nothing). The move between consoles choreographed: the card opens with a slight overshoot that settles and closes quicker, the console leaves toward where you come from and the next one arrives from where you go a moment after its card has started opening, its logo rises into place after it, the closed card's logo comes back once it has closed; consoles passing quickly (stick held) move twice as fast. Speed, bounce and the console's delay in the live tuner (prefs.move*). |
| 1.21 | The light and cards' defaults set to the player's (background colour 60, softness 100, no dark edges or grain; lacquer cards, light 40, no floor or shadow). The Store's closed cards: the name along the card disappears at once when it opens and comes back only once it has closed (never seen while the card changes width). Each console's picture in the Store can be another of ScreenScraper's (its photos by region, illustration, box, controller: `ss_system_pics.<slug>`, kept with the console's media) or a file of one's own (`system_pic.<slug>`; POST /api/v1/systems/<slug>/picture), from Settings → Consoles → the console → Picture in the Store. |
| 1.22 | The Store's closed cards: the name along the card comes back while the card narrows (80 ms, then 200 ms), no longer after it. Lacquer cards a little more coloured. The launch screen in the app's own dark room: the logo in the middle over a hairline of light and one quiet line; when the profiles follow, the logo glides to its place at their top before the room fades. The game's case has no shadow under it. Gameplay videos: a message from ScreenScraper other than NOMEDIA (quota, maintenance) no longer marks a game as having no video, it is asked again next time and noted in the log; X on a game page says why there is no video. |
| 1.23 | One loading screen: the launch shows the logo over a turning ring; once a profile is chosen, its avatar stays ringed by the same ring ("Opening your library…") while the rest steps back, then the library fades in (no second launch screen; a library that cannot load is said and shown empty). CD fronts cut 3.5 % into the hinge band instead of 4.5 % (fronts from ScreenScraper taken again once: `hinge_less1`). Game page buttons further apart, the focused one's ring finer. Game settings: a choice with numbers for values (the version) shows what is chosen. Consoles: ScreenScraper's first photo by default (`ss_system_pics_v2`), X in the Store shows the next picture and keeps it. Emulators: Update now / Install says it started and, when done, whether it was already up to date, updated or failed; its button reads Updating… meanwhile. Search: one page, the physical keyboard types into it. |
| 1.24 | Six more interface languages: Spanish, Italian, German, Portuguese (Portugal), Japanese and Simplified Chinese (`ui/i18n/<code>.json`, compiled like French), offered in Settings → Language in their own names; titles, descriptions and case scans follow through ScreenScraper's regions as before. |
| 1.25 | Opening a profile: the ring stands well clear of the avatar and its name; a library already loaded shows at once, an answer superseded by a newer request is still shown while nothing is, and the profile screen never holds more than 6 s. |
| 1.26 | Search: every match (up to 200) can be reached, six shown at a time around the one selected, with its place ("8 of 16") and how many consoles the matches come from. |
| 1.27 | App icon: on macOS the pictogram on a dark plate filling the system's rounded square (`resources/borne-macos.svg`/`.png`), so it is not set on a grey plate; on Linux the window says it is `borne` (Wayland app id, matching borne.desktop), carries the icon, and the menu entry names its X11 class (`StartupWMClass=Borne`), so desktops show Borne's icon rather than a generic one. |
| 1.28 | The loading ring hugs the profile's avatar. A library refresh arriving while the player moves waits until they pause, and a later answer no longer sends the selection back to the start. |
| 1.29 | A console's folder: everything behind is darker, the rail and the status included, and the console's card stays as it was behind it (it no longer closes, so the cards behind neither slide nor turn their names). |
| 1.30 | Borne's logo top left: the red pictogram and the name, more present. First appearance of a large library lighter: the home's collections and the Store's cards draw their covers and faces through effects (offscreen layers) only when on screen or close, a collection's three covers share one mask, and a folder's tiles off screen keep no mask. |
| 1.31 | Library loading during a sync: one request at a time (changes announced meanwhile make one more when it answers), and an answer is shown unless a newer one already is. Before, each new request discarded the answer of the previous one, so a large library being synced could stay empty or on the loading screen. |
| 1.32 | No standing notes about what a console's games may need (Joy-Con, Wii Remote, touch screen…) in a console's settings or on a game's page: Borne asks only before playing a game that needs something missing. A little more space between the pictogram and the name in the logo top left. |
| 1.33 | Status top right: once every game is listed, a sync still fetching covers says how many are left instead of staying on "Syncing N/N". |
| 1.34 | Game page: left from its first button reaches the rail (up/down along it, A goes there, right or B back to the page). Its header shows the console's logo (or name) once: where it was opened from only when that is not the console, its state only while something happens. Summaries' HTML entities (&quot;…) shown as characters. The server's status top right appears only when RomM cannot be reached; the footer's hairline is gone. |
| 1.35 | A sync that has not counted the games yet says "Syncing the library…" (not 0/0). On a game's page with the rail focused, the footer shows the rail's buttons. |
| 2.16 | **Every game of the Store, and its filters** (`Shelf.js`, `Criteria.js`, `FilterPanel.qml`). The Store's first card, when there are two consoles or more, opens every game still on the server in one folder (`slug: ""`), in groups the order explains, each game saying its console. X in the Store's folders opens the filters: players, ways to play, genres and moods, consoles (not in a console's own folder), the search's criteria, in one place for both. Any of the genres, any of the consoles, one number of players, all the rest together; each chip counts the games it has beside what the other groups pick, and one without any cannot be picked. They last as long as the folder is open. Surprise me, X before, is X in the panel; collections keep it on X. A folder's grid is drawn by as many covers as the screen needs, which change game as it scrolls (`poolSize`, `firstShown`), instead of one per game: 12 000 games tried. |
| 2.15 | **What AppImage's catalog suggested** (`release.yml`, `package.sh`, `manifest.py`). Borne is in the catalog since 0.4.3. The AppImage names where its next version is (`gh-releases-zsync`, the `latest` release, or `dev` for a development build) and a `.zsync` file is published beside it: AppImageUpdate downloads only what changed. The core is linked against Ubuntu 22.04's libc, so that nothing in the package names a newer glibc, not even the functions Rust only tries (`oldest_glibc.py` now refuses those too). The README opens with the name. Left as they are: the dark first screen (made for a TV) and "linux" in the file's name (existing links). A failed start on the older system now keeps a version from being published, which 2.14 meant and the condition of `publish` left out. |
| 2.14 | **A Linux system without X11's small libraries** (`package.sh`, `spare_libraries` in `main.rs`, `release.yml`). AppImage's catalog tried 0.4.2: the interface stopped at once, for `libxkbcommon-x11`, which its Ubuntu 22.04 does not have; the check of 2.13 was made on a system that had it. The package holds these libraries (Ubuntu 22.04's for libxkbcommon, its X11 half and libxcb-xkb) in `lib/spare`; the core gives that folder to the interface only when one is missing from the system, whose own are better otherwise. A job of the release starts the AppImage on GitHub's Ubuntu 22.04 with a screen and nothing else added, and nothing is published if it does not start. |
| 2.13 | **The Linux package on older systems** (`package.sh`, `release.yml`). Seen while AppImage's catalog tested the AppImage: its metainfo names a launcher looked for in `usr/share/applications` (`appstreamcli validate-tree` now runs in the build); run inside Ubuntu 22.04, the interface did not start, for `libxcb-cursor` (24.04's asks for glibc 2.38: 22.04's is packaged) and `libatomic` (needed by Qt's PDF module, installed nowhere by default: packaged, with the small xcb libraries). `scripts/ci/oldest_glibc.py` fails the build when a file asks for more than glibc 2.35. |
| 2.12 | **A Switch controller in PlayStation games: ✕ on A, ○ on B, □ on Y, △ on X** (`controls.rs` `mapping`), its owner's choice: A confirms and B goes back as on the Switch, □ and △ keep their places. Through Steam or not; `controls.cross.raw` "b" still puts ✕ at the bottom. The PlayStations' ten buttons written out one by one, each as itself (`assign` writes them all), are dropped once: they kept the buttons from being placed. |
| 2.11 | **A home certificate chosen in Borne** (#57). A server whose certificate this computer refuses (`romm.rs` `connect`) opens the choice of its authority's file: those found in the home folder and the folders just under it (`GET /server/certificates`), or a path typed; PEM or DER. Kept in the data folder (`romm-certificate.crt`), read at each start; that authority alone is trusted, for RomM's own addresses only. An address the computer trusts by itself forgets it. There is no "trust anyway": the certificate a server shows proves nothing by itself. Tried in CI against a server signed by a home authority, on Linux and, with Caddy, on Windows. |
| 2.10 | **Bugs found by reading and reproducing.** *The address kept* (`romm.rs` `find`): the one a redirect leads to, never from https to http; without a scheme both are tried (a proxy's http → https answered the heartbeat, then refused the pairing's POST and dropped the token; #57). Checked on Windows in CI with Caddy and a home authority. *Transfers* (`Steady`): 30 s without a byte is an error; the only limit was the time 64 KB/s would take, days for a large game, and none for a save. A download cut is asked again from where it stopped, five times in a row without progress at most; pause and cancel are heard while waiting; a file shorter than told keeps its part. *Backups*: no state of the saves (`savesync.`, `edition.`…) nor what this machine has, in what is written and in what is read; another server asks to pair again; the active profile stays. *Children*: deleting a child's profile, or any from one, asks the parent code. *Sync*: a panic no longer leaves it running for ever; a refusal unpairs the profile it was for, not the one opened since, whose own sync follows. |
| 2.09 | **A Switch controller's buttons swapped once, not twice** (`launch.rs` `neutral_note`). Behind Steam's virtual pad, SDL 3.2.10 and later puts A and B, X and Y back in their places by itself when Steam's note (`SteamVirtualGamepadInfo`) says the pad is Nintendo's; earlier SDL does not. Borne did it too, so PCSX2 (SDL 3.4) had them wrong whatever was answered to the question of 2.04, heard before SDL's swap. Every emulator is now given a copy of the note where a Switch controller is an ordinary one (its name kept): no SDL swaps, and Borne alone puts the buttons in their places. How Steam lays them out is seen from a press heard on both pads; the question is only asked when none was. The answers of before (`controls.cross`) and the PlayStations' swapped face buttons are dropped once (`controls.cross.raw` now). PCSX2 and DuckStation name a pad by SDL's player number, which for Steam's virtual pads is the one in their system name (`controls.rs` `sdl_numbers`), not their place in the list. |
| 2.08 | **One save for a game** (`editions.rs`). The versions of a game (region, languages, revision) that have a language in common (`library::languages_of`; Europe alone says English) go on from one save: the last written. Each version's save has a place (`edition.<profile>.<rom>`: `hash`, `n`), the next one each time a game has written it; those Borne finds changed on RomM take theirs in the order they were sent. RomM dates a save by when it was sent, not played: so a device sends one only once it has seen what RomM holds for every version of the game (`unseen`), one of another version still waiting to be sent is dropped when a later one is written, and when this device's last save is not sent and RomM has news, the two went on apart: the player is asked (`last:<name>` in the choices), as for one version's save changed on two devices. Before a game, its own save and the others' taken from RomM: the one of the highest place is given to it, made to fit (a memory card's saves take the disc's product code, checksums and error-correcting bytes included, unless the program looks for the other's, the code is written inside the save, or one is Japan's). The save it takes the place of is copied, read back and held; a state left on closing is archived and not resumed. A state chosen that is later than the last save is what is played, and nothing is given. Nothing is worked out from what a save holds, but that a version erased the one it was given: it is then kept apart, as the player can choose (`POST games/<id>/savecopies {apart}`). The page lists the copies of all of them, one save given to others once; `{time, rom_id}` goes back to any, made to fit. Copies: the last 30, one a day for 30 days, then one a month, those a save took the place of (the last 5) and the last whole one always; synced to the disk, one that cannot be read is no copy. A save left by an interrupted game is mended before it is sent. Left out: hacks, other discs, compressed PlayStation images, folder saves. |
| 2.07 | **"Play with a friend" only where it works** (`netplay::core_for`, `online` in a game's page). It showed on every installed game, PS2 included, though only RetroArch's netplay is wired. RetroArch keeps two sides in step only with cores whose save states are deterministic (`savestate_features` in libretro's core info files): those alone, minus the handhelds' (one screen, one pad), and never a game known to be for one player. The core goes with RetroArch's version in the invitation, so a different one is refused before anything starts; 0.4.0 does not send it, both sides need the same Borne. |
| 2.06 | **The language of every console that has one, checked against each emulator's sources.** shadPS4 reads config.json since 0.16 (Borne wrote config.toml only: language, PS4 Pro mode and trophy messages were ignored, and shadPS4 asked about the old file); Vita3K (`sys-lang`), Xenia (`xconfig.settings`, Linux) and YabaSanshiro were never told. PPSSPP, melonDS DS and DeSmuME follow RetroArch's language, which Borne sets. Vita3K, Xenia and Azahar make their settings at their first start: the language comes from the second. From the sources only: not tried on a game. |
| 2.05 | **A language a PlayStation 2 edition holds but refuses is let through** (`ps2::language_patch`, by PCSX2's CRC, written with the game's cheats). Need for Speed: Most Wanted (SLES-53559) reads the console's language, then keeps only English, Italian and Spanish; its disc has ten. French confirmed by the player on macOS; German and Dutch follow the same path, not tried. *(Withdrawn since: the game crashed with it, while saving.)* |
| 2.04 | **The PlayStation's cross is asked for, not guessed** (`controls.cross`). A Nintendo pad behind Steam's virtual one is laid out by letters or by place according to a Steam setting found in none of its files read on the console (`config.vdf`, `localconfig.vdf`); Borne's guess was still wrong for its player. Before the first PlayStation game (PS1 to PS4, PSP) with such a pad, `play` answers `ask_cross`: the player presses the button wanted for ✕, heard on Steam's pad as the emulators hear it; the other three follow. The answer replaces the guess and a layout swapped by hand; left without one, the guess stays and the question does not come back. Other consoles keep the guess. |
| 2.03 | The home's resume card (1.78) opens the game's page with A instead of starting the game: asked for by the player, for whom one game of the row behaved unlike the others. Its picture, badge and B (ignore) stay; the page's first button is "Continue". |
| 2.02 | **Videos in HD** (`hdvideo.rs`, setting `hd_videos`, off by default). Measured on the console: six of nine ScreenScraper videos have 358 to 480 lines. The YouTube id RomM knows (`youtube_video_id`, catalog fields 6) is fetched by yt-dlp (with Deno, both from their releases, checksums verified, in `tools/video`, looked at again each week) and joined by the system's FFmpeg: H.264, 720 to 1080 lines. Only from a game's page, one at a time, never during a game; the known video plays meanwhile and the new one takes its place (`video` event), after the full screen if it is on. A video of 720 lines or more (read in the file's `tkhd`) is kept. A failure is tried again in an hour, a video that does not exist in a month. 6 GB kept instead of 2. The setting says that YouTube's terms do not allow it. Not tried against YouTube itself (not reachable from the build machine). |
| 2.01 | **Saves.** On a console never started, Eden has no user, so no folder for a save: `pull` found nothing to do, the game started empty, and its new save went over RomM's (RomM's 409 only protects a save the device is known to have had). `first_switch_user` makes the user (profiles.dat) before the first game; `push` compares with RomM first and asks (`conflict`) whenever RomM's copy was never seen here; Smash Bros makes a second folder under a garbled user (seen on the console: the id shifted by 7 bytes, only `.yuzu_save_size` expected in it), which `switch_save_dir` could take: the console's own user first, a folder with a real file only, and a folder without one is never sent; a game open when Borne is closed is noted (`playing.<profile>`): its save goes before Borne quits (12 s at most, `stop_and_save`), else from the background worker or at the next start (`savesync::resume`), where it was never sent before; RPCS3's folders are found by their names on RomM; a Switch title id missing from the file name is read in the game (`switchcheck::game_title`, .nsp and .xci). Ryujinx and Xenia still need one save made here first (then asked about). **Languages.** PS2 (`ps2.rs`: the EEPROM beside the BIOS, the BIOS of the game's region), Wii (`SYSCONF.IPL.LNG`), 3DS (the console's config save, from the second start), Dreamcast and Saturn (core options, the player's others kept). **Pads.** `Twins`: a controller heard twice, three presses in a row, is one player (`PadState.mirrors`); `SteamLayout`: letters or places, seen from the presses. **Page.** The case's meshes (90 ms each, up to six, several times) are made once and four times lighter, the open case's when it opens; one picture size whatever the layout; hidden until its cover is read; nothing drawn under the full-screen video. **Input.** `TCP_NODELAY` on the event channel, shorter moves on the home. **Also.** The page's video is opened again when it stopped or stands still (X with a stopped video said it was loading); Switch asks for a class 3 processor; a refused sign-in is tried again in small letters, then with a capital (RomM 5.5.2 itself ignores the case: the cause was not found). Not tried: the real console. |
| 2.00 | Quitting asked once. Eden reads `confirmStop` (2: never), not `confirmClose` any more; Azahar's `confirmClose` was never written. Both are set before each game. |
| 1.99 | Dolphin, Neo Geo CD, boxes. **Dolphin** on Linux came from Flathub with `flatpak install --user flathub …`, which fails where Flathub is only set up for the whole system ("No remote refs found"): its official AppImage is taken instead, from the page the Windows and macOS builds already come from; Flathub stays the `fallback`, the user's remote added first, Borne's own library paths left out, its last error line logged, and a long runtime download no longer looks stuck. A Dolphin already there as a Flatpak is still found. **Neo Geo CD** (`neo-geo-cd`): the NeoCD core, `.cue` and `.chd`, a save file for each game (`neocd_per_content_saves`), an English console unless Borne is in Japanese, BIOS optional (`system/neocd/`; without one the core uses its own, incomplete). System files whose real name has a dash are recognised. **Boxes**: the 3D view is drawn at the scene's scale (`explicitTextureWidth`), twice finer below 4K, its print matched to it, its paper texture hardly there; `Cases.fair` gives every shape about the same surface; the cover's light behind it (`FocusGlow`); scans kept up to 1800 px, those stored at 1000 fetched again once at the page's opening (`screenscraper::sharpen`). Not tried: a real ChimeraOS, a real Neo Geo CD game. |
| 1.98 | Going on from another device (`elsewhere.rs`). RomM's list of the games the account played last, on any device, is read every two minutes while no game runs, after a sync, a wake and a change of profile: the home's row follows it (`play_stats.last_played`), and the save states left since by another device are brought here with their picture before the game is ever started, so "Resume" is offered on the home and the page, with the device's name and how long ago. A page opened asks for its game's own (event `states`). Only states of the core the game is played with here are taken; a newer one here is never replaced, and what is replaced is archived. States are sent with the device's id, and the automatic one with its picture (RomM ties one picture to a game). Games played on another device and not here have a collection on the home, "To pick up here", from which they are downloaded. The row keeps the selected game selected when it moves. Follows "Saves on RomM". The page's buttons get smaller rather than going under the box. |
| 1.97 | What the player says of their games, shared with RomM (`mine.rs`): favourites (the account's "Favorites" collection, made if missing) and a status (to play, playing, finished, dropped: `backlogged`, `now_playing`, `status`), said on the game's page, a home collection each. Kept here at once, put in an outbox (`romm_outbox`) and sent when RomM answers; read after each sync, RomM winning except on what still waits; the first time both sides' favourites are joined. The favourites need `collections.write`, asked for since this version: a profile paired before keeps them here and the settings offer to pair it again. Several games at once: L3 in a console of the Store marks games, Y downloads them (refused as a whole when the disk cannot hold them, 1 GB left free); L3 in a RomM collection's folder downloads its games not here yet; "Go first" on the Downloads page (`downloads.rank`). Storage page (`StoragePanel.qml`, Settings → Games & saves, and a download the disk cannot hold): each installed game's size measured on the disk, when it was last played, several removed at once. Quit offers sleep, turning off, and turning off once the downloads are finished (`power.rs`: logind asked first, a minute's warning any new download or game cancels). A console's logo or photo that never came or whose file is gone is asked for again, once a day. A game without its file on RomM reaches the Store and its page as such. |
| 1.96 | Downloads beside a game (`downloads::Beside`, setting `downloads_playing`): 2 MB/s by default while a game is played, or paused (the connection closed, the rest asked for by range once the game ends), or at full speed; checking and unpacking wait for the end of the game but at full speed. The space asked for (`space_needed`) is the files', plus what an archive holds (RomM's member list) or an .nsz becomes, instead of twice the size for all. RomM's `missing_from_fs` is read: such a game is dimmed in the Store, its page offers to ask RomM again, and a download of one with a missing file ends at once. |
| 1.95 | Hack-ROMs (`hacks.rs`). A RomM game is a hack when a tag of its file name (or one RomM lists) says "hack", "romhack"… ("Pokemon Radical Red (Hack).gba"), or when RomM's patcher made it ("Pokemon FireRed (USA) (patched-Radical Red).gba": the patch's name is its title); a translation is not one, and stays a version of its game. A hack has a group of its own (`<console>:hack:<title>`), never joined to the official game by a title, a metadata id or a ScreenScraper id; its versions ("v4.0", "v4.1") are grouped, the latest shown. Its title is its file's, or the one typed in RomM when RomM matched it to nothing; matched to the official game, it keeps that cover but not its description nor date, and its page says "Hack of Pokémon FireRed". ScreenScraper is not asked about a hack unless the player picks its game, and never renames it. The library has two sides, never mixed: the games and the hack-ROMs, each with its own home (recent games, collections) and Store (`Shelf.sideOf`, `Main.hackSide`); X goes from one to the other on the home and the Store, a switch at the top shows where one is, and neither appears in a library without hack-ROMs. Borne opens on the side of the game played last; the search looks through both and goes to the side of the game chosen. The Store's next console picture moves from X to L3. A criterion in the search. A file RomM's patcher made is no longer taken for a patch. The player has the last word (`hacks::set`, game settings → Version and language → Hack-ROM, `POST /api/v1/games/<id>/hack`): kept per server and game, read before the file name, the game listed again at once on its other side. A group that changes name as a whole (a hack recognised, a game RomM matched since) takes with it favourites, play time, version, settings and pictures (`catalog::follow_groups`, `Db::move_group`). A hack's version without a save, here or on RomM, starts from a copy of the save last written by one of its versions up to it (`hacks::carry_save`; emulators with one save file per game; never save states). |
| 1.94 | Downloads with Borne closed (`background.rs`, on by default). `borne --background`, started with the session (a systemd user service on Linux, else a desktop autostart entry; a LaunchAgent on macOS; the user's Run key on Windows), waits without a database or the network; once Borne is closed it runs `--background-worker`, the download queue alone, which ends when nothing is left or as soon as Borne starts. File locks in `run/` keep the queue to one process. Downloads cut by the network are asked again, from one minute to half an hour apart. Settings → Games & saves; not in the Flatpak. |
| 1.93 | The whole interface gone over. `WarmRoom` (one drifting pool of light, warm or the selected profile's colour) behind the first start, the profiles, the consoles to choose and the text entry; Ambience's ground slightly warmer. `ScrollFade` masks what scrolls (settings, game settings, folders, downloads, consoles, achievements) and the home fades under the logo when the collections are up; panels nearly opaque (`Theme.sheet`). `Theme.legible` lightens a console's colour used as text on dark, `badInk` is the warning on a light line. `Shelf.playTime` gives every play time (17 h 30); `MiniCover` in the search and the statistics; the footer's trail stops before the buttons. Keyboard: capitals give the other signs, shown on their keys. Confirmations of a deletion offer Cancel first; from the overview, a console's page opens on the file it lacks; toasts translate the core's errors and do not repeat. Downloads: `server_file_missing` when RomM lists a file its web server answers 404 for (its own JSON "not found" is told apart). The standing screens (players, save conflict, parent code, achievements, manual, device check, import) share `WarmRoom`; `GuideMenu` scrolls; a manual's page has white paper under it; pairing scales to the room left. |
| 1.92 | Light and covers. The cases' studio is less exposed: a front has its cover's own colours, whites no longer burn; the console's colour lights the spine from the right; a box shows its flaps' slits, its card less grainy. Covers on the home, in the folders and the collections are finished like objects (`CoverFinish`): light from above, the foot in the shade, a bright lip; the selected one sways slowly with a window's light sliding across it (still with reduced motion), its neighbours a step back. A game without a cover has one drawn for it, its case too (`BareCover`), and a collection shows no blank cover. The selection's glow and the room's light fade out on every side: the fades at the rail, the footer and round the light had no effect (a mask threshold of 0 lets everything through), and the room's light is one pool that drifts very slowly. |
| 1.91 | The case on the game's page made as its console's is (`Cases.build`, `RoundedBox.wrap`). A moulded case: its shell in two halves with the groove between them, showing round the printed insert, one sheet bent round the spine, a thin dark seam at its edge. A CD's jewel case: the same insert on a dark tray inside clear plastic. A box: sharper folds, the print darker along them, a satin varnish. A window's light slides over the sleeve as the case turns (`ui/brand/case-glare.png`, `scripts/brand/case-glare.py`), never on the rounded edges; the spine a step darker than the front; a soft shadow under the case. A game without a cover has its colour lit from above rather than flat. |
| 1.90 | RomM 5.5: signing in with a password works again. RomM 5.5 gives no device the right to list its accounts (`users.read`) and refuses the whole request that asks for it; Borne asks again without it (`pairing::login`), and "Add a profile" then asks for the account's name instead of showing the list. The integration test runs against RomM 5.4.1 and 5.5.2. On-screen keyboard: a stick pressed locks capitals until pressed again; X still makes one capital. |
| 1.88 | Statistics (`stats.rs`, `StatsPanel.qml`). Each session is kept dated (`play_sessions`: profile, game group, console, start, length) beside the totals of `play_stats`. Statistics, from the menu on the left, open beside it like Downloads: a year's time played, games played, sessions and days with a game; its ten most played games with a bar of their time; its consoles. Left and right change the year (newest first); the foot says the time since the first game, which counts the sessions before 0.3 too. `GET /api/v1/stats?year=` answers for the active profile only. |
| 1.87 | A child profile's play time a day (`kids.rs`: `minutes` in `kid.<id>`, 30 min to 3 h, set with the parent code like the other limits). The day is counted from local midnight over `play_sessions` (a session begun before midnight counts for its part after it). A game is refused once the time is used ("today's play time is used up"); one started with five minutes or less left says so. During the game (`emulators::session::watch_time`), five minutes before the end the game pauses and the Guide menu says to save (back to the game by itself after 30 s); at the end a RetroArch game is saved where it is (a state, as "Save here"), paused with the news — only "Quit the game" offered, "back to the game" refused by the core — and closed a minute later. |
| 1.86 | X in a folder (a console, a collection, the Store's console): one of its games at random, selected and opened, never the one already selected; beside the home's Surprise me, which draws from every installed game. |
| 1.85 | Games on several discs (`discs.rs`). A disc is read from its file name ("(Disc 2)", "(Disk 2 of 3)", "(CD2)"); one file per disc (a .cue rather than its .bin). A game RomM keeps as one entry gets a playlist (`.m3u`) next to disc 1 when installed, or in `cache/discs/` when played from the network, on the consoles whose emulators read one (PlayStation, Sega CD, Saturn, Dreamcast, PC Engine CD, PC-FX, GameCube); discs RomM keeps as separate entries (grouped as versions) get one at launch from those installed, the missing ones queued for download. The playlist is named after disc 1, so RetroArch's saves and memory cards keep their names. An emulator that reads no playlist (`discs::reads_playlist`) is given disc 1; Dolphin's cheats read the game ID from disc 1. In a RetroArch game the Guide menu offers the other discs ("Put in disc 2"): the tray opened, the next or previous disc, the tray closed, a moment apart (`DISK_EJECT_TOGGLE`, `DISK_NEXT`, `DISK_PREV`). Dolphin and DuckStation change discs from the playlist themselves. |
| 1.84 | Becoming friends from the interface, and the reciprocity no server can give: a friends panel (Settings › RomM & images → Playing together) shows your verification code, your link as a QR (`GET /api/v1/friends/qr.svg`) and your friends — accept their request, remove, block; adding is by their code or link. The two words that make it work travel over iroh like any friend's message: "I added you" lands as a request on the asked side (blocked stays blocked), "they accepted" completes the friendship on the asker's — best effort, sent again when the friends page opens or Borne listens. A child profile's remote play is turned on or off from its settings, the parent code asked to turn it on (`remote_play` in the settings). Who sends a word or an invitation is the key its connection proves (never what the message says): a blocked peer is closed at once, only a friend invites, and a tunnel exists only inside a session, to the host emulator's port alone, one stream per connection. A profile with friends listens from Borne's start. Two players who add each other are friends at once (adding one who asked is accepting); at most 20 requests wait unanswered, the rest dropped; each invitation is answered by its own number (`invite`), two at once never colliding. |
| 1.83 | The netplay session start: accepted, both sides play — the inviter hosts, its RetroArch starting with `--host` on the netplay port (55435), and every tunnel request joins it; the acceptor waits for that port (`Ready`), opens the tunnel, and starts its own copy of the game behind it (`--connect 127.0.0.1`). Before anything starts the two sides agree on the game's file (its SHA-1 — each plays the file of its own RomM, found by SHA-1 since the libraries do not share identifiers) and the emulator's version: one clear word refuses a mismatch. A game still downloading or installing starts by itself once ready; a save question stops the session. When a game ends however it ended — quit from the Guide menu, crash — the friend is told (`Bye`) and the session closes on both sides. Child profiles play together only once their parent allows it with the parent code (`POST /api/v1/netplay/allow`); inviting checks it too. The interface asks from a game's page (« Play with a friend », choosing among the accepted friends by their verification code) and answers over whatever is on screen (« X invites you to Y » — Join, Decline); an invitation refused or a session that could not start says why. |
| 1.82 | Playing together over the network: the transport under netplay (`netplay.rs`). Each Borne is an iroh node — its identity is the profile's friend key, so a friend dials it by its public key alone (the DHT and the relays find the way, direct when possible); iroh runs on tokio while the core is synchronous, so it lives on its own runtime thread. Two Borne talk over QUIC streams with small JSON messages: an invitation for a game (its file's SHA-1), the answer, and — once both emulators are up — a tunnel: the guest's emulator connects to 127.0.0.1 where its own Borne listens, and Borne carries that connection over iroh to the port its emulator hosts on. No port is ever opened on either box; each direction of the tunnel closes on its own so bytes in flight are never lost. The interface asks (`POST /api/v1/netplay/invite`, only an accepted friend, the answer arriving as a `netplay` event) and answers (`POST /api/v1/netplay/respond`); opening the friends page starts listening. The session start — launching the emulators behind the tunnel, RetroArch's `--host`/`--connect` — comes with the lot's prototype on two machines. |
| 1.81 | Friends' identities, the first step of playing together (`friends.rs`). Each profile gets an Ed25519 key pair at its first use: the private seed stays in its secret file (never in SQLite, never exported, gone with the profile), the public key is the identity — 52 characters, so it travels as a `borne://ami/…` link or a QR code, and Borne shows a short verification code (`7K4Q-2M`) the two players compare out of band. Adding is reciprocal (A adds, B accepts); a friend can be removed or blocked (`GET /api/v1/friends`, `POST /api/v1/friends/{add|accept|remove|block}`). The connection itself — discovery, NAT traversal, relay, tunnel — comes with the netplay lot, after its prototype on two machines. |
| 1.80 | Console bezels (`bezel.rs`). A decorative frame fills the black bars of 4:3 games on a wide screen, in the console's colours with its name on the pillars — drawn for Borne, one per console at 1920×1080 and 3840×2160 (`ui/consoles/<console>/`, aliases sharing one frame), shown by RetroArch alone through an `input_overlay` Borne writes before each game. Chosen like the other display settings — for all games, a console, or one game (“Console frame”) — and off by itself on a 4:3 screen (the interface reports its shape, `POST /api/v1/screen`), under a full-screen CRT shader, or when the picture is stretched or forced wide. The standalone emulators have no reliable equivalent: out of scope. |
| 1.79 | A configuration backup (`backup.rs`). Settings → Help exports one `borne-config-<date>.zip` — a manifest (Borne's and the format's version), then one JSON per domain: every setting (general, per console, per game, the controllers' bindings), the profiles with their RomM account, each profile's version and language choices. Games, saves, BIOS and keys are not in it, and no token ever is (the parent code's hash and any secret-looking key are left out; a test reads every entry back to check): after a restore, every profile pairs again. A newer format is refused with a message, an older one migrated. Import takes a path (a USB stick's). A weekly copy is kept in the data folder's `backups/`, the four last ones (`POST /api/v1/backup/export`, `POST /api/v1/backup/import`). A restore never loosens what a parent set: a child's limits come back only where the profile has none, its remote play never; this machine's own settings (its screen, its last weekly copy) stay; an entry over 8 MB is refused. |
| 1.78 | "Resume" from the home. The first card of the recently played row is the last game played within 30 days: its newest save state's picture (when there is one, under 30 days), a "Resume" badge — or "Continue" when no emulator state exists, and the game then starts normally — and A relaunches the game at that spot instead of opening its page. B hides the offer until the next game (`Main.qml`: `resumeCard`, `resumeActive()`; the states come from `GET /api/v1/games/<id>/states`, the launch from `POST /api/v1/games/<id>/play` with its state). |
| 1.77 | The pads' batteries. The core reads each pad's power state (gilrs `power_info`) while it runs and tells the interface when one moves (`pad.rs`, event `pads`; `GET /api/v1/pads` carries them): wired, charging (%), on battery (%), charged, or unknown — no icon for an unknown state (8BitDo adapters in X-input, Joy-Con through some drivers). The percent shows in the foot bar and on "Who's playing?"; a toast warns once per pad under 15 % and again under 5 %, never during a game (held back and shown on the return to Borne). |
| 1.76 | Download failures explained. The core classifies every failure (`error_kind`: disk space, RomM unreachable, damaged file, damaged file on RomM, interrupted transfer, anything else) and sends it with the error; the downloads page says the cause in plain words and offers the action that fits — manage installed games, retry, test the connection (`POST /api/v1/romm/test`), retry from scratch (`POST /api/v1/downloads/<id>/restart`, partial files go), resume where it stopped, or copy a shareable report (`GET /api/v1/downloads/<id>/report`: game, size, cause, version, log excerpt — no token, no personal path). |
| 1.75 | The secrets are off for now (`secrets` in `Main.qml`, false): the Konami code no longer opens a game's case nor shows a console in 3D on the Store, and Settings no longer offers a console's own 3D model. The code behind them stays, to come back once the case and its opening look right. Held, LB / RB still turn the case over once. |
| 1.74 | What a case holds, modelled. A disc: its label printed with the cover's top (the title kept), a clear hub you see through, its data side silver with a faint rainbow (`ui/brand/disc-data.png`, from `scripts/brand/case-textures.py`). A cartridge: its moulded plastic, the cover on a white-framed sticker where the console's cartridge has its label (`Cases.js`: `label`), its grip ridges (`ridges`: bottom or sides); a photo of the cartridge (`physical`) still covers its face. Inside a plastic case: the hub's ring of teeth and the disc's seat, or a cartridge's slot; behind the lid the cover's insert in paper, held by two clips. The opening in steps (3.2 s): the case comes round to face you, its lid swings open past its stop and settles back, what it holds jumps off its hub, rises and tilts towards you, then comes up close while the case drops out of sight. Held, LB / RB turn the case over once (a repeating button, pad or keyboard, no longer turns it back and forth); the debug pad sends repeats (`&repeat=1`). |
| 1.73 | The secrets show large. On the Store, the Konami code opens the selected console in 3D over the darkened screen (`ConsoleShow.qml`; Borne's model or one's own): the stick or W A S D held turn it every way (150° a second), the arrows a quarter turn, A back as it came, B closes; the cards keep their pictures. On a game's page, once the case is open its disc or cartridge comes up close, large, over the darkened page (the case area widens to the whole page, the case sinks away), turned the same way. |
| 1.72 | The Store's consoles in 3D are a secret: the cards show the consoles' pictures; the Konami code on the Store (up up down down left right left right B A; typed, the arrows then the letters B and A) shows the consoles in 3D instead (Borne's or one's own model), the code again the pictures (`prefs.consoles3d`, kept between sessions). |
| 1.71 | The case on the game's page: its spine on the side it turns towards, larger (up to 620 units, its area's height less 40), the camera fixed while it turns, floats or is turned over (no zoom; only opening it draws the camera back), no sheen on the print (its rounded edges lit up in a pale line), a darker matte shell. LB / RB (Q / E) turn it over: its back scan the right way up. The Konami code on a keyboard: the arrows then the letters B and A (or Esc and Enter). Consoles of one's own in 3D: a `.glb`, `.gltf` or `.obj` model per console in the data folder's `consoles/` (Settings → Consoles → the console → Your own 3D model copies one there; POST /api/v1/systems/<slug>/model {path} or {remove: true}), its extent read from the file by the core (`models3d.rs`: glTF accessors' bounds through the node transforms, OBJ vertices) and given in the settings' `console_models`, loaded by Qt Quick 3D's RuntimeLoader, scaled and centred on the Store's card in place of Borne's own. |
| 1.70 | The selected cover's light on the home row is no longer cut in a rectangle: the row no longer clips (a margin round it, its covers fading out on the left before the rail), and the light is blurred inside a transparent margin wider than its blur (`FocusGlow`). The case on the game's page turned the other way, its textures and light much quieter (a faint tooth under a light gloss, the card barely grained, a softer rim light). |
| 1.69 | The case on the game's page: no reflection, always whole in its area (the camera fits the case, open or closed, to the area's height and width). The Konami code opens it and shows its disc or cartridge (`Cases.media`, `RoundedBox.js`). The Store's cards show the console in 3D: twelve consoles modelled without logos (`Console3D.qml`, `scripts/brand/consoles.py`, `ui/consoles/`), X from the model to the pictures and back. |
| 1.68 | The case on the game's page modelled in 3D (`Case3D.qml`, Qt Quick 3D; `Box3D.qml` where Qt Quick 3D is missing): a mesh at the real case's size with every edge and corner rounded (2.6 mm on a plastic case, 1.2 mm on a box), the scans printed on it and wrapping round the edges; textured surfaces (`ui/brand/case-*.png`, `scripts/brand/case-textures.py`): a plastic case the paper's tooth under its clear, glossy sleeve and the stippled matte skin of its shell, a box the board's fibres under a satin varnish; lit as in a studio (a light probe baked ahead, `ui/brand/studio.ktx`, so nothing is computed at start, and two lights); The packages carry Qt Quick 3D. |
| 1.67 | The 3D case on the game's page (`Box3D.qml`): its edges very slightly rounded (1.4 % of its height for a plastic case, 0.6 % for a cardboard box, cut out of each face's picture), a fine grain over every face (`ui/brand/case-grain.png`, stronger on card), and new top and bottom: a plastic case's moulded edge in the case's colour, lighter where it rounds towards the light, the clear sleeve's lip along the front and a groove down the middle, the bottom a shade deeper; a cardboard box's printed flaps in the spine's colour, the fold lit along the front (`Cases.cardboard`). |
| 1.66 | Steam Deck and handhelds. Waking from sleep (`wake.rs`): the wall clock jumping ahead of the monotonic one (which stops while the machine sleeps, Linux and macOS) means the machine slept; then RomM is asked again until it answers (60 s for the Wi-Fi), the library catches up, downloads the sleep cut (their error says the network) go on where they stopped, now and 20 s later, and saves, play time and screenshots still waiting are sent; the interface is told (`woke`) and reads its status and library again. A handheld (the Steam Deck, ROG Ally, Legion Go…, `hardware.rs`) opens Borne full screen on its desktop too (`BORNE_HANDHELD`), as gamescope does in Game Mode. Checked at 1280×800 (`BORNE_WINDOW_SIZE` for the tests' window): every screen fits as at 1920×1080. |
| 1.65 | Consoles Borne has no emulator for, played with one's own. The Switch 2 (`switch-2`), the PS5 and the Xbox Series (`series-x-s`) are known consoles with no emulator of Borne's, like the Xbox One (their names, makers, years and cases in the interface). The player's own emulators (`devmode::own`) are used whether developer mode is on or not, and a console's page in Settings › Consoles lists those that play it and offers Add an emulator (its program from the file chooser, else typed; `{rom}` in its arguments) whenever Borne has none for it, or in developer mode; the new one plays that console at once. Starting such a game without one says to add it there. |
| 1.64 | Play time and screenshots on RomM (`playlog.rs`; Settings › Games and saves › Play time and screenshots on RomM, `share_play`, on by default). After a game of 30 s or more, the session (its start, end and length) goes to RomM's play sessions (`POST /api/play-sessions`, RomM 5.4) as the profile's device, and the pictures the emulator wrote during it (RetroArch's in the profile's `screenshots/retroarch`, set as its `screenshot_directory`; Dolphin's, PCSX2's, DuckStation's, Eden's, Citron's, RPCS3's, Cemu's, Azahar's in their folders, Ryujinx's in Pictures) to the account's gallery for the game (`POST /api/screenshots`, private until shared from RomM), 30 at most, named `borne-<time>-<n>-<name>`. Both wait on disk while RomM is out of reach (`playq.<profile>`, `screenshots/pending/<rom id>/`) and are sent after the game, before the next one and after each sync. The Guide menu has Take a screenshot in RetroArch games (`SCREENSHOT` on its input; F8 on Windows). A real run of ScreenScraper checks Borne's lookups each week (`screenscraper.yml`, `live_screenscraper`, given a ScreenScraper account in the secrets). |
| 1.63 | Signed releases (`docs/SIGNING.md`, `CODE_SIGNING_POLICY.md`). Every published file gets a build provenance attestation (`actions/attest-build-provenance`, Sigstore): `gh attestation verify <file> --repo Lightmaster00/borne` names the workflow and commit it came from. macOS: with the secrets `MACOS_CERTIFICATE` (Developer ID Application, .p12) and the notary API key (`APPLE_API_KEY`, `_ID`, `_ISSUER`), the app is signed from the inside out with the hardened runtime and `packaging/macos/Borne.entitlements` (QML's JIT only), notarized, stapled and checked by `spctl` before its parts are made; without them, the ad hoc signature as before. Windows: with SignPath Foundation's token (`SIGNPATH_API_TOKEN`, variable `SIGNPATH_ORGANIZATION_ID`), a tagged release's `borne.exe` and `borne-ui.exe` are signed (`packaging/windows/signpath-artifact.xml`, an approver's yes in SignPath) before the tests run on them; both programs carry Borne's product name and version (`core/build.rs`, `borne-ui.rc.in`, from `core/Cargo.toml`, which also gives the macOS bundle its version). The release notes say what each build has. |
| 1.62 | Two more ways to install on Linux, published with each release: the AppImage (the Linux package with an `AppRun`, built by `appimagetool` in the Linux job, its content checked; Steam's entry points to the AppImage file, `$APPIMAGE`; it does not update itself and says so) and the Flatpak bundle (built in the release workflow from the sources, with the build's version). Both are listed in `SHA256SUMS` and the notes, outside the in-app updates. Where Borne runs, and what each way of installing can do, is in `docs/COMPATIBILITY.md` (the Linux matrix). |
| 1.61 | The compatibility engine (§10.2). A game's status here (`compat.rs`, `GET /api/v1/games/{id}` `compat`): requirements met, documented (it works here), known issue, something missing, cannot be played here, the worst of its reasons: no emulator for the console or none Borne can find or install here; its system files; the machine's power (`perf.rs`); the accessory it is made for (`equipment.rs`); Borne's rules; what the player said. The rules (`compat.json`) are versioned (`version`, `updated`), matched on the console, the game's name (as `equipment.json`) or its Switch title id and, when given, the emulator; each carries its status, its text in English (and other languages when written), a fix when there is one, its source and date (a test refuses a rule without them). A rule saying a known issue or an impossibility is said once before the game's first start, with Play anyway (remembered for the game, as an accessory's question). The player says how a game runs here (game settings › Emulator › How it runs here: works well, has problems; `POST /api/v1/games/{id}/report`), kept with the emulator and the date: the page shows it, and the diagnostic report lists every report. The game's page says its status in its fact sheet and a known issue under its buttons. |
| 1.60 | Borne as a Flatpak (`packaging/flatpak`, `io.github.lightmaster00.Borne`, preview): KDE 6.10 runtime (its 25.08 SDK has a Rust recent enough), Qt PDF from the Qt WebEngine base app, the core built offline from the crates of `Cargo.lock` (`scripts/flatpak/cargo-sources.py`, the lock's SHA-256), the same package inside (`/app/lib/borne`: `bin`, `ui`, `resources`). Permissions: network, X11 and Wayland, PulseAudio, every device (controllers, graphics), the host's Flatpak (`org.freedesktop.Flatpak`), the downloads folder read-only. In the sandbox (`/.flatpak-info`) the emulators from Flathub are the host's: `flatpak` runs through `flatpak-spawn --host --watch-bus`, the environment given as `--env=` (`emulators::through_host`); Borne's data has the same path on the host, so the folders given to an emulator are its. A host emulator is paused and resumed with its whole sandbox (`flatpak ps` gives its first process, `pkill --ns … --nslist pid` on the host). Limits: Borne updates with Flatpak; playing from the network (FUSE) is unavailable. The release workflow builds the bundle in Flathub's KDE image and publishes it with each release. |
| 1.59 | RetroAchievements. A profile's RetroAchievements account (Settings › RomM & images: its name and password, typed once; the password kept with the profile's secrets, never answered) goes to RetroArch, which signs in and plays the achievements itself (`cheevos_*`; hardcore mode as chosen): Borne never talks to RetroAchievements. RomM tells what a game offers: the catalog keeps its `ra_id` and achievements (`merged_ra_metadata`: title, description, points, badges; `FIELDS` 4), and the game's page has an Achievements button (a cup) when there are some. The list (`AchievementsView.qml`, `GET /api/v1/games/{id}/achievements`) shows each badge (fetched once from RomM's resources, the grey one while not earned), its points and whether the RomM account earned it, hardcore or not (`ra_progression`, kept by RomM), with how many and how many points. `GET`/`POST /api/v1/retroachievements`. |
| 1.58 | The Guide menu, in a game. Escape, or Select + Start, pauses the game as before and opens a menu instead of the quit question (`GuideMenu.qml`): back to the game, save here and go back to that save (RetroArch, its first slot, said in the game by RetroArch), the game's manual when RomM has one (read while the game stays paused), quit. RetroArch takes these commands on its standard input (`stdin_cmd_enable`, Linux and macOS; never from the network: `network_cmd_enable` stays off), `POST /api/v1/session/command {command: save_state or load_state}`, which also lets the game go on. Each press in the menu or the manual keeps the game paused (`POST /api/v1/session/hold`); 30 s without one, it goes on by itself, as the question did (the menu may be hidden behind the emulator on some desktops). The session says what the menu offers (`states`, `manual`). Windows' RetroArch has no such input: the menu presses its own keys there once its window is back in front (F2 saves, F4 loads; `input_save_state`, `input_load_state`). |
| 1.57 | A guided first start. A first start without a server opens a welcome (`Welcome.qml`): what Borne does, the language (each in its own name, applied as the focus moves), and the controllers connected, named (or how to use the keyboard); A goes on. Its five steps (language, RomM server, profile, library, consoles) stay above each screen of the first start (`StepBar.qml`), the one under way lit and those done ticked, the screens' own logo set aside meanwhile. It ends once the consoles are chosen (or none is to choose) with "Everything is ready" (`prefs.welcomed`); a first start left before a profile was paired goes on at the profile step. A Borne already set up never sees it. |
| 1.56 | Child profiles. A profile can be set for a child (Settings › RomM & images): up to age 3, 7, 12 or 16, and games without an age rating shown or hidden (`kid.<profile>` = {max_age, unrated}; `PUT /api/v1/profiles/{id}/kid`). A game's age is the strictest of every rating RomM lists for its versions (`kids.rs`: ESRB, PEGI, CERO, USK, ACB, ClassInd as IGDB and ScreenScraper give them, an ambiguous letter read as the stricter board). The core keeps the others out of the library (rows carry `min_age`), refuses their page and their start. A child profile's game page has no game settings (emulator, cheats, removal). The parent code, four presses among the directions, A, X and Y chosen twice (`ParentCode.qml`; kept salted and hashed, `POST /api/v1/parent-code`, `…/check`), is asked to leave the child profile (`activate {code}`), to open its settings and to change its limits; it is chosen when a first profile is set for a child. The profiles screen names a child profile and its age. |
| 1.55 | Saves with RomM's Device Sync. Each profile's device (given at pairing) lists, fetches and sends its saves as itself (`device_id`): RomM then knows which version each device has, and refuses (409) a save changed by another device since this one last had it instead of overwriting it. A save changed here and elsewhere since they were last in step is a conflict, asked about instead of resolved by date: before a game (the play request answers `{conflicts}` and starts once the player chose, `{saves: {name: here or there}}`), or after it when RomM refused this device's copy (the `saves` event carries the conflicts; `POST /api/v1/games/{id}/saves {choices}`; `GET /api/v1/saves/conflicts`). The screen ("Which save do you keep?", `SaveConflict.qml`) names the other device and both dates, the newest offered first; the copy not kept is archived (`profiles/<id>/archive/`, RomM's as `<name>.romm.<time>`), never lost. A conflict waits for the choice: nothing is sent meanwhile, and B before a game does not start it. Save states keep the newest (RomM has no Device Sync for them); a RomM without devices keeps the newest-wins policy. |
| 1.54 | Search by what a game is like. The catalog keeps IGDB's themes, keywords and multiplayer modes with each game (`themes`, `keywords`, `multiplayer`: most players offline and online, co-op, LAN, split screen; `FIELDS` 3). `criteria.rs` gives each library row `players_max` (the player count, the multiplayer modes; at least 2 for a game said multiplayer), `criteria` (coop, split, lan, online, horror, feelgood: comedy, kids, party, music, family, casual, and not horror) and `themes`. The search shows criteria above the keyboard (up from its first row, X, or Tab): 2 players, 4 players, more than 4 (one at a time), co-op, split screen, LAN, online, horror, feel-good, the library's eight most common genres and its consoles, each with its number of games; genres and consoles picked are any of them, the rest all together, and criteria alone list their games by name. Typed words also match a game's console, genres, themes and criteria, from a word's start, in English and the interface's language (`Criteria.js` names IGDB's genres and themes); a number asks for at least that many players ("4 players"). A result names its most players. The game page follows a download live (1.53's follow-up): its progress is laid over the page from the core's events instead of reloading the game, which each event put off. |
| 1.53 | Will it run here. The core reads the processor's name and AVX/AVX2, the graphics cards (name and own memory; the strongest of several) and the memory, once per run: Linux `/proc/cpuinfo`, `/sys/class/drm` with the PCI ids database or the NVIDIA driver's name; macOS `sysctl`, `system_profiler` on Intel Macs; Windows the registry (`machine_registry_string`, `machine_registry_u64`). `perf.rs` rates a processor and a graphics card from their names in classes (Intel Core generation, Ryzen series and design, Apple M chips, GeForce and Radeon numbers, AMD's built-in graphics; a software renderer 0; an unknown card by its memory; an unknown name is not judged) and compares the machine with each heavy console's least and recommended needs (Switch, Wii U, PS3, PS4, Xbox 360 with AVX; PS2, GameCube, Wii, 3DS, Vita lighter). The game's answer carries `performance` ({level: below / short / ok, parts, machine}) and, for a game not downloaded, `space` when the disk lacks room (twice its size, as downloads count). The game's page warns below the least (what falls short named: processor, graphics, threads, memory, AVX) or under the recommended, and when the disk is too full; its fact sheet gives the verdict, the processor, the graphics and the memory. The consoles' power warning in Settings uses the same rating (it used threads and memory alone). The Switch 2 has no emulator: Borne already says it cannot run its games. |
| 1.52 | Game manuals. RomM's manual of a game (`path_manual`, read at each sync; a version's or another's of the same game) puts a Manual button (a book) on its page. `GET /api/v1/games/<id>/manual` keeps a copy in `media/manuals/` (the disk hygiene removes those of games gone) and answers a PDF with its path, Markdown or text with the text. The viewer (`ManualViewer.qml`, Qt PDF) shows a PDF page by page: left / right or LB / RB turn the pages, RT / LT zoom, up / down move over a zoomed page and on to the next; Markdown or text scrolls (LB / RB by a screen); B closes. Qt PDF is now bundled (its QML module and the `qpdf` image plugin on Linux, the `qtpdf` module for macOS and Windows). A sync now asks RomM which games changed since its last listing (`updated_after`, ten minutes back for clocks apart) instead of the game changed last: RomM sorts `updated_at` by the player's own record, so a manual, cover or summary changed on RomM was missed until the number of games changed. A RomM that ignores the filter is read whole each time, as when the fields Borne reads change (`FIELDS`). The fact sheet's studios, series, release, rating, modes and age rating are back: an item of the page shared the name `facts` with the page's facts. |
| 1.51 | Save states on the game's page (RetroArch games). RetroArch writes where the player left off when the game ends (`<game>.state.auto`, with its picture); the page then offers Continue first (its picture and how long ago, under the buttons), Play as before (the in-game save), and a menu of every save state here, RomM's included (where you left off, each slot, their dates). Continuing from one copies it over `<game>.state.auto` and has RetroArch load it at start for that game only (`savestate_auto_load`, set per launch). `GET /api/v1/games/{id}/states`, `…/states/{name}/picture` (a state of that game only), `POST …/play {state}`. |
| 1.50 | The home's collections: Favourites, Two players, Never played, To play again (played before, not for 45 days), the profile's RomM collections and smart collections (fetched at each sync, the library's games they hold; `GET /api/v1/collections`), one per console, then Surprise me, which opens the page of an installed game at random (not the one played last). One test decides a game's collection for its folder, its count and the art behind it. Each kind has its sign and colour. |
| 1.49 | Settings → Help → Check this device: five short steps for what a test cannot see on the player's machine. A sound is played (heard? Y plays it again; skipped when Borne's sounds are off); four white marks at the screen's very edges, its frame dropped meanwhile (all four whole?); the same line smaller and smaller (sharp?); every button, then every direction (stick and D-pad), each lit once it reaches Borne, the step ending once all are seen, or on any press repeated three times, the missing ones then named. A yes, B no, X skip. The summary is saved (`POST /api/v1/device-check`) and goes into the diagnostic report in one line (`sound ok, …, directions problem (right) (2026-11-29 21:37 UTC)`), or says it was never done. |
| 1.48 | The library's listing reads each game's ScreenScraper record once (its title and description in the interface language, every region's title for the search), and only those parts of it: the rest, the media list, most of a record's tens of kilobytes, is skipped unread. 2 000 games with records of a real size: 966 ms → 244 ms, the answer byte for byte the same (`tests/perf_library.py` now gives each game such a record). |
| 1.47 | Windows (x86_64, 10 and 11). The core's system calls are in one module (`core/src/sys`: `unix.rs`, `windows.rs`, the same functions). On Windows: data in `%LOCALAPPDATA%\borne`; RomM tokens encrypted for the user's account (DPAPI); a game's processes held in a job object (paused by suspending them for the quit question, closed by their windows' close request, ended with the job, and with Borne); a crash told by its exception code; Escape during a game caught by a keyboard hook, the game's windows hidden while Borne asks; emulators found on the PATH, in Program Files and AppData, else installed from their official Windows releases, their data where each keeps it; Steam's folder from the registry, the shortcut on `borne.exe`; the hardware (memory, touch screen, microphone, Bluetooth, battery). Games played from RomM are temporary copies, as on macOS. Updates: the zip or the changed parts, the folders swapped after Borne quits by a copy of the new core (files of a running program are locked), the old version put back on failure. The package (`scripts/package-windows.sh`): `bin\borne.exe` and `bin\borne-ui.exe` with Qt and the Visual C++ runtime beside them (the core carries its own), started, timed, pictured and updated (whole, then by parts) in CI on Windows. |
| 1.46 | Start timed and screens pictured. The interface tells the core of its first frame and of its first screen ready (`POST /api/v1/ui/ready?stage=frame|library`); the core logs both from its own start and puts them in the diagnostic report. The startup test fails beyond 15 s to the first frame and checks a picture of the first screen (`POST /api/v1/debug/shot`, the window as drawn); against RomM in CI, a picture of each main screen (profiles, consoles, home, Store, game page, its settings, Settings, downloads) is checked (`tests/shot_check.py`: size, colours, something readable in the middle) and kept with the run, under a virtual display drawn with OpenGL. Found by the pictures: the server address screen went past the window's top and bottom with its logo over the text (it now fits the room below the logo, as does the name entry); with no game installed, the home's message was written over the "See all" tile (now beside it); the home's fade above the footer, placed for a 1 080-line scene, never applied at the default interface size (now placed from the bottom, never over the row). |
| 1.45 | Disk hygiene. After a sync, at most once a day and never while a game runs (it waits for the game to end), Borne removes what it keeps for games RomM no longer has: covers, RomM art and screenshots (named by game), ScreenScraper scans and their rows of game groups gone, and their records; consoles' pictures stay. Files less than six hours old are left (a sync's pictures are written before their row). The cover and console-picture previews stay under 64 MB, the oldest removed first. The database gets `PRAGMA optimize`, and a `VACUUM` once a fifth of it is free pages. With no game in the catalog (first start, RomM emptied by mistake) nothing is removed. The journal says how much was freed. |
| 1.44 | A large library, measured. With 2 000 games the library took about 240 ms in the core, 112 of them in one query per game for its versions: every game's versions, media and metadata are now read in three queries (`groups_all`, `media_all`, `extras_all`), the answer identical (checked against the previous build for every filter). 2 000 games (2 400 versions) now take about 90–130 ms. `tests/perf_library.py` fills a database with them and fails above 400 ms (CI, after the unit tests). A new workflow (`romm.yml`) runs the RomM integration test on every change to the core, against the official RomM 5.4.1 image with MariaDB and the generated test library. The CI's package cache, gone stale when the runner image moved to a newer mesa, is dropped and the half-installed packages repaired. |
| 1.43 | Core and interface held together by checks. `scripts/ci/core_texts.py` finds every message the core can send to the interface (`Err(...)`, `ok_or(...)`, `err(req, …)`…) and fails the CI when CoreText.js does not translate one (exact or as a pattern); the few never shown to the player (a malformed request's answer) are listed in `core_texts_internal.txt`. 52 messages were untranslated (emulator installs, pictures, updates, Switch packages, settings) and are now in every language. The RomM integration test checks the contract with the interface: every field the library rows, the status, the settings' sections and a game's page read. |
| 1.42 | macOS updates by parts: Borne's theme module, which macdeployqt copies among Qt's QML modules (`Contents/Resources/qml/Borne/`), counted in the Qt part, so any change to the theme made every Mac update download Qt again (68 MB instead of about 6). It now belongs to the interface part (`qml/Borne/` checked before `qml/`, in `parts.py` and `update.rs` alike). The first update after this one is downloaded whole (the installed version still splits the old way; the update by parts then fails its check and falls back on the whole archive), the next ones by parts. |
| 1.41 | Lighter and sturdier core. Connections to RomM, ScreenScraper and the emulators' hosts are made once and shared (`OnceLock` agents: kept connections and TLS sessions, no handshake per request). The state database has a second connection that only reads (`query_only`): with WAL, the library, a game's page and the status never wait for a sync's writes. Files served to the interface (covers, art) go through 12 workers; other requests keep their own thread, so a long one never holds the covers back. The pad thread waits for events (`next_event_blocking`, until a held direction's next repeat) instead of waking every 4 ms, reads the pads' list only when one comes or goes, and Steam's hidden list once. Every configuration, save and setting is written atomically (`paths::write_atomic`: a temporary file beside it, synced, renamed; a link's target is written), and a failed database transaction is logged instead of ending its thread. The interface's calls to the core end after 60 s with an error ("Borne's core did not answer in time") instead of waiting forever. The library answers with an ETag; asked again with it and unchanged, it is a 304 with no body (no transfer, parse or comparison). Decorative loops (focus glow, floating cases, the background's slow push) run only while Borne is the active application (`Theme.live`). |
| 1.40 | Sharp on large and Retina screens: the scene is drawn at 1080 lines then scaled to the window, so what is drawn into a texture first (the home's fade layer, which held all its text, the covers' rounded masks, the console logos, the pictures) is now drawn at the window's real density (`Theme.density` = scene scale × device pixel ratio, in half steps; `tex()` for layers, `px()` for pictures), not blurred by the scale. Two languages in Settings → Language: the interface's and the games' (`prefs.gameLanguage`, "As the interface" by default; the library asks with `glang`, which picks the version shown and the language set in the emulator). A game's language can always be chosen, one version or several (its known languages first, then the common ones), and a choice is set in the emulator even when the file name does not list it. The cover settings show every edition's box as a picture (`GET /games/<id>/box-preview/<region>`, cached), a console's settings every picture of it (`GET /consoles/<slug>/pic-preview/<n>`), the choice ringed. The case follows the stick with a per-frame spring (smooth whatever the stick's rate). A drifting right stick no longer ends the full-screen video (dead zone 0.22; activity only beyond 0.35) and X never leaves it. The rail and status dim behind the settings, a game's settings and the downloads. The download bar's sheen stays inside the bar. The controller aside names the pad connected, not a guessed brand. |
| 1.39 | The first recently played game no longer carries an "In progress" badge; its line reads like the others (console · played when). |
| 1.38 | Full test pass. Messages that pointed at settings sections that no longer exist (Emulators, System files, Diagnostics, Language and version) now point at the right one (Updates, Consoles, Help, Language), in every language; French says "Paramètres" everywhere. A sync whose RomM count is ahead of its listing (a stale RomM cache after a console is removed) ends complete instead of showing 84 / 1633. |
| 1.37 | Fewer settings. Removed (Borne's choice): buttons shown (always the last device used), the controls' simple/advanced display, the full-screen video's length (3 min), checking for updates automatically (always on); older choices are reset once (`prefs.trimVersion`). In developer mode only (`dev.on`): an emulator's technical options (run-ahead, overclock, renderer, PGXP, filtering, colour buffers, JIT, v-sync, Arcade licence, PS4 Pro), a console's own picture and controls (its Controller the games see stays), each button of the controller, whole-number scaling and the frame rate, the update channel (shown anyway on the dev channel), Reinstall the latest build and GitHub, Fetch everything again, Ask again, Measurements (Developer → This device); a game's own picture and emulator options. The Emulators section is merged into Updates (Borne, then its emulators). What was set stays applied. |
| 1.36 | Settings check: the Measurements panel (Help) opens above everything, fits the window and closes back to where it was opened. Safe mode only applies while it is on: it no longer turns off the page videos, ambient videos or sounds for good (they are restored once). The emulator update button shows the size of the update. |
| 1.10 | New interface: *My library* (games ready here) and the *Store* (the server's others, by console); games in groups set by the order (Resume, This week, A – F, the 1990s…), covers at their own proportions; Filter (consoles as a fan of cards, quick filters, genres) and Sort apart; a border in the colour of the selected game's console with its logo; the game page as a sheet with the players' rating, play time and a table of facts. 3D cases removed. |
| 1.9 | Consoles chosen by the player (asked after the first sync, changed in Settings); detection of the machine's hardware (touch screen, pointer, motion-sensor pads, Wii Remote, Bluetooth, threads, memory, Steam Deck) and per-console warnings; Wii U through Cemu; Saturn BIOS under the Beetle core's names; clearer 3DS and Switch failure reasons. |

## 1. Executive summary

Borne is an application that radically simplifies playing a game library managed by RomM. Turn on
the PC, browse the collection from the couch, download a game, launch it with the best available
emulator, and find the saves on another device after sync.

It replaces today's experience of several independent tools to configure. Borne orchestrates them and
presents one coherent flow, without trying to replace the emulators themselves.

Guiding principle: Borne automates as much as possible, explains the limits clearly, and always leaves
the final decision to the user. Compatibility checks inform and recommend; they are never an arbitrary lock.

### 1.1 Expected results

- A coherent, gamepad-driven library UI, usable from the ChimeraOS Steam session.
- A RomM connection to retrieve games, metadata, users and saves.
- On-demand downloads with local storage, resume after interruption and controlled deletion.
- Centralized emulator management: detection, guided or automated installation, configuration, proposed updates.
- A pre-launch check of requirements, with explicit warnings and the permanent option to launch anyway.
- Individual profiles for several people; only saves and session data are separated, everything else is shared.
- Save sync across devices (another Borne PC, Steam Deck, Android, browser) through RomM.
- Offline use for games already downloaded and profiles/saves already present locally.
- Zelda Tears of the Kingdom playable in good conditions on the reference hardware in V1.

### 1.2 Explicit non-goals

- Developing new emulators or guaranteeing that every game works perfectly.
- Providing ROMs, BIOS, keys, firmware or protected content (Switch emulators are downloaded from their projects' own release pages, as the user decided in Nov 2026).
- Replacing RomM as the source of truth for the library and user accounts.
- Building a proprietary cloud service or requiring Syncthing.
- Imposing a single hardware platform or system.
- Adding unvalidated extras such as parental controls, social statistics or a store.

## 2. Product vision and user journey

### 2.1 Nominal journey

1. **Start**: on ChimeraOS, the user starts Borne from Steam (non-Steam game); elsewhere, from the desktop session or autostart.
2. **Profile**: the user picks their local profile, bound to a RomM account. Online, the profile is authenticated or re-paired; offline, the last authorized local profile stays usable.
3. **Library**: games, covers, systems and metadata come from the local cache and/or RomM.
4. **Local install**: if the game is not present, the user starts its download; the UI shows progress and allows resuming.
5. **Preparation**: Borne identifies the system, required files, available emulators, controllers and configuration profiles.
6. **Check**: a readable report lists satisfied, missing or unknown requirements and known issues. The user can continue despite warnings.
7. **Incoming sync**: if a newer save exists on RomM, it is fetched before launch; the replaced local version is archived.
8. **Launch**: Borne starts the chosen emulator with profile-specific configuration and paths, then follows the session.
9. **Exit**: Borne detects the end of the game, finalizes local operations and syncs with RomM when the network is available.

### 2.2 Experience principles

- The gamepad is the primary input; the keyboard does everything too. The mouse is not used.
- Long operations never block: download, extraction, verification, shader compilation and sync show their state and can be resumed.
- Messages explain the cause and propose a concrete action, not just an error code.
- Advanced settings stay reachable without cluttering the main flow.
- Launching anyway is always possible after a warning, unless technically impossible (missing file, non-executable binary, etc.).

## 3. Functional scope

### 3.1 Target systems

| System | Priority | Planned emulator | Design notes |
|---|---|---|---|
| NES | V1 — stage 3 | RetroArch (pinned core) | First complete end-to-end flow; .srm saves compatible with EmulatorJS and RetroArch Android. |
| Mega Drive / Genesis | V1 — stage 3 | RetroArch (pinned core) | ROM variants and common formats. |
| GameCube | V1 — stage 4 | Dolphin (standalone) | First 3D system; per-game and per-controller profiles; per-profile memory cards. |
| PlayStation 2 | V1 — stage 4 | PCSX2 (standalone) | User-provided BIOS; per-profile memory cards. |
| Nintendo Switch | V1 — stage 4 | Eden and Ryubing, both installed; the player's favourite first (Ryubing on macOS, where Eden's ARM64 recompiler crashes mid-game). A game that crashes or does not start on one within 3 minutes is started on the other at once, without a word, and noted per game (`emu_failed.<group>.<program>`) so it starts there directly next time; a run of 3 minutes clears the note. A favourite that cannot be installed (its server down) also hands the waiting game to the other. One that failed on two games of this computer, more than its partner, is no longer tried first on a new game (its crash would show before each). On macOS Eden runs on one core in its accurate CPU mode (its ARM64 recompiler crashes otherwise), and Ryujinx's firmware folder holds only the firmware given to Borne (an older one beside it is moved to `registered-before-borne`; two contents for one title made Ryujinx stop on \"BuiltInSystem\"). Citron, taken down, is no longer installed: a console left on it uses the next emulator | Reference game: Zelda TotK. Keys and firmware from the user's console; emulator binary provided by the user. See section 9. |
| Game Boy | V1.x | RetroArch | Battery saves and states depending on the emulator. |
| Game Boy Advance | V1.x | RetroArch | Standard controls; per-game profiles if needed. |
| Dreamcast | V1.x | Flycast | Graphics dependencies and BIOS to check. |
| Wii | V1.x | Dolphin | Wiimote / pointer controls handled as specific capabilities. |
| Wii U | V1.x | Cemu | Keys (keys.txt) from the user's console; the GamePad's touch screen and motion are warned about when the machine lacks them. Its controller written as a Cemu profile (SDL GUID with the name's CRC). |
| PlayStation 3 | Experimental | RPCS3 | CPU/GPU requirements, firmware and per-game compatibility vary widely. |

This list is the requested functional scope, not a promise that every system works on every machine.
The most demanding systems (Switch, PS3) have clearly separate support levels and requirements.

### 3.2 Reference hardware

| Component | Value |
|---|---|
| CPU | AMD Ryzen 9 3900X (12 cores / 24 threads, Zen 2) |
| GPU | AMD Radeon RX 6650 XT, 8 GB VRAM (RDNA 2) |
| Graphics driver | Mesa RADV (Vulkan), as shipped by ChimeraOS |
| OS | ChimeraOS (immutable, Steam / gamescope session) |
| Server | Self-hosted RomM on the homelab, latest stable release |

Performance acceptance criteria (TotK in particular) are evaluated on this hardware. Other configurations
are qualified through the matrix in section 13.

### 3.3 Peripherals

- Nintendo Switch Pro, Xbox and PlayStation controllers.
- Joy-Con (pair and separate controllers, if drivers and the input layer allow it).
- Wiimote and accessories as games require and adapters allow (from V1.x).

The input system detects devices, identifies their type where possible, checks their availability before
launch and applies a per-system or per-game mapping. Advanced features (gyro, pointer, motion controls,
USB/Bluetooth accessories) are never assumed: they are detected or reported as unverified.

### 3.4 Synced devices

| Device | Client | Expected save compatibility |
|---|---|---|
| Living-room PC (reference) | Borne | Reference. |
| Another Linux PC | Borne | Full, with identical emulator versions. |
| Steam Deck | Borne (game mode) or Ludo | Full with the same emulators. |
| Android / handheld | RomM client + RetroArch, Dolphin, Eden/Citron Android | Battery saves: yes with the same emulator. Save states: not guaranteed. |
| Browser | EmulatorJS built into RomM | NES/MD only (libretro .srm saves). No GC, PS2 or Switch. |

Rule: only battery / memory saves are considered portable between devices. Save states are synced but
flagged as tied to a specific emulator version.

### 3.5 Consoles shown and hardware warnings

- After the first sync (once the first import is over), the player chooses which consoles of the RomM
  library Borne shows; every console Borne plays is ticked at first. Settings → Consoles → Choose
  changes it later. Hidden consoles leave the library tabs and lists, the platforms list and the
  emulator list, and Borne installs no emulator for them; their games stay on RomM untouched.
  Settings `consoles.hidden` (comma list of slugs) and `consoles.chosen`.
  API: `GET /api/v1/consoles` (each console with its games, shown, supported and warnings, plus the
  machine's hardware), `POST /api/v1/consoles/chosen {shown:[slugs]}`,
  `POST /api/v1/consoles/<slug>/shown {shown}`.
- The core detects the machine (`hardware.rs`): on Linux, touch screens from
  `/sys/class/input/*/properties` (INPUT_PROP_DIRECT) with absolute multitouch axes, mice from
  relative X/Y axes with a left button, Steam Deck and chassis from DMI, memory from `/proc/meminfo`,
  Bluetooth from `/sys/class/bluetooth`; motion-sensor pads (Switch Pro, Joy-Con, DualShock 4,
  DualSense, Steam Deck) and Wii Remotes from the connected pads' vendor and product ids. On macOS,
  the same as far as it can be known (no touch screen; pointer present).
- Each console has its needs (`consoles.rs`), each said missing or met on this machine: DS and 3DS
  (touch screen, two screens, motion on 3DS), Wii (Wii Remote and sensor bar, motion), Wii U
  (GamePad touch screen, motion, power), Switch (Joy-Con-only games, touch-only games, power), PS Vita
  (front and rear touch), PS2, GameCube, PS3, PS4 and Xbox 360 (power, from threads and memory).
  Missing needs are shown in the console chooser, on the console's settings page and on each of its
  games' pages, in the player's words (`ConsoleNeeds.js`). They inform; they never block a launch.

## 4. Target architecture

### 4.1 Logical view

| Layer | Responsibility | Technical approach |
|---|---|---|
| UI | Library, game details, profile, states, warnings, settings. | Dedicated Qt 6 / QML application, separate process, client of the local API. |
| Borne core | Orchestration, rules, local library state, events. | Local Rust service independent of the UI. |
| RomM connector | Authentication, catalog, metadata, downloads, device sync. | RomM REST API and official Device Sync protocol. |
| Library & cache | Local ROM files, extraction, hashes, download state, shader cache. | Filesystem + SQLite for the local index. |
| Emulator manager | Detection, installation, versions, configuration, launch. | Adapters per emulator (RetroArch, Dolphin, PCSX2, Yuzu family) and per installation method. |
| Compatibility engine | Requirements, peripherals, profiles, warnings and reports. | Versioned declarative rules + test base. |
| Profile & save manager | Save separation and per-account sync. | Local profile + RomM account + isolated save directories. |
| Session integration | Steam / gamescope session, autostart, return to the UI. | Non-Steam entry, dedicated Steam Input layout. |

### 4.2 Process architecture

A local core independent of the UI exposes a documented local API (HTTP on loopback with a random
token), runs background tasks and drives the emulators. The UI holds no critical business logic, so it
can evolve or be replaced without rewriting the orchestration. Core and UI are two processes: a UI crash
interrupts neither the running game, downloads nor sync, and the core restarts the UI (safe mode after
repeated crashes); a core outage shows a "reconnecting" state in the UI. A `borne` CLI (launch, status,
sync) is planned for third-party frontends and troubleshooting.

### 4.3 Technologies

| Component | Choice | Rationale |
|---|---|---|
| Local core | Rust (tiny_http, tungstenite, rusqlite, ureq, gilrs) | Robust process management, single binary, good Linux support. |
| UI | Qt 6.8 LTS (pinned), Qt Quick / QML, Qt Multimedia (FFmpeg), QtWebSockets; small C++ launcher | Native GPU rendering, identical on every distribution (bundled Qt), light on memory, FFmpeg video with VA-API. Validated by the stage 0 prototype. |
| Core ↔ UI link | Local HTTP + WebSocket API (127.0.0.1, token) | No Rust ↔ Qt code binding (cxx-qt rejected): versioned contract, isolated crashes, independent builds. |
| Gamepads | Read by the core (gilrs) and relayed to the UI over WebSocket | Qt 6 no longer has a gamepad module; the core is the single source. |
| Local database | SQLite | State, local profiles, tasks, index and operation log. |
| Emulator installation | Flatpak first; user-provided binary for Switch | Works on an immutable system. |
| Borne packaging | Self-contained bundle with Qt today; Flatpak (KDE runtime) and AppImage to validate | Do not assume a single format covers everything. |
| Translations | Qt Linguist (`qsTr`, `.ts` → `.qm`), English source | The UI follows the system language; `BORNE_LANG` overrides it. |

### 4.4 Flow

| Actor | Main flow |
|---|---|
| UI | Asks the core for catalog state, the active profile and user actions. |
| Borne core | Coordinates RomM, local cache, compatibility, emulators and saves. |
| RomM | Remote source of users, ROMs, metadata and saves. |
| Local storage | Downloaded ROMs, shared configuration, shader caches and per-profile saves. |
| Emulators | Started as external processes with prepared arguments, variables and paths. |

## 5. Dedicated UI and extensibility

### 5.1 Decision

Borne has its own UI, designed for this specification: remote RomM catalog, games available but not
downloaded, downloads, profiles, save conflicts, compatibility reports. It is a native Qt 6 / QML
application, client of the Rust core's local API. ES-DE is not used, neither as a base nor as an alternative frontend.

### 5.2 Rejected alternatives

| Option | Reason |
|---|---|
| ES-DE (as is, as a companion, or forked) | Built around local files (folders, gamelist.xml): a remote catalog, profiles and downloads would require changing its C++ data model and merging every upstream release. |
| Tauri + Nuxt | Working prototype, but rendering depends on WebKitGTK (varies across distributions, fragile under gamescope); video and user stylesheets impossible through asset://. |
| Electron + Nuxt | Reliable rendering (Chromium) but heavy on memory, Chromium to keep updated in every release, VA-API off by default. |
| Custom native engine (Rust + wgpu/OpenGL, ES-DE style) | Months of engine work (text, layout, video, input, on-screen keyboard) before any Borne feature. Still possible later thanks to the local API. |
| Godot, Flutter, Slint | Limited video (Godot), weak gamepad support on Linux (Flutter), young ecosystem without a video player (Slint). |

### 5.3 UI architecture

- Small C++ launcher (QQmlApplicationEngine); everything else in QML. No business logic in the UI.
- Communication: HTTP requests to the local API, events pushed over WebSocket (progress, gamepads, sync, catalog changes).
- API version negotiation at startup; UI and core cleanly refuse an incompatible version.
- Virtualized native views (GridView, ListView): only visible items are instantiated.
- Game mode: during a session the UI hides its window, releases video and textures and stops rendering, leaving VRAM to the emulator (critical for the Switch with 8 GB).
- Automatic UI restart by the core or by Steam after a crash.

### 5.4 Look

Since v1.7 Borne has one look, "Halo", instead of interchangeable themes: several themes spread the
effort thin, and a user QML theme is code that runs with the UI's rights.

- Identity: the pictogram (a red tile with a pixel B lying down) and the BORNE lettering, in
  `ui/brand` (picto.svg, logo.svg, wordmark.svg), each usable alone. The pictogram is the app icon
  (cut-outs transparent) and marks the profile, pairing and server screens; the lettering signs the
  Settings sidebar above the version. The red #E60012 belongs to the mark only.
- Background: a video of the selected game being played, off by default since 1.11 (a calmer
  library; `prefs.calmVersion` turns it off once in older settings; Settings → Library). When the selection rests
  (0.9 s), `POST /api/v1/games/{id}/gameplay` returns a local file: ScreenScraper's gameplay capture
  (`video`, else `video-normalized`; its address is noted without credentials during the media fetch
  and downloaded on first use, credentials added only for that request, ScreenScraper hosts only),
  else RomM's trailer. Stored in `media/videos` with the trailers (pruned beyond 2 GB). Played muted,
  looping (GameVideo.qml): filling the screen when its proportions are within 18 % of the screen's,
  else shown whole (a handheld's tall or square picture, a 4:3 capture) over a blurred, darker copy of
  itself filling the rest, the same on the game page; it fades in on its first frames and stays off with trailers off (and in
  safe mode) and in menus. Until it plays, or when the game has no video (`Ambience.qml`, since
  1.14, redone in 1.19): a dark room whose only light comes from what is in front (`lightX`, `glowSource`):
  the console's photo in the Store, else the game's cover, drawn tiny and blurred until only its
  colours are left, spread wide and faint over the console's colour, crossfading when it changes;
  a vignette and a fine grain (`ui/brand/grain.png`). Tuned in Settings → Developer → Light and
  cards (`DesignTuner.qml`, `prefs.look*`); or, chosen in Settings → Library → Background (`prefs.background`), the game's
  art, sharp, drifting very slowly under scrims that darken the left side and the floor.
- Attract: after 5 s without input on the library (Settings → Library → Video in full screen: 5 s, 15 s,
  30 s, 1 min or never), once the video plays, the library (covers, header and
  hints) fades out and the filter lightens, leaving the video; any input or the stick brings
  it back at once, and that input only wakes it. On a game's page the same happens with its
  video (on by default), which then plays with its sound; X turns the sound off or on without
  waking the page (`prefs.videoMuted`), shown bottom right.
- Home (`LibraryHome.qml`, since 1.12): a console's home over the selected game's art. Every game is
  loaded once (`/api/v1/library`); what is shown is built in the UI (`Shelf.js`). On the left a glass
  rail (`HomeChrome.qml`): the profile (its initial, to change profile), Home, Store, Downloads
  (a dot while one runs), Settings, Quit Borne; left from the first game reaches it, its item's name
  shown beside it. Top right: the downloads under way, the server's state, the time.
  - Recently played: the games ready here (downloaded or played from RomM through the mount), the last
    played first (`Shelf.recents`, at most 12), then a "See all" tile. The selected cover grows
    (420 → 460 units, the others 336, OutCubic) with a ring, corners of 14 units.
    Under the row: its console and when it was played, its name in large (66 units), play time,
    genres, year.
  - Collections (down): folders of four covers: Favourites (always, empty it says how to fill it),
    Two players, then one per console with games ready here, in the consoles' order
    (`Shelf.collections`). Going down raises the page (300 units), the row dimmed above.
  - A on a game opens its page; A on "See all", a collection or a console of the Store opens a folder:
    a glass panel over the home (dimmed behind) with its name, the game selected and its count, a
    grid of large covers (about five to a line, at most 330 units high, corners of 12 units; each line
  scaled so it fills the width, `justify`, `Shelf.build` with `tileH`), the
    groups of its order when there are several, LT / RT between them, Y its order (Last played,
    Added, Name, Play time, Release date; My library and the Store keep their own, `prefs.sortHome`,
    `prefs.sortStore`), B back. The filters of earlier versions (Consoles menu X, quick filters,
    genres) and the three layouts are gone: the collections and the Store's consoles replace them.
- Store (RB, or the rail): the server's consoles with games to discover as slanted cards (skewed
  9°) in their colour, in the consoles' order (`Shelf.storeCards`); the one selected opens wide
  (150 → 640 units) on a picture of the console (the Konami code on the Store shows the selected
  one in 3D, large, turned every way: `ConsoleShow.qml`, the console in 3D (`Console3D.qml`: modelled without any logo by
  `scripts/brand/consoles.py`, `ui/consoles/<slug>/`, `ConsoleModels.js`; NES, Super Nintendo,
  Nintendo 64, GameCube, Wii, Switch, Game Boy, Game Boy Advance, Mega Drive, PlayStation,
  PlayStation 2, Dreamcast; or the player's own model of it, the data folder's `consoles/<slug>.glb`,
  `.gltf` or `.obj`), turned three-quarters and swaying, else on a picture of the console
  (ScreenScraper's system `photo`, else `illustration`; without one, three of its newest games;
  L3 goes from the model to each picture and back to the model) and its logo in white across its foot;
  a narrow card carries its logo along its length, slanted with it (its name without one). Under
  them its name, games to discover, how many are in My library, maker and year. A opens its games
  (a folder); LT / RT move it (your own order, `prefs.consoleCustom`); Y the consoles' order
  (`prefs.consoleOrder`, also in Settings → Library): most played, most games, release date, name,
  maker then release (each maker's consoles from the first to the latest), maker then name
  (`Shelf.MADE`), or your own. LB / RB switch Home and Store; B on the Store goes Home.
- The footer (`Footer.qml`): where you are (Home › Favourites › the game), then the buttons and what
  they do. Select (or the rail's Search, Ctrl+F, /) opens the search (on-screen keyboard or the
  physical keyboard; typing elsewhere does not start it, since 1.15); a result opens in its folder (All my games, or its console in the Store),
  selected.
- Game page (`GamePage.qml`, since 1.13): over the game's art and its video (the background), the
  console's logo (its name without one), where it was opened from, the game's state and download
  progress; then its name, a few lines of summary (as many as fit), the studio, release year,
  players and rating, and what to know before playing (what the console needs that this machine
  lacks, the accessory it is made for, the file's own note, the controller a game is known to
  want: the Pokémon Let's Go games refuse the Pro Controller and are shown the console in hand,
  undocked, where they play with the buttons alone (docked, a single Joy-Con is shaken to throw); New Super Mario Bros. Wii, Kirby's Return to Dream Land, Super Paper Mario,
  WarioWare: Smooth Moves the Wii Remote sideways; `controls::wanted_device`). Under them the
  buttons, left / right: Play (or Download, Play from the network, Retry…) in white with its name,
  the heart (favourites), the game's settings (also Y) and the fact sheet (i), which takes the
  summary's place: studios, series, release date, players, rating, play time, last played, modes,
  age rating, regions, languages, versions, file size, emulator, controller. A line under the
  buttons says what the one selected does. On the right the game's case in 3D (`Case3D.qml`, Qt
  Quick 3D: a mesh with rounded edges and corners, made as the console's own: a moulded case and its insert, a CD's clear case, a folded box; lit by a studio light
  probe, always whole in its area, however large the window; where Qt Quick 3D is missing,
  `Box3D.qml`, six faces placed by projected matrices): the front scan, the back scan, the spine scan (else the case's colour
  with the game's logo or name), the moulded plastic (a box: its card) on top, bottom and the
  opening side, at the front scan's proportions and the real case's thickness (`Cases.js`), a
  little turned and floating; the right
  stick (the core's `stick` events) or W A S D held turn it up to 30° more, and it comes back when
  let go. LB / RB (Q / E) turn it over to its back. The Konami code (up up down down left right
  left right B A; on a keyboard the arrows then the letters B and A, or Esc and Enter) opens it: a plastic case
  like a book, its disc or cartridge rising from the tray towards you (the disc turning slowly); a
  cardboard box's top flap, its cartridge sliding out (`Cases.media`: each console's disc or
  cartridge, its size and plastic; the core's picture of it, `physical`, else the cover as its
  label). B or the code again closes it. Once up up down down is in, the presses that go on with
  the code do nothing else on the page. Down: the screenshots (RomM's, then ScreenScraper's in-game and title screens, up to 12;
  A: in large, left / right through them). The video (RomM's trailer, else ScreenScraper's capture of
  the game being played, its original size rather than the "normalized" one) plays behind the page,
  muted; after a few seconds without a press (Settings → Library → Video in full screen), or at once
  with X, the page fades out and it plays in full screen with its sound; any press brings the page
  back. B goes back.
  The versions are chosen in the game's settings (Version and language). The trailer is RomM's
  `path_video`, a path under `/assets/romm/resources/`, downloaded by the core with the profile's
  token through `POST /api/v1/games/{id}/trailer`, cached in `media/videos` and pruned beyond 2 GB;
  when the shown version has none, another version of the same game is used. `/api/v1/games/{id}`
  adds the profile's `last_played`, `play_seconds`, the `emulator`, the `device` its console sees and
  the `device_wanted`; `/facts` adds `game_modes`, `age_ratings` and `rating` (RomM's `average_rating`).
- Selection and light: the cover, card, folder or screenshot selected casts a soft light in its
  console's colour that breathes slowly, its ring breathing with it (`FocusGlow.qml`), and a band of
  light crosses it once as it is reached (`Shine.qml`); the Store's console floats; the rail's
  item grows with a spring, and a light bar glides to the page shown. Every motion follows
  Settings → Screen and sound → Animations.
- Covers: ScreenScraper's front scan when the game has one (CD cases without their hinge), else
  RomM's cover, at its own proportions (0.55 to 1.5 on the home: Switch cases are not cut).
- Settings, Borne's and a game's, stand in a glass panel over the game's art, drawn like the home
  for a screen 1080 units high. Each setting is a line (`SettingRow.qml`): its name and a sentence on
  the left; on the right its value between arrows, with a dot per choice: left and right (or A)
  change it at once; or its buttons, or its state and a chevron for a line that opens a page. The
  line selected is light, its text dark.
- The home, its folders, the game's page and the settings are drawn for a screen 1080 units high,
  whatever the interface size (`stage` in `Main.qml`); the other screens follow the interface size.
- Border and accent (`ScreenBorder.qml`): the screen sits in a border in the colour of the console
  of the game selected (else the folder's console, the Store's card selected, the collection's console: `Cases.js`),
  with a soft glow inside and a small tab hanging from its top edge (260 × 50 units) with the
  console's logo in white, 28 units high (ScreenScraper's `logo-mono` / `logo`), its name without one; the colour
  and the logo change with a fade as the selection crosses from one console's game to another's
  (on the Store's cards, the card chosen). The tab steps aside over a game's settings. That colour is
  the accent. Keycaps are all alike (`KeyCap.qml`): light with a
  dark letter, round for A, B, X, Y, a rounded tag for LB, Start, the arrows. Rounded pills and cards.
- Type: Bricolage Grotesque for titles (static Bold and ExtraBold instances), Manrope for the rest
  (static Regular to ExtraBold instances). The scene keeps a 1080-unit height (or 1600
  units of width on narrow screens) and widens with the window, so 16:10, 21:9, 4:3 and 4K fill the screen.
- Safe mode: repeated UI crashes restart Borne with trailers and sounds off.

### 5.4.1 Game page and input

- A game opens on its own page before anything is downloaded: details, state, actions (download, play from
  the network, play, delete…), version chips (region, languages, revision; updates and DLC left
  out), summary. Choices are stored per profile. The title and the
  summary follow the interface language when ScreenScraper has them in it (else RomM's summary).
- Everything works with the gamepad or the keyboard (focus rings, row/column navigation). The mouse is
  not used: the launcher hides the pointer and drops mouse, wheel and touch events.
- Button hints, and texts that name a button (`theme.key(action)`), follow the device in use (`theme.input`): the gamepad's buttons, or the keyboard's
  keys from the first key press (Enter, Esc, T, M, F2, Q E, R C, Tab), back to the gamepad on its
  next button. The Downloads page has its own button: R3 (right stick click), Tab on the keyboard.
- Launch screen (`BootScreen.qml`, since 1.15): Borne's logo in the dark over a breathing light, a
  slim bar with a running light, and what is going on (Starting…, Opening your library…, or the
  error in red); shown at least a moment, then faded into the first screen.
- Profiles: recently played, play time and favourites (`play_stats`, per profile and game group)
  and saves and save states (`savesync.rs`, `profiles/<id>/`) belong to each profile; installed
  games, settings and emulators are shared.
- Original synthesized UI sounds; bundled OFL font.

### 5.5 Media and trailers

- Managed media: poster/cover, background (fanart), game logo, screenshots, video trailer.
- Source: RomM metadata first; otherwise ScreenScraper with the user's account.
- Local cache shared between profiles, served to the UI through the local API.
- Trailer: starts muted about 1.5 s after stopping on a game, fades in, loops, stops immediately on movement, pauses and releases when a game launches. Volume configurable per theme and per profile.
- A single video decoded at a time; no preloading while scrolling; "disable trailers" option.
- Playback through Qt Multimedia (FFmpeg backend) with VA-API hardware decoding; target cache format H.264 or VP9, 720p maximum.

### 5.6 Extensions (plugins)

| Type | Form | Rules |
|---|---|---|
| UI extensions | QML modules (screen, widget, layout) | Same versioned API and isolation as themes; never a native module compiled against Qt (breaks with each release). |
| Emulators and systems | Declarative manifests read by the core (detection, installation, arguments, paths, per-game profiles) | Versioned and validated format; adding an emulator without recompiling Borne. |
| Metadata sources, compatibility rules | Manifests or external programs talking to the local API | Run outside the core, with consent; no extension ever receives RomM tokens. |

### 5.7 Ludo

Ludo (RomM client in Python + Electron, GPL-3.0) is a reference for the RomM and Eden integration; no code
reuse is planned. Any reuse would require a GPL-3.0-compatible license (Borne is GPL-3.0-or-later).

## 6. RomM integration

### 6.1 Role of RomM

RomM remains the remote source of truth for accounts, permissions, library, metadata and synced saves.
The target is the latest stable release; Borne declares a minimum supported version and cleanly refuses
an older one. Development and tests run against RomM 5.4.1 and 5.5.2.

### 6.2 Authentication and profile pairing

- The user binds a local profile to a RomM account through RomM's device pairing flow: Borne shows a code and a QR code, the user approves it from a phone in RomM.
- Tokens are stored outside the database (`secrets/`, files 0600 in a 0700 directory); the system secret store will be used when available.
- Borne never asks for the RomM password and never stores a secret in plain text in SQLite.
- A local profile stays usable offline after a first successful pairing.
- Each Borne profile on each machine is registered as a distinct RomM device.

### 6.3 Save sync

Use RomM's official Device Sync protocol rather than a custom sync.

- Sync before launch (fetch a newer remote version) and when the game exits.
- Never sync a file still open or being written by an emulator.
- Compute hashes and keep a sync state per profile, device, game and slot.
- Automatically retry idempotent operations after a network outage.
- Show clear states: up to date, pending, offline, conflict resolved, failed, authentication expired.

### 6.4 Conflict policy

A save changed on this device and on another since they were last in step is asked about: the player
keeps one, the other is always archived (RomM's Device Sync tells which version each device has, and
refuses a copy that would overwrite another device's newer one). Save states, and RomM servers
without Device Sync, keep the newest version; the other is archived as well.

- "Newest" is determined by the RomM server timestamp and hash history, never by the local clock alone (clocks drift between devices).
- If the order cannot be established reliably, Borne keeps both versions and asks the user.
- Archives are kept per profile, game and slot, with origin device and date; configurable retention (default: 10 versions).
- A non-blocking notification reports every automatically resolved conflict.

### 6.5 Offline limits

Offline, Borne cannot guarantee that the remote account was not disabled, that permissions did not change,
or that a newer save does not exist on the server. It allows local access based on the last valid pairing,
reports the offline state and syncs on reconnection according to section 6.4.

### 6.6 Library and downloads

- Local cached catalog with stable RomM identifiers, systems, names, covers and local presence state.
- Two tabs (§5.4): *My library*, the games ready here, downloaded or played from RomM through the
  mount, and the *Store*, the others; a game moves from one to the other when it is installed or
  removed. Consoles without games are left out of Filter (`ready_count`, `rom_count` in
  `/api/v1/platforms`).
- On-demand downloads with resume, size/hash verification and error handling. A failure is
classified by the core (`downloads::error_kind`, stored as `error_kind`): disk space, server
unreachable, damaged file, damaged file on RomM, interrupted transfer or anything else; the
downloads page explains each cause in plain words and offers the action that fits (manage installed
games, retry, test the connection, retry from scratch, resume where it stopped, copy a shareable
report — `GET /api/v1/downloads/<id>/report`, no token, no personal path; `POST
/api/v1/romm/test` asks the server again).
- Downloads page (`DownloadsPanel.qml`, R3 / Tab or the rail; since 1.15 a glass page beside the
  rail, at a folder's place): the download under way at the top, the queue in its order, the paused
  and failed ones, then the finished ones (`Db::downloads`), the selection staying on its game; each with its cover,
  console, size, percent, speed and time left (measured between two refreshes) and a bar with a
  running light; per download a Pause (Resume when paused, Retry when failed) and a Cancel button
  (◀ ▶ to choose, A to press); X clears finished and cancelled ones (`DELETE /api/v1/downloads`).
  Its buttons are shown in the foot bar, like Settings' (`hints`, Settings › section).
  A paused download (`POST /api/v1/downloads/<id>/pause`, state `paused`) keeps its partial files and
  resumes with a Range request (`POST …/resume`, or Download again from its page); cancelling one that
  is not running removes them.
- Archives and safe extraction: paths validated against path traversal.
- Locally installed game: no needless re-download; detection of missing or modified files.
- Switch updates and DLC handled as content attached to the base game.
- Local deletion is separate from remote deletion in RomM; clear confirmation, never any confusion between the two.
- Versions of the same game (regions, languages, revisions) are grouped into one library entry, keyed by the
  metadata id RomM matched (RomM's own "sibling" identity) or by the file name without tags. The version shown
  is the profile's choice, then an installed one, then the best match for the UI language. An update, a
  DLC or a patch that RomM stores as a game of its own (a Switch "[v131072]", a DLC title ID) is grouped
  with it but never launched by default, nor offered as a version (`extra` in the version rows).
- The game page offers the playable versions (regions, languages, revision); the one chosen is
  launched. The console's system language is set in the emulator before each game
  (`library::play_language`, `gamesettings::language_apply`): the language chosen for the game in
  its settings if the version has it, else the interface's when the version has it or lists none
  (European releases carry several), else the version's first. Applied to RetroArch
  (`user_language`), Dolphin (GameCube, command line), Eden and Citron (`language_index`),
  Ryubing (`system_language`), RPCS3 (`System: Language`) and shadPS4 (`consoleLanguage`).

### 6.7 Playing from the network (Borne virtual mount)

Instead of downloading, a game can be *linked*: it appears, alone, in `<data>/mount/<platform>/<rom_id>/`, a
read-only FUSE filesystem owned by the user (no root, no NFS export). Only linked games are exposed; the rest
of the catalog never is. Files are read from RomM on demand with Range requests and the active profile's
token, so RomM's per-account permissions apply, through a bounded cache of 4 MiB blocks (default 20 GB,
least recently read evicted first). Unlinking removes the game and its cached blocks. A setting chooses the
default action of a game page (download or network). Linux only (FUSE); macOS builds report it unavailable.
Offline, linked games are unavailable unless their blocks are cached.

## 7. Profiles and data separation

### 7.1 Model

Hybrid model for several people and devices: each Borne profile is a local profile bound to a RomM account.
The RomM account provides identity and remote scope; the local profile provides offline continuity.

| Data | Sharing | Rule |
|---|---|---|
| Library / metadata | Shared | Common catalog, RomM permissions respected. |
| Downloaded ROMs | Shared | A single local game cache. |
| Emulators and BIOS | Shared | Common installs; BIOS/firmware/keys provided by the user. |
| System configuration | Shared | Common defaults, documented per-game overrides. |
| Media (posters, trailers) | Shared | Common cache, manual purge. |
| Themes and extensions | Shared | Installed once; theme chosen per profile. |
| Shader caches | Shared | Non-personal technical data; kept across sessions and updates. |
| Battery saves / memory cards / Switch saves | Per profile | Separate paths; no leak between profiles. |
| Save states | Per profile | Strict separation; warn about portability across emulator versions. |
| Local history / conflict archives | Per profile | Minimal necessary data. |
| RomM tokens | Per profile | Isolated secrets; independent revocation and re-pairing. |

### 7.2 Switching profiles

- Profiles are switched from the home screen, never while a game is running.
- If a game is running, Borne asks for a clean exit or cancels the switch.
- Before switching, finish writing saves, then sync if the network is available.
- Activate the next profile and mount its isolated save paths; an emulator must never write into the previous profile's directory.

### 7.3 Local layout

`~/.local/share/borne/` with `state.db`, `library/` (shared ROMs), `media/` (shared covers and trailers),
`secrets/`, `themes/`, `shaders/` (shared caches), `profiles/<id>/saves/`, `profiles/<id>/states/`,
`profiles/<id>/archive/` and `config/`. Paths follow XDG and are exposed to Flatpak emulators through
`flatpak override --filesystem`, limited to these folders.

## 8. Centralized emulator management

> Implemented: `core/src/emulators.json` lists the programs (official source per system, command
> line) and, per console, the emulators offered (RetroArch cores or standalone programs; the first
> is the default). The user picks one per console (`POST /api/v1/consoles/<slug>/emulator`);
> `core/src/emuinstall.rs` downloads it into `emulators/<id>/<version>/` (GitHub release assets
> checked against their published SHA-256, RetroArch from the libretro buildbot with cores one by
> one, Dolphin's macOS image from its download page, Flathub on Linux where that is the only
> source; RetroArch from the newest stable version whose folder holds this system's build), unpacks .zip/.7z/.tar.xz/.dmg (never taking a shared library, such as Azahar's
> libretro build, for the program: one installed that way is installed again), extracts AppImages once (no FUSE), replaces the old
> version only when the new one is complete, and checks for updates every 6 hours (installed when
> no game runs; Settings → Updates → Install and update by themselves). *Play* installs what is missing then
> starts the game; a game waiting for its emulator while another one is installed for the library
> is told so, and its own emulator is installed next, even when that other installation fails. RetroArch runs with Borne's own `--config` (fullscreen, no menu, no on-screen
> messages, no hotkeys, profile saves and states, Borne's cores and BIOS folders); Dolphin with
> its own user folder per profile (`-u`). Sessions: one at a time, own process group, output in
> `reports/emulator.log`, `session` events. An emulator killed by a signal it raised (abort,
> memory fault) is said to have crashed, with what to do (Eden/Citron on a Mac: choose Ryubing;
> Cemu: its log, in the diagnostic report with the other emulators' own logs). Ryujinx is started
> once without a game when it has no Config.json yet, so Borne can write the pad into it. A RetroArch
> core missing on the buildbot leaves the others installed; an installation that panics or stays
> silent for ten minutes no longer blocks the others; Ryubing is looked for on its Forgejo
> (several repositories), then its former GitLab; a failed installation names its
> emulator and can be put away (`POST /api/v1/emulators/task/dismiss`); a game waiting for its
> emulator is started or told even when another installation failed. The update state carries a
> `seq` so an older answer never brings "Checking…" back. Sources also include Forgejo (Eden) and GitLab
> (Ryubing) releases. Switch: Eden, Citron Neo, Ryubing; PS3: RPCS3; PS4: shadPS4; Xbox 360: Xenia
> Canary (Linux only); Xbox One: no usable emulator exists, the console is listed as unsupported.

### 8.1 Hybrid strategy

| Emulator | Systems | Integration rules |
|---|---|---|
| RetroArch | NES, MD (V1); GB, GBA (V1.x) | Started with an isolated configuration (Borne's own `--config` + per-profile `--appendconfig` forcing the saves/states folders). Pinned core versions; a core update is an explicit action with a warning about save states. Menu and hotkeys aligned with Borne's mapping. Changes made in the RetroArch menu must not overwrite Borne's configuration. |
| Dolphin | GameCube (V1); Wii (V1.x) | Per-profile user directory (`-u`) or redirected memory cards / GCI; shared configuration read-only. |
| PCSX2 | PS2 (V1) | Per-profile memory cards; shared user-provided BIOS. |
| Eden (Yuzu family) | Switch (V1) | See section 9. Common Eden/Citron adapter. |
| Flycast, RPCS3 | Dreamcast, PS3 | Outside V1. |

### 8.2 Required functions

- Detect installed emulators, their versions, paths, installation methods and capabilities.
- Install, or offer to install, a missing component with the supported method (Flatpak first).
- Configure ROM, BIOS, firmware, key, controller and save paths.
- Manage per-system profiles and per-game overrides without overwriting the user's settings.
- Check for updates, show the changes and allow postponing or refusing an update.
- Keep the previous version or a rollback procedure when the installation method allows it.
- Start emulators as separate processes, collect their exit code and detect abnormal exits.

### 8.3 Semi-automatic maintenance

| Action | Expected behavior |
|---|---|
| Detection | Automatic at startup and on demand. |
| Missing install | Automatic through Flatpak when available; otherwise a wizard with precise instructions. Switch: user-provided binary. |
| Standard configuration | Automatic and reversible. |
| Update | Automatic detection, installation after approval. |
| Specific version | Ability to pin a version (`flatpak update --commit`, AppImage kept). |
| Failure | Never overwrite the existing configuration; provide logs and rollback. |

### 8.4 Multi-distribution

Do not assume Flatpak, AppImage or a package manager is present everywhere. Adapter system: Flatpak
(preferred), AppImage, native packages, manual installation. Borne detects the real capabilities and
explains the limits. It never runs privileged commands silently.

### 8.5 ChimeraOS and Steam integration

- Borne is added to Steam as a non-Steam game and runs under gamescope (core/src/steam.rs):
  - ChimeraOS: `~/.local/share/chimera/shortcuts/borne.yaml` (name, command, Borne's grid, poster,
    hero, logo and icon from `resources/steam`); Chimera adds it to every Steam account when the
    Steam session starts. Written by install.sh and kept up to date at each start of Borne (it
    follows the program when it moves), unless removed from Settings → Help → Steam.
  - Elsewhere: Borne's entry in each account's `userdata/<id>/config/shortcuts.vdf` (binary VDF:
    the other entries kept, the previous file kept as `shortcuts.vdf.borne-backup`; id CRC-32 of
    program and name with the top bit set) and its artwork in `config/grid`. Only while Steam is
    closed, as Steam rewrites the file when it quits: `borne --add-to-steam` (install.sh runs it)
    or Settings → Help → Add to Steam. The Overview suggests it while Borne is not in Steam.
- Emulators already on the computer are used: the program the user chose, then those on the PATH
  (`binaries` in emulators.json), then the user's own AppImages in ~/Applications (EmuDeck),
  ~/AppImages, ~/.local/bin, ~/Emulation/tools or ~/bin, by file name (the newest), then a
  Flatpak Borne installs; else Borne installs its own (AppImages extracted once, no FUSE needed).
- Emulators are started as child processes of Borne and inherit Borne's Steam Input layout.
- Pads: on Linux the emulators see the pads as the kernel gives them (`SDL_JOYSTICK_HIDAPI=0`), as
  Borne does, so the pad Borne set up (its SDL GUID) is the one they find — a Switch Pro or
  DualSense pad otherwise gets another GUID from SDL's own drivers. Started from Steam, the pads
  Steam hides from games (`SDL_GAMECONTROLLER_IGNORE_DEVICES`) are left out of the players and
  Steam's virtual pad stands for the one in the player's hands. RetroArch gets a profile per
  connected pad (udev, from SDL_GameControllerDB) next to those it ships, in Borne's own
  autoconfig folder. Each game's pads are written in the log ("pads").
- First start: the RomM server is looked for on the local network (`GET /api/v1/server/discover`:
  the /24 of this computer, ports 8080, 80 and 8443, RomM's heartbeat; a few seconds) and filled in.
  The first sync of an empty library shows "Preparing your library" (games, then covers) until the
  covers are in (A shows it at once; two minutes at most); covers fade in when they arrive.
- In the library, B (Backspace) goes back to "Who's playing?"; the profile pill at the top says so.
  Profile names start with a capital (on creation, renaming, and once for older profiles).
- Started from Steam, the pads Steam hides are not heard by Borne either (each press would count
  twice); a Nintendo pad heard directly is read by its letters in Borne (A on the right confirms).
  In games, a Nintendo pad behind Steam's virtual pad (laid out by letters) gets its face buttons
  put back in place. RetroArch plays one player per pad in hands (`input_max_users`, each player's
  `joypad_index` among every pad), so one pad is never two players.
- The left stick also moves as the D-pad in RetroArch for consoles whose pads had no stick, unless
  chosen otherwise; DuckStation's analog pad moves the D-pad with the stick in digital mode.
- The quit question on Linux: the paused game's windows are unmapped (X11, found by _NET_WM_PID or
  X-Resource) so that Borne's question is seen even under gamescope, and mapped back to resume.
- A game is over only when its whole process group is (a launcher that hands the game to another
  process and leaves does not end it), so two games never run together.
- While a game runs, no interface sound and no video of Borne plays.
- Interface language: Settings → Language (As the system, Français, English), switched at once
  (the launcher reloads the translation), read by the launcher at start (`ui/language`).
- Zips the built-in reader refuses are extracted with the system's tools (bsdtar, unzip, 7z); a
  zip whose end is missing on RomM is reported as such.
- After the full-screen video's time, the games come back and the video goes on, dimmed.
- A "raw gamepad" Steam Input layout is provided and recommended, so Borne and the emulators handle mapping.
- Gyro, separate Joy-Con and Wiimote are tested specifically under Steam Input.
- Returning to the UI is guaranteed when the emulator exits, including after a crash.

## 9. Nintendo Switch

### 9.1 Context

Switch emulation is unstable legally and project-wise: several emulators were discontinued or targeted by
takedown requests. Only a few forks of the Yuzu line (Eden, Citron) are actively developed at the time of
writing. Borne must therefore stay independent of any specific project or distribution source.

### 9.2 Rules

- No hard-coded Switch emulator download source; the user provides the binary (AppImage or local Flatpak), Borne detects its version and capabilities.
- A "Yuzu family" adapter shared by Eden and Citron (`keys/`, `nand/`, `load/`, `sdmc/`, `shader/` tree).
- Keys (`prod.keys`, `title.keys`) and firmware come from the user's console; Borne checks their presence and consistency, never provides or syncs them.
- Per-profile saves: a separate `nand/user/save` folder per Borne profile, mounted at launch.
- Shader caches shared between profiles, kept across emulator updates.
- Mods (`load/<titleid>/`) managed per game, toggleable, without touching global settings.

### 9.3 Reference profile: Zelda Tears of the Kingdom

| Setting | Proposed default |
|---|---|
| Graphics API | Vulkan (RADV) |
| Resolution | 1x (native) by default; 2x offered when performance allows |
| ASTC textures | GPU decoding + recompression enabled (limits use of the 8 GB of VRAM) |
| GPU accuracy | Normal |
| Shader cache | Persistent, shared |
| Mods (60 fps, dynamic resolution) | Off by default, opt-in per game profile |

Acceptance criterion: the game starts from Borne with a gamepad and plays at a stable 30 fps during regular
exploration on the reference hardware once the shader cache is built, with per-profile saves synced
through RomM. These values are starting points to validate in stage 4.

### 9.4 Specific pre-launch checks

- Keys present and readable; installed firmware version compatible with the emulator version.
- Game version and installed updates.
- Available VRAM versus the chosen profile (warning, not a block).
- Compatible gamepad and Pro Controller mapping applied.

## 10. Compatibility engine and launch policy

### 10.1 Goal

The compatibility engine helps the user understand whether the technical requirements seem met. It never
blocks a launch just because a game was not tested or a community database rates it as uncertain.

### 10.2 Status levels

| Status | Meaning | UI action |
|---|---|---|
| Requirements met | Known, verifiable items are present. | Normal launch; remind that this does not guarantee the result. |
| Documented compatibility | A profile or known report exists for this game / emulator. | Show the profile's source, version and date. |
| Unverified | Not enough evidence; no automatic block. | Neutral warning, launch button available. |
| Known issue | A limitation or required peripheral is identified. | Detailed warning + ways to fix + launch anyway. |
| Missing requirement | Required BIOS, firmware, keys, file, peripheral or version is missing. | Explain what is missing; allow launching anyway if technically possible. |
| Technically impossible | Missing binary, unreadable file, incompatible architecture. | Explain why; offer a fix. |

### 10.3 Pre-launch checks

- Emulator present, executable, known version and compatible architecture.
- Game files present, readable, extraction finished.
- Required BIOS/firmware/keys: presence and, when possible, expected hash, without distributing the content.
- Expected peripherals and consistent mapping.
- Per-game configuration valid and compatible with the emulator version.
- Known minimum resources: CPU, GPU, VRAM, RAM, graphics API, drivers.
- Newer remote save fetched or conflict handled (section 6.4).
- A game played from the network: its first bytes read through the mount within 30 s, else a clear
  error instead of an emulator opened on a missing file. The main file of a multi-file game is the
  game itself before an update, a DLC or a patch (Switch title IDs, version tags, names).

### 10.3.1 Passage to the game and back

- A launch screen appears as soon as Play is pressed: the game's art blurred behind, its logo or
  name, "Starting <emulator>…", and how to quit; under the emulator it stays, plain (no GPU effect);
  after the game, "Back to Borne" and what happened to the save, then the library fades in.
- Quitting: Select and Start together (within 0.7 s) on any pad, read by the core itself so it
  works whatever the emulator and the interface do. The game pauses (its process group stopped)
  and Borne comes to the front to ask: Keep playing (chosen first, also B) or Quit the game; the
  chord again quits at once; with no answer in 30 s the game goes on. On macOS the emulator is
  brought back to the front after. Escape does the same on the keyboard (Escape again: the game
  goes on), for every emulator, which never sees the key: on Linux the core grabs it on the X
  server while a game runs (core/src/quitkey.rs; emulators are started as X11 clients, Xwayland on
  a Wayland desktop), on macOS the interface registers it as a hot key (ui/launcher/main.cpp).
- After the game, the session's end is told at once and the save is sent to RomM after it (a
  "saves" event gives the outcome), so another game can be chosen straight away; a game started
  meanwhile waits for that save before taking its own.
- PS Vita: a zip holding a store .pkg is installed with its license (a zRIF found in a text
  file of the zip: `--pkg … --zrif …`), then started as an installed game (`-r <ID>`); without
  a zRIF the player is told what to put on RomM. Vita3K's Discord presence (which crashes it on
  quitting) is turned off in its config.yml, and its log is in the diagnostic report.
- PS Vita: a zip of a dumped game (any zip but a .pkg's) is extracted once at its first launch, with the system's tools when the zip has no readable central directory (the zip then kept) (in the background, the
  game starting once done; Vita3K's own zip reader fails on large zip64 files), the zip removed
  and the folder given from then on.
- PS Vita: a .vpk or .zip is kept as downloaded (never deleted and downloaded again) and given to
  Vita3K as it is when the game is at the zip's root; a zip with the game in a folder (NoNpDrm's
  app/<TITLE ID>/) is extracted once next to it at the first launch, and that folder given. A .7z
  or .rar is extracted; a game dumped as files is given as its folder (the one holding
  sce_sys/param.sfo). Any other archive found compressed in the library is downloaded again once
  at most, then given as it is.
- The emulator's output, and its own log files (`logs` in emulators.json, inside its data folder;
  a folder stands for its newest file), are watched every 250 ms for 90 s for lines that mean the
  game did not start (`fails`): the emulator is then closed and the line shown, instead of leaving
  the player on an error window that needs a mouse.
- Each console of the library gets its chosen emulator (and RetroArch core) installed after each
  sync, before its first game: one at a time, never during a game; a failed installation is tried
  again an hour later.
- No emulator window asks anything: first-run wizards (PCSX2, DuckStation, with their settings
  version so the file is kept), RPCS3's welcome window and update check, quit confirmations are
  turned off; the BIOS is chosen for PCSX2 and DuckStation; Dolphin gets a Wii Remote with its
  Nunchuk on the pad (the pointer on a stick: `gamesettings::wii_pointer`) besides the GameCube pad.
- Pads: Eden and Citron bind the pad's raw controls, taken from SDL_GameControllerDB (bundled) for
  the connected pad; Azahar reads it through SDL's game-controller layer; RPCS3 gets every control
  in its own names. With no pad chosen for a game, the pad last used in Borne is given to it.
- Local multiplayer: every connected pad gets a player (up to eight on the Switch, four elsewhere:
  `controls::max_players`) in Dolphin (GameCube pads and Wii Remotes), PCSX2, DuckStation, Eden,
  Citron, Ryujinx and RPCS3; player 1 has the game's controls. The Switch's slots past the players
  are disconnected before each game (Eden and Citron's `player_N_connected`, Ryujinx's list), so a
  pad of an earlier game never stays a player.
- A pad plugged in during a RetroArch game joins it: the player places left (up to the console's
  players) wait for the pads RetroArch numbers next, after those connected at the start (pads
  connected but left out on "Who's playing?" stay out). The standalone emulators bind each player
  to a pad known at the start: when the pads changed since (their GUIDs, compared when the Guide
  menu opens), the Guide menu offers to start the game again with the pads connected now (after
  saving in the game); the game then starts as from Play. The multitap is decided at the start
  (three pads or more).
- "Who's playing?" (WhoPlays.qml): Play on a game made for several, with two pads or more connected,
  first asks who plays. The pad that pressed Play is player 1; each other pad presses A to take the
  next place (B to leave it); Start, or A again on player 1's pad, starts the game. The pads' places
  go with the start (POST …/play {players}): only those pads play, in that order
  (`controls::choose_players`, read by `players_placed` for that game). The pad events carry their
  place in the pads' list for this (`place`).
- Multitap: with three pads or more and a game made for more than two (its player count, IGDB's
  multiplayer modes: `controls::multitap`), the console's multitap is plugged in: Snes9x's Super
  Multitap in port 2 (`input_libretro_device_p2 = 257`, five players; bsnes the same), Genesis Plus GX's Team
  Player in port 1 (1793), or EA's 4 Way Play on both ports for a game by Electronic Arts (1281),
  SwanStation's multitap in port 1, PicoDrive's `picodrive_input1` ("team player" or "4way play")
  and Beetle PSX's `beetle_psx(_hw)_enable_multitap_port1` (core options, in an option file of
  their own written for the game: `global_core_options`, `core_options_path`), PCSX2's
  `MultitapPort1` and DuckStation's `Port1Only`, whose players 1 to 4 are then pads 1A to 1D
  (sections Pad1, Pad3, Pad4, Pad5: both emulators' ConvertPadToPortAndSlot). The device numbers
  come from each core's sources. PCSX2's and DuckStation's pad sections no player has are set to
  no controller. The pad chosen for a game is remembered by name and GUID, found again wherever it is
  plugged. Pads are numbered the way each emulator counts them (SDL's list for PCSX2/DuckStation,
  per kind for the others).
- shadPS4 gets the game's controls in its input file (default and each game's).
- PS Vita: Vita3K installs a .vpk and starts it (SDL frontend, fullscreen), then starts it by title
  ID; its firmware and fonts (PSVUPDAT.PUP, PSP2UPDAT.PUP) are installed by Vita3K once.
- macOS has no virtual mount: playing from the network downloads a temporary copy; past the cache
  size the least recently played copies are removed (never the one in play).
- Emulator lines that are only warnings never stop a game (Azahar's "Shared Font file missing.
  Loading open source replacement" stopped Pokémon X a few seconds in). Cemu starts in a window, on Vulkan,
  on macOS (a settings.xml without `<Graphic><api>` left it on OpenGL, which macOS does not run) (fullscreen while shaders compile crashes it, cemu-project/Cemu#658). Each emulator's
  output from its last run is kept (`reports/emulator-<id>.log`) for the diagnostic report.
- On macOS Azahar is started through `open -W -n -a Azahar.app --args …` (run directly, it
  opens a warning window only a mouse can close); its processes are signalled by their bundle
  for pausing and quitting.
- A .cia is installed into Azahar once (`azahar -i`), then its installed program is started. An
  encrypted .3ds/.cci/.cxi (no NoCrypto flag in its NCCH header) is refused before the launch:
  Azahar plays decrypted dumps only.
- A .rar is extracted by the system's bsdtar, unrar or 7z. Emulator installations check the
  free space first. Release lists are asked with their ETag (cached), not to spend GitHub's hourly
  limit, and the copy kept is used when that limit is reached.
- Error statuses of the API are never 409 or 410: Qt's XMLHttpRequest turns them into a network
  error without text, shown as "core unreachable".
- A game stored as a zip or 7z on RomM is extracted on download (arcade sets excepted, read zipped
  by their emulators). It cannot be played from the network: linking it, or playing it, downloads
  it instead, and Play starts it once it is ready.
- A game waiting for its file or its emulator (download, installation) is remembered alone: the
  last game the player pressed Play on. Pressing Play on another game, a game starting, or three
  hours forget it, so that no game starts by itself later or instead of another. When it cannot
  start (a game is running), a `play_failed` event says so; it is never sent as a session's end,
  which would take the interface out of game mode while a game runs. The launch screen shows the
  game that actually runs (by its id).
- Before the first game of a console whose games need what this computer lacks (touch screen,
  Wii Remote, motion sensors, Joy-Con; not power), `POST /games/<id>/play` answers
  `{running: false, needs, console}` and the interface asks "Play anyway" / "Not now"; Play anyway
  sends `{anyway: true}`, remembered per console (`consoles.needs_seen`).
- Lines of one's own (`gamesettings/ownlines.rs`, developer mode, never changed from a child
  profile): `emuown.<group|@all>.<program>`, a list of "File [Section] key = value". The file is
  one of a fixed list per emulator, never a path; a line holds no line break; folders, memory
  cards, accounts and RetroArch's command interfaces are refused (`kept`), when typed and again
  when read. Written last before the start; what they replaced is noted beside the file
  (`<file>.borne-own.json`) and put back before the next start, and before the emulator is opened.
  RetroArch's go in an appended configuration, over the changes made in its menu.
- Developer mode (`devmode.rs`, since 1.17; `dev.on`, off by default, Settings → Help): adds a
  Developer section. Open starts an emulator with no game on its own interface, in Borne's setup for
  the active profile (its XDG folders, Dolphin's `-u`, Xenia's content root, BIOS and keys of the
  library's consoles), as a session Borne steps aside for (`tool`: no save sync, play time or
  stand-in). Before that its configuration files (ini, cfg, json, yml, toml, xml… under 1 MB, not
  in save, cache, NAND or firmware folders) are copied to `dev-backups/<profile>/<program>/<time>`
  (five kept); Undo my changes (`POST /dev/undo/<program>`) copies the last one back. Borne patches
  only its own keys before each game, so other changes stay. RetroArch opens on its menu with a
  copy of a game's configuration (`retroarch-dev.cfg`); on closing, the keys changed there (not
  Borne's folders, logs or how it is opened) join `retroarch-user.cfg`, given with
  `--appendconfig` before each game. Arguments per emulator (`dev.args.<program>`, split as a shell
  does) go before the game. Emulators of one's own (`dev.custom`: name, program, arguments with
  `{rom}`, else the game last, consoles) are offered after Borne's for their consoles and games
  (`!own-N`); removed, the consoles and games on them go back to Borne's choice. All of it applies
  only while the mode is on.
- Games made for an accessory (`equipment.rs`, `equipment.json`, since 1.16): rules per console
  match the game's name squeezed to letters and digits (`has`, `start`, `end`, `is`, `except`; the
  first rule wins). Each need is `made_for` (playable on a pad: guitar, turntable, buzzers, bongos),
  `required` (Balance Board, Wii motion and MotionPlus, Joy-Con motion, PlayStation Move,
  microphone) or `unsupported` (the emulator cannot give it: PlayStation VR, Kinect, Ring-Con,
  Labo, cameras, Rocksmith). Found here: guitars and turntables by USB id or a name saying so,
  motion pads and Wii Remotes for motion, a sound card that records for a microphone; a Balance
  Board or a Move talks to the emulator directly and is never seen. When missing, the game's page
  says so first, and Play asks once per game (`equipment.seen`, game groups), together with the
  console's needs; Play anyway is remembered, so a wrong match costs one question. Settings →
  Consoles → Questions before playing → Ask again forgets both (`POST /api/v1/needs/forget`).
- Dolphin binds a pad by its name, and its SDL may name it otherwise than Borne (the system's name,
  SDL's own for a known pad, "Steam Virtual Gamepad" under Steam): every binding names each
  possible name (`` `SDL/0/A:Button S` | `SDL/0/B:Button S` ``). Dolphin hears the pad in the
  background too (`[Input] BackgroundInput`), so a focus taken elsewhere never leaves it deaf.
- Switch packages compressed with nsz (.nsz, whose NCAs are .ncz files no emulator reads) are
  unpacked to the .nsp they were made from: after the download (state "extracting"), and at the
  first launch of a game downloaded earlier or played from RomM (in the background, the game
  starting once done; packages played from RomM are unpacked into `cache/nsp/`). Each .ncz gives
  back its NCA byte for byte: its first 0x4000 bytes, then the zstd data (one stream or NCZBLOCK
  blocks) with each section encrypted again (AES-128-CTR, its own key and counter).
- Switch packages (.nsp, .nsz) are read (PFS0, the ticket's title ID): an update or a DLC given as
  the game is replaced by the base game beside it, or refused with what is missing. "Missing a
  program-type NCA" on a base game means keys and firmware older than the game.
- Wii U disc images (.wud, .wux): the disc key beside them (.key) is added to Cemu's keys.txt.
- A Switch game plays with its update and DLC: the base game starts (a version chosen that is an
  update or a DLC gives way to the group's base game), and the folders holding its updates and DLC
  (its own folder and those below it, RomM's update/ and dlc/, and the updates and DLC RomM keeps
  as games of their own in its group, linked through the virtual mount or downloaded) are given to
  the emulator, which reads them without installing them: Eden's external content folders
  (`[UI] Paths\external_content_dirs\N\path`), Ryubing's `autoload_dirs`.
- Dolphin writes the pads it finds in its log (`Config/Logger.ini`: ControllerInterface, to a
  file); the next game binds a lone player's pad under those names too ("Added device: SDL/0/…").
- The diagnostic report holds the pads (names, system names, ids, GUIDs), the machine's hardware,
  the last game's emulator output and the emulators' own logs of the last two days.
- An update's files are dated at their extraction (`tar -m`): the archives give every file one
  fixed date, and Qt's compiled-QML cache, checked by date, kept running the previous interface
  over a new core. The launcher also drops that cache (`qmlcache`) whenever the interface's files
  change (a hash of their names and contents, `ui/qmlStamp`).
- Sync: before reading every game, the core asks RomM for its number of games and its last
  changed one, and compares them (with the consoles and their counts) with the last full sync's:
  unchanged, the catalog is kept as it is (`sync.fingerprint.<server>`); "Sync now" and a refresh
  of the images read everything again. The first-import screen shows only for a catalog without
  any game (`status.games`).
- Update checks: a minute at most, whole answer included; checking again while a check or a
  download runs says the current state; the check or download frees its lock however it ends.
  "Up to date" names the version and the time of the check.
- Flatpak emulators: started with `flatpak run --die-with-parent` (killing `flatpak run` alone
  leaves its sandbox, and its game, running), any sandbox of the same application left from
  before ended first (`flatpak kill`), the session kept while a sandbox of it runs (`flatpak ps`),
  and ended with it on quit.
- Under Steam, emulators are told to show Steam's virtual pad
  (`SDL_GAMECONTROLLER_ALLOW_STEAM_VIRTUAL_GAMEPAD=1`): SDL shows it only when it can read
  Steam's note about it (`SteamVirtualGamepadInfo`, a file in /tmp), which a Flatpak's sandbox
  cannot; the note is also copied where the sandbox reads it.
- Saturn: with the BIOS of one region only, it is also given under the other region's name (Beetle
  Saturn refuses a game without its region's BIOS).
- Library navigation: the left stick counts as released only below 0.35 once past 0.6, so a stick
  resting near the threshold sends no stream of moves.
- Before a Switch game starts, its package is read with the player's prod.keys
  (`switchcheck.rs`): each NCA header decrypted (header_key, AES-128-XTS, Nintendo's big-endian
  sector tweak) gives its kind (program, meta, control, data…), title ID and master key. The game
  is refused with the cause the emulator would only call "missing a Program-type NCA": keys that
  read none of it (a wrong header_key), keys older than the game (its master key above the
  newest in prod.keys), or a package holding an update, a DLC or no program. What was read is
  written to the log and the diagnostic report.
- Diagnostic report, Switch: each Switch emulator's keys (present, newest master key), title keys
  and firmware files, and each Switch game on this device or on the network with its files and
  what each package holds (PFS0 header: files, tickets, base game, update or DLC).
- Closed by the system (Steam's "Exit game": SIGTERM, SIGINT, SIGHUP), the core closes the
  interface (two seconds, then stopped), the running game and the virtual mount (two seconds at
  most), and quits; an interface ended by such a signal is never started again as after a crash.
- Controls on three levels, each taking the one above until changed: every game (Settings →
  Controllers), a console (its page in Settings → Consoles), a game (its settings); keys
  `controls.game.<group>.<key>` with the groups `@all`, `@console:<slug>` and the game's.
  Settings: player 1's controller (games only), the layout (as on the controller, or A↔B and X↔Y
  swapped), the left stick as the D-pad, and which pad button does each of the console's buttons.
  Each button is set for a game and for a console; for every game, in developer mode only (`dev.on`). There each of the console's own buttons (GameCube A, B, X, Y, Z…, PlayStation ✕ ○ □
  △…, named in `ui/components/Controls.js`) shows the pad button doing it, named as printed on
  the player's pad (Xbox, PlayStation, Nintendo); "Press to change" waits for the next pad
  button pressed (`POST /api/v1/controls/capture`, a "capture" event by the button's place, ten
  seconds), and the two pad buttons concerned trade what they do (`{button, pad}`), the level's
  buttons first written out as they are. `{key: "map.*"}` gives a level's buttons back to the
  level above, `{key: "*"}` everything.
- The Wii's pointer (`controls::POINTER`, a console's level or a game's, for a Wii Remote that
  points): `pointer` `right` (default) or `left` (the Nunchuk's stick is the other one),
  `pointer.move` `stay` (default: `IR/Relative Input`, a dead zone against drift, `IR/Recenter` on
  the stick's click) or `follow`, `pointer.reach` `normal` or `wide` (`IR/Total Yaw`, `Total
  Pitch`). `IR/Calibration` is one radius (95): Dolphin's default takes the stick's travel for a
  square, and a round one stopped at 71 % of the way to the corners.
- The controller the console sees (`controls::devices`, key `device`, a console's level or a
  game's, never every game's): Switch `pro` (default), `dual` (Joy-Con pair), `handheld`; Wii
  `nunchuk` (default), `remote` (alone), `sideways`, `classic`; Wii U
  `gamepad` (default), `pro`. A game without its own takes the one it is known to want
  (`wanted_device`), else its console's. Written by `gamesettings::controllers_as` for player 1 (Dolphin: for every player):
  Eden / Citron `player_0_type` 0 / 1 / 4, in hand the same controls on `player_8_` (the handheld
  slot) connected, else `player_8_connected = false`; Ryujinx `controller_type` ProController /
  JoyconPair / Handheld, in hand at `player_index` Handheld (Player1 left free); Dolphin
  `WiimoteNew.ini` `Extension` Nunchuk / None / Classic and `Options/Sideways Wiimote` (sideways:
  2 on the bottom button, 1 on the left, A on the right, B on the top; Classic: its a, b, x, y by
  position, ZL / ZR on the triggers, L / R on the shoulders, both sticks); Cemu player 1 as a Wii U
  GamePad or Pro Controller. The game's settings show, beside the controller, what each of the
  console's buttons is on the player's pad (`Devices.mapping`, the face buttons by position, the
  layout and each button's own choice included).
- Per-game controls, for every emulator Borne sets up: player 1's controller, A/B and X/Y swapped,
  what each pad button acts as, and (RetroArch) the left stick as the D-pad. RetroArch gets the
  game's remap file (`profiles/<id>/remaps/<core library>/<game>.rmp`); Dolphin, PCSX2,
  DuckStation, Eden, Citron, Ryujinx, RPCS3 and Azahar get their controller settings rewritten
  before each game, by the pad buttons' positions (Nintendo consoles: their A on the right).
  Xenia and shadPS4 read the pad by themselves. The standalone melonDS is no longer offered (it
  needs a manual mapping); the melonDS DS core plays DS games.
- Cemu (Wii U): `-f -g <game>`; its `settings.xml` written without first-run prompts (update
  check, Vulkan warning, graphic packs download, macOS notice off; fullscreen) and with the game's
  console language; a `controllerProfiles/controller<n>.xml` per player, the pad named by its SDL3
  GUID (gilrs' GUID with the CRC-16 of the device name in bytes 2-3). The user's `keys.txt` goes into
  Cemu's data folder; it is accepted in Cemu's own format (one 32-digit key a line, `# comment`
  after it) as well as `name = key`. Formats: .wua, .wud, .wux, .rpx.
- Saturn BIOS files are also copied under the names the Beetle Saturn core looks for (recognised
  by md5): `sega_101.bin` (Japan), `mpr-17933.bin` (US/Europe).
- Failures read from the emulator's output are named: Azahar's fatal errors and missing system
  archives or shared fonts (3DS games that need the console's system files), Eden's missing
  program NCA (an update or DLC given instead of the base game) and missing firmware.

### 10.4 Special cases

| Case | Expected checks |
|---|---|
| Zelda TotK | Keys, firmware, game version, ASTC profile, VRAM, shader cache. |
| Pokémon Let's Go | Shown the handheld console, run undocked (`controls::wanted_device`; emulators/launch.rs forces docked off with the handheld). |
| Guitar Hero | Guitar found by USB id or name (`hardware.rs`); otherwise asked once before playing (`equipment.rs`). |
| Wii | Detect a Wiimote or emulated configuration; check pointer/motion. |
| PS3 | Warn about high requirements, firmware and the title's compatibility status. |

Mandatory rule: every warning offers "Launch anyway" when execution is still technically possible. This is
available to every profile; the user then accepts the risk of malfunction.

### 10.5 Transparent results

Each report states what was actually checked, what is inferred, what is unknown, the emulator version, and
the date and source of a compatibility profile. Never show "100% compatible" based only on met requirements.

## 11. Offline mode and cache

### 11.1 Full offline mode for local content

- Games already downloaded stay visible and launchable.
- Cached metadata and covers stay browsable.
- Already-paired local profiles stay selectable; local saves stay accessible.
- Sync operations are queued and resume on reconnection.
- A new RomM account cannot be validated without access to the server.

### 11.2 Cache management

On-demand downloads, local storage and manual deletion by default. Minimum states: "available on RomM",
"downloading", "available locally", "verification required", "file missing/corrupted". Local deletion
never deletes the game on the server.

### 11.3 Download robustness

- Interrupted downloads resume; temporary file, then atomic rename after validation.
- Safe extraction and estimated disk space (Switch games often exceed 15 GB).
- Duplicate prevention and detection of orphaned local files.
- Explicit manual cleanup; any future automatic deletion will be opt-in.

### 11.4 Updating Borne

- Settings → Updates shows the installed version and build, the channel (Stable: releases tagged `vX.Y.Z`;
  Development: the `dev` pre-release rebuilt on every change of `main`) and automatic checks (startup, then
  every 6 hours; never an automatic install).
- Releases (`.github/workflows/release.yml`): every change of `main` replaces the `dev` pre-release; a
  `vX.Y.Z` tag (matching `core/Cargo.toml`) publishes a stable release. Each holds, per platform, the full
  archive, the package split in parts, `latest.json` (version, build number, notes; per platform the full
  archive and the parts: URL / size / SHA-256, and each part's `tree`), `SHA256SUMS` and release notes
  (changes since the previous tag, install steps, the weight of each part). Builds are ordered by their CI
  build number. The Linux archive installs with `./Borne/install.sh` (to `~/.local/opt/Borne`, with a menu
  entry and `~/.local/bin/borne`; `--uninstall` removes the program, the data stays).
- Parts: `core` (the programs and everything else at the package's root), `ui` (`ui/`, `resources/`;
  macOS `Contents/Resources/ui` and `…/resources`) and `runtime` (Qt: `lib/`, `plugins/`, `qml/`; macOS
  `Contents/Frameworks`, `PlugIns`, `Resources/qml`). A part's `tree` is the SHA-256 over its files sorted
  by path, one line each with the content's SHA-256 and the executable bit, or a link's target
  (`update::tree_hashes`, the same in `scripts/release/parts.py`; CI checks they agree, and
  `borne --part-hashes <package>` prints them).
- Installing: the installed package is hashed; only the parts whose hash differs are downloaded (SHA-256
  checked) and laid over a copy of the installed package next to it (each part's old files removed first);
  every part of the copy must then match the manifest, else the full archive is used instead. A usual
  update is the programs and the interface: about 5 MB instead of 70 MB on Linux. On confirmation, an
  atomic swap of the package folder (the previous one kept as `.borne-previous`, restored if the swap fails)
  and a restart on the new core. Nothing is installed while a game runs. Locally built, Flatpak and
  read-only installs report why they cannot update.

## 12. Security, integrity and data protection

- RomM tokens protected, never in logs, URLs or plain-text configuration files.
- Minimal permissions on profile files and saves; strict separation between profiles.
- Archive paths and file names validated.
- Emulator Flatpak permissions limited to the Borne folders they need.
- No untrusted script run without consent; no silent root command.
- Sensitive operations logged without exposing secrets.
- Saves preserved on conflict, sync error or abrupt exit.
- Export of the local configuration, excluding protected content.

### 12.1 Rights and content

Borne manages and launches content provided by the user. It does not distribute games, BIOS, firmware,
keys or Switch emulators. Users remain responsible for their content and applicable law. The licenses of
emulators and any reused code (Qt, Ludo) are reviewed individually.

## 13. Linux compatibility and distribution

### 13.1 Portability goal

Borne targets every Linux distribution able to meet the documented dependencies, without claiming untested
universal compatibility. ChimeraOS on the reference hardware is the first validated target.

### 13.2 Minimum validation matrix

| Axis | Cases to test |
|---|---|
| Distributions | ChimeraOS (reference), SteamOS (Steam Deck), a Debian/Ubuntu base, Fedora, Arch. |
| Session | Steam / gamescope session, Wayland and X11; full screen and return to the UI. |
| GPU | AMD (reference: RX 6650 XT), Intel and NVIDIA, with detected drivers. |
| Installation | Flatpak, AppImage, native packages depending on the distribution. |
| Gamepads | Bluetooth and USB: Switch Pro, Xbox, PlayStation; Joy-Con; through Steam Input and outside Steam. |
| Storage | Local SSD, secondary volumes, paths with spaces. |
| Network | RomM connection, network loss during download, resume and offline mode. |

### 13.3 Immutable gaming distributions

ChimeraOS and SteamOS have a read-only system and atomic updates: no classic package manager. Flatpak and
AppImage are the only installation methods to assume; every dependency must be bundled.

## 14. Local data model and interfaces

### 14.1 Minimum local entities

| Entity | Indicative fields / role |
|---|---|
| Profile | Local id, name, RomM user, pairing state, last access, offline settings. |
| Device | RomM device id, name, registration date. |
| SecretRef | Reference to the stored secret; never a plain-text token value in the database. |
| Game | RomM ROM id, system, name, metadata, local path, hash, state, attached content (updates/DLC). |
| DownloadTask | Game, source, progress, temporary file, status, error. |
| Emulator | Identifier, family, path, version, installation source, pinned version, capabilities. |
| EmulatorProfile | System/game, emulator, core, settings, active mods, schema version. |
| CompatibilityReport | Game, emulator, machine, requirements, status, source, date, version. |
| SaveSyncState | Profile, game, slot, local/remote hash, server timestamp, origin device. |
| SaveArchive | Profile, game, slot, archived version, device, date, reason (conflict, replacement). |
| OperationLog | Type, date, result, technical message with secrets removed. |

### 14.2 Local API

The local contract exposes at least: system state, profiles, catalog, downloads, progress, local presence,
requirement report, emulator choice, launch/stop, sync, save archives, logs and settings. Long actions
return a task identifier and publish progress events. The same API is used by the UI and the CLI.
`core/src/api.rs` documents the current routes.

### 14.3 Observability

- Structured logs with debug/info/warning/error levels.
- Export of a diagnostics report with secrets removed.
- Correlation identifier from the UI to the service and the emulator.
- History of versions and configuration changes.

## 15. Non-functional requirements and acceptance criteria

| ID | Requirement / acceptance criterion |
|---|---|
| NFR-01 | No keyboard needed for everyday operations: choose a profile, browse, download, launch, go back. |
| NFR-02 | A network loss does not make games already present and known local profiles unusable. |
| NFR-03 | An interruption during a download never leaves a partially valid final file. |
| NFR-04 | No save of one profile is visible to or used by another profile, for every emulator. |
| NFR-05 | No save conflict overwrites a version without archiving it. |
| NFR-06 | Launching anyway is always possible if the executable and the game can technically run. |
| NFR-07 | Compatibility messages distinguish verified, unknown, warning and technical block. |
| NFR-08 | Emulator updates never overwrite user overrides without a backup. |
| NFR-09 | The UI stays usable at a common TV resolution, from a couch. |
| NFR-10 | RomM secrets appear neither in plain text in SQLite nor in logs. |
| NFR-11 | Uninstalling Borne never deletes ROMs/saves without explicit consent. |
| NFR-12 | Every distribution / version declared supported has a reproducible test result. |
| NFR-13 | Automatic conflict resolution relies on the server timestamp and hashes, never on the local clock alone. |
| NFR-14 | Shader caches survive emulator and Borne updates. |
| NFR-15 | RetroArch never writes a save outside the active profile's folders, even after its configuration is changed from its menu. |
| NFR-16 | The UI holds 60 fps while browsing a 2,000-game library on the reference hardware, under gamescope. |
| NFR-17 | An emulator exit or crash always returns to the Borne UI, without keyboard intervention. |
| NFR-18 | A 720p H.264 trailer is decoded by the GPU on the reference hardware without dropping navigation below 60 fps. |
| NFR-19 | The background and accent follow the focus within 600 ms without dropping frames. |

### 15.1 Acceptance test scenarios

- Pair two RomM accounts and create two local profiles.
- Download a game from each profile and confirm the ROM is physically shared.
- Create a save with profile A; check profile B does not use it.
- Launch the game offline with profile A; create a save; reconnect RomM and check the sync.
- Change the same save on two devices; check the newest wins and the other is archived and restorable.
- Deliberately shift one device's clock; check conflict resolution stays correct.
- Disconnect the network during a download; check it resumes without corruption.
- Launch a game without a compatibility profile; check the warning and the option to launch anyway.
- Simulate a missing BIOS or Switch keys; check the diagnosis and the absence of a false "compatible" status.
- Connect Switch Pro, Xbox and PlayStation controllers over USB then Bluetooth, in the Steam session; check detection and mapping.
- Update an emulator; check configurations and shader cache are kept, and rollback works.
- Kill the emulator; check the return to the UI and save consistency.
- Zelda TotK: launch with two profiles, play, quit; check separate saves, RomM sync, shader cache reuse and the performance criterion (section 9.3).
- Themes and trailers: browse 2,000 games with trailers on, switch theme with the gamepad; check smoothness, GPU decoding and fallback to the default theme with a broken theme.
- Cross-device: NES save created in Borne, continued in EmulatorJS (RomM), changed, then fetched back in Borne.

## 16. Delivery plan

| Stage | Deliverables | Exit criterion | Status |
|---|---|---|---|
| 0 — Audit & prototypes | Rust core + QML UI prototype (grid, trailer, themes, game mode); RomM API audit; licenses. | Prototype validated; RomM version, local API format and theme API v1 decided. | Done |
| 1 — Foundation + RomM | Rust service, SQLite, XDG paths, local API, pairing, accounts, devices, catalog, covers, downloads with resume and verification, UI (grid, detailed view, menus, themes), English/French UI, Linux and macOS builds. | A RomM game can be downloaded, verified and seen locally; end-to-end tests against a real RomM. | Done |
| 2 — Profiles & saves | Multi-person profiles, save isolation, Device Sync, conflict policy and archives. | Offline, shifted-clock and conflict tests pass without loss. | Done |
| 3 — RetroArch | Isolated config, pinned cores, NES/MD launch, Steam non-Steam integration. | Complete NES/MD flow, including an EmulatorJS round trip. | Done; to validate on the reference hardware |
| 4 — Dolphin, PCSX2, Switch | Adapters, per-profile memory cards, Flatpak installation; Yuzu-family adapter, keys/firmware, per-profile saves, shaders, mods, TotK profile. | Complete GC/PS2 flow; TotK scenario validated on the reference hardware. | Done (also PS1, DS, PS3, PS4, Xbox 360); to validate on the reference hardware |
| 5 — Compatibility, peripherals, distribution | Rules engine, reports, per-game profiles, gamepads; Flatpak/AppImage packaging, autostart, CLI, documentation. | Warned launch, launch anyway and diagnostics verified; couch/gamepad acceptance and Linux matrix published. | Done: rules engine and reports, per-game profiles, releases with an installer and updates by parts, Flatpak and AppImage; couch acceptance and the Linux matrix to complete on real machines |

### 16.1 Main risks

| Risk | Impact | Mitigation |
|---|---|---|
| A Switch emulator is discontinued or taken down | Critical | Yuzu-family adapter (Eden/Citron), user-provided binary, no hard-coded source. |
| Multi-device save conflicts | Critical | Official Device Sync, server timestamps, systematic archives, failure tests. |
| Steam Input interferes with mapping | High | "Raw gamepad" layout, dedicated tests. |
| Qt Multimedia VA-API video decoding | High | Pinned and tested Qt version, dedicated test, option to disable trailers. |
| Unstable or malicious QML themes / extensions | High | Versioned API, isolated loading, safe mode, warning at install. |
| VRAM used by the UI during a game | High | Game mode (hidden window, released resources), measured in the diagnostics. |
| RetroArch writes outside the profile folders | High | Isolated config, per-profile appendconfig, NFR-15. |
| RomM protocol changes | High | Versioned adapter, declared minimum version. |
| Linux heterogeneity | High | Packaging adapters and a real compatibility matrix. |
| Not enough VRAM for TotK at high resolution | Medium | ASTC recompression, 1x resolution by default, VRAM check. |
| Special peripherals | Medium | Input profiles and documented hardware tests. |

## 17. Decision log

| Topic | Decision | Status |
|---|---|---|
| Name | Borne (working name "GameHub" until v1.3) | Decided |
| Platform | Multi-distribution Linux; ChimeraOS as reference; macOS (Apple Silicon); Windows (x86_64), portable archive | Decided |
| Purpose | Personal use first | Decided |
| Local core | Rust | Decided |
| UI | Dedicated Qt 6 / QML application, separate process; ES-DE dropped | Decided |
| Core ↔ UI link | Versioned local HTTP + WebSocket API | Decided |
| Extensions | UI in QML; emulators and sources on the core side (manifests) | Decided |
| Themes | theme.json + Theme.qml (+ optional components), versioned API, isolation, safe mode | Decided |
| Trailers | Muted background video, local cache, GPU decoding | Decided |
| UI languages | English source, French translation; follows the system language | Decided |
| Ludo | Reference only, no code reuse planned | Decided |
| V1 systems | NES, MD, GameCube, PS2, Switch (TotK) | Decided |
| Emulators | Isolated RetroArch (8/16-bit) + Dolphin, PCSX2, Eden | Decided |
| Installation | Flatpak first; user binary for Switch | Decided |
| Session | Non-Steam game in the ChimeraOS Steam session | Decided |
| RomM | Latest stable release + Device Sync; developed against 5.4.1 | Decided |
| Profiles | Several people, several devices | Decided |
| Conflicts | Newest wins (server timestamp) + archive | Decided |
| Devices | Another PC, Steam Deck, Android, EmulatorJS | Decided |
| Separated data | Per-profile saves/states; shared library, emulators, shaders | Decided |
| Launch anyway | Available to everyone if technically possible | Decided |
| License | GPL-3.0-or-later | Decided |

## 18. Sources and technical references

Versions change: revalidate at the start of each stage and pin the versions actually tested.

- [S1] Qt 6 — doc.qt.io. Qt Quick / QML, Qt Multimedia (FFmpeg backend), Qt Linguist, LGPL licensing.
- [S2] RomM — docs.romm.app. API, users, saves, Device Sync protocol.
- [S3] Ludo — github.com/rommapp/ludo. RomM client (Python + Electron, GPL-3.0): library, downloads, save/state sync, RetroArch and Eden launching.
- [S4] RetroDECK — github.com/RetroDECK/RetroDECK. Reference for Flatpak emulator integration (GPL-3.0).
- [S5] ChimeraOS — chimeraos.org. Immutable gaming distribution, Steam session.
- [S6] State of Switch emulation (specialized press, 2026): discontinuations and takedown requests, Eden and Citron active. Secondary sources to revalidate.
- [S7] Pegasus Frontend — pegasus-frontend.org. Qt/QML launcher with QML themes, reference for theme architecture.

## 19. Cases, art and languages

- Each console's games have a case profile (ui/components/Cases.js): material (cardboard, keep case,
  jewel case, clamshell), plastic color and real outer size in millimetres. Cases keep their
  proportions (PlayStation square, GameCube tall, Super Nintendo wide, or upright when its cover
  is), and every case of a console has the same size: its shape is the one its front scans show
  (media::case_ratios, `case_ar` in `/platforms`: the median of the console's scans, or two shapes
  when it was sold in two kinds of case, a Japanese Saturn jewel case and an American long box, a
  Super Nintendo box wide or upright; a game takes the closer one). A front picture (scan, or RomM's
  cover when there is none) still more than 3 % off that shape (regional editions: N64, Super
  Nintendo; a cover of another shape) gives its case its own proportions, the longest side kept, so
  the print is never stretched nor cut; a picture of absurd proportions (under 0.45 or over 2.2) is
  fitted whole in the console's shape, over the game's tone. A case's thickness follows its spine
  scan's proportions (between 7.5 % and 50 % of its height: a thinner spine is widened a little to
  stay readable), else its kind's, at least 9 % of its height (Cases.depth). Every print covers its
  face edge to edge, up to the middle of the rounded edges (CaseMesh), with textures clamped to
  their edges: no edge colour bleeds into the opposite edge, none is smeared over the curve. A
  bench (synthetic scans with a coloured band on each edge, every console, faced and turned)
  checked that no print is cut, stretched or smeared.
  None is drawn with its longest side under 94 % of the tallest case (Cases.scale), and no spine
  thinner than 9 % of the case's height (Cases.MIN_SPINE), so small cases and their spines stay
  readable. The ink outline is thin (1.5 to 3 units, 6 % of the spine) so it never makes a case look
  thicker. The core cuts a jewel case's hinge out of PlayStation front scans
  (media::cut_hinge: the insert is square, so a scan more than 4 % wider than tall holds a hinge
  about as wide as the excess; the hinge's grey ridges are lighter than the insert's flat black
  "PlayStation" band, so the cut goes where the columns have come down to that black, then 4.5 %
  further so no ridge is left, stopping 1.5 % before the band's logo, at most 20 %; without such a
  band, the excess), once at startup for fronts already stored (`hinge_cut3`; fronts cut with the
  earlier 2.5 % lose 2 % more, `hinge_more1`). Spine scans lose their edges on the long sides
  (media::trim_spine_sides: pale margins, columns of one pale colour from end to end, at most 8 % a
  side, then 5 % a side where a sliver of the front or back panel is often caught; once for stored
  ones, `spine_trim2`), so the print reaches the spine's edges with nothing beside it;   stored; Saturn, Mega-CD and Dreamcast covers are kept whole (their own band on the left), and
  those an earlier version cut are fetched again. Corners and edges are rounded (5.5 mm on plastic,
  3.5 on card, at most a third of the spine). A white margin is trimmed from a scan only when it runs all
  round it: a white case's own band on top (Wii, 3DS) stays; fronts of those consoles stored before
  are fetched again once. Top and bottom take the console's signature colour. The gloss has no
  rim on the edges (seen side-on, it drew a light line along the spines). The back is plain, in the
  spine's colour like the top and bottom: the case never turns far enough to show it, and the back
  scan's own edges, seen on the curve beside the spines, drew a light line there. Spines missing from ScreenScraper are cut from its unfolded case texture (not for CD jewel cases, whose back insert folds into a spine on each side: their spine shows the title), their
  two folds found by edge detection around the place the front's proportions give.
- Select opens Sort and filter (order, genre) directly; everything else lives in Settings. Settings
  stand on a plain background (no game art); the open section is marked by a fill and a bar in the
  accent colour. Sections, each with a sentence under its title and its rows under group titles
  and notes (skipped by the focus):
  - Overview: what needs attention, worked out by the interface from the settings it already has
    (a console without a usable emulator or missing a required system file, a failed emulator
    installation, RomM offline or a failed sync, a Borne update; a ScreenScraper account as a
    suggestion), then the main choices at a glance. Each line opens its section (A); the section
    list shows the count in red.
  - Library: the covers' layout, the consoles' order, the clock, the videos (behind the library,
    full screen after a while and its length, on the game page).
  - Controllers (see below), with links to the consoles whose games can be shown another controller.
  - Language: Borne's language, which also picks the version and the language games start in.
  - Consoles: the library's consoles, each with its emulator, version and whether its system
    files are there ("Ready" or "To fix"). A opens the console's own page, B comes back to the
    list: its emulator (a choice only when there are several) and that program's state; the
    emulator's options for every game it runs (`GET`/`POST /api/v1/emulators/<program>/options`,
    stored as `emuopt.@all.<program>.<key>`; the other consoles using it are named); the console's
    picture over the one for all games; its system files.
  - Updates: Borne's version (and, in developer mode or on the dev channel, its channel), then
    the emulators: install and update by themselves, the programs used by the consoles (and for
    which), and in developer mode the others on this computer.
  - Games and saves: installation, network cache, saves, and the picture for every game.
  - Controllers: those connected, and for every game the face buttons, the left stick and each
    button (`GET`/`POST /api/v1/controls`, stored as `controls.game.@all.<key>`; the pad stays a
    per-game choice).
  - Screen and sound (size, animations, interface sounds), RomM & images (server,
    sync, profile, ScreenScraper), Updates, Help.
  A setting with many choices shows them under its title and explanation, on several lines if need
  be. Lines of the overview pointing at a console (`go:console:<slug>`) open its page.
  A game's own values (its page → Game settings) come first, then the console's (picture) or the
  emulator's and the controllers' for every game, then Borne's defaults.
- Settings → Library, Language, Screen and sound (Qt preferences, `prefs` in Main.qml): Videos — video behind the library on/off
  (`bgVideo`), video in full screen after 5 s / 15 s / 30 s / 1 min / never (`attractDelay`), its length
  1 / 3 / 10 min or no limit (`attractRest`), videos on the game page (`pageVideo`); Look — interface
  size 100 / 115 / 130 / 145 %, 130 % by default to be read from a sofa (`uiScale`: the 1080-unit scene
  scaled, never below 1360 units wide; older settings at 100 % are moved to 130 % once, `scaleVersion`;
  on the shorter scene the logo of the profile screen and the settings' version step aside, the
  shelf, its cases and the settings' section list shrink to keep clear of the hints, and a console
  tab only partly in view is dimmed), animations
  normal or reduced (`motion`: Theme durations and the attract fades × 0.4), clock shown or hidden; Sounds — interface
  sounds, volume low / medium / high. The buttons shown follow the last device used (`prompts`,
  no longer a setting) and the full-screen video lasts 3 min (`attractRest`, no longer a setting).
  The former single `trailers` switch is copied once to both video switches.
- Game page: Play (or Download / Play from the network), the favourite, and Game settings: a page
  over the game page (`GameSettingsPage.qml`), laid out like Settings. Nothing closes by itself: a
  choice applies and stays on screen, B goes back from the rows to the sections, then to the game.
  On the right, what the section changes (for the controller: the map of the buttons, and why the
  game takes another controller when it does). Sections: Version and language (the version
  launched, `POST …/prefs {version}`, and the game's language when it has several), Controller (the
  controller the game sees when its console has a choice, then player 1, the layout, the stick and
  each button; shown even for an emulator that reads the pad itself), Emulator (the game's own, `GET`/`POST /api/v1/games/<id>/emulator`, setting
  `emu_for_game.<group_key>`, used at launch over the console's; and that emulator's options for this
  game), Picture (each display value, or as for its console), Cheats (on / off each, all off, a
  .pnach for PS2), Cover and video (box region, search
  ScreenScraper by name, video sound), Storage (delete, remove from the mount, forget).
- Emulator options of one game (`gamesettings::EMU_OPTIONS`, setting
  `emuopt.<group_key>.<program>.<key>`, `GET`/`POST /api/v1/games/<id>/emuoptions`, "default"
  removes one): RetroArch rewind and run-ahead (1–2 frames); Dolphin widescreen hack and CPU
  overclock (150 / 200 %); PCSX2 widescreen patches and software renderer; DuckStation widescreen
  hack, PGXP and texture filtering; Eden / Citron / Ryubing docked or handheld; RPCS3 write colour
  buffers; melonDS DS or DSi, OpenGL renderer and JIT; Xenia full
  version of Arcade games and vertical sync (given as flags); shadPS4 PS4 Pro mode and trophy
  notifications. Written before every game of that program, defaults included, so one game's choice
  never reaches another.
- Console names: RomM's carry the maker ("Sega Game Gear", "Sony PlayStation"); Borne drops Sega,
  Sony, Microsoft, SNK and NEC where the console is known by its own name, and says Mega Drive,
  Mega-CD, 32X, Master System, Dreamcast (`library::console_name`). Nintendo's names are kept.
About and screenshots side by side on the game page, credits on one line.
- Game Boy and Game Boy Color share one tab (library::JOINED: `/platforms` lists them as one,
  `/library?platform=gb` returns both).
- Attract: after a minute alone on screen the video pauses (on its frame) and the games come back,
  until another game is selected.
- Case top and bottom: the spine scan's dominant colour (media::dominant_color: 16-level bins,
  the fullest averaged; `spine_color` in library entries), else the console's signature colour.
- System files: a file in place and valid (a known dump where dumps are known) shows only Remove.
- Order "by name" (library::shelf_order): the first four letters of the title in the interface
  language (articles and accents set aside), then the exact release date (day, month, year: RomM's
  first release date, the earliest of the game's versions; a game known only by its year stands on
  1 January, games without a date last), then the whole title; "Final Fantasy VII" (31-01-1997)
  stands before "Final Fantasy Tactics" (20-06-1997) and "Final Fantasy IX" (13-07-2000).
- Versions RomM matched differently (one by IGDB, another by ScreenScraper, another not at all),
  the discs of one game, and versions ScreenScraper knows as one game are joined after each sync
  and each ScreenScraper run (library::merge_groups): one entry per game. Logos and printed art
  come only from the user's RomM scans.
- Game media (core/src/media.rs): after each sync the core fetches, for every game, the case scans
  (front `box2d`, spine `box2d_side`, back `box2d_back`), the cartridge or disc (`physical`) and the
  logo, 4 at a time, into `media/art/sets`. One coherent set per game: the case faces come from the
  version with the most of them. Each image is cleaned once (white or transparent scan margins
  trimmed, at most 6% per side; a spine stored lying down stood up; size capped) and its pixel size
  is stored, so boxes are shaped before images load. A changed source in RomM is fetched again.
  Settings → Server → Game media shows, per console, what is on disk and what RomM lacks;
  *Fetch again* forgets the files and fetches them anew (`POST /api/v1/media/refresh`;
  `GET /api/v1/media/report`).
- Cases are rebuilt from ScreenScraper's case elements (through RomM or Borne's own access): the front scan (`box2d`) is the
  front and sets the width, the spine scan (`box2d_side`) is printed on the spine and sets the
  thickness (stood up if stored lying down), the back scan (`box2d_back`) is the back. The console's
  real case size fills in what is missing.
- `GET /api/v1/games/{id}/art/{front|side|back|fanart|logo|physical|title|backdrop}`: ScreenScraper media
  stored by RomM (`ss_metadata.*_path`), from any version of the game, fetched once with the profile's
  token and cached in `media/art`. Library entries and the game page list the kinds available
  (`art_kinds`) so the UI asks only for those.
- Game settings `languages`: the languages found across the game's versions, each with the version
  launched for it (the region that natively speaks it first, then installed, then the usual score).
  Choosing one stores both the version and the language.

## 20. ScreenScraper (Borne's own access)

- Settings → RomM & images: the user's ScreenScraper account (user name and password, checked with
  `ssuserInfos.php`, kept in a 0600 file, never logged). Borne's developer credentials are compiled
  in (see "External services").
- After each sync, and on demand, the core asks `jeuInfos.php` for each game not asked yet: by
  ScreenScraper's game id when RomM has it, else by console, file name, size and hashes. One request
  at a time; quota and refusals (403 credentials, 429/430 quota, 401/423 closed) stop the run with a
  clear message.
- Kept: `box-2D` (front), `box-2D-side` (spine), `box-2D-back` (back), `support-2D` (cartridge or
  disc), `wheel-hd` / `wheel` (logo), `fanart`, in the version's region first (Europe → eu, France →
  fr then eu, then wor, us, ss, jp). No spine scan: the spine is cut from `box-texture` (back | spine |
  front) using the front's proportions. ScreenScraper's images take precedence over RomM's copies.
- A cover takes the exact proportions of its image (scan, else RomM's cover), so nothing is cropped.

## 21. External services

Borne talks to RomM, to ScreenScraper (Borne's own access, optional) and to GitHub (its own
updates), and to nothing else. Earlier sources (LaunchBox Games Database, Wikidata / Wikipedia) were
removed; their caches are dropped when the database is opened.

### 21.1 ScreenScraper developer credentials

ScreenScraper requires the software's developer credentials with every request. They are repository
secrets (`SCREENSCRAPER_DEV_ID`, `SCREENSCRAPER_DEV_PASSWORD`), passed to the build as
`BORNE_SS_DEV_ID` / `BORNE_SS_DEV_PASSWORD` and compiled in by `core/build.rs` masked with a key drawn
for each build: never in the repository, not readable as strings in the binary, masked in CI logs,
never logged by Borne, never returned by the API (only `developer_access: true/false`), and stripped
from stored media URLs. Errors from the network never carry the request URL. A build without them
says so in Settings; development builds can set the same variables in the environment.

