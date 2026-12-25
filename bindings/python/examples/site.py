"""A page of the web in a tkinter window with an address bar: python3 examples/site.py https://example.com"""

import sys
import tkinter
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))  # (Not needed once the package is installed.)

from lilyframe import Error, Event, EventKind
from lilyframe.tk import Page


def show(root: tkinter.Tk, address: str) -> "tuple[tkinter.Entry, Page]":
    bar = tkinter.Entry(root)
    said = tkinter.Label(root, name="said", anchor="w")
    there = ""

    def hear(event: Event) -> None:
        nonlocal there
        if event.kind == EventKind.ADDRESS:
            there = event.text
            write(bar, there)
        elif event.kind in (EventKind.LOADED, EventKind.TITLE):
            root.title(event.text)
            if event.kind == EventKind.LOADED and said["text"].startswith("Going to "):
                said["text"] = ""
        elif event.kind == EventKind.NAVIGATE:
            said["text"] = f"Going to {event.text}"
        elif event.kind == EventKind.OPEN:
            said["text"] = f"The page asks to open {event.text}"
        elif event.kind == EventKind.LOAD_FAILED:
            said["text"] = event.text
            # The page before stays: the bar says where the page shown really is, whatever was asked for.
            write(bar, there or bar.get())

    page = Page(root, width=900, height=600, on_event=hear)
    bar.pack(fill="x")
    said.pack(side="bottom", fill="x")
    page.pack(fill="both", expand=True)
    bar.bind("<Return>", lambda _: go(bar, page))
    bar.insert(0, address)
    go(bar, page)
    return bar, page


def write(bar: tkinter.Entry, address: str) -> None:
    bar.delete(0, "end")
    bar.insert(0, address)


def go(bar: tkinter.Entry, page: Page) -> None:
    text, said = bar.get().strip(), page.master.nametowidget("said")
    said["text"] = ""
    try:
        page.view.show(text if "://" in text else f"https://{text}")
    except Error as error:
        # (Where no page of the web is shown, it says what is missing.)
        said["text"] = str(error)
    page.focus_set()


if __name__ == "__main__":
    window = tkinter.Tk()
    window.title("LilyFrame")
    show(window, sys.argv[1] if len(sys.argv) > 1 else "https://example.com")
    window.mainloop()
