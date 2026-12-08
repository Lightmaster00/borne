# Drops the largest mip levels of a KTX 1 cube map (a light probe baked by balsam): smaller to ship.
import struct, sys
src, dst, drop = sys.argv[1], sys.argv[2], int(sys.argv[3])
d = open(src, "rb").read()
h = list(struct.unpack("<13I", d[12:64]))
kv = h[12]
pos = 64 + kv
levels = []
for m in range(h[11]):
    size = struct.unpack("<I", d[pos:pos + 4])[0]; pos += 4
    faces = []
    for f in range(h[10]):
        faces.append(d[pos:pos + size]); pos += size + (-size % 4)
    pos += -pos % 4
    levels.append((size, faces))
keep = levels[drop:]
h[6] >>= drop; h[7] >>= drop; h[11] = len(keep)
out = bytearray(d[:12] + struct.pack("<13I", *h) + d[64:64 + kv])
for size, faces in keep:
    out += struct.pack("<I", size)
    for f in faces: out += f + b"\0" * (-size % 4)
open(dst, "wb").write(out)
print(dst, len(out), "bytes,", h[6], "px,", h[11], "levels")
