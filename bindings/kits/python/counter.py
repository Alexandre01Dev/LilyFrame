"""A page with a button that calls this program: in a window where Python has tkinter, else pressed here and kept in counter.png."""
import sys

import lilyframe

count = 0


def add():  # what <button data-call="add"> calls
    global count
    count += 1
    view.set("count", count)
    print("the page called add:", count)


try:
    import tkinter

    import lilyframe.tk
except ImportError:
    tkinter = None

if tkinter and "--picture" not in sys.argv:
    window = tkinter.Tk()
    page = lilyframe.tk.Page(window, "counter.html", width=320, height=220)
    page.pack(fill="both", expand=True)
    view = page.view
    view.define("add", add)
    window.mainloop()
else:
    view = lilyframe.Page.open("counter.html", 320, 220, scale=2)
    view.define("add", add)
    view.wait()
    for _ in range(3):
        view.pointer(lilyframe.Pointer.DOWN, 160, 150)
        view.pointer(lilyframe.Pointer.UP, 160, 150)
        view.wait()
    view.refresh()
    view.picture.save("counter.png")
    print("counter.png")
    if not tkinter:
        print("(This Python has no tkinter, so no window: python.org's has it, and Homebrew's with brew install python-tk.)")
