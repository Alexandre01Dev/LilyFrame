"""An address a page of native code asks to be opened in the user's browser: http and https alone, on a press or a key alone,
one for each. No browser is opened: FrogLight gives the addresses to a socket (FROGLIGHT_OPEN_SOCKET). macOS, Linux.

opens.py <froglight, its engine beside it or in it> <the page, built>
The page: `frog build --lib ui/app.fletx --shared` in tests/opens (its folder `dist`). No window is shown."""
import os
import socket
import subprocess
import sys
import tempfile

THERE, STAR = 'https://there.example/a?b=c#d', 'https://star.example/'


def opened(froglight, page, *steps, search=''):
    with tempfile.TemporaryDirectory(dir='/tmp') as out, socket.socket(socket.AF_UNIX, socket.SOCK_DGRAM) as given:
        given.bind(out + '/s')
        run = subprocess.run([froglight, '--site', page, '--page', 'app.html' + search, '--grant', 'froglet-native', '--app', '--hidden', '--size', '400x600',
                              '--wait', '500', *steps, '--wait', '700', '--capture', out + '/x.bmp'], env={**os.environ, 'FROGLIGHT_OPEN_SOCKET': out + '/s'},
                             capture_output=True, text=True, timeout=90)
        assert run.returncode == 0, run.stdout[-2000:] + run.stderr[-2000:]
        given.setblocking(False)
        got = []
        while True:
            try:
                got.append(given.recv(4096).decode())
            except BlockingIOError:
                return got


def main():
    froglight, page = sys.argv[1:]
    press = lambda i: ['--click', f'100,{28 + 40 * i}', '--wait', '60']
    each = [opened(froglight, page, *press(i)) for i in range(12)]
    assert each == [[THERE], ['http://there.example/'], *[[]] * 8, [STAR], [THERE]], each
    assert (got := opened(froglight, page, '--key', 'Tab', '--key', 'Enter', '--wait', '60', '--key', 'Space')) == [THERE, THERE], got
    assert (got := opened(froglight, page, search='?alone')) == [], got
    # A press that asks for nothing, then the page of itself: within the 5 seconds a press lasts, once.
    assert (got := opened(froglight, page, *press(7), search='?alone')) == [THERE], got
    print('opens: ok')


main()
