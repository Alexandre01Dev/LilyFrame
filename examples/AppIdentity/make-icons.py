#!/usr/bin/env python3
"""Draws this example's icon, a water lily on its pad, as square PNGs of every size in SIZES (icons/lily-<side>.png).

No dependency: the PNGs are written with zlib, each pixel the average of a grid of samples (more samples at the
smaller sizes, where an edge is one pixel). Run it from anywhere: python3 examples/AppIdentity/make-icons.py
"""

import math
import os
import struct
import zlib

SIZES = [16, 32, 48, 64, 128, 256, 512, 1024]
HERE = os.path.dirname(os.path.abspath(__file__))


def mix(a, b, t):
    t = min(1.0, max(0.0, t))
    return tuple(x + (y - x) * t for x, y in zip(a, b))


def hex_color(text):
    return tuple(int(text[i:i + 2], 16) / 255.0 for i in (0, 2, 4))


WATER_TOP, WATER_BOTTOM = hex_color("2f8f83"), hex_color("17485a")
PAD, PAD_DARK = hex_color("8fd18a"), hex_color("4f9e5f")
PETAL_BASE, PETAL_TIP = hex_color("e8568f"), hex_color("fde7ef")
HEART = hex_color("ffcf40")


def in_rounded_square(x, y, inset=0.09, radius=0.2):
    """macOS's icon grid: the square inset by about a tenth, its corners rounded by a fifth."""
    lo, hi = inset + radius, 1.0 - inset - radius
    dx = max(lo - x, 0.0, x - hi)
    dy = max(lo - y, 0.0, y - hi)
    return dx * dx + dy * dy <= radius * radius and inset <= x <= 1.0 - inset and inset <= y <= 1.0 - inset


def petal(x, y, cx, cy, angle, length, width):
    """Where (x, y) lies along a petal from its base (0) to its tip (1), or None outside it."""
    ux, uy = math.cos(angle), math.sin(angle)
    px, py = x - cx, y - cy
    along = px * ux + py * uy
    across = -px * uy + py * ux
    mid = length / 2.0
    if ((along - mid) / mid) ** 2 + (across / width) ** 2 > 1.0:
        return None
    return along / length


def color_at(x, y):
    """The icon's colour at (x, y) in [0, 1]², y down, with its alpha: None outside the rounded square."""
    if not in_rounded_square(x, y):
        return None
    color = mix(WATER_TOP, WATER_BOTTOM, (y - 0.09) / 0.82)

    # The pad: an ellipse with a wedge cut towards the lower right, lighter towards its top.
    px, py = (x - 0.5) / 0.36, (y - 0.68) / 0.17
    if px * px + py * py <= 1.0:
        wedge = math.atan2(py, px)
        if not (0.35 < wedge < 0.95):
            color = mix(PAD, PAD_DARK, (y - 0.55) / 0.3)

    # The flower: petals fanned upwards from one point, the outer ones first so that the inner ones lie over them.
    base_x, base_y = 0.5, 0.62
    for spread, length, width in ((1.25, 0.30, 0.075), (0.65, 0.36, 0.085), (0.0, 0.40, 0.09)):
        for side in ((-1, 1) if spread else (1,)):
            t = petal(x, y, base_x, base_y, -math.pi / 2 + side * spread, length, width)
            if t is not None:
                color = mix(PETAL_BASE, PETAL_TIP, 0.15 + t)
    hx, hy = (x - base_x) / 0.06, (y - (base_y - 0.035)) / 0.045
    if hx * hx + hy * hy <= 1.0:
        color = HEART
    return color


def render(side):
    grid = max(2, 64 // side)
    rows = []
    for row in range(side):
        line = bytearray([0])  # filter: none
        for column in range(side):
            r = g = b = a = 0.0
            for sy in range(grid):
                for sx in range(grid):
                    c = color_at((column + (sx + 0.5) / grid) / side, (row + (sy + 0.5) / grid) / side)
                    if c is not None:
                        r, g, b, a = r + c[0], g + c[1], b + c[2], a + 1.0
            if a == 0:
                line += bytes(4)
            else:
                # Straight alpha: the samples inside, averaged, at the share of the pixel they cover.
                line += bytes([round(r / a * 255), round(g / a * 255), round(b / a * 255), round(a / grid / grid * 255)])
        rows.append(bytes(line))
    return b"".join(rows)


def png(side, rgba):
    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data) & 0xFFFFFFFF)

    header = struct.pack(">IIBBBBB", side, side, 8, 6, 0, 0, 0)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header) + chunk(b"IDAT", zlib.compress(rgba, 9)) + chunk(b"IEND", b"")


def main():
    folder = os.path.join(HERE, "icons")
    os.makedirs(folder, exist_ok=True)
    for side in SIZES:
        path = os.path.join(folder, f"lily-{side}.png")
        with open(path, "wb") as out:
            out.write(png(side, render(side)))
        print(f"{path}: {side}x{side}")


if __name__ == "__main__":
    main()
