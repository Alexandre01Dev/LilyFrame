"""Writes the club's two drawings of Heron: the plan, seen from above (crew/heron.svg), and the side, plank by plank (log/hull.css)."""
import os
from hull import STRAKES, fit, hull, sheer, stem
HERE = os.path.dirname(os.path.abspath(__file__)); f = lambda v: f'{v:.1f}'.rstrip('0').rstrip('.')

def curve(P, first='M'):
    a, b, c, d = fit(P); g = lambda q: ' '.join(f(v) for v in q); return f'{first}{g(a)}C{g(b)} {g(c)} {g(d)}'

# ---- The plan. 138 px to the metre, the bow to the left, starboard above.
K, X0, Y0 = 138, 26, 150; INK, PAPER = '#22323B', '#F4EDDF'
P = lambda x, y: (X0 + x * K, Y0 - y * K)
half = lambda x: max(0, min(((abs(sheer(i / 400)[0] - x), sheer(i / 400)[1]) for i in range(401)))[1])      # the half breadth at x
out = []; add = lambda d, w=1, o=1, fill='none': out.append(f'<path d="{d}" fill="{fill}" stroke="{INK}" stroke-width="{w}" stroke-opacity="{o}" stroke-linejoin="round"/>')
edge = lambda t, s, inset=0: [P(hull(i / 60, t)[0] + inset * (1 - i / 60), s * max(0, hull(i / 60, t)[1] - inset)) for i in range(61)]
ln = lambda *pts: 'M' + 'L'.join(' '.join(f(v) for v in P(*p)) for p in pts)
out.append(f'<path d="{curve(edge(1, 1))}{curve(edge(1, -1)[::-1], "L")}Z" fill="{PAPER}"/>')
for t in STRAKES[1:-1]:                                             # the seams of the planks
    for s in (1, -1): add(curve(edge(t, s)), .7, .42)
for i in range(15):                                                 # the ribs
    x = .62 + i * .262; h = half(x) - .05
    if h > .08: add(ln((x, h), (x, -h)), .7, .42); add(ln((x + .028, h), (x + .028, -h)), .7, .42)
add(ln((.5, .035), (4.42, .035)), .8, .7); add(ln((.5, -.035), (4.42, -.035)), .8, .7)          # the keelson
def bench(x, w, inset=.045):
    a, b = half(x) - inset, half(x + w) - inset
    out.append(f'<path d="{ln((x, a), (x + w, b), (x + w, -b), (x, -a))}Z" fill="{PAPER}" stroke="{INK}" stroke-width="1.1" stroke-linejoin="round"/>')
    for k in (.33, .66): add(ln((x + w * k, a - .05), (x + w * k, -b + .05)), .5, .3)
bench(1.12, .24); bench(2.02, .25); bench(2.98, .25)
a, b = half(3.72) - .045, half(4.44) - .045                         # the bench of the stern, three sides of a square
out.append(f'<path d="{ln((3.5, half(3.5) - .045), (3.5, half(3.5) - .3), (4.1, half(4.1) - .33), (4.1, -half(4.1) + .33), (3.5, -half(3.5) + .3), (3.5, -half(3.5) + .045), (4.0, -half(4.0) + .045), (4.47, -half(4.47) + .045), (4.47, half(4.47) - .045), (4.0, half(4.0) - .045))}Z" fill="{PAPER}" stroke="{INK}" stroke-width="1.1" stroke-linejoin="round"/>')
out.append(f'<path d="{ln((1.62, .045), (2.92, .045), (2.92, -.045), (1.62, -.045))}Z" fill="{PAPER}" stroke="{INK}" stroke-width="1.1"/>'); add(ln((1.72, 0), (2.82, 0)), 1.4)        # the case of the centreboard
cx, cy = P(1.24, 0); out.append(f'<circle cx="{f(cx)}" cy="{f(cy)}" r="8.5" fill="{PAPER}" stroke="{INK}" stroke-width="1.1"/><circle cx="{f(cx)}" cy="{f(cy)}" r="5" fill="{INK}"/>')      # the mast
for s in (1, -1): add(curve(edge(1, s, .045)), .8, .8)              # the gunwale, inside then outside
add(curve(edge(1, 1)), 2); add(curve(edge(1, -1)), 2); add(ln((4.55, half(4.55)), (4.55, -half(4.55))), 2.4)
add(ln((-.05, 0), (.42, 0)), 1.6); add(ln((0, half(0)), (0, -half(0))), 2)      # the stem
out.append(f'<path d="{ln((4.55, .03), (4.98, .018), (4.98, -.018), (4.55, -.03))}Z" fill="{INK}"/>')                    # the rudder
def leader(x, y, up):                                               # from a place to its name
    a = P(x, y); y2 = 6 if up else 294; out.append(f'<path d="M{f(a[0])} {f(a[1])}V{y2}" fill="none" stroke="{INK}" stroke-width=".9"/><circle cx="{f(a[0])}" cy="{f(a[1])}" r="3.2" fill="{INK}"/>')
leader(1.24, .24, True); leader(3.1, .42, True); leader(2.14, -.42, False); leader(3.74, -.5, False)
os.makedirs(HERE + '/../source/crew', exist_ok=True)
open(HERE + '/../source/crew/heron.svg', 'w').write(f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 720 300" width="720" height="300">\n' + '\n'.join(out) + '\n</svg>\n'); print(len('\n'.join(out)))

# ---- The side. The same boat, 138 px to the metre, the bow to the left: a shape for each plank, and the lines over them.
K, X0, Z0 = 138, 8, 1.13; Q = lambda p: (X0 + p[0] * K, (Z0 - p[2]) * K)
row = lambda t: [Q(hull(i / 60, t)) for i in range(61)]
pct = lambda x, y: f'{x / 6.48:.2f}% {y / 1.6:.2f}%'
shapes = [f'.p{i + 1} {{ clip-path: polygon({", ".join(pct(*p) for p in row(STRAKES[i + 1])[::3] + row(STRAKES[i])[::-3])}) }}' for i in range(7)]
os.makedirs(HERE + '/../source/log', exist_ok=True)
open(HERE + '/../source/log/hull.css', 'w').write('/* The planks of Heron, from the keel (1) to the top (7), in a box of 648 by 160: the numbers are shares of it */\n' + '\n'.join(shapes) + '\n')
side = []; DARK = '#0B1F18'
line = lambda t, w, o, c=DARK, dy=0: side.append(f'<path d="{curve([(x, y + dy) for x, y in row(t)])}" fill="none" stroke="{c}" stroke-width="{w}" stroke-opacity="{o}"/>')
for t in STRAKES[1:-1]: line(t, 3.4, .16, dy=2.2); line(t, 1.1, .6); line(t, .9, .22, '#fff', -1.1)      # the edge of a plank, its shadow and the light on it
for i, t in enumerate(STRAKES[1:-1]):                                                                     # the rivets, one line of them at each rib
    for j in range(15):
        u = .10 + j * .061; x, y = Q(hull(u, t)); side.append(f'<circle cx="{f(x)}" cy="{f(y - 4)}" r=".9" fill="{DARK}" fill-opacity=".45"/>')
spine = [Q((stem(i / 30)[0], 0, stem(i / 30)[1])) for i in range(30, -1, -1)]; foot = row(0)               # the stem, the keel and the transom in one piece of larch
back = [Q(hull(1, t)) for t in (0, 1)]; wood = f'{curve(spine)}{curve(foot, "L")}L{f(back[1][0])} {f(back[1][1])}'
side.append(f'<path d="{wood}" fill="none" stroke="{DARK}" stroke-width="7.6" stroke-opacity=".5" stroke-linejoin="round"/><path d="{wood}" fill="none" stroke="#C99A62" stroke-width="6" stroke-linejoin="round"/>')
line(1, 5, 1, '#C99A62'); line(1, .8, .6, DARK, 2.6)                                                       # the gunwale
for x in (176, 494):                                                                                       # two trestles, under the ribs
    y = min(row(0), key=lambda p: abs(p[0] - x))[1] + 5; W = '#D8B584'
    side.append(f'<g stroke="{DARK}" stroke-opacity=".55" stroke-width="1" fill="{W}"><path d="M{x - 26} {f(y + 9)}L{x - 40} 194h8L{x - 18} {f(y + 9)}ZM{x + 26} {f(y + 9)}L{x + 40} 194h-8L{x + 18} {f(y + 9)}Z"/><path d="M{x - 32} {f(y + 24)}h64v6h-64Z"/><path d="M{x - 38} {f(y)}h76v10h-76Z"/></g>')
open(HERE + '/../source/log/side.svg', 'w').write('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 648 194" width="648" height="194">\n' + '\n'.join(side) + '\n</svg>\n'); print(len('\n'.join(side)), len('\n'.join(shapes)))
