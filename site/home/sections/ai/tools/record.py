"""Builds the three applications and keeps what the tools say about them.

    python3 record.py [timer|crew|lamp|log …] [--lang en|fr] [--scratch <folder>]

From source/<app>/ (one text for both languages, "[[English|French]]") it writes apps/<app>/<lang>/:
  index.html main.js froglet-vm.js style.css …   the page frog built, the one the visitor uses
  page.html main.flet tests.flet                 what was written, the lines the section shows
  runs.json look-1.png look-2.png                the tools' own words, and two pictures: with the fault, then without it

mistakes.json names, for each application, the line that is wrong on purpose and the right one: a name the compiler refuses,
and a line of the stylesheet whose fault only shows when somebody looks. Nothing here is typed by hand: a run writes it.
The tools run one at a time, off screen, and keep their own files in the scratch folder. Nothing reaches apps/ before every step has passed.
"""
import json, os, re, shutil, subprocess, sys
HERE = os.path.dirname(os.path.abspath(__file__)); ROOT = os.path.dirname(HERE)
FROG = os.environ.get('FROG', os.path.expanduser('~/build/site-frog/frog')); RUNTIME = '/Applications/Unbound Browser.app/Contents/Resources/runtime'
args = sys.argv[1:]; opt = lambda k, d: args[args.index(k) + 1] if k in args else d
SCRATCH = opt('--scratch', os.environ.get('SCRATCH', '')) or sys.exit('--scratch <folder> is needed'); LANGS = [opt('--lang', '')] if '--lang' in args else ['en', 'fr']
ALL = ('timer', 'crew', 'lamp', 'log'); APPS = [a for a in args if a in ALL] or ALL
ENV = {**os.environ, 'PATH': '/opt/homebrew/opt/coreutils/libexec/gnubin:/opt/homebrew/bin:' + os.environ['PATH']}
PAGE = {**ENV, 'HOME': SCRATCH + '/home', 'LILYFRAME_CACHE': SCRATCH + '/cache', 'FROG_TRACE': '0', 'FROG_JSBRIDGE': RUNTIME + '/v8/lilyframe_jsbridge.dylib', 'LILY_INSPECT_MOTION': '0', 'LILYFRAME': os.environ.get('LILYFRAME', os.path.expanduser('~/dev/alexandre/lilyframe'))}
def run(cmd, cwd=None, env=ENV): r = subprocess.run(cmd, cwd=cwd, env=env, capture_output=True, text=True, timeout=150); return r.stdout + r.stderr
def put(path, text): os.makedirs(os.path.dirname(path), exist_ok=True); open(path, 'w').write(text)
def fresh(path): shutil.rmtree(path, ignore_errors=True) if path.startswith(SCRATCH) else sys.exit('not my folder'); os.makedirs(path)

def frog(folder):
    """What `frog check` answers: the sentence, its help lines, or its OK."""
    out = run([FROG, 'check', '--dry-run', 'main.flet'], folder); ok = re.search(r'^OK .*$', out, re.M)
    if ok: return {'ok': ok[0]}
    m = re.search(r'^error (FLET\d+): (.*)$', out, re.M); at = re.search(r'--> .*?(main\.flet:\d+:\d+)', out); under = re.search(r'^\s*\d+ \| (.*)\n\s*\| ( *)(\^+)', out, re.M)
    return {'code': m[1], 'says': m[2], 'at': at[1], 'from': len(under[2]), 'length': len(under[3]), 'line': under[1], 'help': re.findall(r'^\s+= (.*)$', out, re.M), 'errors': len(re.findall(r'^error FLET', out, re.M))}

def picture(site, page, size, to, crop=None, half=True):
    bmp = f'{SCRATCH}/look.bmp'; run([RUNTIME + '/froglight', '--site', site, '--page', page, '--size', size, '--capture', bmp, '--frames', '90'], env=PAGE)
    cut(bmp, to, crop, half)
def cut(bmp, to, crop, half): run(['python3', HERE + '/bmp2png.py', bmp, to] + ([str(v * 2) for v in crop] if crop else []) + (['half'] if half else [])); os.remove(bmp)

def inspector(site, page, look, to):
    """The page in LilyFrame's page program, its inspector open; an agent selects an element through the repository's own bridge."""
    calls = f'{SCRATCH}/calls.json'; put(calls, json.dumps([['inspect_open', {}], ['inspect_select', {'selector': look['select']}]])); bmp = f'{SCRATCH}/look.bmp'
    run(['node', HERE + '/inspect.mjs', site, page, look['size'], calls, bmp, SCRATCH, '--click', look['tab']], env=PAGE); cut(bmp, to, look['crop'], False)

for app in APPS:
    for lang in LANGS:
        work, web, out = f'{SCRATCH}/work/{app}/{lang}', f'{SCRATCH}/site/{app}/{lang}', f'{ROOT}/apps/{app}/{lang}'; mistakes = json.load(open(f'{ROOT}/source/{app}/mistakes.json')); fresh(work); fresh(web); os.makedirs(out, exist_ok=True)
        shutil.rmtree(f'{SCRATCH}/site/fonts', ignore_errors=True); shutil.copytree(f'{ROOT}/apps/fonts', f'{SCRATCH}/site/fonts')
        for name in os.listdir(f'{ROOT}/source/{app}'):
            if name != 'mistakes.json' and name[0] != '.': put(f'{work}/{name}', re.sub(r'\[\[([^|\]]*)\|([^\]]*)\]\]', r'\1' if lang == 'en' else r'\2', open(f'{ROOT}/source/{app}/{name}').read()))
        read = lambda name: open(f'{work}/{name}').read(); logic, sheet = read('main.flet'), read('style.css'); name, look = mistakes['name'], mistakes['look']
        for text, line in ((logic, name['right']), (sheet, look['right'])): assert text.count(line + '\n') == 1, (app, line)
        put(f'{work}/main.flet', logic.replace(name['right'], name['wrong'])); refused = frog(work); put(f'{work}/main.flet', logic); good = frog(work)      # 1. a wrong name, then the right one
        print(app, lang, refused.get('says'), refused.get('help'), good); assert refused.get('errors') == 1 and 'ok' in good
        run([FROG, 'build', '--target', 'web', 'main.flet', '-o', web], work)                                                                             # 2. the page, built
        for f in os.listdir(work):
            if not os.path.exists(f'{web}/{f}') and f.split('.')[-1] in ('svg', 'css'): shutil.copy(f'{work}/{f}', web)
        site, page, shots = f'{SCRATCH}/site', f'{app}/{lang}/index.html', []                                                                              # 3. looked at: with the fault, then without it
        for i, css in enumerate((sheet.replace(look['right'], look['wrong']), sheet)):
            put(f'{web}/style.css', css); to = f'{SCRATCH}/look-{i + 1}.png'; shots.append(to)
            if look['by'] == 'picture': picture(site, page, look['size'], to, look.get('crop'), 'crop' not in look)
            else: inspector(site, page, look, to)
        assert open(shots[0], 'rb').read() != open(shots[1], 'rb').read(), 'the two pictures are the same: the fault is not seen'
        said = run([RUNTIME + '/froglight', '--site', site, '--page', page, '--size', mistakes['window'], '--test', f'{work}/tests.flet'], env=PAGE)        # 4. its tests, by name
        tests = [{'name': m[1], 'ms': int(m[2])} for m in re.finditer(r'^  ok  (.*) \((\d+) ms\)$', said, re.M)]; end = re.search(r'^froglight test: (\d+ passed.*)$', said, re.M)[1]; print(app, lang, end); assert ' 0 failed' in end, said[-1500:]
        for shot in shots: shutil.copy(shot, out)
        for f in os.listdir(web): shutil.copy(f'{web}/{f}', out)
        put(f'{out}/stage.html', '<!doctype html>\n<html><head><meta charset="utf-8"><title></title></head><body></body></html>\n')                             # the empty page the section fills line by line
        shutil.copy(f'{work}/index.html', f'{out}/page.html'); shutil.copy(f'{work}/main.flet', out); shutil.copy(f'{work}/tests.flet', out)
        put(f'{out}/runs.json', json.dumps({'name': {**name, **refused, 'then': good['ok']}, 'look': {k: look[k] for k in ('by', 'size', 'right', 'wrong')}, 'tests': tests, 'end': end}, ensure_ascii=False, indent=1) + '\n')
