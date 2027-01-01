"""python -m lilyframe hud.fletx --size 800x600 --scale 2 --out page.png: a page's picture, in a PNG file."""

import argparse
import json
import sys

from . import Error, EventKind, Page, Status
from ._png import png  # noqa: F401 (where programs have found it)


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
        view.picture.save(given.out)
        print(f"{given.out}: {view.picture.width} by {view.picture.height}")
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (Error, OSError, ValueError) as error:
        sys.exit(f"lilyframe: {error}")
