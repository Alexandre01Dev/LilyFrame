"""A health bar and a bag in a tkinter window, written in Froglet and MOSS (../examples/hud.fletx): python3 examples/hud.py"""

import sys
import tkinter
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))  # (Not needed once the package is installed.)

from lilyframe.tk import Page

PRICES = {"Sword": 250, "Potion": 12}


def show(root: tkinter.Tk) -> Page:
    page = Page(root, HERE.parents[1] / "examples" / "hud.fletx", width=292, height=260, watch=True)
    page.pack(fill="both", expand=True)
    hud = page.view
    bag = [{"name": "Sword", "count": 1, "rank": "rare"}, {"name": "Potion", "count": 5, "rank": "common"}]

    def use(name: str) -> None:
        for item in bag:
            if item["name"] == name:
                item["count"] -= 1
        bag[:] = [item for item in bag if item["count"] > 0]
        hud.set("items", bag)
        hud.set("health", min(100, hud.get("health") + 20))

    hud.define("price", PRICES.get)
    hud.define("use", use)
    hud.set("items", bag)
    hud.set("health", 25)
    return page


if __name__ == "__main__":
    window = tkinter.Tk()
    window.title("Froglet in tkinter")
    show(window)
    window.mainloop()
