"""python -m lilyframe hud.fletx --size 800x600 --scale 2 --out page.png: a page's picture, in a PNG file."""

import argparse
import json
import struct
import sys
import zlib

from . import Error, EventKind, Page, Picture, Status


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


def size(text: str) -> "tuple[int, int]":
    width, height = text.lower().split("x")
    return int(width), int(height)


def main() -> int:
    parser = argparse.ArgumentParser(prog="python -m lilyframe", description="Writes a page's picture in a PNG file.")
    parser.add_argument("page", help="a .fletx page (its .moss styles with it), or an .html one; its folder is the site")
    parser.add_argument("--size", type=size, default=(800, 600), metavar="WxH", help="in CSS pixels (800x600)")
    parser.add_argument("--scale", type=float, default=1.0, help="the picture's pixels per CSS pixel (1)")
    parser.add_argument("--out", default="page.png", help="the file to write (page.png)")
    parser.add_argument("--wait", type=float, default=5, metavar="SECONDS", help="how long a page that never rests is given (5)")
    parser.add_argument("--dark", action="store_true", help="the dark colour scheme")
    parser.add_argument("--transparent", action="store_true", help="what the page does not paint stays transparent")
    parser.add_argument("--set", action="append", default=[], metavar="NAME=JSON", help="a value of the page's (repeatable)")
    given = parser.parse_args()
    with Page.open(given.page, *given.size, given.scale, dark=given.dark, transparent=given.transparent) as view:
        for value in given.set:
            name, _, text = value.partition("=")
            view.set(name, json.loads(text))
        try:
            view.wait(given.wait)
        except Error as error:
            if error.status != Status.TIMEOUT:
                raise
        for event in view.events():
            if event.kind == EventKind.CONSOLE:
                print(f"{given.page}: {event.text}", file=sys.stderr)
        view.refresh()
        assert view.picture is not None
        with open(given.out, "wb") as file:
            file.write(png(view.picture))
        print(f"{given.out}: {view.picture.width} by {view.picture.height}")
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (Error, OSError, ValueError) as error:
        sys.exit(f"lilyframe: {error}")
