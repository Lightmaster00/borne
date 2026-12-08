# A studio light probe (Radiance HDR): a dark room, a large soft box, a strip light, a warm kicker.
# Baked into the cube map Borne ships (ui/brand/studio.ktx), so nothing is computed at start:
#   python3 studio-probe.py studio.hdr 512 && balsam studio.hdr && python3 probe-trim.py studio.ktx ui/brand/studio.ktx 1
# (balsam: Qt Quick 3D's asset tool; probe-trim keeps the cube map from 256 px, 4 MB rather than 16.)
import sys, numpy as np
OUT = sys.argv[1]; W = int(sys.argv[2]) if len(sys.argv) > 2 else 512; H = W // 2; k = W / 1024
img = np.zeros((H, W, 3), np.float32)
v = np.linspace(0, 1, H)[:, None]
img[:] = (0.04 + 0.10 * (1 - v))[..., None] * np.array([1, 1, 1.05])
uu = np.arange(W)[None, :].astype(np.float32); vv = np.arange(H)[:, None].astype(np.float32)
def box(u0, u1, v0, v1, val, soft):
    d = np.minimum(np.minimum(uu - u0 * k, u1 * k - uu), np.minimum(vv - v0 * k, v1 * k - vv))
    img[:] += np.clip(d / max(1, soft * k), 0, 1)[..., None] * np.array(val, np.float32)
box(80, 330, 90, 230, [7, 6.8, 6.4], 6)
box(560, 600, 60, 330, [5, 5.2, 6], 3)
box(820, 900, 170, 260, [2.2, 1.6, 1.0], 10)
m = img.max(-1); e = np.ceil(np.log2(np.maximum(m, 1e-32)))
sc = np.where(m > 1e-32, 256 / np.exp2(e), 0)
out = np.zeros((H, W, 4), np.uint8)
out[..., :3] = np.clip(img * sc[..., None], 0, 255); out[..., 3] = np.where(m > 1e-32, e + 128, 0)
with open(OUT, "wb") as f:
    f.write(b"#?RADIANCE\nFORMAT=32-bit_rle_rgbe\n\n-Y %d +X %d\n" % (H, W)); f.write(out.tobytes())
