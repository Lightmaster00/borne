#!/usr/bin/env python3
"""Writes the update manifest, the checksums and the release notes of a build.

    scripts/release/manifest.py <dist dir> <tag> <channel>

<dist dir> holds what the build jobs produced: per platform the full archive and
`parts-<platform>.json` (scripts/release/parts.py) with its part archives. Writes into it:

    latest.json   read by Borne's updater (core/src/update.rs): version, build, notes, and per
                  platform the full archive and its parts (url, sha256, size, tree)
    SHA256SUMS    every published file
and `notes.md` in the current folder: the release notes.

Environment: BORNE_VERSION, BORNE_BUILD, BORNE_COMMIT, GITHUB_REPOSITORY, PREVIOUS_TAG (stable),
PREVIOUS_MANIFEST (optional: the latest.json clients have now, to state what updating from it costs).
"""
import datetime
import hashlib
import json
import os
import subprocess
import sys

PLATFORMS = {  # manifest key: (full archive, parts file, label)
    "linux-x86_64": ("Borne-linux-x86_64.tar.gz", "parts-linux-x86_64.json", "Linux (x86_64)"),
    "macos-aarch64": ("Borne-macos-arm64.zip", "parts-macos-arm64.json", "macOS (Apple Silicon)"),
    "windows-x86_64": ("Borne-windows-x86_64.zip", "parts-windows-x86_64.json", "Windows (x86_64)"),
}


def sha256(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def mb(n):
    return f"{n / 1048576:.1f} MB"


EXTRA = ["Borne-linux-x86_64.AppImage", "Borne-linux-x86_64.AppImage.zsync", "Borne-linux-x86_64.flatpak"]


def changes(tag, channel):
    """Commit subjects since the previous stable tag (stable), or this build's commit (dev)."""
    if channel == "stable":
        prev = os.environ.get("PREVIOUS_TAG", "")
        rng = f"{prev}..{tag}" if prev else tag
        out = subprocess.run(["git", "log", "--no-merges", "--format=%s", rng], capture_output=True, text=True).stdout
    else:
        out = subprocess.run(["git", "log", "-1", "--format=%s"], capture_output=True, text=True).stdout
    return [l.strip() for l in out.splitlines() if l.strip()]


def main():
    dist, tag, channel = sys.argv[1:4]
    repo = os.environ["GITHUB_REPOSITORY"]
    url = f"https://github.com/{repo}/releases/download/{tag}/"
    assets, files = {}, []
    for key, (archive, parts_file, _) in PLATFORMS.items():
        path = os.path.join(dist, archive)
        if not os.path.exists(path):
            continue
        parts = json.load(open(os.path.join(dist, parts_file)))
        assets[key] = {
            "url": url + archive, "sha256": sha256(path), "size": os.path.getsize(path),
            "parts": {name: {"url": url + p["file"], "sha256": p["sha256"], "size": p["size"], "tree": p["tree"]}
                      for name, p in parts.items()},
        }
        files += [archive] + [p["file"] for p in parts.values()]
    # Other ways to install, outside updates: checked like the rest.
    files += [f for f in EXTRA if os.path.exists(os.path.join(dist, f))]
    subjects = changes(tag, channel)
    # A stable release can have its notes written by hand (docs/releases/<tag>.md: a first line,
    # then "- " points): used instead of the commit subjects (the first release has them all).
    written = os.path.join("docs", "releases", f"{tag}.md")
    intro = ""
    if channel == "stable" and os.path.exists(written):
        text = open(written).read().splitlines()
        points = [l[2:].strip() for l in text if l.startswith("- ")]
        intro = " ".join(l.strip() for l in text if l.strip() and not l.startswith("- "))
        if points:
            subjects = points
    manifest = {
        "version": os.environ["BORNE_VERSION"], "build": int(os.environ["BORNE_BUILD"]), "channel": channel,
        "commit": os.environ["BORNE_COMMIT"], "date": datetime.date.today().isoformat(),
        "notes": "\n".join(f"- {s}" for s in subjects), "assets": assets,
    }
    json.dump(manifest, open(os.path.join(dist, "latest.json"), "w"), indent=1)
    with open(os.path.join(dist, "SHA256SUMS"), "w") as f:
        for name in files + ["latest.json"]:
            f.write(f"{sha256(os.path.join(dist, name))}  {name}\n")

    # Release notes: what changed, how to install, what an update weighs.
    lines = []
    if channel == "dev":
        lines += [f"Development build {manifest['build']} ({manifest['version']}, {manifest['commit']}), "
                  "rebuilt on every change of `main`. For the tested versions, use the latest stable release.", ""]
        # The last one stays among the files (release.yml), and Borne there says it is up to date.
        missing = [label for key, (_, _, label) in PLATFORMS.items() if key not in assets]
        if missing:
            lines += [f"Without {', '.join(missing)} this time: the file below is the previous build's.", ""]
    if intro:
        lines += [intro, ""]
    lines += ["## Changes" if not intro else "## Highlights", ""] + [f"- {s}" for s in subjects] + [""]
    # Whether this build's macOS app was notarized and its Windows programs signed (release.yml says).
    macos_signed = os.environ.get("MACOS_SIGNED") == "true"
    windows_signed = os.environ.get("WINDOWS_SIGNED") == "true"
    lines += ["## Install", "",
              "- **Linux** (x86_64; ChimeraOS, SteamOS, any desktop): download `Borne-linux-x86_64.tar.gz`, then",
              "  ```", "  tar xzf Borne-linux-x86_64.tar.gz && ./Borne/install.sh", "  ```",
              "  Borne is added to your applications menu and to Steam, with its artwork (on ChimeraOS it shows",
              "  after the next Steam session start; elsewhere Steam must be closed, or use Settings → Help → Add to Steam).",
              "  Or `Borne-linux-x86_64.AppImage` (make it executable and run it; AppImageUpdate updates it), or",
              "  `Borne-linux-x86_64.flatpak` (`flatpak install --user Borne-linux-x86_64.flatpak`; needs Flathub's KDE 6.10",
              "  runtime; updates with Flatpak).",
              "- **macOS** (Apple Silicon): download `Borne-macos-arm64.zip` and move `Borne.app` to Applications."
              + (" It is signed and notarized by Apple." if macos_signed else
                 " The first time, right-click it → **Open** (the app is not notarized)."),
              "- **Windows** (x86_64, Windows 10 or 11): download `Borne-windows-x86_64.zip`, extract it anywhere you can",
              "  write (your user folder, not Program Files: Borne updates itself there) and start `Borne\\bin\\borne.exe`.",
              ("  Its programs are signed (free code signing provided by SignPath.io, certificate by SignPath Foundation)."
               if windows_signed else
               "  The first time, Windows may say it protected your PC (the program is not signed): **More info** → **Run anyway**."), "",
              "## Updates", "",
              "Borne updates itself (Settings → Updates) and downloads only the parts that changed:", "",
              "| | Whole version | Programs | Interface | Qt runtime |", "|---|---|---|---|---|"]
    for key, (_, _, label) in PLATFORMS.items():
        a = assets.get(key)
        if a:
            p = a["parts"]
            lines.append(f"| {label} | {mb(a['size'])} | {mb(p['core']['size'])} | {mb(p['ui']['size'])} | {mb(p['runtime']['size'])} |")
    prev_path = os.environ.get("PREVIOUS_MANIFEST", "")
    if prev_path and os.path.exists(prev_path):
        prev = json.load(open(prev_path))
        lines += ["", f"From build {prev.get('build')} ({prev.get('version')}), the update downloads:", ""]
        for key, (_, _, label) in PLATFORMS.items():
            a, b = assets.get(key), prev.get("assets", {}).get(key, {})
            if not a:
                continue
            old = b.get("parts", {})
            if not old:
                lines.append(f"- {label}: the whole version, {mb(a['size'])} (that build has no parts)")
                continue
            changed = [n for n, p in a["parts"].items() if old.get(n, {}).get("tree") != p["tree"]]
            size = sum(a["parts"][n]["size"] for n in changed)
            what = ", ".join({"core": "programs", "ui": "interface", "runtime": "Qt runtime"}[n] for n in changed) or "nothing"
            lines.append(f"- {label}: {what}, {mb(size)} instead of {mb(a['size'])}")
    lines += ["", "The Qt runtime only changes when Qt does; a usual update is the programs and the interface.",
              "Every file is checked against its SHA-256 (`SHA256SUMS`), and each one has a build provenance",
              "attestation: `gh attestation verify <file> --repo Lightmaster00/borne` proves it was built by this",
              "repository's release workflow, and from which commit."]
    open("notes.md", "w").write("\n".join(lines) + "\n")


if __name__ == "__main__":
    main()
