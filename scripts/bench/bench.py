"""FrogLight measured on Windows: how soon a page is on the screen, what an animation or a script costs, whether two builds
draw the same, and all of it beside Edge. How to use it, and how to read it: docs/bench.md.

    py scripts/bench/bench.py start     BUILD... [--runs 9] [--edge]
    py scripts/bench/bench.py compile   BUILD... [--runs 5] [--page PAGE]
    py scripts/bench/bench.py animate   BUILD... [--runs 9] [--seconds 5] [--page PAGE]
    py scripts/bench/bench.py scripts   BUILD... [--runs 5] [--page PAGE...]
    py scripts/bench/bench.py pictures  BUILD BUILD [--page PAGE...]
    py scripts/bench/bench.py edge      BUILD... [--runs 3] [--seconds 8] [--page PAGE]

BUILD is a folder with froglight.exe (and Engine.dll, lilyframe_jsbridge.dll where they are not found beside it).
Python 3 alone, no package. Builds take turns, so what the machine does meanwhile weighs on each alike."""
import argparse
import ctypes as C
import ctypes.wintypes as W
import os
import re
import shutil
import statistics as st
import struct
import subprocess
import sys
import tempfile
import time

HERE = os.path.dirname(os.path.abspath(__file__))
PAGES = os.path.join(HERE, "pages")
SIZE = "1280x776"
MARK = 0x13 | 0xC7 << 8 | 0xA5 << 16  # the band of pages/start, #13c7a5, as GetPixel says a colour
PICTURES = ["layers", "blurs", "masks", "turned", "clips"]
# (Asked and not waited for, SWP_ASYNCWINDOWPOS: a window at work answers late, and is on the screen all the same.)
TOPMOST, NO_SIZE_MOVE_ACTIVATE = -1, 0x4013

if sys.platform != "win32":
    sys.exit("bench.py measures Windows builds: see docs/browser-benchmarks.md for macOS")
user, gdi, kernel, psapi = C.WinDLL("user32"), C.WinDLL("gdi32"), C.WinDLL("kernel32"), C.WinDLL("psapi")
user.SetProcessDPIAware()
user.GetDC.restype = C.c_void_p
gdi.GetPixel.argtypes, gdi.GetPixel.restype = [C.c_void_p, C.c_int, C.c_int], C.c_uint
user.GetWindowThreadProcessId.argtypes = [C.c_void_p, C.POINTER(W.DWORD)]
user.IsWindowVisible.argtypes = [C.c_void_p]
user.GetWindowRect.argtypes = [C.c_void_p, C.POINTER(W.RECT)]
user.GetWindowTextW.argtypes = [C.c_void_p, C.c_wchar_p, C.c_int]
user.SetWindowPos.argtypes = [C.c_void_p, C.c_void_p] + [C.c_int] * 4 + [C.c_uint]
kernel.OpenProcess.restype = W.HANDLE
Each = C.WINFUNCTYPE(W.BOOL, C.c_void_p, C.c_void_p)


class Memory(C.Structure):
    """PROCESS_MEMORY_COUNTERS_EX2."""

    _fields_ = [("cb", W.DWORD), ("faults", W.DWORD)]
    _fields_ += [(n, C.c_size_t) for n in ("peak", "ws", "a", "b", "c", "d", "page", "peak_page", "private", "private_ws")]
    _fields_ += [("shared", C.c_uint64)]


# ---- What is run.


def environment(build, **more):
    env = dict(os.environ, **more)
    for name, file in (("FROG_ENGINE", "Engine.dll"), ("FROG_JSBRIDGE", "lilyframe_jsbridge.dll")):
        if os.path.exists(os.path.join(build, file)):
            env[name] = os.path.join(build, file)
    return env


def page_of(name):
    """A page by its name in pages/, by its folder, by its file, or a bundle: its folder and its file."""
    path = name if os.path.exists(name) else os.path.join(PAGES, name)
    if name == "heavy":
        path = heavy()
    if os.path.isdir(path):
        path = os.path.join(path, "index.html")
    if not os.path.exists(path):
        path += ".html"
    if not os.path.exists(path):
        sys.exit(f"no page {name}: a name of {PAGES}, a folder, an .html or an .lfb")
    return os.path.split(os.path.abspath(path))


def shown(page):
    folder, file = page
    return [os.path.join(folder, file)] if file.endswith(".lfb") else ["--site", folder, "--page", file]


def frog(build, page, seconds, *options, **env):
    """The page for so many seconds: what the program said, and the processor's time it took, in ms."""
    command = [os.path.join(build, "froglight.exe"), *shown(page), "--size", SIZE, "--exit-after", str(seconds), *options]
    p = subprocess.Popen(command, env=environment(build, **env), stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
    said = p.communicate()[0].decode("utf-8", "replace")
    return said, spent(int(p._handle))


class Listened:
    """The page shown, its console kept: `heard` reads it while the page goes on, `close` ends it."""

    def __init__(self, build, page, seconds):
        self.path = os.path.join(tempfile.mkdtemp(prefix="froglight-bench-"), "console.txt")
        command = [os.path.join(build, "froglight.exe"), *shown(page), "--size", SIZE, "--exit-after", str(seconds)]
        with open(self.path, "wb") as console:
            self.program = subprocess.Popen(command, env=environment(build), stdout=console, stderr=console)

    def heard(self):
        with open(self.path, encoding="utf-8", errors="replace") as f:
            return f.read()

    def close(self):
        self.program.terminate()
        self.program.wait()
        shutil.rmtree(os.path.dirname(self.path), ignore_errors=True)


def spent(handle):
    t = [W.FILETIME() for _ in range(4)]
    kernel.GetProcessTimes(W.HANDLE(handle), *[C.byref(x) for x in t])
    return sum((f.dwHighDateTime << 32 | f.dwLowDateTime) / 1e4 for f in t[2:])


def turns(builds, runs, one, warm=True):
    """`one` of each build, in turn, the other way round every other time; the first turn only fills the caches."""
    found = {b: [] for b in builds}
    for i in range(runs + warm):
        for b in builds if i % 2 == 0 else builds[::-1]:
            value = one(b)
            if i or not warm:
                found[b].append(value)
    return found


def name_of(build):
    return os.path.basename(os.path.normpath(build))


def table(rows, heads):
    rows = [heads] + [[r if isinstance(r, str) else f"{r:.1f}" if abs(r) < 100 else f"{r:.0f}" for r in row] for row in rows]
    wide = [max(len(r[k]) for r in rows) for k in range(len(heads))]
    for r in rows:
        print("  ".join(c.ljust(w) if k == 0 else c.rjust(w) for k, (c, w) in enumerate(zip(r, wide))).rstrip(), flush=True)


def heavy():
    """A long page, the same each time: 2,000 rules and 12,000 elements, some 700 KB, with `start`'s band. Made here, not kept in
    the repository."""
    folder = os.path.join(tempfile.gettempdir(), "froglight-bench-heavy")
    os.makedirs(folder, exist_ok=True)
    words = "page list colour site menu border title link image column text shadow".split()
    rules = "".join(f".c{i}{{padding:{i % 9}px;margin:{i % 5}px;color:#{i % 16:x}{i % 7}{i % 13:x};border:{i % 3}px solid #{i % 11:x}0{i % 9}}}.g{i % 40} .c{i}:hover{{opacity:.{i % 9 + 1}}}" for i in range(1000))
    text = lambda i, n: " ".join(words[(i * 7 + k * k) % 12] for k in range(n))
    boxes = "".join(f'<div class="c{i % 1000}"><p>{text(i, 14)}</p><p><a href="#">{text(i + 3, 2)}</a> {text(i + 5, 8)}</p></div>' for i in range(3000))
    with open(os.path.join(folder, "index.html"), "w", encoding="utf-8", newline="\n") as f:
        f.write(f"<!doctype html><meta charset=utf-8><title>heavy</title><style>{rules}.g{{display:grid;grid-template-columns:repeat(3,1fr);gap:4px}}</style><body><div style='position:fixed;left:0;right:0;top:45%;height:80px;background:#13c7a5;z-index:1'></div><div class=g>{boxes}</div>")
    return folder


# ---- Windows and processes.


def window_of(pid):
    found = []

    def one(h, _):
        owner = W.DWORD()
        user.GetWindowThreadProcessId(h, C.byref(owner))
        if owner.value == pid and user.IsWindowVisible(h):
            r = W.RECT()
            user.GetWindowRect(h, C.byref(r))
            if r.right - r.left > 600:
                found.append((h, r))
        return True

    user.EnumWindows(Each(one), None)
    return found[0] if found else None


def title_of(pid):
    window = window_of(pid)
    text = C.create_unicode_buffer(300)
    if window:
        user.GetWindowTextW(window[0], text, 300)
    return text.value


def seen(command, env):
    """Starts the program and looks at the screen: the ms until the page's band is there (None: never in 6 s)."""
    dc = C.c_void_p(user.GetDC(None))
    start = time.perf_counter()
    p = subprocess.Popen(command, env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    found = None
    while found is None and time.perf_counter() - start < 6:
        window = window_of(p.pid)
        if window:
            h, r = window
            user.SetWindowPos(C.c_void_p(h), C.c_void_p(TOPMOST), 0, 0, 0, 0, NO_SIZE_MOVE_ACTIVATE)
            middle = (r.top + r.bottom) // 2
            if any(gdi.GetPixel(dc, (r.left + r.right) // 2, y) == MARK for y in (middle, middle + 20)):
                found = (time.perf_counter() - start) * 1000
        time.sleep(0.002)
    user.ReleaseDC(None, dc)
    return p, found


def powershell(command):
    return subprocess.run(["powershell", "-NoProfile", "-Command", command], capture_output=True, text=True).stdout


# Covered by another window, Edge draws nothing, and its figures are those of a page asleep.
AWAKE = ["--disable-features=CalculateNativeWinOcclusion", "--disable-backgrounding-occluded-windows", "--disable-renderer-backgrounding"]


class Edge:
    """A window of Edge on one page, with a profile of its own, thrown away after; never the user's."""

    def __init__(self, page):
        self.profile = tempfile.mkdtemp(prefix="froglight-bench-edge-")
        address = "file:///" + os.path.join(*page).replace("\\", "/")
        across, down = SIZE.split("x")
        self.command = [edge_exe(), f"--user-data-dir={self.profile}", "--no-first-run", "--no-default-browser-check", "--disable-extensions", *AWAKE, "--window-position=60,60", f"--window-size={int(across) + 16},{int(down) + 39}", f"--app={address}"]

    def pids(self):
        mark = os.path.basename(self.profile)
        return [int(x) for x in powershell(f"Get-CimInstance Win32_Process -Filter \"Name='msedge.exe'\" | Where-Object {{ $_.CommandLine -like '*{mark}*' }} | ForEach-Object {{ $_.ProcessId }}").split()]

    def close(self):
        for pid in self.pids():
            subprocess.run(["taskkill", "/PID", str(pid), "/F"], capture_output=True)
        time.sleep(0.8)
        shutil.rmtree(self.profile, ignore_errors=True)


def edge_exe():
    for root in (os.environ.get("ProgramFiles(x86)"), os.environ.get("ProgramFiles")):
        path = os.path.join(root or "", "Microsoft", "Edge", "Application", "msedge.exe")
        if os.path.exists(path):
            return path
    sys.exit("Edge is not where Windows puts it")


def held(pids):
    """Memory reserved and in RAM (the Task Manager's), in MB, and the processor's time in ms, of these processes together."""
    total = [0.0, 0.0, 0.0]
    for pid in pids:
        h = kernel.OpenProcess(0x1000, False, pid)
        if h:
            m = Memory(cb=C.sizeof(Memory))
            psapi.GetProcessMemoryInfo(W.HANDLE(h), C.byref(m), m.cb)
            total = [total[0] + m.private / 2**20, total[1] + m.private_ws / 2**20, total[2] + spent(h)]
            kernel.CloseHandle(W.HANDLE(h))
    return total


def graphics(pids, seconds):
    """Started now, read later: the share of the graphics card these processes take, in %, over so many seconds."""
    script = f"""$l = {",".join(map(str, pids))}; $end = (Get-Date).AddSeconds({seconds}); $s = 0.0; $n = 0
while ((Get-Date) -lt $end) {{ foreach ($e in Get-CimInstance Win32_PerfFormattedData_GPUPerformanceCounters_GPUEngine -Filter 'UtilizationPercentage > 0') {{
if ($e.Name -match '^pid_(\\d+)_' -and $l -contains $Matches[1]) {{ $s += $e.UtilizationPercentage }} }}; $n++; Start-Sleep -Milliseconds 150 }}
($s / [Math]::Max(1, $n)).ToString([Globalization.CultureInfo]::InvariantCulture)"""
    return subprocess.Popen(["powershell", "-NoProfile", "-Command", script], stdout=subprocess.PIPE, text=True)


# ---- The measures.


def start(o):
    """From the program's launch to its page on the screen."""
    page = page_of(o.page or "start")
    folder = tempfile.mkdtemp(prefix="froglight-bench-")
    rows = []

    def one(build, what):
        p, ms = seen([os.path.join(build, "froglight.exe"), *shown(what), "--size", SIZE, "--exit-after", "1"], environment(build))
        p.wait()
        time.sleep(0.4)
        return ms

    def add(name, values):
        seen_ones = [v for v in values if v is not None]
        rows.append([name, st.median(seen_ones), min(seen_ones), max(seen_ones), f"{len(seen_ones)}/{len(values)}"] if seen_ones else [name, "never", "", "", f"0/{len(values)}"])

    kinds = [("folder", lambda b: page)]
    if not page[1].endswith(".lfb"):
        bundles = {}
        for k, b in enumerate(o.builds):
            made = os.path.join(folder, f"{k}.lfb")
            subprocess.run([os.path.join(b, "froglight.exe"), "--site", page[0], "--page", page[1], "--build", made], env=environment(b), capture_output=True)
            bundles[b] = (folder, f"{k}.lfb")
        if all(os.path.exists(os.path.join(*made)) for made in bundles.values()):
            kinds.append((".lfb", bundles.get))
    for kind, of in kinds:
        for b, values in turns(o.builds, o.runs or 9, lambda b: one(b, of(b))).items():
            add(f"{name_of(b)}, {kind}", values)
    if o.edge:
        values = []
        for i in range((o.runs or 9) + 1):
            edge = Edge(page)
            values.append(seen(edge.command, None)[1])
            edge.close()
        add("Edge", values[1:])
    table(rows, ["on the screen, ms", "median", "best", "worst", "seen"])
    shutil.rmtree(folder, ignore_errors=True)


def compile_(o):
    """A page compiled as it opens, and its first picture."""
    page = page_of(o.page or "heavy")

    def one(build):
        said, cpu = frog(build, page, 3, FROGLIGHT_TRACE_TIMES="1")
        compiled, view = re.search(r"compiled in the process in ([\d.]+) ms", said), re.search(r"view ([\d.]+)", said)
        return [float(m[1]) if m else float("nan") for m in (compiled, view)] + [cpu]

    rows = [[name_of(b)] + [st.median(v[k] for v in values) for k in range(3)] for b, values in turns(o.builds, o.runs or 5, one).items()]
    table(rows, ["ms", "compiled", "first picture", "processor in 3 s"])


def animate(o):
    """What a page that moves takes of the processor, and how many frames it shows."""
    page, seconds = page_of(o.page or "motion"), o.seconds or 5

    def one(build):
        said, cpu = frog(build, page, seconds)
        frames = re.search(r"exit: (\d+) frames presented", said)
        return int(frames[1]) if frames else 0, cpu

    rows = []
    for b, values in turns(o.builds, o.runs or 9, one).items():
        cpu = sorted(v[1] for v in values)
        rows.append([name_of(b), st.median(v[0] for v in values) / seconds, st.median(cpu), cpu[len(cpu) // 4], cpu[0], cpu[-1]])
    table(rows, [f"{seconds} s", "frames/s", "processor ms", "low quarter", "least", "most"])


def scripts(o):
    """What a page times itself, and says in the console: `BENCH name number | name number`."""
    for name in o.pages or ["styles", "pointer"]:
        page, names = page_of(name), []

        def one(build):
            shown_page, said, end = Listened(build, page, o.seconds or 60), None, time.time() + (o.seconds or 60)
            while not said and shown_page.program.poll() is None and time.time() < end:
                time.sleep(0.2)
                said = re.search(r"BENCH (.+)\n", shown_page.heard())
            shown_page.close()
            pairs = [x.rsplit(" ", 1) for x in said[1].split(" | ")] if said else []
            names.extend(n for n, _ in pairs if n not in names)
            return {n: float(v) for n, v in pairs}

        found = turns(o.builds, o.runs or 5, one)
        rows = [[n] + [st.median(v[n] for v in found[b] if n in v) if any(n in v for v in found[b]) else "-" for b in o.builds] for n in names]
        table(rows or [["nothing said"] + ["-"] * len(o.builds)], [f"{name}, us each"] + [name_of(b) for b in o.builds])
        print()


def read_bmp(path):
    with open(path, "rb") as f:
        d = f.read()
    at, (w, h), bits = struct.unpack_from("<I", d, 10)[0], struct.unpack_from("<ii", d, 18), struct.unpack_from("<H", d, 28)[0]
    row, size = (w * bits // 8 + 3) // 4 * 4, bits // 8
    return w, abs(h), size, [d[at + y * row : at + y * row + w * size] for y in range(abs(h))]


def pictures(o):
    """The same pages in two builds: the pixels that differ."""
    if len(o.builds) != 2:
        sys.exit("pictures compares two builds")
    folder, rows, same = tempfile.mkdtemp(prefix="froglight-bench-"), [], True
    for name in o.pages or PICTURES:
        shots = []
        for k, b in enumerate(o.builds):
            shot = os.path.join(folder, f"{os.path.basename(name)}-{k}.bmp")
            subprocess.run([os.path.join(b, "froglight.exe"), *shown(page_of(name)), "--size", SIZE, "--capture", shot, "--frames", "90"], env=environment(b), capture_output=True)
            shots.append(read_bmp(shot) if os.path.exists(shot) else None)
        if None in shots or shots[0][:3] != shots[1][:3]:
            rows.append([name, "no picture, or not of one size", "", ""])
            same = False
            continue
        (w, h, size, a), (*_, b) = shots
        differ = worst = 0
        for x, y in zip(a, b):
            if x != y:
                far = [max(abs(x[i + k] - y[i + k]) for k in range(3)) for i in range(0, w * size, size)]
                differ, worst = differ + sum(v > 0 for v in far), max(worst, max(far))
        rows.append([name, str(differ), str(worst), f"{100 * differ / (w * h):.2f} %"])
        same = same and not differ
    table(rows, ["page", "pixels otherwise", "worst, of 255", "share"])
    if same:
        shutil.rmtree(folder, ignore_errors=True)
    else:
        print(f"\nthe pictures are kept in {folder}")
        sys.exit(1)


def edge(o):
    """The same page here and in Edge: what each takes while it moves."""
    page, seconds, runs = page_of(o.page or "motion"), int(o.seconds or 8), o.runs or 3
    heads = ["", "frames/s", "processor %", "graphics %", "reserved MB", "in RAM MB", "processes"]

    def watched(pids, heard):
        time.sleep(3)
        of = pids()
        # (The page says how many frames it was asked for, and when, twice a second.)
        said = lambda: [float(x) for x in (re.findall(r"FRAMES (\d+) ([\d.]+)", heard()) or [()])[-1]]
        first, before, t, card = said(), held(of), time.perf_counter(), graphics(of, seconds - 1)
        time.sleep(seconds)
        after, last = held(of), said()
        passed = time.perf_counter() - t
        frames = (last[0] - first[0]) / (last[1] - first[1]) if len(first) == len(last) == 2 and last[1] > first[1] else float("nan")
        return [frames, (after[2] - before[2]) / passed / 10, float(card.communicate()[0].strip() or "nan"), after[0], after[1], float(len(of))]

    def ours(build):
        page_shown = Listened(build, page, seconds + 12)
        try:
            return watched(lambda: [page_shown.program.pid], page_shown.heard)
        finally:
            page_shown.close()

    def theirs(_):
        browser = Edge(page)
        p = subprocess.Popen(browser.command, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        try:
            return watched(browser.pids, lambda: title_of(p.pid))
        finally:
            browser.close()

    found = turns([*o.builds, "Edge"], runs, lambda b: theirs(b) if b == "Edge" else ours(b), warm=False)
    table([[name_of(b)] + [st.median(v[k] for v in values) for k in range(6)] for b, values in found.items()], heads)


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("measure", choices=["start", "compile", "animate", "scripts", "pictures", "edge"])
    p.add_argument("builds", nargs="+", metavar="BUILD")
    p.add_argument("--runs", type=int)
    p.add_argument("--seconds", type=float)
    p.add_argument("--page", action="append", dest="pages", metavar="PAGE", help="a name of pages/, `heavy`, a folder, an .html or an .lfb")
    p.add_argument("--edge", action="store_true", help="start: Edge too")
    o = p.parse_args()
    o.page = o.pages[0] if o.pages else None
    o.builds = [os.path.abspath(b) for b in o.builds]
    for b in o.builds:
        if not os.path.exists(os.path.join(b, "froglight.exe")):
            sys.exit(f"no froglight.exe in {b}")
    {"start": start, "compile": compile_, "animate": animate, "scripts": scripts, "pictures": pictures, "edge": edge}[o.measure](o)


if __name__ == "__main__":
    main()
