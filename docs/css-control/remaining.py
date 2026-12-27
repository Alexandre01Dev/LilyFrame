# Writes reste.md: what our engine still answers otherwise than Edge, from the last run of the control page.
#   python remaining.py <tables json> <generator json> <families json>
import collections, json, sys, time
tables, gen, fam = (json.load(open(p, encoding='utf-8')) for p in sys.argv[1:4])
# Why a property's hole is one, where it is known.
WHY = {}
out = []; w = out.append
b = tables['bilan'] if 'bilan' in tables else tables
f = fam['bilan']; B = gen['total']
w('# What is left\n'); w(f'Made by `remaining.py` on {time.strftime("%Y-%m-%d %H:%M")}, from the control page in our browser against Edge 159.\n')
w('| part of the page | cases Edge takes | right | holes |\n|---|---:|---:|---:|')
w(f"| tables | {b['bon'] + b['trou'] + b['absent']} | {b['bon']} | {b['trou'] + b['absent']} |")
bad = B['trou'] + B['refuse'] + B['absent']; ok = B['bon'] + B['ecrit']
w(f"| generator | {ok + bad} | {ok} ({B['ecrit']} the same color written otherwise) | {bad} |")
w(f"| units, selectors, rules, cascade, animated values | {f['bon'] + f['ecrit'] + f['trou']} | {f['bon'] + f['ecrit']} | {f['trou']} |\n")
w(f"The generator tries {sum(B.values())} values: Edge refuses {sum(B.values()) - ok - bad} of them, and our engine takes {B['trop']} of those.\n")
rows = {p: r for p, r in gen['props'].items() if r['compte']['trou'] + r['compte']['refuse'] + r['compte']['absent'] + r['compte']['trop']}
cell = lambda s: '`' + str(s).replace('|', '\\|').replace('`', "'")[:110] + '`' if str(s) else '(nothing)'
w(f'## Generator: {bad} holes\n')
if bad:
    w('| property | value | here | Edge | why |\n|---|---|---|---|---|')
    for p, r in rows.items():
        for e in [e for e in r['faux'] if e[0] in 'tra']: w(f"| `{p}` | {cell(e[1])} | {cell(e[2])} | {cell(e[3])} | {WHY.get(p, '')} |")
extra = [(p, r['compte']['trop']) for p, r in rows.items() if r['compte']['trop']]
w(f"\n## Taken here, refused by Edge: {B['trop']} values\n\n" + (', '.join(f'`{p}` ×{k}' for p, k in extra) or 'None.') + '\n')
FAM = [
]
w(f"## Units, selectors, rules, cascade, animated values: {f['trou']} cases\n")
left = list(fam['faux'])
for test, note in FAM:
    those = [c for c in left if test(c[0], c[1])]; left = [c for c in left if c not in those]
    if those: w(f'- {note}'); [w(f'  - `{c[1]}`: {cell(c[2])} here, {cell(c[3])} in Edge') for c in those]
for c in left: w(f'- `{c[1]}`: {cell(c[2])} here, {cell(c[3])} in Edge')
w('\n## Known, and not seen by the page\n')
for l in ['`getComputedStyle(grid).gridTemplateColumns` gives the tracks as written (`1fr 2fr`); Edge gives them laid out (`100px 200px`). Needs the layout\'s sizes from the core.',
 'The width and the height of a pseudo-element (`::before`, `::picker(select)`) are read as written (`auto`, `fit-content`), not as laid out.',
 'A script that reads back what it wrote in `element.style`, or the `style` attribute, gets its own words (`#ff0000`, `RED`, `calc(1px * 2 + 10%)`); Edge writes them anew (`rgb(255, 0, 0)`, `red`, `calc(10% + 2px)`).',
 'Told right but not drawn: gap decorations (`rule-*`, `row-rule-*`), `mask-mode: luminance`, a gradient as `list-style-image`.',
 '`corner-shape` with `overflow: hidden` and a border: what the box holds goes over the inside of the border at its corners.',
 '`transition-behavior: allow-discrete` moves `display` alone; the other properties that switch halfway change at once.',
 'The first color of the new notations (`oklch()`...) that a script brings to a page without any starts its transition from black on an element that holds no text.',
 '`@container` inside `@function` is ignored.',
 'A view transition is for a change within a page. Between two documents (`@view-transition { navigation: auto }`), the new page opens at once; no group is put in another (`view-transition-group: nearest`); one asked for in an iframe, in a page scrolled sideways or magnified by a pinch is skipped, its change made at once.']: w(f'- {l}')
open(sys.argv[4] if len(sys.argv) > 4 else 'reste.md', 'w', encoding='utf-8', newline='\n').write('\n'.join(out) + '\n'); print(len(out), 'lines;', bad, 'of the generator,', f['trou'], 'of the families')
