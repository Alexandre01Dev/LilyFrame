"""The same pages as memory.py, in Edge and in our engine, compared by what the page's process holds of its own.

    py memory_edge.py <froglight.exe> [how many boxes] [runs]

memory.py counts our engine's own bytes; Edge says nothing of the kind, so both are read here from outside: the private
memory of the process of the page (Edge's renderer; ours has no script to run in these pages), for a page of boxes with
the thing, less the same page without it. What the graphics card holds is in neither. Writes memory-edge.json."""
import ctypes, json, os, statistics, subprocess, sys, tempfile, time
from ctypes import wintypes
HERE = os.path.dirname(os.path.abspath(__file__)); EXE = os.path.abspath(sys.argv[1])
N = int(sys.argv[2]) if len(sys.argv) > 2 else 10000; RUNS = int(sys.argv[3]) if len(sys.argv) > 3 else 3
EDGE = r'C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe'
# (The lists of memory.py, read without running it.)
source = open(os.path.join(HERE, 'memory.py'), encoding='utf-8').read(); known = {'GIF': 'data:image/gif;base64,R0lGODlhAQABAAAAACw='}
for name in ('ELEMENTS', 'EFFECTS'):
    at = source.index(f'\n{name} = ['); exec(source[at:source.index('\n]', at) + 2] if name == 'ELEMENTS' else source[at:source.index('\nLIVE', at)], known)
CASES = {'(empty)': ('', None), '(boxes)': ('', ''), '(boxes, x)': ('', 'x')}
CASES.update({n: ('', h) for n, h in known['ELEMENTS']})
CASES.update({'effect ' + n: ((f'.b::before{{{c}}}' if n == '::before' else f'.b{{{c}}}'), 'x') for n, c in known['EFFECTS']})

k32, psapi = ctypes.WinDLL('kernel32'), ctypes.WinDLL('psapi'); k32.OpenProcess.restype = wintypes.HANDLE
class Memory(ctypes.Structure): _fields_ = [('cb', wintypes.DWORD), ('faults', wintypes.DWORD)] + [(n, ctypes.c_size_t) for n in ('peak', 'working', 'a', 'b', 'c', 'd', 'pagefile', 'peakfile', 'private')]
def private(pid):
    h = k32.OpenProcess(0x1000, False, pid)
    if not h: return 0
    m = Memory(); m.cb = ctypes.sizeof(m); ok = psapi.GetProcessMemoryInfo(wintypes.HANDLE(h), ctypes.byref(m), m.cb); k32.CloseHandle(wintypes.HANDLE(h)); return m.private if ok else 0
def renderers(folder):
    ask = "Get-CimInstance Win32_Process -Filter \"Name='msedge.exe'\" | Where-Object { $_.CommandLine -match '--type=renderer' -and $_.CommandLine -match '" + os.path.basename(folder) + "' } | ForEach-Object { $_.ProcessId }"
    return [int(x) for x in subprocess.run(['powershell', '-NoProfile', '-Command', ask], capture_output=True, text=True).stdout.split()]
def settled(read, most=25):
    """Its value once it moves no more: three readings half a second apart, within 1 %."""
    seen, end = [], time.time() + most
    while time.time() < end:
        seen.append(read()); time.sleep(.5)
        if len(seen) > 3 and seen[-1] and max(seen[-3:]) - min(seen[-3:]) < .01 * seen[-1]: break
    return min(seen[-3:])
def page(folder, css, inner):
    body = '' if inner is None else f'<div class=b>{inner}</div>' * N
    with open(os.path.join(folder, 'index.html'), 'w', encoding='utf-8') as f: f.write(f'<!doctype html><meta charset=utf-8><style>.b{{height:9px}}@keyframes k{{to{{opacity:.5}}}}{css}</style>' + body)
def in_edge(css, inner):
    with tempfile.TemporaryDirectory(prefix='css-edge-memory-', ignore_cleanup_errors=True) as d:
        page(d, css, inner); own = os.path.join(d, 'profile')
        p = subprocess.Popen([EDGE, '--headless=new', '--no-first-run', '--disable-extensions', '--window-size=900,600', '--user-data-dir=' + own, 'file:///' + os.path.join(d, 'index.html').replace('\\', '/')], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        try:
            time.sleep(3); pids = renderers(d); return settled(lambda: max(map(private, pids), default=0))
        finally: subprocess.run(['taskkill', '/PID', str(p.pid), '/T', '/F'], capture_output=True); time.sleep(.5)
def in_ours(css, inner):
    with tempfile.TemporaryDirectory(prefix='css-our-memory-', ignore_cleanup_errors=True) as d:
        page(d, css, inner)
        p = subprocess.Popen([EXE, '--site', d, '--hidden', '--size', '900x600', '--exit-after', '60'], cwd=d, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        try: time.sleep(2); return settled(lambda: private(p.pid))
        finally: p.kill(); p.wait()

out = {'boxes': N, 'runs': RUNS, 'when': time.strftime('%Y-%m-%d %H:%M'), 'edge': {}, 'ours': {}}
for k, (name, (css, inner)) in enumerate(CASES.items()):
    for who, read in (('edge', in_edge), ('ours', in_ours)):
        seen = [read(css, inner) for _ in range(RUNS)]; out[who][name] = {'median': statistics.median(seen), 'spread': max(seen) - min(seen)}
    print(k + 1, 'of', len(CASES), name, *(f"{who} {out[who][name]['median'] / 1048576:.1f} MB (±{out[who][name]['spread'] / 1048576:.1f})" for who in ('edge', 'ours')), flush=True)
    with open(os.path.join(os.environ.get('CSS_CONTROL_OUT') or HERE, 'memory-edge.json'), 'w', encoding='utf-8') as f: json.dump(out, f, indent=1)
