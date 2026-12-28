"""Une page Froglet dans un programme sans fenêtre, son image dans bag.png : python3 examples/bag.py"""

import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))  # (Inutile une fois le paquet installé.)

import lilyframe
from lilyframe import Pointer
from lilyframe.__main__ import png

PRICES = {"Sword": 250, "Potion": 12}

with lilyframe.Page.open(HERE.parents[1] / "examples" / "hud.fletx", 292, 170, scale=2, transparent=True) as hud:
    # Ce que la page peut demander à ce programme.
    hud.define("price", lambda item: PRICES[item])
    hud.define("use", lambda item: print("le joueur utilise :", item))

    # Ce que ce programme donne à la page.
    hud.set("health", 25)
    hud.set("items", [{"name": "Sword", "count": 1, "rank": "epic"}, {"name": "Potion", "count": 5, "rank": "common"}])
    hud.wait()

    # Un clic sur la première case, comme le passerait une fenêtre.
    hud.pointer(Pointer.DOWN, 40, 80)
    hud.pointer(Pointer.UP, 40, 80)

    # Une fonction de la page, et la valeur qu'elle a changée.
    print("heal rend", hud.call("heal", 50), "et la santé est à", hud.get("health"))

    hud.set_style("color.accent", "#2f9e44")
    hud.wait()
    hud.refresh()
    Path("bag.png").write_bytes(png(hud.picture))
