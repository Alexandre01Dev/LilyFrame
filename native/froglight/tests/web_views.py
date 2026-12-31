"""Pages of the web that a native Froglet page stands in its window (src/sites.rs), against a server on this machine.

web_views.py <froglight with the feature web-views, its engine and its QuickJS bridge beside it or in it> <the page, built>
The page: `frog build --lib ui/app.fletx --shared` in tests/web_views (its folder `dist`). macOS arm64. No window is shown."""
import http.server
import json
import os
from pathlib import Path
import re
import struct
import subprocess
import sys
import tempfile
import threading
import time
from urllib.parse import quote

RED, BLUE, GREEN = (255, 0, 0), (0, 0, 255), (0, 128, 0)
PAGE = '''<!doctype html><title>Theirs</title><style>html,body{margin:0;height:100%;background:rgb(255,0,0)}</style>
<body><script>
const say = (what, value) => fetch('/said?' + what + '=' + encodeURIComponent(value));
say('has', Object.keys(globalThis).filter((k) => /lily|frog|electron|require|process/i.test(k)).join());
say('at', location.search + location.hash);
say('send', typeof globalThis.send + ' ' + typeof globalThis.lilyframe);
const asked = decodeURIComponent(location.pathname.split('/opens/')[1] || '');
addEventListener('click', () => { if (asked) window.open(asked, '_blank'); });
addEventListener('mousedown', (e) => { document.body.style.background = 'rgb(0,128,0)'; say('pressed', e.clientX + ',' + e.clientY); });
</script>'''

# Others, for an address that holds their name.
PAGES = {}


class Server(http.server.ThreadingHTTPServer):
    daemon_threads = True

    def __init__(self):
        self.seen, server = [], self

        class Answers(http.server.BaseHTTPRequestHandler):
            def do_GET(self):
                server.seen.append(self.path)
                body = b'' if self.path.startswith('/said') else next((p for name, p in PAGES.items() if name in self.path), PAGE).encode()
                self.send_response(200)
                for name, value in (('Content-Type', 'application/zip' if self.path == '/file.zip' else 'text/html'), ('Content-Length', len(body))):
                    self.send_header(name, str(value))
                self.end_headers()
                self.wfile.write(body)

            def log_message(self, *_):
                pass
        super().__init__(('127.0.0.1', 0), Answers)
        threading.Thread(target=self.serve_forever, daemon=True).start()

    def at(self, path='/', host='127.0.0.1'):
        return f'http://{host}:{self.server_port}{path}'


def pixel(path, x, y):
    """The colour at a point of a picture of 480 by 300 points."""
    bmp = path.read_bytes()
    at, = struct.unpack_from('<I', bmp, 10)
    w, h = struct.unpack_from('<ii', bmp, 18)
    size = struct.unpack_from('<H', bmp, 28)[0] // 8
    x, y = round(x * w / 480), round(y * abs(h) / 300)
    start = at + (y if h < 0 else h - 1 - y) * ((w * size + 3) // 4 * 4) + x * size
    b, g, r = bmp[start:start + 3]
    return r, g, b


def near(a, b):
    return all(abs(x - y) <= 6 for x, y in zip(a, b))


def main(program, page):
    # (A short name: the sockets of the pages' processes are in it.)
    with tempfile.TemporaryDirectory(dir='/tmp') as tmp:
        shot = Path(tmp) / 'shot.bmp'
        # (A temporary folder of its own: another program's are not looked at.)
        (own := Path(tmp) / 'T').mkdir()
        os.environ['TMPDIR'] = f'{own}/'
        left = lambda: [p.name for p in own.iterdir()]

        def run(url, *more, grant='froglet-native,web-views'):
            shot.unlink(missing_ok=True)
            out = subprocess.run([program, '--site', page, '--page', f'app.html?{url}', '--grant', grant, '--size', '480x300', '--app', *more, '--capture', shot],
                                 capture_output=True, text=True, timeout=60)
            text = out.stdout + out.stderr
            assert not left(), f'left behind: {left()}'
            assert out.returncode == 0 and shot.is_file(), text
            return text, [json.loads(line) for line in re.findall(r'froglet: message heard (\{.*\})', text)]

        # Shown flat, where our page says, with what it has to say, and a press in it is its own.
        server = Server()
        text, heard = run(server.at('/a'), '--web-views-near', '--wait', '3000', '--click', '60,80', '--wait', '1000')
        assert near(pixel(shot, 200, 160), GREEN) and near(pixel(shot, 20, 160), BLUE) and near(pixel(shot, 420, 280), BLUE), (text, pixel(shot, 200, 160))
        assert heard and all(h['id'] == 1 for h in heard), text
        last = {k: v for h in heard for k, v in h.items()}
        assert last['title'] == 'Theirs' and last['url'] == server.at('/a') and last['busy'] is False and last['back'] is False, heard
        assert any(h.get('focus') for h in heard) and 'froglet: message pressed' not in text, text
        # What had the focus in our page has it no more once a page of the web is pressed.
        assert text.count('froglet: message left mine') == 1, text
        assert '/said?pressed=20%2C20' in server.seen, server.seen
        # It has nothing of ours, and the command line, which every account reads, nothing of its address.
        server = Server()
        ours = subprocess.Popen([program, '--site', page, '--page', f"app.html?{server.at('/reset/a?code=secret')}", '--grant', 'froglet-native,web-views', '--web-views-near', '--app',
                                 '--hidden', '--exit-after', '5'], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        time.sleep(3)
        child = subprocess.run(['pgrep', '-P', str(ours.pid)], capture_output=True, text=True).stdout.split()
        said = subprocess.run(['ps', '-o', 'command=', '-p', ','.join(child) or '0'], capture_output=True, text=True).stdout
        ours.wait(timeout=30)
        # (A window that closes, as a user's does.)
        assert not left(), f'left behind: {left()}'
        assert len(child) == 1 and '--view-out' in said and 'secret' not in said and 'reset' not in said and '/reset/a?code=secret' in server.seen, (said, server.seen)
        assert '/said?at=%3Fcode%3Dsecret' in server.seen, server.seen
        assert '/said?has=' in server.seen and '/said?send=undefined%20undefined' in server.seen, server.seen

        # What it opens in a window comes in its place, one can go back from it; another address of this machine is not opened for it,
        # though a test let the page itself come from here.
        for host, comes in (('127.0.0.1', True), ('localhost', False)):
            server = Server()
            there = server.at('/last', host)
            text, heard = run(server.at('/first/opens/' + quote(there, safe='')), '--web-views-near', '--wait', '2500', '--click', '60,80', '--wait', '2500')
            assert ('/last' in server.seen) is comes, (host, server.seen, text)
            assert (heard[-1]['url'] == there) is comes and heard[-1]['back'] is comes, heard

        # A link to a file: it is asked for once, not kept, and the page stays.
        server = Server()
        text, heard = run(server.at('/first/opens/' + quote(server.at('/file.zip'), safe='')), '--web-views-near', '--wait', '2500', '--click', '60,80', '--wait', '2500')
        assert server.seen.count('/file.zip') == 1 and heard[-1]['url'].endswith('zip') and '/first/' in heard[-1]['url'], (server.seen, heard)
        assert any('file to keep' in h.get('failed', '') for h in heard), heard

        # A page that never answers has a white picture under its address, or its own first one, never that of the page before it.
        server = Server()
        PAGES.update(leaves=f'<style>html{{background:rgb(255,0,0)}}</style><script>setTimeout(() => location.href = "{server.at("/never")}", 1500)</script>',
                     never='<style>html{background:rgb(0,128,0)}</style><script>for (;;);</script>')
        text, heard = run(server.at('/leaves'), '--web-views-near', '--wait', '1200', '--shot', shot.with_name('before.bmp'), '--wait', '8500')
        assert heard[-1]['url'] == server.at('/never') and not near(pixel(shot, 200, 160), RED), (heard, pixel(shot, 200, 160))
        # What each was compiled in comes with its own address.
        assert [h['url'] for h in heard if 'compiled' in h] == [server.at('/leaves'), server.at('/never')], heard
        PAGES.clear()

        # Turned, it takes no pointer: our page does.
        server = Server()
        text, _ = run('turned,' + server.at(), '--web-views-near', '--wait', '3000', '--click', '200,160', '--wait', '500')
        assert near(pixel(shot, 200, 160), RED) and 'froglet: message pressed' in text, (text, pixel(shot, 200, 160))
        assert not any('pressed' in path for path in server.seen), server.seen

        # Nothing of this machine is reached but by a test's word, and it is said.
        server = Server()
        text, heard = run(server.at(), '--wait', '2000')
        assert not server.seen and any(h.get('failed') for h in heard), (server.seen, text)

        # Without the grant nobody hears the page.
        text, heard = run(server.at(), '--web-views-near', '--wait', '1500', grant='froglet-native')
        assert not server.seen and not heard and 'froglet: message sites' in text, text
    print('web views: ok')


if __name__ == '__main__':
    main(os.path.abspath(sys.argv[1]), os.path.abspath(sys.argv[2]))
