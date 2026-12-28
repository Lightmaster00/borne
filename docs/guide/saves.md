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

## One save for a game, whichever version you play

When a game is on RomM in several versions (another region, other languages, a revision), those that have **a language
in common** go on from the same save: the last one written, in any of them. Borne makes it fit the version you start. Two
European discs that both hold French share one; a French and an English cartridge each have their own.

A new game begun over it becomes the game's save too, as on a single memory card. **Nothing is lost**: every save it takes
the place of is kept first. **Y**, **Saves** lists them all, whichever version wrote them, with **Put back**.

If you played one version here and another on a second device before they could catch up (off line, say), Borne asks which
save goes on. It never chooses for you.

If a game says the save is broken, quit without saving, then choose **This version's own** at the top of the same page: this
version is kept apart, with the save it had before, or none. A version that erases the save it was given is kept apart
by itself.

This works for cartridge consoles, PlayStation and PlayStation 2. These have their own save:

- games of the other consoles;
- PlayStation games in `.chd`, `.pbp` or another compressed format, which do not say which version they are;
- [ROM hacks](library.md).

## A broken save

A crash while the game saves can break its save. Borne keeps a copy each time the game has saved: when it sees a save
cut off, it puts the last whole one back by itself, before anything goes to RomM, and says so.

To go back yourself: the game's page, **Y**, **Saves**, then **Put back**. The last thirty copies are there, one a
day for a month, then one a month. The save in place is kept too, so you can change your mind.

## Where the files are

In [Borne's folder](install.md#where-things-are-kept), `profiles/<id>/` holds each profile's saves, and
`profiles/<id>/archive/` those that were replaced (in `before/`, the copies made while you play). To put an old one back, close Borne and copy it over the
current one.

## Keep a copy

Saves are sent to RomM, but a server can fail too: include RomM's folder in your own backups.
**Settings → Help → Your settings, in one file** saves Borne's settings, not your games nor your saves.

## Turn it off

**Settings → Games and saves → Saves on RomM**. Saves then stay on this computer only.
