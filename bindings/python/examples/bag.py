"""A page in Froglet used by a program without a window, its picture kept in bag.png: python3 examples/bag.py"""

import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))  # (Not needed once the package is installed.)

import lilyframe
from lilyframe import Pointer
from lilyframe.__main__ import png

PRICES = {"Sword": 250, "Potion": 12}

with lilyframe.Page.open(HERE.parents[1] / "examples" / "hud.fletx", 292, 170, scale=2, transparent=True) as hud:
    # What the page may ask of this program.
    hud.define("price", lambda item: PRICES[item])
    hud.define("use", lambda item: print("the player uses:", item))

    # What this program gives the page.
    hud.set("health", 25)
    hud.set("items", [{"name": "Sword", "count": 1, "rank": "epic"}, {"name": "Potion", "count": 5, "rank": "common"}])
    hud.wait()

    # A click on the first slot, as a window would pass it on.
    hud.pointer(Pointer.DOWN, 40, 80)
    hud.pointer(Pointer.UP, 40, 80)

    # A function of the page's, and the value it changed.
    print("heal gives", hud.call("heal", 50), "and health is", hud.get("health"))

    hud.set_style("color.accent", "#2f9e44")
    hud.wait()
    hud.refresh()
    Path("bag.png").write_bytes(png(hud.picture))
