# Security

## Reporting a vulnerability

Please report security problems privately, through GitHub's
[private vulnerability reporting](https://github.com/Lightmaster00/borne/security/advisories/new),
not in a public issue. Say what is affected, how to reproduce it and which version of Borne
(Settings › Updates shows it).

## What is in scope

- The core's local API (`127.0.0.1`, a token in each address) and the WebSocket.
- What Borne downloads and runs: emulators, their updates, Borne's own updates (signed manifests,
  SHA-256 per file), archives it extracts.
- What Borne keeps: RomM tokens, ScreenScraper and RetroAchievements passwords (encrypted with the
  profile's secrets), the parent code (salted and hashed).
- The packages: the archive, the Flatpak, the AppImage, the macOS app, the Windows folder, and
  their signatures and attestations ([`docs/SIGNING.md`](docs/SIGNING.md)).

Emulators themselves, RomM and ScreenScraper are other projects: report their problems to them.

## Supported versions

The latest stable release and the `dev` pre-release. Borne updates itself (the archive, macOS and
Windows), so a fix reaches every copy at its next update.
