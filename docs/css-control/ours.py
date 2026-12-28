"""Opens a page in our engine and reads what it says: what the other scripts of this folder start it with.

    python ours.py check [folder of a build]     the whole control page: tables, generator, the rest; then reste.md

The build is the folder that holds froglight.exe (with Engine.dll and lilyframe_jsbridge.dll where it has them), or
CSS_CONTROL_BUILD; without either, the one unbound-electron finds by itself. unbound-electron is looked for in the
repositories around this folder, or is UNBOUND_ELECTRON. The page opens in Unbound Browser when its sources are there too
(or UNBOUND_BROWSER_LIVE names its browser.cjs), else in a window of its own."""
import functools, glob, http.server, json, os, shutil, subprocess, sys, tempfile, threading
HERE = os.path.dirname(os.path.abspath(__file__)); OUT = os.environ.get('CSS_CONTROL_OUT') or os.path.join(tempfile.gettempdir(), 'css-control')
def found(name, *tails):
    # Named outright, or in one of the folders above.
    if os.environ.get(name): return os.environ[name]
    at = HERE
    while os.path.dirname(at) != at:
        at = os.path.dirname(at)
        for tail in tails:
            if os.path.exists(os.path.join(at, tail)): return os.path.join(at, tail)
    return None
ELECTRON = ('native/unbound-electron/bin/unbound-electron.js', 'lilyframe/native/unbound-electron/bin/unbound-electron.js')
def start(page, name, read, limit=180, build=None, more=None):
    """The process that opens `page`; what it reads is in OUT/<name>/result.json, the engine's own words in err.log."""
    electron = found('UNBOUND_ELECTRON', *ELECTRON)
    if not electron: raise SystemExit('unbound-electron was not found: name its unbound-electron.js in UNBOUND_ELECTRON')
    folder = os.path.join(OUT, name); shutil.rmtree(folder, ignore_errors=True)
    for part in ('profile', 'tmp'): os.makedirs(os.path.join(folder, part))
    env = {**os.environ, 'CONTROL_PAGE': page, 'CONTROL_READ': read, 'CONTROL_LIMIT': str(limit), 'CONTROL_OUT': os.path.join(folder, 'result.json'), 'CONTROL_PROFILE': os.path.join(folder, 'profile'),
           'CONTROL_BROWSER': found('UNBOUND_BROWSER_LIVE', 'unbound-browser/tools/browser/live/browser.cjs') or '', 'UNBOUND_BROWSER_ENGINE': 'V8', 'UNBOUND_BROWSER_PROFILE': os.path.join(folder, 'profile'), 'UNBOUND_BROWSER_OTHERS': os.path.join(folder, 'none'),
           'UNBOUND_ELECTRON_COMPACT_HEAP': '1', 'UNBOUND_ELECTRON_FILES_FIRST': '1', 'TEMP': os.path.join(folder, 'tmp'), 'TMP': os.path.join(folder, 'tmp')}
    build = build or os.environ.get('CSS_CONTROL_BUILD')
    if build:
        for key, file in (('UNBOUND_ELECTRON_FROGLIGHT', 'froglight.exe'), ('FROG_ENGINE', 'Engine.dll'), ('FROG_JSBRIDGE', 'lilyframe_jsbridge.dll')):
            if os.path.exists(os.path.join(build, file)): env[key] = os.path.join(os.path.abspath(build), file)
    env.update(more or {})
    with open(os.path.join(folder, 'out.log'), 'w') as out, open(os.path.join(folder, 'err.log'), 'w') as err:
        return subprocess.Popen(['node', electron, os.path.join(HERE, 'ours')], cwd=os.path.join(folder, 'tmp'), env=env, stdout=out, stderr=err)
def wait(process, limit):
    try: process.wait(limit)
    except subprocess.TimeoutExpired: subprocess.run(['taskkill', '/PID', str(process.pid), '/T', '/F'], capture_output=True)
def site():
    """This folder, served to this machine alone: its address, and what ends it."""
    class Quiet(http.server.SimpleHTTPRequestHandler):
        def log_message(self, *a): pass
    server = http.server.ThreadingHTTPServer(('127.0.0.1', 0), functools.partial(Quiet, directory=HERE)); threading.Thread(target=server.serve_forever, daemon=True).start()
    return f'http://127.0.0.1:{server.server_port}/index.html', server.shutdown
def check(build):
    address, end = site(); files = []
    try:
        for name, hash, read, limit in (('tables', '', 'window.resultat || null', 180), ('generator', '#vite', 'window.generateur || null', 420), ('families', '#vite,g:zzz', 'window.familles || null', 200), ('known', '#known', 'window.connus || null', 300), ('written', '#written', 'window.ecrits || null', 300)):
            process = start(address + hash, name, read, limit, build); wait(process, limit + 60); file = os.path.join(OUT, name, 'result.json')
            if not os.path.exists(file): raise SystemExit(f'{name}: nothing came (see {os.path.dirname(file)})')
            print(name, 'read', flush=True); files.append(file)
        # Between two documents: the page that is arrived at says what it saw, counted with the known ones.
        process = start(address.replace('index.html', 'leaves.html'), 'arrived', 'window.arrived || null', 40, build); wait(process, 100); said = os.path.join(OUT, 'arrived', 'result.json')
        with open(os.path.join(HERE, 'edge-known.js'), encoding='utf-8') as f: text = f.read()
        edge = json.loads(text[text.index('= ') + 2:].rstrip().rstrip(';')); edge = {c.split('|', 1)[1]: v for c, v in zip(edge['cas'], edge['valeurs']) if c.startswith('Between two documents|')}
        here = dict(json.load(open(said, encoding='utf-8'))) if os.path.exists(said) else {}; known = json.load(open(files[3], encoding='utf-8'))
        for name, value in edge.items():
            good = here.get(name) == value; known['bilan']['bon' if good else 'trou'] += 1
            if not good: known['faux'].append(['Between two documents', name, here.get(name, '(nothing)'), value])
        json.dump(known, open(files[3], 'w', encoding='utf-8')); print('arrived read', flush=True)
        # The names it knows, for features.py.
        process = start(address.replace('index.html', 'names.html'), 'names', 'window.names || null', 40, build); wait(process, 100); print('names read', flush=True)
        # What scripts are told of fields and forms (not CSS: counted by itself).
        process = start(address.replace('index.html', 'forms.html'), 'forms', 'window.forms || null', 60, build); wait(process, 120); said = os.path.join(OUT, 'forms', 'result.json')
        if os.path.exists(said): forms = json.load(open(said, encoding='utf-8')); print('forms', forms['right'], 'right of', forms['asked'], flush=True)
        # What is drawn: photographed as it is scrolled, then compared with Edge's picture.
        import drawn; result = {'bilan': {'bon': 0, 'trou': 0}, 'faux': []}
        for part, tall in enumerate([4080, 960, 4440]):
            name = f'drawn{f"-{part}" if part else ""}'; folder = os.path.join(OUT, name)
            process = start(address.replace('index.html', f'drawn.html#{part}'), name, "document.readyState === 'complete' ? JSON.stringify(window.cellules) : null", 60, build, {'CONTROL_PHOTOS': ','.join(str(y) for y in range(0, tall, 480))}); wait(process, 200)
            if not glob.glob(os.path.join(folder, 'photo-*.png')): raise SystemExit(f'drawn: no photograph came (see {folder})')
            one = drawn.compare(folder, json.load(open(os.path.join(folder, 'result.json'), encoding='utf-8')), f'edge-{name}.png'); result['faux'] += one['faux']
            for k in one['bilan']: result['bilan'][k] += one['bilan'][k]
        files.append(os.path.join(OUT, 'drawn', 'compared.json')); json.dump(result, open(files[-1], 'w', encoding='utf-8')); print('drawn', result['bilan'], flush=True)
    finally: end()
    subprocess.run([sys.executable, os.path.join(HERE, 'remaining.py'), *files], env={**os.environ, 'PYTHONIOENCODING': 'utf-8'}, check=True)
if __name__ == '__main__':
    if len(sys.argv) < 2 or sys.argv[1] != 'check': raise SystemExit(__doc__)
    check(sys.argv[2] if len(sys.argv) > 2 else None)
