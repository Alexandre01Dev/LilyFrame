"""A site in a tkinter window, bound to the program: the purse and the prices are the program's.

python3 examples/bound.py http://127.0.0.1:8123/shop.html      after: python3 ../site/serve.py
"""

import sys
import tkinter
from pathlib import Path
from urllib.parse import urlsplit

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))  # (Not needed once the package is installed.)

from lilyframe.tk import Page

PRICES = {"Potion": 12, "Sword": 90}


def show(root: tkinter.Tk, address: str) -> "tuple[Page, tkinter.Button]":
    site = "{0.scheme}://{0.netloc}".format(urlsplit(address))
    gold, off = 100, 0
    bought = tkinter.Label(root, text="Nothing is bought yet.")

    def buy(item: str) -> str:
        nonlocal gold
        price = round(PRICES[item] * (100 - off) / 100)  # (The site names an item. What it costs is looked up here.)
        if price > gold:
            return "Not enough gold"
        gold -= price
        page.view.set("gold", gold)
        bought["text"] = f"Bought: {item}, for {price}. {gold} gold left."
        return f"Sold: {item}"

    def discount() -> None:
        nonlocal off
        off = 25
        page.view.call("discount", off)

    page = Page(root, address, width=360, height=260)
    page.view.set("gold", gold)
    page.view.allow(site, values=["gold"], buy=buy)
    button = tkinter.Button(root, text="25% off", command=discount)
    page.pack(fill="both", expand=True)
    bought.pack(side="left", padx=12, pady=8)
    button.pack(side="right", padx=12, pady=8)
    return page, button


if __name__ == "__main__":
    window = tkinter.Tk()
    window.title("LilyFrame")
    show(window, sys.argv[1] if len(sys.argv) > 1 else "http://127.0.0.1:8123/shop.html")
    window.mainloop()
