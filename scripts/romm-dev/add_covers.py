#!/usr/bin/env python3
"""Gives every game of the development RomM a cover: a plain coloured picture (no real box art),
uploaded through RomM's API as custom artwork. The test library has no metadata provider, so
without this RomM has no covers to serve.

Usage: add_covers.py <RomM address> <admin user> <password>
"""
import base64
import json
import struct
import sys
import urllib.request
import uuid
import zlib

BASE, USER, PWD = sys.argv[1].rstrip("/"), sys.argv[2], sys.argv[3]
AUTH = "Basic " + base64.b64encode(f"{USER}:{PWD}".encode()).decode()


def png(width, height, rgb):
    """A plain PNG of one colour (no imaging library needed)."""
    raw = b"".join(b"\x00" + bytes(rgb) * width for _ in range(height))

    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data) & 0xFFFFFFFF)

    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(raw, 9)) + chunk(b"IEND", b""))


def call(method, path, body=None, headers=None):
    req = urllib.request.Request(BASE + path, data=body, method=method, headers={"Authorization": AUTH, **(headers or {})})
    with urllib.request.urlopen(req, timeout=60) as r:
        return json.load(r) if r.headers.get("Content-Type", "").startswith("application/json") else None


def main():
    roms = call("GET", "/api/roms?limit=500")
    items = roms["items"] if isinstance(roms, dict) else roms
    for n, rom in enumerate(items):
        # A colour per game, so each cover is a different file (Borne keeps them by content).
        rgb = ((n * 67) % 200 + 40, (n * 131) % 200 + 40, (n * 29) % 200 + 40)
        boundary = uuid.uuid4().hex
        body = (f"--{boundary}\r\nContent-Disposition: form-data; name=\"artwork\"; filename=\"cover.png\"\r\n"
                f"Content-Type: image/png\r\n\r\n").encode() + png(264, 352, rgb) + f"\r\n--{boundary}--\r\n".encode()
        call("PUT", f"/api/roms/{rom['id']}", body, {"Content-Type": f"multipart/form-data; boundary={boundary}"})
    print(f"{len(items)} covers uploaded")


main()
