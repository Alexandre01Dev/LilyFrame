# Writes the page of the demonstration in both languages: python3 pages.py <pieces.html, printed by pizza.py> <folder>
import sys
from pathlib import Path
pieces = Path(sys.argv[1]).read_text().rstrip()
DISH = '<span class="dish"><b class="{0}"></b><b class="{0}"></b><b class="{0}"></b></span>'
T = {
    "en": dict(title="Saturday’s pizza", place="At Nour’s, 7:30\u00a0pm", oven="Into the oven", toppings=[("basil", "basil", "Basil"), ("olives", "olive", "Olives"), ("mushrooms", "mushroom", "Mushrooms"), ("pineapple", "pineapple", "Pineapple")]),
    "fr": dict(title="La pizza de samedi", place="Chez Nour, 19\u00a0h\u00a030", oven="Au four", toppings=[("basil", "basil", "Basilic"), ("olives", "olive", "Olives"), ("mushrooms", "mushroom", "Champignons"), ("pineapple", "pineapple", "Ananas")]),
}
for lang, t in T.items():
    bowls = "\n".join(f'  <button class="bowl" value="{value}">{DISH.format(kind)}{name}</button>' for value, kind, name in t["toppings"])
    (Path(sys.argv[2]) / f"pizza.{lang}.html").write_text(f"""<!doctype html>
<html lang="{lang}">
<meta charset="utf-8">
<meta name="viewport" content="width=device-width">
<title>{t["title"]}</title>
<link rel="stylesheet" href="pizza.css">

<header>
  <h1>{t["title"]}</h1>
  <p>{t["place"]}</p>
</header>

<div class="pizza">
{pieces}
</div>

<footer>
{bowls}
  <button class="oven">{t["oven"]}</button>
</footer>
""")
