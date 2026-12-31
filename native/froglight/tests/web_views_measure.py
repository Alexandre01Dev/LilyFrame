"""Six pages of the web that float and turn over a native page, two of which move all the time: what the window and the pages' processes
cost. web_views_measure.py <froglight with web-views> <the page, built> [seconds]. FROGLIGHT_WEB_VIEWS_COPY=1: each picture copied.
A window is shown for that time. Against a server on this machine."""
import ctypes
import importlib.util
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time

here = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location('web_views', here / 'web_views.py')
web_views = importlib.util.module_from_spec(spec)
spec.loader.exec_module(web_views)
lib = ctypes.CDLL('/usr/lib/libproc.dylib')

TEXT = ' '.join(['A page of the web with words, as many as an article has, and a picture made of colours.'] * 40)
STILL = f'<!doctype html><title>Still</title><style>body{{margin:24px;font:15px/1.5 -apple-system;background:#fff}}div{{height:160px;background:linear-gradient(90deg,#2a6,#26a,#a26)}}</style><h1>Still</h1><div></div><p>{TEXT}</p>'
MOVES = f'''<!doctype html><title>Moves</title><style>body{{margin:24px;font:15px/1.5 -apple-system;background:#fff}}canvas{{width:340px;height:180px}}</style><h1>Moves</h1>
<canvas width=680 height=360></canvas><p>{TEXT}</p><script>const c = document.querySelector('canvas').getContext('2d'); let n = 0;
const draw = (t) => {{ n++; c.fillStyle = '#123'; c.fillRect(0, 0, 680, 360); for (let i = 0; i < 60; i++) {{ c.fillStyle = `hsl(${{i * 6}} 80% 60%)`;
c.beginPath(); c.arc(340 + 300 * Math.sin(t / 900 + i), 180 + 150 * Math.cos(t / 700 + i * 2), 14, 0, 7); c.fill(); }} requestAnimationFrame(draw); }};
requestAnimationFrame(draw); setInterval(() => {{ fetch('/said?pictures=' + n); n = 0; }}, 1000);</script>'''


def of(pid):
    """Its processor time in seconds and its footprint in MB, as the system counts them; None when it is over."""
    said = (ctypes.c_uint64 * 12)()
    if lib.proc_pid_rusage(pid, 0, said):
        return None
    return (said[2] + said[3]) * 125 / 3 / 1e9, said[9] / 1048576


def children(pid):
    out = subprocess.run(['pgrep', '-P', str(pid)], capture_output=True, text=True).stdout
    return [int(line) for line in out.split()]


def main(program, page, seconds):
    server = web_views.Server()
    web_views.PAGES = {'moves': MOVES, 'still': STILL}
    with tempfile.TemporaryDirectory() as tmp:
        ours = subprocess.Popen([program, '--site', page, '--page', 'app.html?six,' + server.at('/'), '--grant', 'froglet-native,web-views', '--web-views-near', '--app',
                                 '--size', '1280x800', '--exit-after', str(seconds)], env={**os.environ, 'FROGLIGHT_STATS': tmp}, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True)
        time.sleep(seconds * 0.4)
        everyone = [ours.pid, *children(ours.pid)]
        before, start = {pid: of(pid) for pid in everyone}, time.time()
        time.sleep(seconds * 0.45)
        after, spent = {pid: of(pid) for pid in everyone}, time.time() - start
        said = json.loads(next(Path(tmp).glob('*-window.json')).read_text())
        errors = ours.communicate(timeout=60)[1]
        lost = [pid for pid in everyone if not before[pid] or not after[pid]]
        assert not lost and len(everyone) == 7, (everyone, lost, errors[-2000:])
        cost = {pid: ((after[pid][0] - before[pid][0]) / spent * 100, after[pid][1]) for pid in everyone}
        pages = sorted((cost[pid] for pid in everyone[1:]), reverse=True)
        moved = [int(path.split('=')[1]) for path in server.seen if path.startswith('/said?pictures=')][4:]
        interval = said['interval']
        print(f"window: {interval['presented'] / interval['seconds']:.0f} pictures a second, gaps {json.dumps(interval['gap_ms'])}, work {json.dumps(interval['work_ms'])}, {cost[ours.pid][0]:.0f} % of a core, {cost[ours.pid][1]:.0f} MB")
        print('pages: ' + ', '.join(f'{cpu:.0f} % {mb:.0f} MB' for cpu, mb in pages) + f'; the two that move drew {sum(moved) / max(1, len(moved)):.0f} a second')
        print(f'all: {sum(cpu for cpu, _ in cost.values()):.0f} % of a core, {sum(mb for _, mb in cost.values()):.0f} MB; stages {json.dumps(interval["stages_ms"])}')


if __name__ == '__main__':
    main(os.path.abspath(sys.argv[1]), os.path.abspath(sys.argv[2]), float(sys.argv[3]) if len(sys.argv) > 3 else 12.0)
