# Measures what each property and each effect costs, in our engine and in Edge, and writes perf-data.js and performance.md.
#   python performance.py [runs]     3 runs of each by default, the median kept; Edge's drawing once (15 minutes)
#   python performance.py 2 window     Edge in a window too, its drawing at each run: the comparison (30 minutes)
#   python performance.py quick      a first look: one run, without Edge's drawing (5 minutes)
# Our browser is started by ours.py, which says how its build is found; the measures are kept in its folder (perf.json).
# The page (performance.js) does the work and tells this server when each effect starts and ends; the processor's time, the
# memory and the graphics card's time are read here, from the browser's processes. Nothing else must be building: it waits
# until no rustc, cl or ninja runs, and says so in the result.
import collections, ctypes, http.server, json, os, re, shutil, statistics, subprocess, sys, tempfile, threading, time
from ctypes import wintypes
from urllib.parse import parse_qs, quote, unquote, urlparse
import ours as browser
HERE = os.path.dirname(os.path.abspath(__file__)); EDGE = r'C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe'
WINDOW = 'window' in sys.argv; QUICK = 'quick' in sys.argv; RUNS = 1 if QUICK else int(sys.argv[1]) if len(sys.argv) > 1 and sys.argv[1].isdigit() else 3
median = statistics.median
def names(): return [n for n in subprocess.run(['tasklist', '/fo', 'csv', '/nh'], capture_output=True, text=True, errors='replace').stdout.lower().split('"') if n.endswith('.exe')]
def busy(): return [n for n in names() if n in ('rustc.exe', 'cl.exe', 'ninja.exe', 'cargo.exe', 'link.exe', 'lld-link.exe', 'rust-lld.exe')]
waited = 0
def quiet():
    global waited
    while busy(): waited += 10; print('waiting: something is building', flush=True); time.sleep(10)

# ---- What some processes have used. ----
k32, psapi = ctypes.WinDLL('kernel32'), ctypes.WinDLL('psapi')
k32.OpenProcess.restype = wintypes.HANDLE; k32.OpenProcess.argtypes = [wintypes.DWORD, wintypes.BOOL, wintypes.DWORD]
class Memory(ctypes.Structure): _fields_ = [('cb', wintypes.DWORD), ('faults', wintypes.DWORD)] + [(n, ctypes.c_size_t) for n in ('peak', 'working', 'a', 'b', 'c', 'd', 'pagefile', 'peakfile', 'private')]
# (The processor's own count of cycles: GetProcessTimes counts by ticks of 15.6 ms. In milliseconds of its base clock.)
def base_clock():
    import winreg
    with winreg.OpenKey(winreg.HKEY_LOCAL_MACHINE, r'HARDWARE\DESCRIPTION\System\CentralProcessor\0') as k: return winreg.QueryValueEx(k, '~MHz')[0] * 1000
CYCLES = base_clock()
def used(pid):
    h = k32.OpenProcess(0x1000, False, pid)
    if not h: return None
    try:
        t = [wintypes.FILETIME() for _ in range(4)]; m = Memory(); m.cb = ctypes.sizeof(m)
        if not k32.GetProcessTimes(wintypes.HANDLE(h), *[ctypes.byref(x) for x in t]) or not psapi.GetProcessMemoryInfo(wintypes.HANDLE(h), ctypes.byref(m), m.cb): return None
        c = ctypes.c_ulonglong()
        if not k32.QueryProcessCycleTime(wintypes.HANDLE(h), ctypes.byref(c)): return None
        return c.value / CYCLES, m.private / 1048576
    finally: k32.CloseHandle(wintypes.HANDLE(h))
# (One PowerShell kept open: starting one takes a second.)
SHELL = r'''$ErrorActionPreference='SilentlyContinue'; while ($true) { $l=[Console]::In.ReadLine(); if ($null -eq $l) { break }
if ($l -eq 'tree') { Get-CimInstance Win32_Process | ForEach-Object { "$($_.ProcessId) $($_.ParentProcessId) $($_.Name)" }; 'END'; continue }
$ids=@{}; $l.Split(' ') | ForEach-Object { $ids[$_]=1 }; $m=0; $t=0
Get-CimInstance Win32_PerfRawData_GPUPerformanceCounters_GPUProcessMemory | ForEach-Object { if ($_.Name -match '^pid_(\d+)_' -and $ids[$Matches[1]]) { $m += $_.TotalCommitted } }
Get-CimInstance Win32_PerfRawData_GPUPerformanceCounters_GPUEngine | ForEach-Object { if ($_.Name -match '^pid_(\d+)_' -and $ids[$Matches[1]]) { $t += $_.RunningTime } }
"$m $t"; 'END' }'''
class Shell:
    def __init__(s): s.p = subprocess.Popen(['powershell', '-NoProfile', '-Command', SHELL], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, errors='replace'); s.lock = threading.Lock()
    def ask(s, q):
        with s.lock:
            s.p.stdin.write(q + '\n'); s.p.stdin.flush(); out = []
            while (l := s.p.stdout.readline()) and l.strip() != 'END': out.append(l.strip())
            return out
shell = Shell()
def under(root, only=None):
    rows = [l.split(' ', 2) for l in shell.ask('tree') if l.count(' ') >= 2]; kids = collections.defaultdict(list); name = {}
    for pid, parent, n in rows: kids[int(parent)].append(int(pid)); name[int(pid)] = n.lower()
    out, stack = [], [root]
    while stack: x = stack.pop(); out.append(x); stack += kids[x]
    return [p for p in out if only is None or name.get(p) == only]
def processor(pids): u = [x for x in map(used, pids) if x]; return sum(x[0] for x in u), sum(x[1] for x in u)
def sample(pids, first_graphics):
    cpu = lambda: processor(pids)
    def graphics(): a = (shell.ask(' '.join(map(str, pids))) or ['0 0'])[0].replace(',', '.').split(); return float(a[0]) / 1048576, float(a[1]) / 1e4
    if first_graphics: g = graphics(); c = cpu()
    else: c = cpu(); g = graphics()
    return {'cpu': c[0], 'ram': c[1], 'gmem': g[0], 'gpu': g[1]}

# ---- The page, from here, in one browser or the other. ----
def measure(start, only, log=None, isolated=True):
    done, marks, state = [], [], {}
    class H(http.server.SimpleHTTPRequestHandler):
        def __init__(s, *a): super().__init__(*a, directory=HERE)
        def end_headers(s):
            # (Edge's finer clock asks for them; in our browser they move the page to another process, whose trace is not read.)
            if isolated: s.send_header('Cross-Origin-Opener-Policy', 'same-origin'); s.send_header('Cross-Origin-Embedder-Policy', 'require-corp')
            s.send_header('Cache-Control', 'no-store'); super().end_headers()
        def say(s, text, kind='text/plain'): b = text.encode(); s.send_response(200); s.send_header('content-type', kind); s.send_header('content-length', str(len(b))); s.end_headers(); s.wfile.write(b)
        def do_POST(s): done.append(s.rfile.read(int(s.headers['content-length'])).decode()); s.say('ok')
        def do_GET(s):
            u = urlparse(s.path)
            if u.path == '/perf-data.js': return s.say("window.PERF_POST = '/done';", 'text/javascript')
            if u.path == '/mark':
                q = parse_qs(u.query); when = q['when'][0]
                if when == 'start': state['pids'] = state['pids'] if QUICK and 'pids' in state else under(state['root'], only); state['at'] = os.path.getsize(log) if log else 0; state['s'] = sample(state['pids'], True) if not QUICK or 'last' not in state else dict(state['last'], cpu=processor(state['pids'])[0]); return s.say('ok')
                e = state['last'] = sample(state['pids'], False); b = state['s']; lines = ''
                if log:
                    time.sleep(.1)
                    with open(log, 'rb') as f: f.seek(state['at']); lines = f.read().decode('utf-8', 'replace')
                marks.append({'name': unquote(q['name'][0]), 'cpu': e['cpu'] - b['cpu'], 'gpu': e['gpu'] - b['gpu'], 'ram': e['ram'], 'gmem': e['gmem'], 'log': lines}); return s.say('ok')
            super().do_GET()
        def log_message(s, *a): pass
    srv = http.server.ThreadingHTTPServer(('127.0.0.1', 0), H); threading.Thread(target=srv.serve_forever, daemon=True).start(); p, end = start(srv.server_port); state['root'] = p.pid; t = time.time()
    while not done and time.time() - t < 1200 and p.poll() is None: time.sleep(.3)
    end(); srv.shutdown(); return (json.loads(done[0]) if done else None), marks
def edge(parts):
    def start(port):
        d = tempfile.mkdtemp(prefix='edge-perf-'); p = subprocess.Popen([EDGE, *([] if WINDOW else ['--headless=new']), '--no-first-run', '--no-default-browser-check', '--disable-features=CalculateNativeWinOcclusion', '--window-position=0,0', '--window-size=1280,900', '--user-data-dir=' + d, f'http://127.0.0.1:{port}/index.html#perf={quote(parts)}'], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        def end(): subprocess.run(['taskkill', '/PID', str(p.pid), '/T', '/F'], capture_output=True); time.sleep(1); shutil.rmtree(d, ignore_errors=True)
        return p, end
    return measure(start, None)
def ours(name, parts, trace=False):
    def start(port):
        p = browser.start(f'http://127.0.0.1:{port}/index.html#perf={quote(parts)}', name, 'window.perf || null', 1200, more={'FROGLIGHT_TRACE_TIMES': '1'} if trace else None)
        return p, lambda: browser.wait(p, 120)
    return measure(start, 'froglight.exe', os.path.join(browser.OUT, name, 'err.log') if trace else None, False)
FRAME = re.compile(r'times: frame \d+ at ([\d.]+)s: waited ([\d.]+), input [\d.]+ \(\d+ events\), steps ([\d.]+), scripts ([\d.]+), view ([\d.]+), (?:draw ([\d.]+), present ([\d.]+)|not drawn) ms')
def steps(text):
    # What a frame drawn took in each of the engine's steps, its median: the page's process is the one of the most frames.
    by = collections.defaultdict(list)
    for l in text.splitlines():
        m = FRAME.search(l)
        if m and m[6]: by[l.split('times:')[0]].append([float(x) for x in m.groups()])
    rows = max(by.values(), key=len, default=[])
    return {n: round(median([r[i] for r in rows]), 2) for n, i in (('scripts', 3), ('view', 4), ('draw', 5), ('present', 6))} if len(rows) > 5 else {}

if __name__ == '__main__' and 'raw' not in sys.argv:
    raw = {'window': WINDOW, 'edge': [], 'here': [], 'waited': 0, 'when': time.strftime('%Y-%m-%d %H:%M')}
    for k in range(RUNS):
        for who, run in (('edge', lambda parts: edge(parts)), ('here', lambda parts: ours(f'perf-{k}', parts, 'draw' in parts))):
            for parts in ('style',) if who == 'edge' and (QUICK or k and not WINDOW) else ('style', 'draw'):
                quiet(); page, marks = run(parts + ' quick' if QUICK else parts)
                if page is None: print(who, parts, 'nothing came'); continue
                for m in marks: m['steps'] = steps(m.pop('log'))
                raw[who].append({'run': k, 'parts': parts, 'quick': QUICK, 'moved': True, 'page': page, 'marks': marks}); print(k, who, parts, 'ok', flush=True)
        raw['waited'] = waited; json.dump(raw, open(os.path.join(browser.OUT, 'perf.json'), 'w'))
    shell.p.stdin.close()
