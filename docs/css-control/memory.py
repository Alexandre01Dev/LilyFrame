"""What each element and each CSS property holds in memory, exactly: a page of 2000 boxes with it, less the same without,
as the engine counts its own bytes (FROG_MEMORY_MAP: "Rust's live allocations"). No script runs in these pages; what the
graphics card and the scripts' engine hold is not in it.

    py memory.py <froglight.exe> [elements|properties|all] [how many at once]

Writes memory-data.js (window.MEMORY), which the control page shows, and memory.md."""
import concurrent.futures as F, html, json, os, re, subprocess, sys, tempfile, time
HERE = os.path.dirname(os.path.abspath(__file__)); EXE = os.path.abspath(sys.argv[1]); WHAT = sys.argv[2] if len(sys.argv) > 2 else 'all'; AT_ONCE = int(sys.argv[3]) if len(sys.argv) > 3 else 3
N = 2000
GIF = 'data:image/gif;base64,R0lGODlhAQABAAAAACw='
ELEMENTS = [
    ('text alone (in the div)', 'x'), ('div', '<div></div>'), ('div with a text', '<div>x</div>'), ('div with 100 letters', '<div>' + 'some words ' * 9 + 'x</div>'), ('span with a text', '<span>x</span>'), ('p with a text', '<p>x</p>'),
    ('a with a text', '<a href="/x">x</a>'), ('b with a text', '<b>x</b>'), ('br', '<br>'), ('hr', '<hr>'), ('img of 1 px', f'<img src="{GIF}">'), ('img not found', '<img src="none.png">'), ('svg empty', '<svg width=9 height=9></svg>'),
    ('svg with a path', '<svg width=9 height=9 viewBox="0 0 9 9"><path d="M0 0L9 9"/></svg>'), ('canvas', '<canvas width=9 height=9></canvas>'), ('button', '<button>x</button>'), ('input text', '<input>'), ('input checkbox', '<input type=checkbox>'), ('input range', '<input type=range>'),
    ('select of 3 options', '<select><option>1<option>2<option>3</select>'), ('textarea', '<textarea></textarea>'), ('label', '<label>x</label>'), ('table of 1 cell', '<table><tr><td>x</table>'), ('ul of 1 li', '<ul><li>x</ul>'), ('details', '<details><summary>x</summary>y</details>'),
    ('progress', '<progress value=.5></progress>'), ('meter', '<meter value=.5></meter>'), ('h2 with a text', '<h2>x</h2>'), ('10 classes', '<div class="a1 a2 a3 a4 a5 a6 a7 a8 a9 a10"></div>'), ('5 data- attributes', '<div data-a=1 data-b=2 data-c=3 data-d=4 data-e=5></div>'), ('style attribute', '<div style="width:9px;height:9px;color:red"></div>'),
]
EFFECTS = [('gradient', 'background:linear-gradient(red,blue)'), ('4 backgrounds', 'background:linear-gradient(red,blue),linear-gradient(red,green),linear-gradient(red,white),blue'), ('box-shadow', 'box-shadow:0 2px 6px red'), ('radius', 'border-radius:4px'), ('transform', 'transform:translate(1px)'), ('transition', 'transition:all 1s'),
    ('animation', 'animation:k 1s infinite'), ('filter: blur', 'filter:blur(2px)'), ('backdrop-filter', 'backdrop-filter:blur(2px)'), ('clip-path', 'clip-path:circle()'), ('mask', 'mask-image:linear-gradient(red,#0000)'), ('flex', 'display:flex'), ('grid', 'display:grid'), ('columns', 'columns:2'), ('::before', 'content:"y"'), ('5 custom properties', '--a:1;--b:2;--c:3;--d:4;--e:5'), ('overflow: hidden', 'overflow:hidden'), ('overflow: auto', 'overflow:auto'), ('position: absolute', 'position:absolute')]
LIVE = re.compile(r"Rust's live allocations\s+([\d.]+) MB")
def bytes_of(case):
    """The engine's own bytes for a page; the least of what it says (a frame more or less leaves some)."""
    css, body = case
    with tempfile.TemporaryDirectory(prefix='css-memory-') as d:
        with open(os.path.join(d, 'index.html'), 'w', encoding='utf-8') as f: f.write(f'<!doctype html><meta charset=utf-8><style>.b{{height:9px}}@keyframes k{{to{{opacity:.5}}}}{css}</style>' + body)
        best = None
        for _ in range(2):
            out = subprocess.run([EXE, '--site', d, '--hidden', '--size', '900x600', '--exit-after', '1'], capture_output=True, text=True, encoding='utf-8', errors='replace', env={**os.environ, 'FROG_MEMORY_MAP': '1'}, cwd=d, timeout=120)
            m = LIVE.search(out.stdout + out.stderr)
            if m: best = min(best, float(m[1])) if best else float(m[1])
        return best
def boxes(inner=''): return f'<div class=b>{inner}</div>' * N
def run(cases, base):
    keys = list(cases); done = 0
    with F.ThreadPoolExecutor(AT_ONCE) as pool:
        plain = [pool.submit(bytes_of, base) for _ in range(3)]; asked = {k: pool.submit(bytes_of, cases[k]) for k in keys}
        plain = min(p.result() for p in plain if p.result()); out = {}
        for k in keys:
            v = asked[k].result(); out[k] = None if v is None else round((v - plain) * 1048576 / N); done += 1
            if done % 40 == 0: print(done, 'of', len(keys), flush=True)
    return plain, out
try: data = json.loads(open(os.path.join(HERE, 'memory-data.js'), encoding='utf-8').read().split('=', 1)[1].rstrip().rstrip(';'))
except (OSError, IndexError, ValueError): data = {}
if WHAT in ('all', 'elements'):
    empty = bytes_of(('', '')); plain, data['elements'] = run({n: ('', boxes(h)) for n, h in ELEMENTS}, ('', boxes())); data['page'] = round(empty * 1048576); data['box'] = round((plain - empty) * 1048576 / N)
    _, data['effects'] = run({n: ((f'.b::before{{{c}}}' if n == '::before' else f'.b{{{c}}}'), boxes('x')) for n, c in EFFECTS}, ('', boxes('x')))
if WHAT in ('all', 'properties'):
    text = open(os.path.join(HERE, 'perf-data.js'), encoding='utf-8').read(); props = {p['name']: p['value'] for p in json.loads(text[text.index('{'):text.rindex('}') + 1])['props']}
    plain, held = run({n: (f'.b{{{n}:{v}}}', boxes('x')) for n, v in props.items()}, ('', boxes('x'))); data['properties'] = {n: [props[n], b] for n, b in held.items()}
data['when'] = time.strftime('%Y-%m-%d %H:%M'); data['boxes'] = N
with open(os.path.join(HERE, 'memory-data.js'), 'w', encoding='utf-8') as f: f.write('// Made by memory.py.\nwindow.MEMORY = ' + json.dumps(data) + ';\n')
cell = lambda s: '`' + str(s).replace('|', '\\|')[:90] + '`'
rows = lambda d: ''.join(f'| {n} | {b if b is not None else "—"} |\n' for n, b in sorted(d.items(), key=lambda x: -(x[1] or 0)))
with open(os.path.join(HERE, 'memory.md'), 'w', encoding='utf-8') as f:
    f.write(f"# What each element and property holds in memory\n\nMade by `memory.py` on {data['when']}: the engine's own bytes for {N} boxes with it, less the same boxes without, to some 5 bytes a box. Neither the scripts' engine nor the graphics card is in it.\n\n")
    if 'box' in data: f.write(f"An empty page: {data['page'] / 1048576:.2f} MB. An empty `div` of its own, with its place in the layout: **{data['box']} bytes**.\n\n## Elements, each in such a box\n\n| element | bytes |\n|---|---:|\n{rows(data['elements'])}\n## Effects\n\n| effect | bytes a box |\n|---|---:|\n{rows(data['effects'])}\n")
    if 'properties' in data: f.write('## Properties\n\n| property | value | bytes a box |\n|---|---|---:|\n' + ''.join(f'| {cell(n)} | {cell(v)} | {b if b is not None else "—"} |\n' for n, (v, b) in sorted(data['properties'].items(), key=lambda x: -(x[1][1] or 0))))
print('written')
