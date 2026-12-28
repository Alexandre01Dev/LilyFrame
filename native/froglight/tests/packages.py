"""End-to-end packaging test. Run with the path to the freshly built SDK."""
import os
from pathlib import Path
import struct
import subprocess
import sys
import tempfile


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
    assert len(list(folder.iterdir())) == 3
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
