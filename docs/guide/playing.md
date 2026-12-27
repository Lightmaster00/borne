# Playing

## What happens when you press Play

1. If RomM has a newer save, it is fetched.
2. Borne sets the emulator up for this game: screen, controllers, language, BIOS.
3. The game starts full screen.
4. When you quit, your save goes back to RomM, with your play time and screenshots.

If the emulator cannot start the game, Borne comes back and says why.

## The menu in a game

**Select + Start** together, or **Escape**, pauses any game:

- **Back to the game**
- **Save here** and **Go back to the last save here** (consoles played by RetroArch)
- **Take a screenshot** (RetroArch), added to the game's gallery on RomM
- **Put in the other disc**, for games on several discs
- **Manual**, when RomM has one
- **Quit**. Save inside the game first, as on the real console.

Pressing Select + Start again quits at once. With no answer for 30 seconds, the game goes on.

## Continue where you stopped

In the consoles played by RetroArch, quitting saves the exact spot. The game's page then offers
**Continue**, and **Play** to start from the game's own save. **Save states** lists every other one.

## Download or play from the network

Set in **Settings → Games and saves**:

- **Download** (default): the whole game is copied first. Loads fastest and works without the server.
- **Mount**: on Linux, the game is read from RomM while you play, so it starts in seconds and takes no room.
  It needs FUSE and a server that stays reachable. On macOS and Windows, Borne makes a temporary copy
  instead, and removes the oldest ones when the space you allow is full.

A game stored as `.zip` or `.7z` on RomM is always downloaded.

## Downloads

They resume after a cut and are checked against RomM. They go on when Borne is closed (not in the Flatpak) and slow down while
you play; both can be changed in **Settings → Games and saves**. **R3** opens the list from anywhere.

## Will this game run here?

Borne compares your processor, graphics card and memory with what the heavy consoles need, and says on the
game's page when it may be slow. It is a warning, never a lock.

## One game's own settings

![A game's settings](../../website/assets/shots/gamesettings.webp)

**Y** on a game's page: its version and language, controller, emulator and options, cheats, picture, cover
and storage. What you leave alone follows its console.

- **Emulator**: some consoles have several. If a game misbehaves on one, try another here. Its options are
  below: widescreen, speed, how new effects are drawn…
- **Cheats** come from public databases. For PlayStation 2, give a `.pnach` file.
- **How it runs here**: say whether it works well. It is shown on the page and in the diagnostic report.
