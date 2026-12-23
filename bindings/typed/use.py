"""The page ../examples/hud.fletx by the names it has: python3 use.py. Its values, functions and styles are in hud.py, which
`frog embed` wrote: an editor completes them, and mypy or pyright tells a wrong name or a wrong type before the program runs."""

import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path[:0] = [str(HERE), str(HERE.parent / "python")]  # (Not needed once the package is installed.)

from hud import Hud, Item, Rank
from lilyframe import Pointer

page = Hud.open(HERE.parent / "examples" / "hud.fletx", 292, 170)
bag = [Item("Sword", 1, Rank.EPIC), Item("Potion", 5, Rank.COMMON)]


def use(name: str) -> None:
    print(f"the player uses {name}")
    for item in bag:
        item.count -= item.name == name
    page.items = bag


page.price = lambda name: 250 if name == "Sword" else 12
page.use = use
page.on_health(lambda now: print(f"the page says health is {now}"))
page.health = 25
page.items = bag
page.wait()

print(f"heal answers {page.heal(50)}")
page.pointer(Pointer.DOWN, 40, 118)  # The second slot of the bag.
page.pointer(Pointer.UP, 40, 118)
page.wait()
print(", ".join(f"{item.name} {item.count} {item.rank.value}" for item in page.items))
page.style.color_accent = "#2f9e44"
page.close()
