"""Draw the brushed-light textures the dark theme is lit with.

    python3 design/silk.py app/src/lib/design

Two images come out: silk-deep.webp lies on the shelf (white text sits on it) and
silk-bright.webp dresses the cards and rows (ink text sits on it) and rides the
light and dark change. Everything is computed here, nothing is traced from a photo.
Needs numpy and Pillow, only when you want to redraw them.
"""

import sys
from pathlib import Path

import numpy as np
from PIL import Image


def lattice(rng, shape):
    return rng.random(shape)


def noise(field, u, v):
    """Smooth value noise sampled at float coordinates, wrapping at the lattice edge."""
    h, w = field.shape
    iu, iv = np.floor(u).astype(int), np.floor(v).astype(int)
    fu, fv = u - iu, v - iv
    fu, fv = fu * fu * (3 - 2 * fu), fv * fv * (3 - 2 * fv)
    a = field[iv % h, iu % w] * (1 - fu) + field[iv % h, (iu + 1) % w] * fu
    b = field[(iv + 1) % h, iu % w] * (1 - fu) + field[(iv + 1) % h, (iu + 1) % w] * fu
    return a * (1 - fv) + b * fv


def strands(rng, w, h, tilt, unit):
    """Hair-fine streaks that follow one slowly bending flow. Returns 0..1."""
    y, x = np.mgrid[0:h, 0:w].astype(float)
    x, y = x / unit, y / unit
    bend = lattice(rng, (64, 64))
    slow = noise(bend, x * 0.55 + 3, y * 0.9 + 5) - 0.5
    fold = noise(bend, x * 1.3 + 21, y * 2.1 + 9) - 0.5
    across = y + np.tan(np.radians(tilt)) * x + slow * 0.95 + fold * 0.22 * np.clip(y, 0, 1.4)
    out = np.zeros((h, w))
    total = 0
    for freq, along, weight in ((3.2, 0.35, 1.0), (8, 0.5, 0.62), (21, 0.8, 0.34), (54, 1.3, 0.2), (120, 2.2, 0.1)):
        out += weight * noise(lattice(rng, (257, 97)), x * along + 11, across * freq + 40)
        total += weight
    out /= total
    lo, hi = np.percentile(out, (1, 99))
    return np.clip((out - lo) / (hi - lo), 0, 1)


def ramp(t, stops):
    at = np.array([s[0] for s in stops])
    rgb = np.array([[int(s[1][i : i + 2], 16) for i in (1, 3, 5)] for s in stops], float) / 255
    lin = rgb**2.2
    return np.stack([np.interp(t, at, lin[:, c]) for c in range(3)], -1) ** (1 / 2.2)


def save(rng, rgb, path, grain):
    h, w, _ = rgb.shape
    speck = rng.normal(0, grain, (h, w, 1))
    img = (np.clip(rgb + speck, 0, 1) * 255 + 0.5).astype(np.uint8)
    Image.fromarray(img).save(path, quality=72, method=6)
    print(path, img.shape, path.stat().st_size, "bytes")


def main(out):
    rng = np.random.default_rng(7)

    # The shelf: a lit rim, then blue that sinks to the floor of the window.
    w, h = 1600, 760
    s = strands(rng, w, h, 17, 360)
    y = np.linspace(0, 1, h)[:, None]
    depth = np.interp(y, [0, 0.035, 0.2, 0.42, 1], [0.86, 0.62, 0.5, 0.26, 0.05])
    t = depth + (s - 0.5) * np.interp(y, [0, 0.06, 0.4, 1], [0.12, 0.26, 0.24, 0.06])
    save(
        rng,
        ramp(
            np.clip(t, 0, 1),
            [(0, "#0c1626"), (0.18, "#112a47"), (0.36, "#18456f"), (0.55, "#1f6699"), (0.74, "#2f86bd"), (1, "#a6def4")],
        ),
        out / "silk-deep.webp",
        0.012,
    )

    # Cards and rows: the lit side of the same cloth.
    w, h = 1200, 760
    s = strands(rng, w, h, 24, 420)
    x = np.linspace(0, 1, w)[None, :]
    y = np.linspace(0, 1, h)[:, None]
    t = 0.68 - 0.3 * y + 0.08 * x + (s - 0.5) * 0.62
    save(
        rng,
        ramp(
            np.clip(t, 0, 1),
            [(0, "#2d8bc4"), (0.25, "#4aa3d3"), (0.5, "#6fbfe2"), (0.75, "#9ad6ef"), (1, "#d3f0fa")],
        ),
        out / "silk-bright.webp",
        0.014,
    )


if __name__ == "__main__":
    main(Path(sys.argv[1] if len(sys.argv) > 1 else "."))
