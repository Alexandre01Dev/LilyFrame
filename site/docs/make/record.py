# record.py [group…]: makes the example again in a work folder, runs every command that the pages quote, and keeps what each one answered in answers/ and its pictures in ../ai/pictures/.
# Nothing is typed by hand: the corrections of the example are read in the page "index", the commands of the instructions in AGENTS.md, and a command is run as it is written.
# WORK: an empty folder. INSPECTOR: scripts/inspector-mcp.py of LilyFrame's repository. FROGLIGHT and FROG: the two programs.
# Groups: story pictures agents options look wrong steps diff points tools follow client rights names more folder again frog. Without a name, all of them but "folder", which leaves a test server running.
import collections, datetime, json, os, pathlib, re, shlex, shutil, signal, struct, subprocess, sys, time, zlib
import build
from build import states, swap
HERE = build.HERE; AI = HERE.parent / 'ai'; WORK = pathlib.Path(os.environ['WORK']).resolve(); LANGS = ('en', 'fr')
FROGLIGHT = os.environ.get('FROGLIGHT', '/Applications/Unbound Browser.app/Contents/Resources/runtime/froglight'); FROG = os.environ.get('FROG', 'frog'); INSPECTOR = os.environ.get('INSPECTOR', '')
ENV = {**os.environ, 'HOME': str(WORK / 'home'), 'LILYFRAME_CACHE': str(WORK / 'cache'), 'FROG_TRACE': '0', 'FROG_JSBRIDGE': str(pathlib.Path(FROGLIGHT).parent / 'v8/lilyframe_jsbridge.dylib')}
SEE = 'froglight --site pizza --size 720x420'; TEST = f'{SEE} --test pizza.test.flet'

# ---- one command: run in its folder, then kept with its date, its exit code and its time. Private paths and tokens are masked
def clean(text):
    text = re.sub(re.escape(str(WORK)) + r'(?:/[\w.-]+?)*(?=/(?:pizza|notes|curious|letters|tests|names|timer|other\.txt|cache)\b)', '…', text).replace(str(WORK), '…').replace(str(WORK).replace('/', '\\'), '…') # FrogLight writes one of its messages with backslashes
    return re.sub(r'token=[0-9a-f]+', 'token=…', re.sub(r'/Users/\w+', '~', text))
def keep(name, command, about, text):
    (HERE / f'answers/{name}.txt').write_text(f'$ {command}\n# {datetime.datetime.now():%Y-%m-%d %H:%M}, {about}\n' + clean(text), encoding='utf-8')
def program(command):
    words = shlex.split(command); return [{'froglight': FROGLIGHT, 'frog': FROG}[words[0]] if words[0] in ('froglight', 'frog') else words[0]] + words[1:]
def run(name, folder, command, limit=90):
    start = time.time(); done = subprocess.run(program(command), cwd=folder, env=ENV, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=limit); text = done.stdout.decode('utf-8', 'replace')
    if name: keep(name, command, f'exit {done.returncode}, {time.time() - start:.1f} s', text); print(f'{name}: exit {done.returncode}, {time.time() - start:.1f} s'); print('    ' + '\n    '.join(build.answer(name).split('\n')[-8:]))
    return done.returncode, text
def shot(name, folder, command):
    # a picture that a page shows is kept when a second one is the same: a scroll bar that fades, or a gradient that a capture has lost, would show
    file = folder / command.split()[-1]
    for _ in range(5):
        run(None, folder, command); first = file.read_bytes(); run(name, folder, command)
        if file.read_bytes() == first: return
        print(f'    {file.name}: two pictures differ, taken again')
    raise SystemExit(f'{file}: never twice the same')
def write(path, text): path.parent.mkdir(parents=True, exist_ok=True); path.write_text(text, encoding='utf-8')

# ---- the example in one of its four states, in a folder of its own, emptied first: a picture left by an earlier run would be compared with
def folder(lang, state, name=None):
    place = WORK / lang / (name or str(state)); shutil.rmtree(place, ignore_errors=True); write(place / 'pizza/index.html', list(states(lang))[state - 1]); write(place / 'pizza.test.flet', build.read(f'files/{lang}/pizza.test.flet') + '\n'); return place

# ---- pictures: FrogLight writes BMP files, the pages show PNG ones with 256 colours: the most common ones, and for each other the nearest
def png(bmp, name):
    data = bmp.read_bytes(); at, = struct.unpack_from('<I', data, 10); wide, high = struct.unpack_from('<ii', data, 18); size = struct.unpack_from('<H', data, 28)[0] // 8; line = (wide * size + 3) // 4 * 4; high, up = abs(high), high > 0; rows = []
    for y in range(high): i = at + line * (high - 1 - y if up else y); raw = data[i:i + wide * size]; rows.append(list(zip(raw[2::size], raw[1::size], raw[0::size])))
    counted = collections.Counter(c for row in rows for c in row).most_common(); far = lambda a, b: max(abs(x - y) for x, y in zip(a, b)); apart, kept = 0, [c for c, _ in counted]
    while len(kept) > 256:
        apart += 1; kept = []
        for c, _ in counted:
            if all(far(c, k) > apart for k in kept): kept.append(c)
            if len(kept) > 256: break
    place = {c: min(range(len(kept)), key=lambda i: sum((x - y) ** 2 for x, y in zip(c, kept[i]))) for c, _ in counted}
    part = lambda kind, body: struct.pack('>I', len(body)) + kind + body + struct.pack('>I', zlib.crc32(kind + body)); body = zlib.compress(b''.join(b'\0' + bytes(place[c] for c in row) for row in rows), 9)
    out = AI / f'pictures/{name}.png'; out.write_bytes(b'\x89PNG\r\n\x1a\n' + part(b'IHDR', struct.pack('>IIBBBBB', wide, high, 8, 3, 0, 0, 0)) + part(b'PLTE', bytes(v for c in kept for v in c)) + part(b'IDAT', body) + part(b'IEND', b''))
    print(f'    {name}.png {wide} x {high}, {out.stat().st_size // 1024} KB, {len(counted)} colours in {len(kept)}, none moved by more than {max(far(c, kept[place[c]]) for c, _ in counted)}')

# ---- the groups
def story():
    for l in LANGS:
        one, two, three = folder(l, 1), folder(l, 2), folder(l, 3); run(f'story-{l}-1', one, TEST); run(f'story-{l}-2', two, TEST); shot(f'story-{l}-2n', two, 'froglight --site pizza --size 360x640 --capture narrow.bmp')
        run(f'story-{l}-3', three, TEST); shot(f'story-{l}-3w', three, f'{SEE} --capture wide.bmp'); shot(None, three, 'froglight --site pizza --size 360x640 --capture narrow.bmp'); pictures(l)
def pictures(*langs):
    for l in langs or LANGS:
        place = WORK / l; png(place / '1/pizza.test.flet.0.failure.bmp', f'pizza-{l}-failure'); png(place / '2/narrow.bmp', f'pizza-{l}-narrow-1'); png(place / '3/narrow.bmp', f'pizza-{l}-narrow-2'); png(place / '3/wide.bmp', f'pizza-{l}-wide')
        first, _, last, _ = states(l); write(AI / f'pizza/{l}-first.html', first); write(AI / f'pizza/{l}-last.html', last)
def agents():
    for l in LANGS:
        place = folder(l, 3, 'agents'); shutil.copy(HERE / f'files/{l}/AGENTS.md', place)
        for n, command in enumerate(re.findall(r'^ {7}(\S.*)$', build.read(f'files/{l}/AGENTS.md'), re.M), 1): run(f'agents-{l}-{n}', place, command)
def options():
    for l, word in zip(LANGS, ('nobody', 'personne')):
        run(f'list-{l}', WORK / l / '3', 'froglight --site pizza --test pizza.test.flet --test-list'); run(f'grep-{l}', WORK / l / '3', f'{TEST} --test-grep {word}'); run(f'jsonl-{l}', folder(l, 1, 'jsonl'), f'{TEST} --test-reporter jsonl')
def look():
    for l, name in zip(LANGS, ('the page looks as it did', 'la page n’a pas changé')):
        same, other = folder(l, 3, 'look'), folder(l, 4, 'look-other')
        for place in (same, other): write(place / 'look.test.flet', f'test("{name}") {{\n    expect(page).toHaveScreenshot("pizza.bmp");\n}}\n')
        run(f'look1-{l}', same, f'{SEE} --test look.test.flet'); shutil.copy(same / 'pizza.bmp', other); run(f'look2-{l}', same, f'{SEE} --test look.test.flet'); run(f'look3-{l}', other, f'{SEE} --test look.test.flet')
def wrong():
    for l, label in zip(LANGS, ('Your name', 'Votre nom')):
        place = folder(l, 3, 'wrong'); shutil.copy(HERE / f'files/{l}/wrong.test.flet', place); write(place / 'before.test.flet', f'test.beforeEach(() => {{\n    page.getByLabel("{label}").fill("Lily");\n}});\n')
        run(f'wrong-{l}', place, f'{SEE} --test wrong.test.flet', 120); run(f'before-{l}', place, f'{SEE} --test before.test.flet')
def steps():
    for l, what in zip(LANGS, ('the dessert', 'le dessert')): shot(f'steps-{l}', WORK / l / '3', f'{SEE} --click 340,190 --type-text Lily --click 470,190 --type-text "{what}" --key enter --wait 600 --capture counted.bmp'); png(WORK / l / '3/counted.bmp', f'pizza-{l}-counted')
def diff():
    for l in LANGS:
        place = WORK / l / 'diff'; place.mkdir(parents=True, exist_ok=True); shot(None, folder(l, 4), f'{SEE} --capture other.bmp'); shutil.copy(WORK / l / '3/wide.bmp', place / 'before.bmp'); shutil.copy(WORK / l / '4/other.bmp', place / 'after.bmp')
        run(f'diff-{l}', place, 'froglight --diff before.bmp after.bmp --diff-out changed.bmp'); png(place / 'changed.bmp', f'pizza-{l}-changed')

# ---- the inspector: the page is opened with its door, then questions are asked through inspector-mcp.py, as an assistant would
class Open:
    def __init__(self, place, command, bridge): self.place, self.command, self.bridge, self.said = place, command, bridge, ''
    def __enter__(self):
        self.log = open(WORK / 'page.log', 'w+b'); self.page = subprocess.Popen(program(self.command), cwd=self.place, env=ENV, stdin=subprocess.DEVNULL, stdout=self.log, stderr=subprocess.STDOUT); self.until('opened in'); time.sleep(1.5)
        if self.bridge: self.tools = subprocess.Popen(self.bridge, cwd=self.place, env=ENV, stdin=subprocess.PIPE, stdout=subprocess.PIPE); self.n = 0; self.hello = self.ask('initialize', protocolVersion='2025-06-18', capabilities={}, clientInfo={'name': 'stand-in', 'version': '1'})
        return self
    def text(self): return (WORK / 'page.log').read_text(encoding='utf-8', errors='replace')
    def until(self, word, count=1, limit=60):
        for _ in range(limit * 5):
            if self.text().count(word) >= count: return
            if self.page.poll() is not None: break
            time.sleep(.2)
        raise SystemExit(f'"{word}" did not come:\n{self.text()}')
    def ask(self, method, **what):
        self.n += 1; self.tools.stdin.write((json.dumps({'jsonrpc': '2.0', 'id': self.n, 'method': method, 'params': what}) + '\n').encode()); self.tools.stdin.flush()
        while True:
            answer = json.loads(self.tools.stdout.readline())
            if answer.get('id') == self.n: return answer['result']
    def call(self, name, args):
        start = time.time(); got = self.ask('tools/call', name=name, arguments=args); text = '\n'.join(c.get('text', f"[{c['type']}]") for c in got['content']); self.said += f">> {name} {json.dumps(args, ensure_ascii=False, separators=(',', ':'))} {1000 * (time.time() - start):.0f} ms {'ERROR' if got.get('isError') else ''}\n{text}\n"; return text
    def __exit__(self, *_):
        if self.bridge: self.tools.stdin.close(); self.tools.wait(10)
        self.page.send_signal(signal.SIGTERM)
        try: self.page.wait(15)
        except subprocess.TimeoutExpired: self.page.kill()
BRIDGE = ['python3', INSPECTOR]; DOOR = f'{SEE} --hidden --inspect-port 0'
def ask(name, place, calls):
    with Open(place, DOOR, BRIDGE) as page:
        for what, args in calls: page.call(what, args)
    keep(name, DOOR, 'then questions asked through inspector-mcp.py', page.said + '---- froglight\n' + page.text()); print(name, len(calls), 'questions', page.said.count(' ERROR\n'), 'errors'); return page.said
POINTS = {'en': [(420, 229), (40, 150), (240, 210), (97, 160), (312, 121), (340, 190), (640, 190)], 'fr': [(420, 229), (40, 150), (240, 210), (97, 160), (312, 121), (340, 190), (600, 190)]}
def points():
    for l in LANGS:
        with Open(WORK / l / '3', DOOR, BRIDGE) as page:
            page.call('inspect_describe', {'selector': '#what'}); main = json.loads(page.call('inspect_describe', {'selector': 'main'}))['node']; page.call('inspect_tree', {'node': json.loads(page.call('inspect_tree', {'node': main}))[-1]['node']}) # what stands beside the pizza
            for x, y in POINTS[l]: page.call('inspect_paint_at', {'x': x, 'y': y})
        keep(f'points-{l}', DOOR, 'then questions asked through inspector-mcp.py', page.said + '---- froglight\n' + page.text()); print(f'points-{l}', page.said.count('\n>> ') + 1, 'questions', page.said.count(' ERROR\n'), 'errors')
def tools():
    place = folder('en', 3, 'tools'); before = (place / 'pizza/index.html').read_bytes(); s = lambda what, **more: {'selector': what, **more}
    said = ask('tools', place, [('inspect_context', {}), ('inspect_select', s('form')), ('inspect_events', {}), ('inspect_query', {'text': 'Basile'}), ('inspect_tree', s('ul')), ('inspect_describe', s('form')), ('inspect_paint_at', {'x': 340, 'y': 190}), ('inspect_set_style', s('main', property='gap', value='12px', where='rule')),
        ('inspect_toggle_style', s('form', property='gap', on=False)), ('inspect_set_class', s('form', name='wide', on=True)), ('inspect_set_attribute', s('#who', name='placeholder', value='Lily')), ('inspect_hide', s('.pizza')), ('inspect_remove', s('ul')), ('inspect_changes', {}), ('inspect_undo', {'steps': 2}), ('inspect_eval', {'code': "document.querySelector('#count').textContent"}),
        ('inspect_console', {}), ('inspect_device', {}), ('inspect_network', {}), ('inspect_storage', {}), ('inspect_sources', {}), ('inspect_stats', {}), ('inspect_request', {'op': 'tree.path', 'args': {'node': 'e12'}}), ('inspect_highlight', s('button')), ('inspect_open', {'dock': 'right'}), ('inspect_hot_reload', {'wait_seconds': 1})])
    print('    tools:', len(set(re.findall(r'^>> (\w+)', said, re.M))), 'the file is the same:', before == (place / 'pizza/index.html').read_bytes())
def client():
    place = folder('en', 3, 'client'); shutil.copy(HERE / 'files/mcp.json', place / '.mcp.json'); (place / 'scripts').mkdir(exist_ok=True); shutil.copy(INSPECTOR, place / 'scripts/inspector-mcp.py'); (name, server), = json.loads((place / '.mcp.json').read_text())['mcpServers'].items()
    with Open(place, DOOR, [server['command'], *server['args']]) as page: many = len(page.ask('tools/list')['tools']); page.call('inspect_context', {})
    keep('mcp-page', DOOR, 'then .mcp.json read by a small client, and the page stopped', f'---- client: {name}, {many} tools\n{page.said}---- froglight\n{page.text()}'); print('mcp-page', many, 'tools')

# ---- a page that follows its file, with its styles in a file of their own
def follow():
    place = folder('en', 3, 'follow'); page, style = place / 'pizza/index.html', place / 'pizza/pizza.css'; text = page.read_text(encoding='utf-8'); inside = re.search(r'<style>\n([\s\S]*?)</style>', text)
    write(style, re.sub(r'^  ', '', inside[1], flags=re.M)); write(page, text.replace(inside[0], '<link rel="stylesheet" href="pizza.css">')); command = f'{SEE} --hidden --watch --watch-capture shot.bmp'
    with Open(place, command, None) as it:
        write(style, swap(style.read_text(encoding='utf-8'), 'background: #152B45', 'background: #D1382A')); it.until('"event":"reloaded"', 1, 30); time.sleep(2); write(page, swap(page.read_text(encoding='utf-8'), 'Count me in', 'I am coming')); it.until('"event":"reloaded"', 2, 30); time.sleep(1)
    keep('watch-css', command, 'the style sheet changed, then the page, then the page was stopped', it.text()); print('watch-css\n    ' + build.part('watch-css', '"event":"reloaded"', 2).replace('\n', '\n    '))

# ---- the rights, for each pair of choices. No run gives the right to read the clipboard
def rights():
    place = WORK / 'rights'; shutil.copytree(HERE / 'files/curious', place / 'curious', dirs_exist_ok=True); write(place / 'notes/pizza.txt', 'Nour, Basile, Inès, Théo\n'); write(place / 'other.txt', 'x\n'); write(place / 'letters/a.txt', 'x\n'); base = 'froglight --site curious --size 480x320'
    for f, files in (('none', ''), ('read', ' --grant fs-read=notes'), ('write', ' --grant fs=notes')):
        for n, net in (('none', ''), ('site', ' --net https://example.com'), ('machine', ' --net-local 8125')): run(f'grant-{f}-{n}', place, f'{base}{files}{net} --wait 2500 --capture curious.bmp')
    run('grant-two', place, f'{base} --grant "fs=notes;letters" --wait 800 --capture curious.bmp'); own = WORK / 'own'; page = build.read('files/curious/own.html'); write(own / 'curious/index.html', page); write(own / 'notes/a.txt', 'x\n')
    run('own-folder', own, f'{base} --grant "fs=curious;notes" --wait 900 --capture own.bmp'); print('    its page is the same:', (own / 'curious/index.html').read_text(encoding='utf-8') == page)

# ---- every name of the page "try", and what the pages say of the options, the endings and the keyboard
def names():
    place = WORK / 'names-page'; shutil.rmtree(place, ignore_errors=True); shutil.copytree(HERE / 'files/names', place / 'names', dirs_exist_ok=True)
    for n in ('names', 'acts', 'acc', 'lab', 'opt', 'absent'): shutil.copy(HERE / f'files/{n}.test.flet', place); run(n, place, f'froglight --site names --size 700x600 --test {n}.test.flet', 300)
def more():
    place = folder('en', 3, 'more'); tests = build.read('files/en/pizza.test.flet') + '\n'
    for end in ('pizza.flet', 'pizza.spec.flet', 'pizza.test.ts', 'pizza.spec.ts'): write(place / end, tests); run(f'ending-{end}', place, f'{SEE} --test {end}')
    write(place / 'same.test.flet', 'test("one") { page.getByLabel("Your name").fill("Lily"); }\ntest("two") { expect(page.getByLabel("Your name")).toHaveValue("Lily"); }\n'); run('iso', place, f'{SEE} --test same.test.flet --test-isolation file')
    write(place / 'size.test.flet', 'test("narrow") { page.setViewportSize({ width: 360, height: 640 }); page.screenshot("size-1.bmp"); }\ntest("the next one") { page.screenshot("size-2.bmp"); }\n'); run('size', place, f'{SEE} --test size.test.flet')
    write(place / 'tab.test.flet', 'test("by the keyboard alone") {\n    page.getByLabel("Your name").click();\n    page.keyboard.type("Lily");\n    page.keyboard.press("Tab");\n    page.keyboard.type("cake");\n    expect(page.getByLabel("Your name")).toHaveValue("Lily");\n}\n'); run('tab', place, f'{SEE} --test tab.test.flet')
    run('light', place, f'{SEE} --capture x.bmp --color-scheme dark --reduced-motion on --device mobile'); run('dark', place, f'{SEE} --capture whole.bmp --zoom 200%'); run('png', place, f'{SEE} --capture wide.png'); print('    wide.png begins with', (place / 'wide.png').read_bytes()[:2]); run('help', place, 'froglight --help')
    lost = folder('en', 3, 'lost'); write(lost / 'pizza/index.html', (lost / 'pizza/index.html').read_text(encoding='utf-8').replace('id="answers"', 'id="answer"')); run('broken', lost, TEST); run('broken2', lost, f'{SEE} --capture x.bmp')
def many():
    place = folder('en', 3, 'many'); shutil.copy(place / 'pizza.test.flet', (place / 'tests').mkdir(exist_ok=True) or place / 'tests'); write(place / 'tests/look.test.flet', 'test("the page looks as it did") {\n    expect(page).toHaveScreenshot("pizza.bmp");\n}\n')
    run('folder', place, f'{SEE} --test tests'); run('folder2', place, f'{SEE} --test tests --test-workers 2')
def again(times=100):
    for l in LANGS:
        lines = []
        for n in range(1, times + 1): code, text = run(None, WORK / l / '3', TEST); lines.append(f"{n} {text.count('Uncaught null')} null; " + '|'.join(' '.join(x.split()) for x in text.split('\n') if 'obtenu' in x or ': no element' in x) + text.rstrip('\n').split('\n')[-1])
        keep(f'again-pizza-{l}', TEST, f'{times} times', '\n'.join(lines) + '\n'); print(f'again-pizza-{l}: {times} runs, {sum(" 0 failed" not in x for x in lines)} failed, {sum(" 0 null" not in x for x in lines)} with "Uncaught null"')
def frog():
    place = WORK / 'timer'; shutil.copytree(HERE / 'files/timer', place, dirs_exist_ok=True); run('frogcheck', place, 'frog check --dry-run main.flet')

ALL = dict(story=story, pictures=pictures, agents=agents, options=options, look=look, wrong=wrong, steps=steps, diff=diff, points=points, tools=tools, client=client, follow=follow, rights=rights, names=names, more=more, folder=many, again=again, frog=frog)
if __name__ == '__main__':
    (WORK / 'home').mkdir(parents=True, exist_ok=True)
    for name in sys.argv[1:] or [n for n in ALL if n not in ('pictures', 'folder')]: ALL[name]()
