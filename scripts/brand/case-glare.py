#!/usr/bin/env python3
"""The light on a case's clear sleeve and its shadow (ui/brand/case-glare.png, case-shadow.png),
used by ui/components/Case3D.qml. Needs Pillow and NumPy.

  scripts/brand/case-glare.py [ui/brand]
"""
import sys
from pathlib import Path

import numpy as np
from PIL import Image

out = Path(sys.argv[1] if len(sys.argv) > 1 else Path(__file__).resolve().parents[2] / "ui" / "brand")
rng = np.random.default_rng(7)


def save(alpha, name, white):
    """A one-colour picture whose alpha is given (0–1), dithered so no band shows."""
    a = np.clip(alpha * 255 + rng.uniform(-0.5, 0.5, alpha.shape), 0, 255).round().astype(np.uint8)
    rgb = np.full(alpha.shape + (3,), 255 if white else 0, np.uint8)
    Image.fromarray(np.dstack([rgb, a]), "RGBA").save(out / name, optimize=True)


def step(x, a, b):
    t = np.clip((x - a) / (b - a), 0, 1)
    return t * t * (3 - 2 * t)


# The glare: a tall window's light, slanting: a wide pane, crisp on one side and fading on the
# other, then a thin one. Drawn twice as wide as the front, which looks at a part of it.
h, w = 512, 1024
y, x = np.mgrid[0:h, 0:w]
u = x / w * 2 - 0.42 * (1 - y / h)
wide = step(u, 0.60, 0.63) * (1 - step(u, 0.72, 1.12))
thin = step(u, 0.52, 0.535) * (1 - step(u, 0.555, 0.57)) * 0.45
save((wide + thin) * (1 - 0.72 * step(y / h, 0.1, 0.95)), "case-glare.png", True)

# The shadow under the case: soft, darker in its middle.
n = 256
y, x = np.mgrid[0:n, 0:n] / (n - 1) * 2 - 1
save(np.exp(-(x**2 + y**2) * 3.2) * (1 - step(np.hypot(x, y), 0.7, 1.0)), "case-shadow.png", False)
