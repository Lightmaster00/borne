# Saves

Each profile has its own saves, kept on this computer **and** on your RomM server, under that profile's
account. Two profiles never share one.

## When they travel

- **Before a game**, Borne asks RomM for a newer save and takes it. The one it replaces is archived here.
- **After a game**, yours is sent. If RomM is out of reach, it waits and leaves later.
- **If Borne is closed with a game open**, it sends the save before quitting, or at its next start.

Save inside the game, as on the real console, before you quit.

## Which save do you keep?

When the same game was played on two devices without either knowing of the other, or when RomM holds a
save this device has never seen, Borne does not choose for you. It shows both, with their device and date.
The one you do not keep is archived, not deleted.

## Two kinds of saves

| | What it is | Between devices |
|---|---|---|
| **The game's save** | What the game writes: memory card, cartridge, save folder | Works on another device, with the same emulator |
| **A save state** | The exact instant, made by "Save here" or when quitting a RetroArch game | Only with the same emulator core; may stop working when the emulator changes |

Do not rely on save states alone for a long game.

## The first time on a new device

Most consoles take their save from RomM at once. For **Ryujinx (Ryubing)** and **Xbox 360**, the game must have
saved once on the new device first; Borne then asks which save to keep.

A **Wii U** game in a `.wud` or `.wux` file does not say which game it is: its saves stay on the computer that
made them. A `.wua` file or a game in a folder does.

## The same game in another edition

When you start another edition of a game (another region, other languages), Borne gives it a copy of your save, by
itself. It asks nothing:

- **Before the game**, it checks that the save is whole and can be made to fit this edition. If not, the game starts
  without a save.
- **After the game**, it looks at what became of it. If the game went on from your save, the two editions share your
  progress from then on: the one you start takes the save of the one played last. If the game wiped it, began a new
  game in its place, or was closed at once twice without saving, each edition keeps its own for good.

Borne never replaces a save when it is not sure. If you played both editions apart, began a new game on one, or went on
with a save state only, each keeps its own. A save that is replaced is kept first, and stays in **Y**, **Saves**.

Borne cannot see the game's screen: if a game says the save is broken, quit without saving. The edition it comes from
still has it.

This works for cartridge consoles, PlayStation and PlayStation 2. A PlayStation game in `.chd`, `.pbp` or another
compressed format does not say which edition it is, so it starts without the other's save. Japanese editions only share with
Japanese ones, and [ROM hacks](library.md) stay apart.

## A broken save

A crash while the game saves can break its save. Borne keeps a copy each time the game has saved: when it sees a save
cut off, it puts the last whole one back by itself, before anything goes to RomM, and says so.

To go back yourself: the game's page, **Y**, **Saves**, then **Put back**. The last ten copies are there, and one a
day for a week. The save in place is kept too, so you can change your mind.

## Where the files are

In [Borne's folder](install.md#where-things-are-kept), `profiles/<id>/` holds each profile's saves, and
`profiles/<id>/archive/` those that were replaced (in `before/`, the copies made while you play). To put an old one back, close Borne and copy it over the
current one.

## Keep a copy

Saves are sent to RomM, but a server can fail too: include RomM's folder in your own backups.
**Settings → Help → Your settings, in one file** saves Borne's settings, not your games nor your saves.

## Turn it off

**Settings → Games and saves → Saves on RomM**. Saves then stay on this computer only.
