"""Every CSS feature the control page knows of, and whether our engine has it: features.json, and the same in words.

    python features.py [folder of lilyframe-compiler/src] [folder of the last results of ours.py]

Where each answer comes from is said with it, for they are not of one kind:
- `edge`: right / asked, computed values compared with Edge 159's for the same page (the last whole run of ours.py);
- `drawn`: the engine's own word, supported.txt, what `CSS.supports` answers. It says that something is done with the property,
  not that all of it is drawn as Edge draws it: only the cells of drawn.html are compared by picture;
- `read`: a name the engine's sources read, that no case of the page asks;
- `known`: [Edge, here], whether each browser reads the name when it is asked (names.html), and `applied`, whether a rule with it
  colours an element that a script has put in that state. Missing until reference.py names and ours.py check have run.
- `never`: the engine reads the selector, and by its sources no element ever matches it.
The names are Chromium's: what Safari or Firefox alone have is not in it, neither as had nor as missing."""
import collections, glob, json, os, re, subprocess, sys, tempfile
HERE = os.path.dirname(os.path.abspath(__file__))
SRC = sys.argv[1] if len(sys.argv) > 1 else next((p for p in (os.path.join(HERE, *t, 'native/lilyframe-compiler/src') for t in (('..', '..'), ('..', 'lilyframe'), ('..',))) if os.path.isdir(p)), None)
RUN = sys.argv[2] if len(sys.argv) > 2 else os.environ.get('CSS_CONTROL_OUT') or os.path.join(tempfile.gettempdir(), 'css-control')
def said(name):
    with open(os.path.join(HERE, name), encoding='utf-8') as f: t = f.read()
    return json.loads(t[t.index('= ') + 2:].rstrip().rstrip(';'))
def asked_by_name():
    edge = said('edge-names.js') if os.path.exists(os.path.join(HERE, 'edge-names.js')) else None; here = ran('names')
    return edge, here
def ran(name):
    path = os.path.join(RUN, name, 'result.json')
    return json.load(open(path, encoding='utf-8')) if os.path.exists(path) else None
source = lambda name: open(os.path.join(SRC, name), encoding='utf-8').read()
gen, fam, tables, known, written = said('edge-gen.js'), said('edge-fam.js'), said('edge.js'), said('edge-known.js'), said('edge-written.js')
ours = {n: ran(n) for n in ('generator', 'families', 'tables', 'known', 'written')}
# The values the generator gives every property.
LOT = json.loads(subprocess.run(['node', '-e', "globalThis.window=globalThis;globalThis.document={getElementById:()=>null,createElement:()=>({style:{}}),head:{append(){}},body:{style:{}},documentElement:{}};globalThis.CSS={supports:()=>true};globalThis.getComputedStyle=()=>[];globalThis.location={hash:''};try{eval(require('fs').readFileSync(process.argv[1],'utf8'))}catch{}process.stdout.write(JSON.stringify(VALEURS.LOT))", os.path.join(HERE, 'generator.js')], capture_output=True, text=True, encoding='utf-8', check=True).stdout)

# ---- Properties. ----
drawn = {name for line in source('supported.txt').splitlines() for name in line.split('|')[0].split()}
NOTHING_ON_A_SCREEN = 'page page-orientation size speak buffered-rendering'.split()
def taken(code):
    out = []
    for c in code.split(' '):
        m = re.fullmatch(r'(.*?)~(\d+)', c)
        out.append(m[1] if m else c); out += [''] * (int(m[2]) if m else 0)
    return out
properties = []
for name in sorted(set(written['props']) | set(gen['props']) | drawn):
    row = {'name': name, 'drawn': name in drawn, 'in_edge': name in written['props'] or name in gen['props']}
    words = written['mots'].get(name) or (gen['props'][name][4] if name in gen['props'] and len(gen['props'][name]) > 4 else '')
    if words: row['keywords'] = [w for w in words.split() if w not in ('inherit', 'initial', 'unset', 'revert', 'revert-layer')]
    if ours['generator'] and name in ours['generator']['props']:
        c = ours['generator']['props'][name]['compte']; right = c['bon'] + c['ecrit']; row['edge'] = [right, right + c['trou'] + c['refuse'] + c['absent']]
    if name in NOTHING_ON_A_SCREEN: row['note'] = 'taken and read back; nothing to show on a screen'
    properties.append(row)

# ---- Functions: in how many properties Edge takes a value with each, and how many of those are right here. ----
functions = collections.OrderedDict()
def function(name, right, asked, example):
    f = functions.setdefault(name + '()', {'name': name + '()', 'edge': [0, 0], 'example': example}); f['edge'][0] += right; f['edge'][1] += asked
names_in = lambda text: {n.lower() for n in re.findall(r'(?<![\w-])(-?[a-zA-Z][\w-]*)\(', text)}
wrong = {(p, e[1]) for p, r in (ours['generator'] or {'props': {}})['props'].items() for e in r['faux'] if e[0] in 'tra'}
for p, code in written['props'].items():
    for value, c in zip(LOT, taken(code)):
        if c and '(' in value:
            for n in names_in(value): function(n, (p, value) not in wrong, 1, value)
for case in tables:
    kind, prop, way = case.split('|', 2); r = (ours['tables'] or {}).get('resultat', {}).get(case)
    if not tables[case][0]: continue  # (Edge takes no such writing there.)
    for n in names_in(way): function(n, bool(r and r[0] == 1), 1, f'{prop}: {way}')
read_by_the_grammar = sorted(set(re.findall(r'^([a-z-]+)\(\) = ', source('grammar.txt'), re.M)))
for n in read_by_the_grammar: functions.setdefault(n + '()', {'name': n + '()', 'read': True})

# ---- What families.js and known.js ask, by family: selectors, rules, media features, units… ----
groups = collections.OrderedDict()
for ref, run in ((fam, ours['families']), (known, ours['known'])):
    holes = {(f[0], f[1]) for f in run['faux']} if run else None
    for case in ref['cas']:
        family, name = case.split('|', 1); g = groups.setdefault(family, {'edge': [0, 0], 'cases': []}); good = None if holes is None else (family, name) not in holes
        g['edge'][0] += bool(good); g['edge'][1] += 1; g['cases'].append([name, good])
        if good is None: g['not_run'] = True
listed = lambda name: re.findall(r'"([\w-]+)"', re.search(r'const ' + name + r': &\[&str\] =\s*&\[(.*?)\];', source('selector.rs'), re.S)[1])
asked = lambda family, pattern: collections.Counter(n for name, _ in groups.get(family, {'cases': []})['cases'] for n in set(re.findall(pattern, name)))
# (`Known::AtRest` in selector.rs: read, and matched by nothing. The host's two are matched where its shadow tree is.)
NEVER = set(listed('AT_REST')) - {'hover', 'active', 'focus', 'focus-visible', 'focus-within', 'host', 'host-context'}
in_cases = asked('Selectors', r'(?<!:):([a-z-]+)')
pseudo_classes = [{'name': ':' + n + ('()' if n in listed('WITH_ARGUMENTS') else ''), 'cases': in_cases.get(n, 0), **({} if in_cases.get(n) else {'read': True}), **({'never': True} if n in NEVER else {}), **({'note': 'nor in Edge, by what a script reads: a visited link is told to no one'} if n == 'visited' else {})} for n in sorted(set(listed('AT_REST') + listed('STRUCTURAL') + listed('WITH_ARGUMENTS')))]
in_cases = asked('Pseudo-elements', r'::?([a-z-]+)') + asked('Pseudo-elements laid out', r'::?([a-z-]+)')
pseudo_elements = [{'name': '::' + n, 'cases': in_cases.get(n, 0), **({} if in_cases.get(n) else {'read': True})} for n in listed('PSEUDO_ELEMENTS')] + [{'name': '::view-transition' + n, 'cases': len(groups.get('View transitions', {'cases': []})['cases'])} for n in ('', '-group()', '-group-children()', '-image-pair()', '-old()', '-new()')]
rules = {'@' + r for r in re.findall(r'"(media|supports|container|layer|scope|property|starting-style|counter-style|keyframes|font-face|font-feature-values|import|namespace|page|position-try|charset|function|view-transition)"', source('css_parser.rs') + source('cascade.rs'))}
FAMILY_OF = {'@function': 'Functions that ask their container', '@view-transition': 'Between two documents'}
at_rules = [{'name': r, **({'edge': groups[f]['edge']} if (f := FAMILY_OF.get(r, r)) in groups else {'read': True})} for r in sorted(rules)]
arms = source('cascade.rs'); at = arms.index('("orientation", Some("portrait"))'); arms = arms[at:arms.index('_ => false,', at)]
constant = set(re.findall(r'"([\w-]+)"', arms[arms.index('("prefers-reduced-transparency"'):arms.index('=> true,')])) - {'no-preference', 'none', 'scroll', 'fast', 'browser', 'srgb', 'standard', '0'}
in_cases = asked('@media', r'(-?[a-z][a-z-]+)(?= *[:<>=)])')
media = [{'name': n, 'cases': sum(k for c, k in in_cases.items() if c in (n, 'min-' + n, 'max-' + n)), **({'note': 'one answer, whatever the system says'} if n in constant else {})} for n in sorted({'width', 'height', 'device-width', 'device-height', 'aspect-ratio', 'resolution', '-webkit-device-pixel-ratio', 'color', 'pointer', 'any-pointer', 'hover', 'any-hover', 'orientation', 'scripting', 'prefers-color-scheme', 'prefers-reduced-motion'} | constant)]
units = sorted({m for name, _ in groups['Units']['cases'] for m in re.findall(r'width: 2([a-z]+)', name)})
# ---- What each browser says when it is asked by name, put with the rows above; a name Edge knows and nothing here reads gets its own. ----
edge_names, our_names = asked_by_name()
if edge_names:
    for rows, start in ((pseudo_classes, (':',)), (pseudo_elements, ('::',)), (at_rules, ('@',)), (media, ('(',))):
        bare = lambda n: re.sub(r'\(.*', '', n.strip('()') if start == ('(',) else n)
        have = {bare(r['name']): r for r in rows}
        for n, k in edge_names['known'].items():
            if not n.startswith(start) or start == (':',) and n.startswith('::'): continue
            row = have.get(bare(n))
            if row is None: rows.append(row := {'name': n.strip('()') if start == ('(',) else n, 'cases': 0}); have[bare(n)] = row
            row['known'] = [k, our_names['known'].get(n) if our_names else None]
            if n in edge_names['applied']: row['applied'] = [edge_names['applied'][n], our_names['applied'].get(n) if our_names else None]
        rows.sort(key=lambda r: r['name'])
out = {'compared_with': gen['agent'], 'results_from': RUN.replace('\\', '/'), 'properties': properties, 'functions': [functions[k] for k in sorted(functions)], 'units': units, 'pseudo_classes': pseudo_classes, 'pseudo_elements': pseudo_elements, 'at_rules': at_rules, 'media_features': media, 'families': groups}
with open(os.path.join(HERE, 'features.json'), 'w', encoding='utf-8', newline='\n') as f: json.dump(out, f, ensure_ascii=False, indent=1)
inside = [p for p in properties if p['in_edge']]; missing = [p['name'] for p in inside if not p['drawn']]
print(f"{len(inside)} properties Edge has: {len(inside) - len(missing)} the engine says it does something with, {len(missing)} it only keeps and reads back.\nNot drawn: {', '.join(missing)}")
print(f"Functions: {len(functions)}, {sum('edge' in f for f in functions.values())} of them asked by the page. Units: {len(units)}. Pseudo-classes: {len(pseudo_classes)}. Pseudo-elements: {len(pseudo_elements)}. At-rules: {', '.join(r['name'] for r in at_rules)}. Media features: {len(media)}.")
print('Read, and matched by no element:', ', '.join(r['name'] for r in pseudo_classes if r.get('never')))
if our_names:
    lost = [r['name'] for rows in (pseudo_classes, pseudo_elements, at_rules, media) for r in rows if r.get('known') == [True, False]]
    print('Known to Edge and not here:', ', '.join(lost) or 'none'); print('A state Edge applies and not here:', ', '.join(r['name'] for r in pseudo_classes if (r.get('applied') or [0, 1])[0] is True and r['applied'][1] is not True) or 'none')
else: print('(names.html has not run in both browsers yet: what Edge alone knows is not in the list.)')
for name, g in groups.items(): print(f"{name}: " + ('not run' if g.get('not_run') else f"{g['edge'][0]} / {g['edge'][1]}"))
