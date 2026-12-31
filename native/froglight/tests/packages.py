"""End-to-end packaging test. Run with the path to the freshly built SDK."""
import os
from pathlib import Path
import shutil
import struct
import subprocess
import sys
import tempfile
import zlib

MAKER, PROJECT = 'zorblax-the-maker', 'a-secret-project'
FONTS = [Path(p) for p in ('/System/Library/Fonts/Supplemental/Verdana.ttf', 'C:/Windows/Fonts/verdana.ttf',
                           '/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf', '/usr/share/fonts/dejavu/DejaVuSans.ttf',
                           '/usr/share/fonts/TTF/DejaVuSans.ttf')]
EXT = '.exe' if os.name == 'nt' else ''


def pixels(path):
    """A BMP's rows from the top, each the darkness of its pixels."""
    bmp = path.read_bytes()
    at, = struct.unpack_from('<I', bmp, 10)
    w, h = struct.unpack_from('<ii', bmp, 18)
    size = struct.unpack_from('<H', bmp, 28)[0] // 8
    row = (w * size + 3) // 4 * 4
    rows = [bmp[at + y * row:][:w * size] for y in range(abs(h))]
    return [[255 - min(r[x:x + 3]) for x in range(0, w * size, size)] for r in (rows if h < 0 else rows[::-1])]


def contents(file):
    """A file's bytes, and a Lite page's as they are before it is packed."""
    data = file.read_bytes()
    yield data
    if data.endswith(b'FLSTAT01'):
        length, = struct.unpack_from('<Q', data, len(data) - 32)
        yield zlib.decompress(data[-32 - length:-32])


def png(w, h):
    def part(tag, body):
        return struct.pack('>I', len(body)) + tag + body + struct.pack('>I', zlib.crc32(tag + body))
    rows = b''.join(b'\0' + bytes([200, 40, 90]) * w for _ in range(h))
    return (b'\x89PNG\r\n\x1a\n' + part(b'IHDR', struct.pack('>IIBBBBB', w, h, 8, 2, 0, 0, 0))
            + part(b'IDAT', zlib.compress(rows)) + part(b'IEND', b''))


def verify_text(sdk, root, run):
    """Lite draws the letters the full host draws, where it draws them, or the build says why not."""
    compiler, lite = sdk / ('froglight' + EXT), sdk / ('froglight-lite' + EXT)
    site = root / 'text'
    site.mkdir()
    page = site / 'index.html'
    options = ['--site', site, '--size', '640x420', '--app', '--shared']
    page.write_text('''<!doctype html><meta charset="utf-8"><title>Text</title>
<style>body{margin:16px;font:16px/1.5 system-ui,sans-serif;background:#fff;color:#111}p{margin:0}h1{font-size:34px;font-weight:700}
.m{font-weight:500}.s{font-size:12px}.a{font-family:-apple-system,system-ui}.f{font:20px Georgia,serif}.u{font-family:"No Such Family"}
.n{font-variant-numeric:tabular-nums}.t{-webkit-font-smoothing:antialiased}</style>
<h1>AVATAR Today 700</h1><p>Regular: The quick brown fox, Tomorrow Way 0123.</p><p class="m">Medium: Tomorrow Way.</p>
<p class="s">Small, <u>underlined jpg</u> and <s>struck</s></p><p class="a">-apple-system</p><p class="f">Georgia</p>
<p>Emoji: \U0001f438 done</p><p class="u">An unknown family</p><p class="n">1111 2222</p><p class="t">Antialiased</p>''', encoding='utf-8')
    run(compiler, *options, '--lite', '--build', root / 'text-lite.lfb')
    run(compiler, *options, '--build', root / 'text-full.lfb')
    run(compiler, root / 'text-full.lfb', '--hidden', '--frames', '6', '--size', '640x420', '--capture', root / 'text-full.bmp')
    full = pixels(root / 'text-full.bmp')
    scale = len(full[0]) // 640
    run(lite, root / 'text-lite.lfb', '--capture', root / 'text-lite.bmp', '--scale', str(scale))
    drawn = pixels(root / 'text-lite.bmp')
    ink = [sum(v > 96 for row in picture for v in row) for picture in (drawn, full)]
    apart = sum(abs(a - b) > 96 for one, two in zip(drawn, full) for a, b in zip(one, two))
    print(f'Text at scale {scale}: {ink[0]} dark pixels in Lite, {ink[1]} in the full host, {apart} apart', flush=True)
    assert ink[1] > 4000 * scale and abs(ink[0] - ink[1]) < ink[1] // 20
    assert sys.platform != 'darwin' or apart < ink[1] // 100

    shutil.copy(next(f for f in FONTS if f.is_file()), site / 'own.ttf')
    for source, reason in (
        ('<style>@font-face{font-family:Own;src:url(own.ttf)}p{font-family:Own}</style><p>Hi</p>', b"font 'own' is the page's own"),
        ('<style>p{opacity:.5}</style><p>Hi</p>', b'an opacity'),
        ('<style>p{text-shadow:1px 1px red}</style><p>Hi</p>', b'a shadow'),
        ('<style>p{writing-mode:vertical-rl}</style><p>Hi</p>', b'vertical text'),
        ('<style>p{width:9px;overflow:hidden;white-space:nowrap;text-overflow:ellipsis}</style><p>Hi you</p>', b'text-overflow'),
        ('<style>p{background:linear-gradient(red,blue)}</style><p>Hi</p>', b'gradient'),
        ('<a href="https://example.org">Hi</a>', b'a link to another page'),
        ('<select><option>One</select>', b'a list'),
        ('<details><summary>More</summary><p>Hi</p></details>', b'a part to unfold'),
    ):
        page.write_text('<!doctype html><meta charset="utf-8"><title>T</title>' + source, encoding='utf-8')
        said = run(compiler, *options, '--lite', '--build', root / 'refused.lfb', success=False)
        assert reason in said and not (root / 'refused.lfb').exists(), (source, said)
        assert b'--auto selected full froglight' in run(compiler, *options, '--auto', '--build', root / 'auto-full.lfb')
    print('Lite refuses with a reason what it does not draw, --auto takes the full host', flush=True)


def verify_parts(sdk, root, run):
    """A modular application takes the parts its page needs, says why, and starts with them alone."""
    compiler, app = sdk / ('froglight' + EXT), 'FrogLightApp' + EXT
    if not list(sdk.glob('*lilyframe_jsbridge_v8.*')) or not (sdk / ('froglight-app' + EXT)).is_file():
        print('(The SDK lacks froglight-app or a second bridge: the choice of parts is not tested)', flush=True)
        return
    site = root / 'parts'
    site.mkdir()
    head = '<!doctype html><meta charset="utf-8"><title>P</title>'
    size = lambda file: file.stat().st_size
    v8, quickjs = (size(next(sdk.glob(f'*lilyframe_jsbridge{kind}.*'))) for kind in ('_v8', ''))
    count = 0

    def export(files, *options):
        nonlocal count
        count += 1
        for old in site.iterdir():
            old.unlink()
        for name, text in files.items():
            (site / name).write_text(head + text if name.endswith('html') else text, encoding='utf-8')
        folder = root / f'parts-{count}'
        said = run(compiler, '--site', site, '--size', '300x200', '--app', '--modular', *options, '--build', folder)
        bridge = [size(f) for f in folder.glob('*lilyframe_jsbridge*')]
        return said, folder, {0: None, quickjs: 'quickjs', v8: 'v8'}[sum(bridge)]

    script = '<p id="p">no</p><script>p.textContent = "PARTS-" + 1; console.log(p.textContent)</script>'
    for files, options, engine, reason in (
        ({'index.html': '<h1>Hi</h1>'}, [], None, b'the page has no script'),
        ({'index.html': script}, [], 'quickjs', b'nothing in the scripts asks for V8'),
        ({'index.html': script}, ['--js', 'v8'], 'v8', b'--js'),
        ({'index.html': script}, ['--js', 'none'], None, b'--js'),
        ({'index.html': '<h1>Hi</h1>'}, ['--with-js'], 'quickjs', b'--with-js'),
        ({'index.html': script + '<script src="a.js"></script>', 'a.js': 'new Intl.Collator("fr")'}, [], 'v8', b'a.js may use Intl'),
        ({'index.html': script + '<script src="https://example.org/a.js"></script>'}, [], 'v8', b'from the network'),
        ({'index.html': '<h1>Hi</h1>', 'two.html': script}, [], 'quickjs', b'two.html holds a script'),
        ({'index.html': '<iframe src="https://example.org/"></iframe>'}, [], 'v8', b'from the network'),
    ):
        said, folder, taken = export(files, *options)
        assert taken == engine and reason in said, (files, options, taken, said)
        assert b'left out the inspector' in said and size(folder / app) == size(sdk / ('froglight-app' + EXT))
        out = run(folder / app, '--hidden', '--frames', '4', '--capture', folder / 'shot.bmp')
        assert (b'PARTS-1' in out) == (script in files['index.html'] and engine is not None), (files, options, out)
    # What opens the inspector keeps it: the application's manifest, or its author.
    manifest = {'index.html': '<link rel="manifest" href="app.webmanifest"><h1>Hi</h1>', 'app.webmanifest': '{"name":"P","display":"standalone","inspector":true}'}
    for files, options in ((manifest, []), ({'index.html': '<h1>Hi</h1>'}, ['--with-inspector'])):
        said, folder, _ = export(files, *options)
        assert b'kept     the inspector' in said and size(folder / app) == size(compiler), said
    print('Parts: nine pages took the engine they need, or none, and ran; the inspector goes only where it is opened', flush=True)


def verify_maker(sdk, root, environment):
    """What is delivered says nothing of who made it, and opens without them: another folder, an empty home."""
    compiler, lite = sdk / ('froglight' + EXT), sdk / ('froglight-lite' + EXT)
    mac = sys.platform == 'darwin'
    home = root / 'home' / MAKER
    site = home / PROJECT / 'site'
    installed = home / ('Library/Fonts' if mac else '.fonts')
    for folder in (site / 'css', installed):
        folder.mkdir(parents=True)
    font = next(f for f in FONTS if f.is_file())
    shutil.copy(font, installed / font.name)
    shutil.copy(font, site / 'css/own.ttf')
    (site / 'picture.png').write_bytes(png(40, 30))
    head = '''<!doctype html><meta charset="utf-8"><title>T</title><style>body{font:16px system-ui;background:#fff}
h1{font-weight:700;font-size:30px}.i{font-family:Verdana,"DejaVu Sans"}.n{font-variant-numeric:tabular-nums}</style>'''
    text = '<h1>Title</h1><p>Text</p><p class="i">A font of the maker</p><p class="n">0123</p>'
    for name, source in {
        'css/first.css': '@import "second.css";@font-face{font-family:Own;src:url(own.ttf)}h2{font-family:Own}div{background:url(../picture.png)}',
        'css/second.css': 'p{color:#123}',
        'module.js': 'console.log("module")',
        'frame.html': '<!doctype html><p>In a frame</p>',
        'text.html': head + text,
        'installed.html': '<!doctype html><title>T</title><style>p{font:16px Verdana,"DejaVu Sans"}</style><p>One</p>',
        'picture.html': head + text + '<img src="picture.png" width="40" height="30">',
        'pointer.html': head + '<style>p{cursor:url(picture.png),pointer}</style>' + text,
        'rich.html': head + '<link rel="stylesheet" href="css/first.css">' + text + '''<h2>Own</h2><div>Behind</div>
<img src="picture.png"><iframe src="frame.html"></iframe><iframe srcdoc="<p>Within"></iframe>
<script type="module" src="module.js"></script><script>console.log(1)</script>''',
    }.items():
        (site / name).write_text(source, encoding='utf-8')

    def at_home(folder):
        env = {**environment, 'HOME': str(folder), 'USERPROFILE': str(folder), 'LOCALAPPDATA': str(folder / 'AppData')}
        return {k: v for k, v in env.items() if k not in ('LILYFRAME_CACHE', 'FROGLIGHT_BUILD_BASE')}

    def call(env, *cmd):
        done = subprocess.run(cmd, cwd=env['HOME'], env=env, capture_output=True, timeout=120,
                              creationflags=getattr(subprocess, 'CREATE_NO_WINDOW', 0))
        assert done.returncode == 0, (cmd, done.stdout, done.stderr)

    made = root / 'made'
    made.mkdir()
    static = ('text', 'installed', 'picture', 'pointer')
    kinds = {'--shared': '.lfb', '--modular': '', '--standalone': '.app' if mac else EXT}
    modes = ('--shared', '--modular', '--shared --auto', '--shared --lite', '--modular --lite', '--standalone')
    file_of = lambda page, mode: page + mode.replace(' ', '').replace('--', '-') + kinds[mode.split()[0]]
    traces = [form for word in (MAKER, PROJECT) for form in (word.encode(), word.encode('utf-16-le'))]
    for page in (*static, 'rich'):
        for mode in modes[:3] if page == 'rich' else modes:
            target = made / file_of(page, mode)
            call(at_home(home), compiler, '--site', site, '--page', page + '.html', '--size', '500x400', '--app', *mode.split(), '--build', target)
            for file in [target] if target.is_file() else [f for f in target.rglob('*') if f.is_file()]:
                for data in contents(file):
                    for trace in traces:
                        at = data.lower().find(trace)
                        assert at < 0, (target.name, file.name, data[max(0, at - 80):at + 80])
    print('Nothing delivered names its maker, their folders or their project', flush=True)

    def captures(folder, name, env):
        shots = []
        for page in static:
            for mode in modes:
                target = folder / file_of(page, mode)
                host = compiler if target.suffix == '.lfb' and mode == '--shared' else lite if mode == '--shared --lite' else None
                if mode == '--shared --auto':
                    continue
                program = target / ('Contents/MacOS' if mode == '--standalone' else '') / ('FrogLightApp' + EXT) if target.is_dir() else target
                shot = root / f'{name}-{len(shots)}.bmp'
                hidden = [] if 'lite' in mode or 'alone' in mode else ['--hidden', '--frames', '4', '--size', '500x400']
                call(env, *([host, target] if host else [program]), *hidden, '--capture', shot)
                shots.append(shot.read_bytes())
        return shots

    before = captures(made, 'before', at_home(home))
    moved = root / 'elsewhere' / 'given'
    moved.parent.mkdir()
    made.rename(moved)
    shutil.rmtree(root / 'home')
    empty = root / 'empty'
    empty.mkdir()
    # (The font the maker had installed is the system's here: the same letters.)
    assert captures(moved, 'after', at_home(empty)) == before
    print('Every package draws the same once moved, its maker and their fonts gone', flush=True)


def verify(sdk, root):
    ext = '.exe' if os.name == 'nt' else ''
    app_ext = '.app' if sys.platform == 'darwin' else ext
    compiler = sdk / ('froglight' + ext)
    lite = sdk / ('froglight-lite' + ext)
    app = 'FrogLightApp' + ext
    site = root / 'site'
    site.mkdir()
    html = '''<!doctype html><meta charset="utf-8"><title>Bonjour</title>
<style>body{background:#ffffff;color:#24402e;font:24px Arial}button{padding:10px}</style>
<h1>Bonjour !</h1><button>Continuer</button>'''
    (site / 'index.html').write_text(html, encoding='utf-8')
    options = ['--site', site, '--size', '640x400', '--app']
    environment = os.environ.copy()
    for k in ('FROG_ENGINE', 'FROG_JSBRIDGE', 'FROGLIGHT_SWITCHES', 'FROGLIGHT_HOT'):
        environment.pop(k, None)
    environment['TEMP'] = environment['TMP'] = str(root)

    def run(*cmd, success=True):
        test = subprocess.run(cmd, cwd=root, env=environment, capture_output=True, timeout=60,
                              creationflags=getattr(subprocess, 'CREATE_NO_WINDOW', 0))
        if (test.returncode == 0) != success:
            raise RuntimeError(f'{cmd} exited {test.returncode}\n{test.stdout!r}\n{test.stderr!r}')
        return test.stdout + test.stderr

    def build(target, *modes, success=True):
        out = run(compiler, *options, *modes, '--build', target, success=success)
        if success:
            files = [target] if target.is_file() else [f for f in target.rglob('*') if f.is_file()]
            print(target.name, sum(f.stat().st_size for f in files), [f.name for f in files], flush=True)
        return out

    binary = root / ('Bonjour' + app_ext)
    bundle = root / 'bonjour-lite.lfb'
    modular = root / 'modular-lite'
    build(binary, '--standalone')
    build(modular, '--modular', '--lite')
    build(bundle, '--shared', '--lite')
    assert {p.name for p in modular.iterdir()} == {app, 'app.lfb'}
    assert (modular / 'app.lfb').read_bytes() == bundle.read_bytes()
    run(lite, '--check-shared', bundle)
    run(compiler, '--check-shared', bundle)
    run(compiler, bundle, '--capture', root / 'dispatch.bmp')
    single = binary / 'Contents/MacOS/FrogLightApp' if sys.platform == 'darwin' else binary
    captures = []
    for i, args in enumerate([(single,), (modular / app,), (lite, bundle)]):
        path = root / f'lite{i}.bmp'
        run(*args, '--capture', path)
        bmp = path.read_bytes()
        assert bmp[:2] == b'BM' and struct.unpack_from('<ii', bmp, 18) == (640, -400)
        assert len(bmp) == 54 + 640 * 400 * 4
        assert len(set(bmp[54:])) > 25
        captures.append(bmp)
    assert captures[0] == captures[1] == captures[2]
    assert captures[0] == (root / 'dispatch.bmp').read_bytes()
    run(single, '--size', '360x540', '--capture', root / 'resize.bmp')
    assert struct.unpack_from('<ii', (root / 'resize.bmp').read_bytes(), 18) == (360, -540)
    print('Lite: all three captures agree, resize OK', flush=True)

    for dest, modes in ((binary, ['--standalone']), (modular, ['--modular', '--lite']),
                        (bundle, ['--shared', '--lite']), (root / 'bad.lfb', ['--modular', '--shared']),
                        (root / 'bad.lfb', ['--lite']), (root / 'bad.lfb', ['--shared', '--with-js'])):
        build(dest, *modes, success=False)
    run(compiler, '--standalone', success=False)
    bad = root / 'damaged.lfb'
    corrupt = bytearray(bundle.read_bytes())
    corrupt[20] ^= 0x40
    bad.write_bytes(corrupt)
    run(lite, '--check-shared', bad, success=False)
    run(lite, bad, '--capture', root / 'bad.bmp', success=False)
    assert not (root / 'bad.bmp').exists()

    full = root / 'bonjour.lfb'
    folder = root / 'modular'
    build(full, '--shared')
    build(folder, '--modular')
    run(compiler, '--check-shared', full)
    bad.write_bytes(full.read_bytes()[:-9])
    run(compiler, '--check-shared', bad, success=False)
    # (The engine is in froglight-app, where the SDK has that runtime.)
    assert len(list(folder.iterdir())) == (2 if (sdk / ('froglight-app' + ext)).is_file() else 3)
    render = ['--hidden', '--frames', '4', '--size', '640x400']
    if os.name == 'nt':
        render.extend(['--renderer', 'd3d11'])
    run(compiler, full, *render, '--capture', root / 'shared.bmp')
    run(folder / app, *render, '--capture', root / 'modular.bmp')
    assert (root / 'modular.bmp').read_bytes() == (root / 'shared.bmp').read_bytes()
    print('Full: shared and modular captures agree, corrupt bundles refused', flush=True)

    (site / 'index.html').write_text(html + '<script>console.log("JS-OK")</script>', encoding='utf-8')
    build(root / ('Bad' + app_ext), '--standalone', success=False)
    build(root / 'bad-js.lfb', '--shared', '--lite', success=False)
    build(root / 'bad-js', '--modular', '--lite', success=False)
    js = root / 'modular-js'
    build(js, '--modular')
    assert any('lilyframe_jsbridge' in p.name for p in js.iterdir())
    assert b'JS-OK' in run(js / app, *render, '--capture', root / 'js.bmp')
    print('Static runtime rejects JS, modular JS ran', flush=True)

    plain = '<!doctype html><meta charset=utf-8><title>Hi</title><style>body{color:green}</style><h1>Bonjour</h1>'
    for name, source, expect_lite in (
        ('simple', plain, True),
        ('script', plain + '<script>console.log(1)</script>', False),
        ('handler', plain + '<p onclick="void 0">Hi</p>', False),
        ('hover', plain + '<style>h1:hover{color:red}</style>', False),
        ('media', plain + '<style>@media(max-width:900px){h1{color:red}}</style>', False),
        ('units', plain + '<style>h1{font-size:5vw}</style>', False),
        ('field', plain + '<input>', False),
    ):
        (site / 'index.html').write_text(source, encoding='utf-8')
        target = root / (name + '.lfb')
        log = build(target, '--shared', '--auto')
        assert b'--auto selected' in log
        assert target.read_bytes().endswith(b'FLSTAT01') == expect_lite, (name, log)
        run(compiler, '--check-shared', target)
        if name == 'simple':
            appdir = root / 'auto'
            build(appdir, '--modular', '--auto')
            assert {p.name for p in appdir.iterdir()} == {app, 'app.lfb'}
            assert (appdir / 'app.lfb').read_bytes() == target.read_bytes()
    build(root / 'invalid.lfb', '--auto', '--lite', '--shared', success=False)
    build(root / 'invalid.lfb', '--auto', '--standalone', success=False)
    print('Automatic selection and routing OK', flush=True)

    verify_parts(sdk, root, run)
    verify_text(sdk, root, run)
    verify_maker(sdk, root, environment)

    if os.name == 'nt' and (sdk / 'froglight-launcher.exe').is_file():
        version = (sdk / 'runtime.version').read_bytes().strip()
        for flag, text, modes in ((1, plain, ['--auto']), (0, plain, []),
                                  (2, plain + '<script>console.log(1)</script>', ['--auto'])):
            (site / 'index.html').write_text(text, encoding='utf-8')
            pair = root / f'Mon édition {flag}.exe'
            build(pair, '--shared', *modes)
            page = pair.with_suffix('.lfb')
            run(compiler, '--check-shared', page)
            assert b'FLRQ1' + bytes([flag]) + version + b'\0' in pair.read_bytes()
            assert page.read_bytes().endswith(b'FLSTAT01') == (flag == 1)
            build(pair, '--shared', *modes, success=False)
        for wrong in ('1', '1.2', '1.0.a', '01.2.3', '1.0.65536'):
            build(root / 'wrong.exe', '--shared', '--min-runtime', wrong, success=False)
            assert not (root / 'wrong.exe').exists() and not (root / 'wrong.lfb').exists()
        build(root / 'bare.lfb', '--shared', '--min-runtime', '1.2.3', success=False)
        print('Shared executable profiles, versions and collision checks OK', flush=True)


if __name__ == '__main__':
    sdk = Path(sys.argv[1]).resolve()
    with tempfile.TemporaryDirectory() as tmp:
        verify(sdk, Path(tmp))
