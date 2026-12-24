# Draws the pizza of the demonstration, once: the dough before and after the oven, the burnt one, and the four toppings, as small SVG
# files; then the places of the 28 pieces, printed as the HTML that pizza.en.html and pizza.fr.html hold. Nothing of this is published.
# python3 pizza.py <folder of the drawings>
import math, random, sys
from pathlib import Path

out = Path(sys.argv[1])

def blob(cx, cy, r, rough, points, seed, turn=0):
    """A closed smooth line around a point, a little irregular: Catmull-Rom, written as cubic curves."""
    rnd = random.Random(seed)
    ring = []
    for i in range(points):
        a = turn + math.tau * i / points
        k = r * (1 + rnd.uniform(-rough, rough))
        ring.append((cx + k * math.cos(a), cy + k * math.sin(a)))
    d = f"M{ring[0][0]:.1f} {ring[0][1]:.1f}"
    for i in range(points):
        p0, p1, p2, p3 = (ring[(i + k) % points] for k in (-1, 0, 1, 2))
        d += "C" + " ".join(f"{v:.1f}" for v in (p1[0] + (p2[0] - p0[0]) / 6, p1[1] + (p2[1] - p0[1]) / 6, p2[0] - (p3[0] - p1[0]) / 6, p2[1] - (p3[1] - p1[1]) / 6, *p2))
    return d + "Z"

def svg(name, size, body):
    (out / name).write_text(f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {size}">{body}</svg>\n')

def path(d, fill, more=""):
    return f'<path fill="{fill}" d="{d}"{more}/>'

# ---- the pizza: before the oven, after it, and forgotten in it
CHEESE = [(196, 118, 40), (118, 158, 34), (284, 164, 36), (160, 226, 42), (246, 246, 40), (112, 268, 30), (196, 312, 34), (300, 276, 26), (214, 182, 22)]
raw = path(blob(200, 200, 195, .012, 22, 3), "#EFCB95") + path(blob(200, 200, 172, .014, 20, 8), "#E2B577") + path(blob(200, 200, 164, .022, 24, 5), "#DB4A2F")
raw += path(blob(204, 206, 120, .09, 13, 21), "#E25C3C")
for i, (x, y, r) in enumerate(CHEESE): raw += path(blob(x, y, r, .06, 9, 40 + i), "#FFF6E3")
svg("raw.svg", "400 400", raw)

rnd = random.Random(12)
baked = path(blob(200, 200, 197, .014, 22, 3), "#D08A3E") + path(blob(200, 200, 172, .014, 20, 8), "#B96F2B") + path(blob(200, 200, 165, .024, 24, 5), "#C4391F")
for i in range(26):
    a, r = math.tau * i / 26 + rnd.uniform(-.09, .09), rnd.uniform(180, 188)
    baked += path(blob(200 + r * math.cos(a), 200 + r * math.sin(a), rnd.uniform(3.5, 9), .25, 7, 90 + i), "#9A5420" if i % 3 else "#7E3F17")
for i, (x, y, r) in enumerate(CHEESE): baked += path(blob(x, y, r * 1.34, .11, 11, 60 + i), "#FFC95C")
for i, (x, y, r) in enumerate(CHEESE): baked += path(blob(x - r * .2, y + r * .1, r * .72, .12, 9, 70 + i), "#FFDB85")
for i in range(17):
    x, y, r = rnd.choice(CHEESE)
    baked += path(blob(x + rnd.uniform(-r, r) * .8, y + rnd.uniform(-r, r) * .8, rnd.uniform(3, 7.5), .25, 7, 120 + i), "#D68A2C")
svg("baked.svg", "400 400", baked)

burnt = path(blob(200, 200, 198, .02, 22, 3), "#1B1310", ' fill-opacity=".97"') + path(blob(200, 200, 168, .03, 24, 5), "#2A1C16", ' fill-opacity=".72"')
for i in range(30):
    a, r = math.tau * i * .618, 176 * math.sqrt((i + .5) / 30)
    burnt += path(blob(200 + r * math.cos(a), 200 + r * math.sin(a), rnd.uniform(5, 15), .3, 8, 200 + i), "#0D0908" if i % 4 else "#4A3026", ' fill-opacity=".8"')
svg("burnt.svg", "400 400", burnt)

# ---- the toppings
svg("basil.svg", "44 56", path("M22 2C35 11 42 25 38 39 35 49 28 54 22 55 16 54 9 49 6 39 2 25 9 11 22 2Z", "#2E8B4F") + path("M22 2C35 11 42 25 38 39 35 49 28 54 22 55Z", "#26784A")
    + '<path fill="none" stroke="#8CCB84" stroke-width="1.7" stroke-linecap="round" d="M22 9V50M22 21l8-6M22 21l-8-6M22 32l10-7M22 32l-10-7M22 42l8-6M22 42l-8-6"/>')
svg("olive.svg", "34 34", '<path fill="#33263F" fill-rule="evenodd" d="M17 1a16 16 0 1 0 0 32 16 16 0 0 0 0-32Zm0 9.500a6.500 6.500 0 1 1 0 13 6.500 6.500 0 0 1 0-13Z"/><path fill="none" stroke="#7D6A90" stroke-width="2.400" stroke-linecap="round" d="M6.500 12.500A11.500 11.500 0 0 1 14 5.900"/>')
svg("mushroom.svg", "52 46", path("M2 24C2 10 13 2 26 2s24 8 24 22c0 5-6 6-12 4l-4-1v12c0 4-4 6-8 6s-8-2-8-6V27l-4 1C8 30 2 29 2 24Z", "#F4E4CB")
    + '<path fill="none" stroke="#B4875A" stroke-width="2.200" stroke-linejoin="round" d="M2 24C2 10 13 2 26 2s24 8 24 22c0 5-6 6-12 4l-4-1v12c0 4-4 6-8 6s-8-2-8-6V27l-4 1C8 30 2 29 2 24Z"/><path fill="none" stroke="#C9A077" stroke-width="2" stroke-linecap="round" d="M9 22c3-6 9-9 17-9s14 3 17 9"/>')
svg("pineapple.svg", "50 38", path("M3 9C15 1 35 1 47 9 45 19 42 27 38 34 30 38 20 38 12 34 8 27 5 19 3 9Z", "#FFD93F") + path("M3 9C15 1 35 1 47 9l-1.500 5C34 6 16 6 4.500 14Z", "#F2B829")
    + '<path fill="none" stroke="#E3A21F" stroke-width="1.900" stroke-linecap="round" d="M16 13l4 19M25 11.500v22M34 13l-4 19"/>')

# ---- where the 28 pieces fall: three rings, the four kinds in turn, so that no two of them touch
KINDS, rnd = ["basil", "olive", "mushroom", "pineapple"], random.Random(29)
places = []
for ring, (r, n, turn) in enumerate([(11.5, 4, .35), (25.5, 10, .1), (37.4, 14, .24)]):
    for i in range(n):
        a = turn + math.tau * i / n + rnd.uniform(-.05, .05)
        places.append((50 + (r + rnd.uniform(-.8, .8)) * math.cos(a), 50 + (r + rnd.uniform(-.8, .8)) * math.sin(a), KINDS[(i + ring) % 4]))
for kind in KINDS:
    mine = [p for p in places if p[2] == kind]
    line = " ".join(f'<i class="{kind}" style="--x:{x:.1f}%;--y:{y:.1f}%;--a:{rnd.randrange(-170, 180)}deg;--n:{i}"></i>' for i, (x, y, _) in enumerate(mine))
    print("    " + line)
