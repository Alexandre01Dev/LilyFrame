"""bindings/page in a tkinter window: python3 examples/window.py"""

import sys
import tkinter
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))  # (Not needed once the package is installed.)

from lilyframe import Event, EventKind
from lilyframe.tk import Page


def said(event: Event) -> None:
    if event.kind == EventKind.MESSAGE:
        print("the page says", event.text)
    elif event.kind == EventKind.OPEN:
        print("the page asks to open", event.text)
    elif event.kind in (EventKind.LOAD_FAILED, EventKind.CONSOLE, EventKind.DEAD):
        print(event.text, file=sys.stderr)


def show(root: tkinter.Tk) -> Page:
    page = Page(root, width=480, height=400, on_event=said)
    page.pack(fill="both", expand=True)
    page.view.load_folder(HERE.parents[1] / "page")
    page.view.post({"host": "tkinter"})
    page.focus_set()
    return page


if __name__ == "__main__":
    window = tkinter.Tk()
    window.title("LilyFrame in tkinter")
    show(window)
    window.mainloop()
