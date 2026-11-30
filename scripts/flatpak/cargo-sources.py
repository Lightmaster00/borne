#!/usr/bin/env python3
"""The crates of core/Cargo.lock as flatpak-builder sources, for an offline build.

    python3 scripts/flatpak/cargo-sources.py core/Cargo.lock > packaging/flatpak/cargo-sources.json

Each crate from crates.io is fetched by flatpak-builder (checked against the lock's SHA-256) into
cargo/vendor/<name>-<version>, with the checksum file cargo expects; cargo/config.toml points
cargo at that folder instead of crates.io. Git dependencies are not supported (Borne has none).
"""
import json
import sys
import tomllib


def main(lock_path):
    with open(lock_path, "rb") as f:
        lock = tomllib.load(f)
    sources = []
    for pkg in lock.get("package", []):
        source = pkg.get("source")
        if source is None:
            continue  # the workspace's own crates
        if not source.startswith("registry+https://github.com/rust-lang/crates.io-index"):
            sys.exit(f"unsupported source for {pkg['name']}: {source}")
        name, version, checksum = pkg["name"], pkg["version"], pkg["checksum"]
        dest = f"cargo/vendor/{name}-{version}"
        sources.append({
            "type": "archive",
            "archive-type": "tar-gzip",
            "url": f"https://static.crates.io/crates/{name}/{name}-{version}.crate",
            "sha256": checksum,
            "dest": dest,
        })
        sources.append({
            "type": "inline",
            "contents": json.dumps({"package": checksum, "files": {}}),
            "dest": dest,
            "dest-filename": ".cargo-checksum.json",
        })
    sources.append({
        "type": "inline",
        "contents": (
            '[source.vendored-sources]\ndirectory = "cargo/vendor"\n\n'
            '[source.crates-io]\nreplace-with = "vendored-sources"\n'
        ),
        "dest": "cargo",
        "dest-filename": "config.toml",
    })
    json.dump(sources, sys.stdout, indent=1)
    sys.stdout.write("\n")


if __name__ == "__main__":
    main(sys.argv[1] if len(sys.argv) > 1 else "core/Cargo.lock")
