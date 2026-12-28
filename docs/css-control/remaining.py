# Writes reste.md: what our engine still answers otherwise than Edge, from the last run of the control page.
#   python remaining.py <tables json> <generator json> <families json> <known json> <written json> <drawn json>
import collections, json, sys, time
tables, gen, fam, known, written, drawn = (json.load(open(p, encoding='utf-8')) for p in sys.argv[1:7])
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
w(f"| units, selectors, rules, cascade, animated values | {f['bon'] + f['ecrit'] + f['trou']} | {f['bon'] + f['ecrit']} | {f['trou']} |")
MORE = (('flips, tracks, pseudo-elements, functions, view transitions', known), ('a style read back', written), ('what is drawn, by its picture', drawn))
for name, part in MORE: w(f"| {name} | {part['bilan']['bon'] + part['bilan']['trou']} | {part['bilan']['bon']} | {part['bilan']['trou']} |")
w('')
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
# Why a case of these is a hole, where that is known: by the start of its family and name.
REASONS = {
    ('Transitions that flip', 'margin-block: 12px to 10px auto'): "Edge gives the margin of its last layout there: the same change reads `12px`, `auto` or `0px` by what is beside the box, and `0px` once the style is still. Here it is what the box has.",
    ('Transitions that flip', 'margin-inline: 12px to 10px auto'): "The same.",
    ('SVG', 'a text on a path'): "The letters are where Edge has them, turned as they are there; the edges of turned letters are smoothed a little otherwise.",
    ('Letters stroked', 'small'): "The strokes are the same; those of small letters are smoothed in colors in Edge (ClearType), in grays here.",
    ('Alternates of a font', 'chosen by the letters beside'): "Gabriola chooses these letters by those beside them (its contextual substitutions). Here a feature changes a letter for another whatever is beside it, and several letters for one (ligatures); the rest would take a step of shaping of its own.",
    ('Alternates of a font', 'chosen by the letters beside, by the feature'): "The same.",
    ('Corners', 'transformed'): "The corners are alike; the stripes of the gradient in them are not: Edge works out a turned gradient at each pixel of the screen (jagged edges), here it is a picture that is turned (smooth ones). It would take gradients drawn by the graphics card.",
}
for name, part in MORE:
    if part['faux']:
        w(f"\n## {name[0].upper() + name[1:]}: {part['bilan']['trou']} cases\n")
        for c in part['faux'][:400]: w(f'- `{c[0]}`, `{c[1]}`: {cell(c[2])} here' + (f', {cell(c[3])} in Edge' if c[3] else '') + (f'. {REASONS[c[0], c[1]]}' if (c[0], c[1]) in REASONS else ''))
# What no case counts, said here so that nobody takes the count for all of CSS.
import os
HERE = os.path.dirname(os.path.abspath(__file__))
def kept_only():
    # The properties the engine keeps and reads back, and does nothing with (features.py: `drawn` false).
    path = os.path.join(HERE, 'features.json')
    return [p['name'] for p in json.load(open(path, encoding='utf-8'))['properties'] if p['in_edge'] and not p['drawn']] if os.path.exists(path) else []
KEPT = kept_only()
if KEPT: w(f'\n## Read, no effect: {len(KEPT)} properties\n\nThe page counts what is read back of them, which is right. They are not supported: nothing is laid out, drawn or done by them.\n\n' + ', '.join(f'`{p}`' for p in KEPT) + '\n')
KNOWN = [
    "These states are read in a style sheet and no element is ever in them; the page asks none of them of an element that is in one: `:playing`, `:paused`, `:muted`, `:seeking`, `:buffering`, `:stalled`, `:volume-locked`, `:picture-in-picture`, `:autofill`, `:current`, `:past`, `:future`, `:window-inactive`.",
    "Edge knows these names and our engine does not: `:-webkit-any()`, `:interest-source`, `:interest-target`, `:target-after`, `:target-before`, `:target-current`, `:xr-overlay`, `::search-text`.",
    "The pointer on the shapes of an inline svg: one that is in a plane seen in depth (`perspective`) takes the pointer as a whole; one an `<img>` or a background shows has no shape for it, as in Edge.",
    "`systemLanguage` in an svg's `switch`: English and French are taken for the user's languages, whatever the browser's are (`navigator.language` has them; the svg engine is not told).",
    "Letters that stand on a vertical line are smoothed in colors down the screen here, across it in Edge.",
    "`revert-rule` of a longhand whose shorthand is in the same rule: the shorthand's value stays (Edge rolls it back too).",
    "Forms: what a custom element says of its validity (`ElementInternals.setValidity()`) is taken and not judged; the bubble Edge shows under a wrong field is not drawn; a comma typed as a number's point (French) is refused.",
]
if KNOWN: w('\n## Known, and not seen by the page\n'); [w('- ' + line) for line in KNOWN]
open(sys.argv[7] if len(sys.argv) > 7 else 'reste.md', 'w', encoding='utf-8', newline='\n').write('\n'.join(out) + '\n'); print(len(out), 'lines;', bad, 'of the generator,', f['trou'], 'of the families,', ', '.join(f"{p['bilan']['trou']} of {n}" for n, p in MORE))
