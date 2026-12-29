# First start

A controller is enough for everything. No controller at hand? The arrows, Enter and Escape do it too.

## 1. Language

Borne follows the system's language. It speaks English, French, Spanish, Italian, German, Portuguese,
Japanese and Simplified Chinese.

## 2. Your server

Borne looks for RomM on your network and fills in the address it finds. Otherwise type it with the
on-screen keyboard, as you would in a browser: `http://192.168.1.20:8080` or `https://romm.example.com`.

If your server signs its own certificate (Caddy's `tls internal`, an authority of your own) and this computer
does not know it, Borne asks for the authority's file: copy it to the Downloads folder (with Caddy, `root.crt`)
and choose it in the list.

If Borne cannot reach it, open that same address in a browser **on this computer**. If the browser cannot
either, the trouble is between the two machines, not in Borne.

## 3. Your profile

A profile is one player, tied to one RomM account. Two ways to connect it:

- **With your phone.** Scan the QR code, or open the address shown, sign in to RomM and confirm the code.
  Nothing to type on the TV. A code lasts a few minutes, then a new one is made.
- **With the account's password**, typed on the on-screen keyboard.

Borne keeps an access token, never your password. You can withdraw it at any time from RomM.

## 4. Your consoles

![Choosing the consoles to show](../../website/assets/shots/consoles.webp)

Borne lists the consoles of your server. Untick those you do not want to see: they stay on RomM, and no
emulator is installed for them. **Good to know** marks a console whose games need something this computer
lacks, such as a touch screen or a stronger processor.

You can change this later in **Settings → Consoles → Choose**.

## 5. The emulators

Borne then downloads the emulators of the consoles you kept, from their official sites. You can already
browse. A dot beside **Settings** means something is missing, most often a BIOS or keys:
**Settings → Overview** lists it, and A takes you to it. See [Consoles and system files](consoles.md).

## Better images

Covers come from RomM. For the full boxes (front, spine and back), logos and videos, connect a free
[ScreenScraper](https://www.screenscraper.fr) account in **Settings → RomM & images**. A large library
takes a few days: ScreenScraper limits the requests of each account per day.
