# Changelog

Each release's notes are also on the [releases page](https://github.com/Lightmaster00/borne/releases);
the `dev` pre-release is rebuilt on every change of `main`. What Borne does in detail is in
[`docs/SPEC.md`](docs/SPEC.md) (its change log lists every step).

## Next (in `dev`)

- The Store opens on **All games**: every console's games together, in the order you choose
- The Store's games can be filtered (X): number of players, co-op, split screen, online, genres, moods, consoles; Surprise me is in there
- A list of thousands of games opens and scrolls faster
- The AppImage can be updated by AppImageUpdate, which downloads only what changed
- Linux older than glibc 2.39: no more warning about it at each start

## 0.4.3 (2026-12-31)

- Linux: Borne starts on a system without `libxkbcommon-x11` or the other small X11 libraries a minimal install leaves out (it closed at once): the package holds its own, used only when one is missing

## 0.4.2 (2026-12-31)

### Saves

- A restored backup no longer brings back where each save stood with RomM, nor the emulators another computer had
- One save for a game, whichever of its versions is played, when they have a language in common (cartridge consoles, PlayStation, PlayStation 2): the last one written goes on in the next version started, and every save it replaces stays in **Y**, **Saves**. A version can be kept apart
- More saves are kept while you play: the last thirty, then one a day for a month, then one a month
- A save broken by a power cut while the game saved is put right before anything goes to RomM (it could be sent as it was), and the copies kept while you play are safely on the disk: one that cannot be read is passed over for the one before
- GameCube: a game's saves go to RomM and come back. Dolphin adds the disc's region to the name of its memory card, and Borne looked for it without
- Wii, Nintendo 3DS, Wii U and PS Vita: saves go to RomM and come back, as on the other consoles (a Wii U .wud or .wux excepted: it does not say which game it is)
- A save erased from this device comes back from RomM at the next start of its game, and no save is replaced when its copy cannot be kept in the archive
- A crash while a game saves no longer costs the save: Borne keeps a copy each time the game has saved, sees a save cut off and puts the last whole one back, before anything goes to RomM. The copies are on the game's page (**Y**, **Saves**)
- Quitting leaves an emulator the time to write its save state, one installed as a Flatpak included: it was ended at once
- Quitting while a game saves waits for the end of the save

### Controllers

- PlayStation and PlayStation 2 through Steam: the controller could do nothing at all in a game, when Steam gave its virtual pad another number than 0
- PlayStation games on a Switch controller: ✕ is A, ○ is B, □ is Y and △ is X. Recent emulators swapped the buttons a second time after Borne; none does any more. The answer given before to “Press the button you want for ✕” is dropped, and Borne finds the order by itself; Settings → Controllers → PlayStation buttons puts ✕ on B
- PlayStation 1 and 2: the buttons chosen in Borne are the only ones the emulator hears. A binding left from before in PCSX2 or DuckStation, or a controller profile set for the game in PCSX2, went on in their place
- Wii U and PS Vita: the buttons chosen in Borne reach the emulator, which kept its own (PS Vita: L and R included, from the emulator's second start)
- A console whose emulator does not take Borne's buttons (Nintendo DS with melonDS, Xbox 360) says so in Settings → Consoles
- GameCube: players 2 to 4 have a controller plugged in
- Wii: the pointer reaches the corners of the screen (it stopped short of them), and stays where the stick leaves it; a press on the stick brings it back to the middle. Which stick points, whether the pointer goes back to the middle by itself and how far it reaches are chosen for the console or for a game
- Wii: with several players, all hold the controller the game wants (four Wii Remotes held sideways, and not the first alone); a game without a pointer no longer keeps the one of the game before

### RomM and downloads

- RomM behind a proxy that sends http to https (Caddy, Nginx…): Borne keeps the https address, where the pairing failed before. An address typed without http:// or https:// tries both (#57)
- RomM with a certificate made at home (Caddy, one's own authority): when this computer does not know it, Borne offers to choose the authority's file (`root.crt`), found in Downloads (#57)
- A download cut (the Wi-Fi lost, the computer asleep, RomM restarted) goes on by itself from where it stopped; one whose server went silent could wait for days, deaf to Pause and Cancel, and so could a save fetched before a game
- A profile opened during a sync gets its own when that one ends
- The covers a cut connection or Borne closed too early left out are fetched at the next sync
- ScreenScraper: pictures cut short by the network or the daily quota are fetched the next time, "Stop" is heard from the start, and a favourite or a play time is kept when two versions of a game are joined

### Games and emulators

- GameCube, Wii and PlayStation 2: several processor cores, for speed. GameCube and Wii: how new effects are drawn, against stutter, and a faster disc
- Need for Speed: Most Wanted (PlayStation 2, SLES-53559) is back to English for French, German and Dutch: with the change that let them through, it could crash, even while saving
- Games on several discs whose discs are separate on RomM, or played from the network: the discs are within reach of an emulator installed as a Flatpak
- An emulator updated while a game is starting no longer loses its files under the game
- A game's page, Y: each button, the emulator's options and the picture show without developer mode; so do a console's, in Settings → Consoles
- Developer mode: lines of your own in the settings of RetroArch, Dolphin, PCSX2, DuckStation, Eden, Citron and Azahar, for all their games or for one. Borne does not write over them, and puts back what they replaced as soon as they are removed
- Speed first, on a game's page (Y, Emulator): for a game that slows down, a lower resolution and the emulator's faster settings in one choice. Off, your own settings come back
- The resolution of 3D games is chosen for the computer: twice the console's, or the console's own where the graphics card would not follow. A resolution you chose is kept

### Profiles and friends

- A child's profile can only be deleted with the parent code; restoring a backup no longer leaves it
- Leaving a child profile asks the parent code in every language, not in English only
- Playing together: an invitation is no longer shown to another profile, nor a game above a child's age; a friend request reaches the friend; the friend's game waits for a host slow to open it
- Declining a friend's invitation with B tells them; hiding a console whose games are shown goes back to the list; giving up the choice of a system file no longer asks for its path; a controller switched off no longer leaves the game's case turning

### Borne itself

- Linux: Borne starts on Ubuntu 22.04 and other systems of its age, and on those without `libatomic` or the small X11 libraries Qt needs. The AppImage passes the check of AppImage's catalog
- A full disk no longer makes Borne start again from an empty library
- The library that answers Borne's interface (`tiny_http`) is brought to 0.12.2, which closes two known flaws and several ways to stop it
- A game that crashed after a while counts as played, in the statistics and in a child's daily time; a session ended while others were being sent to RomM is no longer lost
- "Resume" on the home follows the last game even when it was already the first
- Borne's own update: a download that stalls ends with an error and can be started again, and one ready to install is no longer downloaded twice
- The diagnostic report holds the buttons PCSX2 was given
- The diagnostic report holds what the emulator said of the last three games, not only of the last one

## 0.4.1 (2026-12-24)

- "Play with a friend" shows only on the games that can be played online: for two players or more, on a console and an emulator that allow it. An invitation is refused at once when the two sides do not use the same emulator

## 0.4.0 (2026-12-24)

- PlayStation 4, PS Vita and Xbox 360 games start in the language chosen in Borne, and Saturn games with its second core too. PS Vita and Xbox 360: from the emulator's second start, once it has made its settings
- PlayStation 4: the PS4 Pro mode and the trophy messages chosen in Borne are heard again (shadPS4 changed its settings file)
- Need for Speed: Most Wanted (PlayStation 2, SLES-53559) plays in French, German and Dutch: this edition holds them but always fell back to English
- PlayStation games on a Switch controller through Steam: Borne asks once which button is ✕ (press it) and places the others; Settings → Controllers asks again
- The first game of the home opens its page like the others, instead of starting at once ("Continue" is the page's first button)
- Videos in HD (Settings → Library, off by default): a game whose video is coarse gets its trailer from YouTube, up to 1080p, the first time its page is opened. YouTube's terms do not allow downloading its videos: it is the player's choice. Needs FFmpeg on the computer
- Saves: a console set up again brings a Switch game's save back from RomM before its first start (it started without it), and a save RomM holds that this device never saw is never replaced without asking
- A game still open when Borne is closed (from Steam, or the power cut) has its save sent to RomM: before Borne quits, else in the background or at the next start
- X on a game's page always brings its video full screen: one that stopped or stands still is started again
- No more power warning on every Switch game with a processor good enough for them (Ryzen 3000, Core 8th to 10th generation)
- Signing in with a RomM name in small letters works where RomM asked for a capital
- Super Smash Bros. Ultimate's save is found (Borne could take the empty second folder the game makes)
- Saves of Switch games whose file name has no title id are sent to RomM too (read in the game with your keys)
- PlayStation 2, Wii, 3DS, Dreamcast and Saturn games start in the language chosen in Borne; the PlayStation 2 starts with the BIOS of the game's region
- One controller seen twice (itself and Steam's) is one player, not two
- A Nintendo pad behind Steam has its buttons in place whichever layout Steam uses
- Opening a game's page no longer freezes the screen nor its video, and its box no longer flickers
- Quicker answer to the controller in the interface
- Leaving a Switch game (Eden) or a 3DS game (Azahar) no longer brings up the emulator's own "are you sure?"
- Dolphin installs again on Linux: its own AppImage, from its official page (Flathub only if that page does not answer, and set up for you when it is missing)
- Neo Geo CD games: installed, started and saved like the others (the BIOS is optional but recommended)
- Boxes in 3D drawn at the screen's own pixels: sharp on a 4K screen, clean edges, a legible spine, no more grain over the cover
- No box larger than the others: a CD case or a wide Super Nintendo box takes the same room as a DVD case, on the home and on the game's page
- A game's box stands out: its own colours light up behind it
- Box scans kept larger; those already here are fetched again as you open their game's page
- Go on from another device: the game you left on one is offered to resume on the other, at the same spot, with its picture and where you left it; the games not installed here have a collection on the home
- Say where you are with a game (to play, playing, finished, dropped): on its page, a collection each on the home, shared with RomM
- Favourites shared with RomM, both ways (a profile already paired is paired once more for it)
- Download several games at once: L3 in a console of the Store, or the rest of a RomM collection from its folder; put a waiting game first
- Storage: what each game takes, when you last played it, several removed at once (Settings → Games & saves)
- Sleep or turn off the computer from Borne, at once or when the downloads are finished
- A console's picture that never arrived in the Store, or was lost, is asked for again
- A game whose file is gone from RomM is now really dimmed in the Store and explained on its page
- Downloads page: the game being downloaded is at the top, then the ones waiting, in their order
- Downloads slow down while you play, or wait for the end of the game: your choice (Settings → Games & saves)
- A download asks only for the space it takes: twice the size is no longer needed for a game that is not unpacked
- A game whose file is gone from RomM shows it before you try to download it
- Downloads go on with Borne closed, from the computer's start (Settings → Games & saves to turn it off)
- Softer, livelier light: the selection's glow fades out on every side, the room's light drifts, covers fade before the menu and the footer
- Covers look like objects: lit from above, the selected one swaying slowly under a sliding light
- 3D cases keep their cover's true colours, and a cardboard box shows its flaps
- A game without a cover gets one drawn for it, on the shelves and on its 3D case
- A warmer room: the profiles, the first start and the keyboard have their own soft light, in the colour of the profile selected
- Nothing is cut or overlaps any more: lists and grids fade out at their ends, no text shows through a panel, a long title stops before the buttons, warnings read on a white line
- Play time as people say it (17 h 30), cover or initial beside every game in the search and the statistics
- On-screen keyboard: every sign a password may need (`!`, `$`, `*`, `+`…), shown on its key, given by capitals
- Safer and clearer to use: "Cancel" comes first before deleting, a missing file's line opens on that file, a console with a Borne emulator no longer claims to have none, the buttons shown are the ones that do something, errors come in your language
- A game whose file RomM no longer finds says so, and how to get it back
- A PDF manual without a background of its own is read on white paper, no longer black on black
- The Guide menu scrolls when a game has several discs, instead of going past the screen
- A failed download tells its reason in full; only what is moving counts as in progress
- A friend request can be declined or blocked, and an error adding a friend is shown

## 0.3.0 (2026-12-22)

Play together, keep every save, and let the youngest play safely: Borne grows up for the living room.

- A Guide menu in every game (Escape, or Select + Start): back to the game, save here and go back to it, the game's manual, quit
- Up to eight controllers on Switch, the console's multitap plugged in by itself for games made for more, "Who's playing?" before a game, and a pad plugged in during a RetroArch game joins it
- Saves with RomM's Device Sync: when a save changed on two devices, Borne asks which one to keep, and the other is archived
- Child profiles: only the games rated for the child's age, and a parent code of four controller buttons
- A guided first start: the language, your server, who plays, the consoles
- RetroAchievements through RetroArch, and each game's achievements on its page, as RomM knows them
- The 3D case of a game looks like its console's: a moulded case with its printed insert, a CD's clear case, a cardboard box, with a light sliding over it as it turns
- Works with RomM 5.5: signing in with a password was refused
- On-screen keyboard: press a stick for capitals, again for small letters
- Each game's compatibility on its page, Borne's rules for known issues, and how it runs here in your own words
- Search by what a game is like: two players, online, four or more, horror, feel-good, a console
- Game manuals read on screen, save states on the game's page, a warning when this machine is too weak for a console, the download's progress live
- Windows builds, a Flatpak and an AppImage alongside the Linux archive and the macOS app
- Play time and screenshots on RomM: after each game, the time played and the screenshots taken (Take a screenshot in the Guide menu for RetroArch games) go to your RomM account
- Switch 2, PS5 and Xbox Series games played with an emulator of your own, added from the console's page in Settings
- Steam Deck: full screen on its desktop too, and back from sleep Borne reconnects, resumes the downloads the sleep cut and sends what was waiting
- A game's case modelled in 3D on its page: rounded edges, the plastic's grain and the card's fibres, studio lighting
- A game's case turned over with LB / RB to see its back
- Signed releases: every file attested by the release workflow (`gh attestation verify`), the macOS app signed and notarized and the Windows programs signed once the project's certificates are in place, and a code signing policy
- Security and reliability: dependencies audited weekly, archives and links hardened, a failing request no longer takes the API down
- Friends' identities for playing together: each profile's Ed25519 key (private seed never leaves the machine), its link and short code to compare, and a reciprocal friend list — the connection comes with the netplay lot
- Playing together over the network: each Borne is an iroh node under its friend identity — an invitation travels over QUIC (found on the DHT, direct when possible, relayed when not), and a tunnel carries the emulators' connection between the two machines so no port is ever opened; launching the games behind the tunnel comes with the netplay lot's prototype
- Netplay sessions start by themselves once an invitation is accepted: a game's page offers « Play with a friend », an invitation arrives over whatever is on screen (« X invites you to Y »), both sides check the game's file and the emulator's version, RetroArch hosts or joins through the tunnel, a game still downloading starts when it is ready, and quitting from the Guide menu closes the session on both sides — child profiles play together only with their parent's word
- Friends from the interface: your code and QR to be added by a friend, your list (accept, remove, block), adding by code or link — and the reciprocity travels over iroh itself (« I added you », « they accepted »), sent again when a request is still waiting; a child's remote play is turned on with the parent code
- Console bezels: a decorative frame around 4:3 games on a wide screen (RetroArch), in each console's colours — chosen per game or per console, off by itself on a 4:3 screen or under a CRT shader
- A configuration backup: one file with every setting, the controllers' bindings and the profiles (to pair again) — never a token; export to a USB stick or Borne's folder, import back, and a weekly copy kept on its own
- "Resume" from the home: the last game played within 30 days comes first with its save state's picture; A relaunches it where you left off (B hides the offer until the next game)
- Controllers' batteries: the level of each pad in the foot bar and on "Who's playing?", with a quiet warning under 15 % (and again under 5 %), never during a game
- Download failures explained: each one says its cause in plain words (disk full, server not answering, damaged file, interrupted transfer…) and offers the action that fits — retry, resume where it stopped, test the connection, or copy a shareable report
- Games on several discs: Borne writes their playlist (PlayStation, Sega CD, Saturn, Dreamcast, PC Engine CD, GameCube), installed or played from the network, and the Guide menu puts in another disc in RetroArch games; discs RomM keeps as separate entries are joined, the missing ones downloaded
- A random game in any folder: X picks one of its games (a console, a collection, the Store's console)
- A child profile's play time a day: counted from midnight, a pause five minutes before the end to save, then the game saved where it is (RetroArch) and closed; no game once the day's time is used
- Statistics: your year of play from the menu — time played, games, sessions and days, the most played games and the consoles, year after year
- Hack-ROMs (Pokémon Radical Red, Unbound…): games of their own beside the official one, in a library of their own that X opens from the home and the Store; tagged "(Hack)" in their file name on RomM, or made with RomM's patcher
- A game wrongly taken for a hack-ROM, or not taken for one, is put right in its settings (Version and language)
- A hack-ROM's new version goes on from the save of the one before, which keeps its own
- A game that RomM matches or that is recognised as a hack keeps its favourite, play time and settings
- Borne opens on the side of the library played last: the games or the hack-ROMs

## 0.2.0 (2026-11-24)

A new interface built for the couch, eight languages, and a launcher that is steadier from start to game.

- A new home: recently played games and collections, the game in a glass window, its case in 3D turned with the stick and its video in full screen
- The Store by console, as slanted cards lit from above; choose each console's picture (X), its order and its own folder
- One loading ring from launch to library, and a library that stays usable while a large sync runs
- Search reaches every match, across every console, from a single search page
- Eight interface languages: English, French, Spanish, Italian, German, Portuguese, Japanese and Simplified Chinese
- Fewer, clearer settings; the technical ones (every emulator option, a console's own picture and controls, each controller button) wait in developer mode
- Developer mode: open an emulator on its own interface, give it extra arguments, add emulators of your own
- Updates in one place: Borne and its emulators, with visible progress when an emulator updates
- Controls on three levels (every game, a console, a game), buttons set by pressing them; games made for an accessory are told before playing
- Switch: Eden and Ryubing stand in for each other; .nsz unpacked; updates and DLC; the player's keys checked first
- PS Vita with Vita3K, Wii U with Cemu, Saturn and 3DS fixes, Flatpak emulators closed with the game
- Safe mode no longer turns videos and sounds off for good; many fixes from testing on ChimeraOS and macOS

## 0.1.0 (2026-11-16)

The first stable release of Borne: a controller-driven launcher for your RomM library, on Linux
(ChimeraOS, SteamOS, any desktop) and macOS.

- Profiles ("Who's playing?") bound to RomM accounts, paired from the phone without a keyboard
- Your library offline too: consoles, favourites, recently played, genres, search, play time
- Download a game or play it straight from the network; archives extracted, multi-disc games handled
- The right emulator installed, updated and configured for each console: RetroArch, PCSX2, DuckStation, Dolphin, melonDS, Azahar, RPCS3, shadPS4, Vita3K, Eden, Citron, Ryubing
- Settings per console: its emulator, that emulator's options for all its games, picture and system files (BIOS from RomM, a file or a link); a game can have its own
- Controllers set up in every emulator, several players, buttons for every game or one game
- Escape or Select + Start: Borne asks before quitting a game, whatever the emulator
- Saves kept on RomM for each profile, taken before a game and sent after it
- Cheats from public databases (libretro, DeadSkullzJr's DS list, Dolphin, switch-cheats-db)
- Case scans, cartridges and logos from ScreenScraper; titles and summaries in the interface's language
- Added to Steam by itself, with its artwork (ChimeraOS through Chimera); uses the emulators already on your computer, AppImages in ~/Applications included
- Updates signed and downloaded by parts: a usual update weighs a few MB
- English and French interface
