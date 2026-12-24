# Draws the pond at rest that closes the page (pond.svg): leaves on still water, two lotuses, a few fireflies. Numbers only, no picture
# taken from anywhere. python3 pond.py <pond.svg>
import math, random, sys

rnd, W, H = random.Random(26), 1600, 520
n = lambda v: f"{v:.1f}".rstrip("0").rstrip(".")
far = lambda y: .3 + .95 * max(0, y) / H            # how near a place is: small and flat at the top, large at the bottom
flat = lambda y: .17 + .15 * max(0, y) / H          # how open a circle on the water looks there

def smooth(points):
    """A line through the middles of these points, each point drawing it to itself."""
    middle = lambda a, b: f"{n((a[0] + b[0]) / 2)} {n((a[1] + b[1]) / 2)}"
    return f"{n(points[0][0])} {n(points[0][1])}" + "".join(f"Q{n(b[0])} {n(b[1])} {middle(b, c)}" for b, c in zip(points[1:], points[2:])) + f"L{n(points[-1][0])} {n(points[-1][1])}"

def leaf(x, y, size, turn):
    """A leaf of a water lily: a round one with its cut, lying flat, thicker towards us, with its veins."""
    r, k, cut = size * far(y), flat(y), .2
    ring = [(turn + cut + (math.tau - 2 * cut) * i / 22, 1 + rnd.uniform(-.014, .014)) for i in range(23)]
    at = lambda a, q: (x + r * q * math.cos(a), y + r * q * k * math.sin(a))
    line = "M" + smooth([at(turn, .08)] * 2 + [at(a, q) for a, q in ring]) + "Z"
    veins = "".join(f"M{n(at(turn, .08)[0])} {n(at(turn, .08)[1])}L{n(px)} {n(py)}" for px, py in (at(turn + math.tau * (i + 1) / 10, .86) for i in range(9)))
    lit = sorted((at(a, q) for a, q in ring if math.sin(a) < .1), key=lambda one: one[0])
    rim = "M" + smooth(lit)
    deep = r * .05
    return (f'<path fill="#04100F" fill-opacity=".55" d="{line}" transform="translate(0 {n(deep * 2.6)})"/><path fill="#0A2C26" d="{line}" transform="translate(0 {n(deep)})"/><path fill="url(#leaf)" d="{line}" stroke="url(#leaf)" stroke-width="{n(r * .03)}" stroke-linejoin="round"/>'
            f'<path fill="none" stroke="#7CC49A" stroke-opacity=".16" stroke-width="{n(max(.7, r * .012))}" d="{veins}"/><path fill="none" stroke="#9BDDB4" stroke-opacity=".34" stroke-width="{n(max(.8, r * .014))}" stroke-linecap="round" d="{rim}"/>')

PETALS = [("M0 0C-34-2-86-20-104-54-70-62-22-46 0 0Z", "#C9527F"), ("M0 0C-24-14-66-52-70-98-36-90-6-52 0 0Z", "#DE6A97"), ("M0 0C-16-26-40-74-28-122-2-100 10-46 0 0Z", "#EC7FAA")]
def lotus(x, y, size, open_=1.0):
    k = size * far(y)
    both = lambda d, fill: f'<path fill="{fill}" d="{d}"/><path fill="{fill}" d="{d}" transform="scale(-1 1)"/>'
    body = "".join(both(d, c) for d, c in PETALS) + '<path fill="#F9A9C6" d="M0 2C-22-22-24-78 0-124 24-78 22-22 0 2Z"/>' + both("M0 6C-20-6-46-34-46-70-20-60-2-30 0 6Z", "#F78BB6") + '<path fill="#FFD0E0" d="M0 8C-15-8-17-44 0-76 17-44 15-8 0 8Z"/>'
    return f'<g transform="translate({n(x)} {n(y)}) scale({n(k * open_)} {n(k)})">{body}</g>', f'<g transform="translate({n(x)} {n(y + 10 * k)}) scale({n(k * open_)} {n(-k * .62)})" opacity=".13">{body}</g>'

LEAVES = [(1420, 190, 150, 2.2), (1268, 214, 120, .6), (1560, 236, 190, 2.9), (250, 214, 130, .9), (96, 250, 170, 2.4), (1170, 262, 96, 1.9), (1372, 300, 196, 1.2), (392, 286, 120, 2.7), (-10, 372, 230, .5), (232, 392, 190, 1.7), (1596, 400, 230, 2.1), (1204, 404, 150, .3), (1420, 470, 210, 2.6), (30, 520, 240, 2.5)]
flower, under = zip(*[lotus(1376, 296, .98), lotus(238, 388, .5, .5)])
streaks = "".join(f'<ellipse cx="{n(rnd.uniform(0, W))}" cy="{n(y)}" rx="{n(rnd.uniform(26, 150) * far(y))}" ry="{n(.5 + .9 * far(y))}" fill-opacity="{rnd.uniform(.02, .075):.3f}"/>' for y in sorted(rnd.uniform(90, H) for _ in range(70)))
flies = "".join(f'<circle cx="{x}" cy="{y}" r="{r * 9}" fill="url(#fly)"/><circle cx="{x}" cy="{y}" r="{r}" fill="#FFF0B8"/>' for x, y, r in [(1130, 150, 2), (1236, 96, 1.6), (1500, 118, 1.8), (430, 150, 1.8), (330, 84, 1.4)])
open(sys.argv[1], "w").write(f'''<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {W} {H}">
<defs><linearGradient id="leaf" x2="0" y2="1"><stop stop-color="#1C6349"/><stop offset="1" stop-color="#0F4236"/></linearGradient><radialGradient id="fly"><stop stop-color="#FFD766" stop-opacity=".55"/><stop offset="1" stop-color="#FFD766" stop-opacity="0"/></radialGradient></defs>
<g fill="#CDEDE6">{streaks}</g>{"".join(under)}{"".join(leaf(*one) for one in sorted(LEAVES, key=lambda one: one[1]))}{"".join(flower)}{flies}</svg>
''')
