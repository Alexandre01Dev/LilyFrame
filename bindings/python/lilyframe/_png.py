"""A picture as a PNG file."""

from __future__ import annotations

import struct
import zlib
from typing import TYPE_CHECKING

if TYPE_CHECKING:
    from . import Picture


def png(picture: Picture) -> bytes:
    """An RGBA picture as a PNG file. PNG keeps colours that are not premultiplied by alpha."""
    pixels = bytearray(picture.pixels)
    for number, alpha in enumerate(pixels[3::4]):
        if 0 < alpha < 255:
            colour = slice(number * 4, number * 4 + 3)
            pixels[colour] = bytes(min(255, (value * 255 + alpha // 2) // alpha) for value in pixels[colour])
    rows = b"".join(b"\0" + pixels[at : at + picture.stride] for at in range(0, len(pixels), picture.stride))

    def chunk(kind: bytes, data: bytes) -> bytes:
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))

    header = struct.pack(">IIBBBBB", picture.width, picture.height, 8, 6, 0, 0, 0)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header) + chunk(b"IDAT", zlib.compress(rows, 6)) + chunk(b"IEND", b"")
