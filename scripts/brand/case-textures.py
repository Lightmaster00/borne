# Surface textures for the cases (tileable normal maps, drawn from noise) and a disc's data side.
import sys, numpy as np
from PIL import Image
OUT = sys.argv[1] if len(sys.argv) > 1 else "."
rng = np.random.default_rng(7)
N = 512
fx = np.fft.fftfreq(N)[None, :]; fy = np.fft.fftfreq(N)[:, None]
def filt(noise, kern): return np.real(np.fft.ifft2(np.fft.fft2(noise) * kern))   # periodic: tiles
def gauss(sx, sy=None, ang=0.0):
    sy = sx if sy is None else sy
    c, s = np.cos(ang), np.sin(ang)
    u = fx * c + fy * s; v = -fx * s + fy * c
    return np.exp(-2 * np.pi ** 2 * ((u * sx) ** 2 + (v * sy) ** 2))
def norm(h): h = h - h.mean(); return h / (np.abs(h).max() + 1e-9)
def normal_map(h, k, name):
    gx = (np.roll(h, -1, 1) - np.roll(h, 1, 1)) * 0.5 * k
    gy = (np.roll(h, -1, 0) - np.roll(h, 1, 0)) * 0.5 * k
    n = np.stack([-gx, -gy, np.ones_like(h)], -1); n /= np.linalg.norm(n, axis=-1, keepdims=True)
    Image.fromarray(((n * 0.5 + 0.5) * 255).astype(np.uint8)).save(f"{OUT}/{name}")
noise = lambda: rng.standard_normal((N, N))
# Moulded plastic: a fine even stipple, the matte skin of a case's shell.
w = noise()
normal_map(norm(filt(w, gauss(2.2)) + 0.5 * filt(w, gauss(5.5))), 9.0, "case-stipple.png")
# Card: paper fibres, short streaks every way, over a soft mottle.
h = sum(filt(noise(), gauss(16.0, 2.0, a)) for a in np.linspace(0, np.pi, 9, endpoint=False))
h = norm(norm(h) + 0.45 * norm(filt(noise(), gauss(36))))
normal_map(h, 9.0, "case-fibre.png")
# The print under a case's clear sleeve: a faint paper tooth.
normal_map(norm(filt(noise(), gauss(2.8))), 4.0, "case-paper.png")

# A disc's data side: silver, with the faint rainbow its tracks split the light into, turning with
# the angle round the centre, and fainter towards the rim.
S = 512
yy, xx = np.mgrid[0:S, 0:S] / (S - 1) * 2 - 1
ang, rad = np.arctan2(yy, xx), np.hypot(xx, yy)
hue = (ang / (2 * np.pi) * 2 + rad * 0.6) % 1.0
rainbow = np.stack([0.5 + 0.5 * np.cos(2 * np.pi * (hue - o)) for o in (0, 1 / 3, 2 / 3)], -1)
silver = np.array([0.80, 0.82, 0.85])
mix = 0.22 * (1 - 0.4 * np.clip(rad, 0, 1))[..., None]
data = silver * (1 - mix) + rainbow * mix
Image.fromarray((np.clip(data, 0, 1) * 255).astype(np.uint8)).save(f"{OUT}/disc-data.png")
