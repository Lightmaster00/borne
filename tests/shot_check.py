#!/usr/bin/env python3
"""Checks pictures of Borne's window taken by the tests (POST /api/v1/debug/shot): each is a real
PNG of the expected size with something drawn on it (not a black, white or single-colour frame).

    tests/shot_check.py <shot.png>...

Standard library only: the PNG is read and unfiltered here.
"""
import struct
import sys
import zlib


def pixels(path):
    data = open(path, "rb").read()
    if data[:8] != b"\x89PNG\r\n\x1a\n":
        raise ValueError("not a PNG")
    pos, idat, w = 8, b"", 0
    while pos < len(data):
        n, kind = struct.unpack(">I4s", data[pos:pos + 8])
        body = data[pos + 8:pos + 8 + n]
        if kind == b"IHDR":
            w, h, depth, ctype = struct.unpack(">IIBB", body[:10])
            if depth != 8 or ctype not in (2, 6):
                raise ValueError(f"unexpected PNG format (depth {depth}, colour type {ctype})")
            bpp = 4 if ctype == 6 else 3
        elif kind == b"IDAT":
            idat += body
        pos += 12 + n
    raw = zlib.decompress(idat)
    stride = w * bpp
    rows, prev = [], bytearray(stride)
    for y in range(h):
        f, line = raw[y * (stride + 1)], bytearray(raw[y * (stride + 1) + 1:(y + 1) * (stride + 1)])
        for i in range(stride):
            a = line[i - bpp] if i >= bpp else 0
            b, c = prev[i], prev[i - bpp] if i >= bpp else 0
            if f == 1:
                line[i] = (line[i] + a) & 255
            elif f == 2:
                line[i] = (line[i] + b) & 255
            elif f == 3:
                line[i] = (line[i] + (a + b) // 2) & 255
            elif f == 4:
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                line[i] = (line[i] + (a if pa <= pb and pa <= pc else b if pb <= pc else c)) & 255
        rows.append(bytes(line))
        prev = line
    return w, h, bpp, rows


def check(path):
    w, h, bpp, rows = pixels(path)
    if w < 640 or h < 360:
        return f"too small ({w}×{h})"
    # Colours on a coarse grid: a drawn screen has many, a blank one a single one.
    seen = set()
    for y in range(0, h, max(1, h // 60)):
        row = rows[y]
        for x in range(0, w, max(1, w // 80)):
            seen.add(row[x * bpp:x * bpp + 3])
    if len(seen) < 24:
        return f"almost blank ({len(seen)} colours)"
    lum = [sum(c) / 3 for c in seen]
    if max(lum) - min(lum) < 40:
        return "no contrast (nothing readable drawn)"
    # The middle of the screen (without the rail on the left, the status above, the hints below):
    # a screen drawn without its content keeps its frame but leaves this dark and even.
    mid = []
    for y in range(h * 15 // 100, h * 85 // 100, max(1, h // 180)):
        row = rows[y]
        for x in range(w * 12 // 100, w * 95 // 100, max(1, w // 240)):
            mid.append(sum(row[x * bpp:x * bpp + 3]) / 3)
    mid.sort()
    # Text can be a few pixels in a thousand (an empty list's one line): the brightest 0.1 %.
    if mid[len(mid) * 999 // 1000] - mid[len(mid) * 2 // 100] < 80:
        return "the middle of the screen is empty"
    return None


def main():
    bad = 0
    for p in sys.argv[1:]:
        try:
            problem = check(p)
        except (OSError, ValueError, zlib.error) as e:
            problem = str(e)
        print(f"{'FAILED' if problem else 'ok'}: {p}{': ' + problem if problem else ''}")
        bad += problem is not None
    if not sys.argv[1:]:
        print("FAILED: no picture")
        bad = 1
    sys.exit(1 if bad else 0)


if __name__ == "__main__":
    main()
