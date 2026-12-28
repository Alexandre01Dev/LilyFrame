# From what performance.py measured (perf.json), writes perf-data.js (the page's tables) and performance.md.
#   python perf_report.py <perf.json> [<engine memory, tsv>] [<causes, md>]     causes.md of this folder when none is named
import collections, json, os, statistics, sys
median = lambda l: statistics.median(l) if l else None
raw = json.load(open(sys.argv[1], encoding='utf-8'))
# (Until 2026-12-27 the boxes were placed in a page that did not move them: the same picture at each frame, which the engine
# does not draw again. Such a run says what the page's own work costs, style, layout and the list of what to draw, and nothing
# of the graphics card nor of the memory.)
still = not all(r.get('moved') for r in raw['here'] if 'draw' in r['parts'])
drawn = json.load(open(os.path.join(os.path.dirname(os.path.abspath(__file__)), 'drawn.json'), encoding='utf-8')) if still else None
N_DRAW, N_STYLE = 448, 300; quick = any(r.get('quick') for r in raw['here'])
bytes_of = {}
if len(sys.argv) > 2 and os.path.exists(sys.argv[2]):
    for l in open(sys.argv[2], encoding='utf-8'): c = l.rstrip('\n').split('\t'); bytes_of[c[0].lstrip('!')] = float(c[1])
rnd = lambda x, k=2: None if x is None else round(x, k)
def drawing(who):
    runs = []
    for r in raw[who]:
        if 'draw' not in r['parts']: continue
        fps = [e for e in r['page']['draw']['effects']]; rows = [dict(m, frames=e['frames'], ms=e['frame'], worst=e['worst']) for m, e in zip(r['marks'], fps)]
        bare = [(k, m) for k, m in enumerate(rows) if m['name'] == 'nothing']; out = {}
        for k, m in enumerate(rows):
            # (Beside the two nearest pages of plain boxes: the machine is not the same at the start and at the end.)
            near = [b for _, b in sorted(bare, key=lambda b: abs(b[0] - k))[:2]]; per = lambda key: m[key] / m['frames'] - median([b[key] / b['frames'] for b in near])
            out.setdefault(m['name'], []).append({'cpu': per('cpu'), 'gpu': per('gpu'), 'ram': m['ram'] - median([b['ram'] for b in near]), 'gmem': m['gmem'] - median([b['gmem'] for b in near]), 'total': m['cpu'] / m['frames'], 'gtotal': m['gpu'] / m['frames'], 'ms': m['ms'], 'steps': m.get('steps', {})})
        runs.append(out)
    names = list(runs[0]) if runs else []; res = {}
    for n in names:
        all_ = [x for r in runs for x in r.get(n, [])]; q = lambda key: median([x[key] for x in all_]); spread = max(x['cpu'] for x in all_) - min(x['cpu'] for x in all_)
        res[n] = {'name': n, 'cpu': rnd(q('cpu') * 1000 / N_DRAW, 1), 'total': rnd(q('total')), 'gpu': rnd(q('gpu')), 'ram': rnd(q('ram'), 0), 'gmem': rnd(q('gmem'), 0), 'ms': rnd(q('ms'), 1), 'core': rnd(100 * q('total') / q('ms'), 0), 'noisy': len(all_) > 1 and n != 'nothing' and spread > max(.5, abs(q('cpu')) * .6)}
    bare = [x['cpu'] for r in runs for x in r.get('nothing', [])]; return res, (max(bare) - min(bare) if bare else 0)
def style(who):
    runs = [r['page']['style'] for r in raw[who] if 'style' in r['parts']]; out = {}
    for p in runs[0]['props'] if runs else []: v = [r['props'][p]['us'] for r in runs]; out[p] = (median(v), max(v) - min(v), runs[0]['props'][p]['value'], median([r['props'][p]['spread'] for r in runs]))
    return out, median([r['blank'] for r in runs]) * 1000 / N_STYLE if runs else 0
effects, noise = drawing('here'); edge_effects, _ = drawing('edge'); here, blank = style('here'); edge, eblank = style('edge'); props = []
for p, (us, sp, value, inner) in here.items():
    e = edge.get(p); times = us / e[0] if e and e[0] > .2 and us > .2 else None
    props.append({'name': p, 'value': value, 'here': rnd(us), 'edge': rnd(e[0]) if e else None, 'times': rnd(times, 1), 'flag': bool(us > 3 and (times is None or times > 4)), 'noisy': max(inner, sp) > max(1, abs(us)), 'bytes': bytes_of.get(p)})
if still:
    for e in effects.values(): e['gpu'] = e['ram'] = e['gmem'] = None
dear = sorted((e for e in effects.values() if e['name'] != 'nothing'), key=lambda e: -(e['cpu'] * N_DRAW / 1000 + (e['gpu'] or 0)))
for e in effects.values(): e['cost'] = rnd(e['cpu'] * N_DRAW / 1000 + (e['gpu'] or 0)); e['flag'] = e in dear[:5]; x = edge_effects.get(e['name']); e['edge'] = rnd(x['cpu'], 1) if x and not still else None; e['edgegpu'] = x['gpu'] if x and not still else None; e['bytes'] = bytes_of.get(e['name'])
note = ('One quick run: good to see what costs the most, to 20 or 30 % at best. ' if quick else f"The median of {len([r for r in raw['here'] if 'draw' in r['parts']])} runs. ") + 'What an effect costs is what the page took more than the same boxes without it, in all the processes of the browser. ' + (f"±{noise:.1f} ms a frame between two pages of plain boxes: what costs less than that cannot be told from nothing. ") + 'Other programs were running on the machine.' + (' THE BOXES DID NOT MOVE in these runs, by a mistake of the bench found on 2026-12-27: the table says what the page itself costs at each frame (style, layout, what to draw), not what drawing it costs. What was measured of the drawing since is said apart.' if still else '')
data = {'when': raw['when'], 'machine': 'AMD Radeon 780M, Windows 11', 'note': note, 'boxes': N_DRAW, 'styleBoxes': N_STYLE, 'effects': list(effects.values()), 'props': props, 'edgeDraw': bool(edge_effects) and not still, 'still': still, 'drawn': drawn}
here_dir = os.path.dirname(os.path.abspath(__file__)); open(os.path.join(here_dir, 'perf-data.js'), 'w', encoding='utf-8', newline='\n').write('// Made by perf_report.py from what performance.py measured.\nwindow.PERF = ' + json.dumps(data, ensure_ascii=False, separators=(',', ':')) + ';\n')
say = lambda x, u='': '—' if x is None else f'{x:g}{u}'; w = []; a = w.append
a(f"# What the CSS costs\n\nMeasured on {raw['when']} by `performance.py`, on an AMD Radeon 780M. {note}\n")
if still:
    pair = lambda v: f'{v[0]:g}' if v[0] == v[1] else f'{min(v):g} to {max(v):g}'
    a(f"## Drawing: {N_DRAW} boxes of 36 px that move at each frame, in our engine\n\n{drawn['note']} The other effects are still to be measured: `python performance.py` does it, with a window on the screen for some minutes.\n")
    a('| effect | graphics card, ms a frame | processor, ms a frame | ms between two frames | memory, MB more | graphics memory, MB more |\n|---|---:|---:|---:|---:|---:|')
    for r in drawn['rows']: a(f"| {r['name']} | {pair(r['gpu'])} | {pair(r['cpu'])} | {pair(r['ms'])} | {r['ram']} | {r['gmem']} |")
    a('\n**The blurs are the dearest by far:** 448 of them leave 20 to 30 frames a second. The processor waits for the graphics card there.\n')
a(f"## {'The work of the page alone' if still else 'Drawing'}: {N_DRAW} boxes of 36 px{', the same picture at each frame' if still else ' moved at each frame'}, in our engine\n\nSorted by what they add to a frame. A frame has 16.7 ms.\n")
if edge_effects and still: edge_effects = {}
a('| effect | processor, µs a box | processor, ms a frame | of a core | graphics card, ms a frame | memory, MB more | graphics memory, MB more | ms between two frames |' + (' Edge: processor, µs a box | Edge: graphics card, ms a frame |' if edge_effects else '')); a('|---|' + '---:|' * (9 if edge_effects else 7))
for e in dear + [effects['nothing']]: a(f"| {e['name']} | {say(e['cpu'])}{' ±' if e['noisy'] else ''} | {say(e['total'])} | {say(e['core'], ' %')} | {say(e['gpu'])} | {say(e['ram'])} | {say(e['gmem'])} | {say(e['ms'])} |" + (f" {say(e['edge'])} | {say(e['edgegpu'])} |" if edge_effects else ''))
if edge_effects and not raw.get('window'): a('\nEdge runs here without a window (headless): what its drawing takes is only a hint, not a comparison.')
a(f"\n## Style and layout: a rule given to {N_STYLE} boxes and taken away\n\nThe time of the property's rule less that of a rule that says nothing ({blank:.1f} µs a box here, {eblank:.1f} in Edge). Those that cost more than 3 µs a box, or four times what they do in Edge.\n")
a('| property | value | here, µs a box | Edge, µs a box | times Edge | memory in the engine, bytes a box |\n|---|---|---:|---:|---:|---:|')
top = [p for p in sorted(props, key=lambda p: -p['here']) if p['here'] > 3 or p['flag']]
for p in top[:80]: a(f"| `{p['name']}` | `{p['value'][:60].replace('|', chr(92) + '|')}` | {say(p['here'])}{' ±' if p['noisy'] else ''} | {say(p['edge'])} | {say(p['times'])} | {say(p['bytes'])} |")
a(f"\n{len(props) - len(top[:80])} other properties cost less; all of them are in the page (`index.html`, Performance).")
causes = sys.argv[3] if len(sys.argv) > 3 else os.path.join(os.path.dirname(os.path.abspath(__file__)), 'causes.md')
if os.path.exists(causes): a('\n' + open(causes, encoding='utf-8').read().strip())
open(os.path.join(here_dir, 'performance.md'), 'w', encoding='utf-8', newline='\n').write('\n'.join(w) + '\n'); print('noise', round(noise, 2), 'ms a frame'); print('\n'.join(w[4:40])); print('\n'.join(w[-85:-40]))
