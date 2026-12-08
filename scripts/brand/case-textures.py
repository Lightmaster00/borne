# Tileable surface textures for the cases (normal maps and a roughness map), drawn from noise.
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
r = norm(filt(noise(), gauss(24)))
Image.fromarray(((0.62 + 0.2 * r) * 255).astype(np.uint8)).save(f"{OUT}/case-fibre-rough.png")
# The print under a case's clear sleeve: a faint paper tooth.
normal_map(norm(filt(noise(), gauss(2.8))), 4.0, "case-paper.png")
