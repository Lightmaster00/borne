# Code signing policy

Borne's released programs are built and signed only by this repository's
[release workflow](.github/workflows/release.yml), from the commit their version's tag points to.
No one signs a file by hand, and nothing built elsewhere is signed.

**Today neither the Windows nor the macOS signing below is on**: the release workflow is ready for both
and waits for the certificates. The attestations and the signed update manifests are in use.

- **Windows**: free code signing provided by [SignPath.io](https://signpath.io), certificate by
  [SignPath Foundation](https://signpath.org). `borne.exe` and `borne-ui.exe` of each stable
  release (tags `vX.Y.Z`) are signed. The Qt libraries shipped beside them are Qt's own files and
  are not signed with this certificate. Development builds (the `dev` pre-release) are not signed.
- **macOS**: `Borne.app` is signed with the project's Apple Developer ID and notarized by Apple.
- **Every platform**: each published file has a build provenance attestation, recorded in
  Sigstore's public log, and `SHA256SUMS` lists every file's hash. Borne's in-app updates are
  accepted only when their manifest is signed with the project's update key.

The release notes of each version say which of these it has. How to check a download is in
[docs/SIGNING.md](docs/SIGNING.md#checking-a-download).

## Team and roles

| Role | Who | What they do |
|---|---|---|
| Author | [Lightmaster00](https://github.com/Lightmaster00) | Changes the code directly |
| Reviewer | [Lightmaster00](https://github.com/Lightmaster00) | Reviews every pull request from someone else before it is merged |
| Approver | [Lightmaster00](https://github.com/Lightmaster00) | Approves each signing request in SignPath, after checking the release it belongs to |

Every member uses two-factor authentication on GitHub and on SignPath.

## Privacy

Borne sends nothing about you or your use of it to its authors: it has no telemetry, no
analytics and no crash upload. Diagnostic reports stay on your computer until you choose to share
one. Borne connects only to:

- **your RomM server**, the address you type, to read your library, download games and keep your
  saves, and (unless turned off in Settings) to record your play time and the screenshots taken
  in games, in your own account there;
- **the image hosts your RomM's records point to** (IGDB's, for instance), to show those
  pictures, without your RomM token;
- **ScreenScraper** (`api.screenscraper.fr`), only once you connect your own ScreenScraper
  account, to fetch game images and details. It receives that account's name and password and the
  identifiers of the games it is asked about;
- **the emulators' and cheat databases' download hosts** (GitHub, the libretro buildbot, Dolphin,
  Eden, Ryujinx, Flathub), when an emulator or a cheat list is installed or updated;
- **YouTube**, only if you turn on "Videos in HD" (off by default), to fetch a game's trailer;
- **the relays and the directory of [iroh](https://www.iroh.computer)** and your friend's Borne, for
  "Play with a friend": they help the two computers find each other and carry the game, encrypted, when
  no direct way exists;
- **GitHub**, to check for and download Borne's own updates (the Flatpak and the AppImage do not
  update themselves).

If you sign in to RetroAchievements, it is RetroArch that connects to it with your account, under
RetroAchievements' own privacy policy; Borne itself never contacts it.
