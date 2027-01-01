#!/usr/bin/env python3
"""Does a page that goes on changing what it shows hold more and more? Fifteen pages, each changing one kind of picture at each
frame, are run one after the other and what the program holds is read each tenth of a second.

  grow.py --froglight <program> [--engine <library>] [--bridge <library>]     in a window of FrogLight that nobody sees
  grow.py --embed <folder of the lilyframe_embed library>                     in a small application that embeds LilyFrame
  grow.py ... --pages large-drawing,elements --seconds 30 --json <file>       fewer pages, longer, the figures kept

Each has an end (`bounds.json`): the most it may hold, and how much it may still gain in the second half. The program ends with 1
when a page passes its end, and 2 when a page could not be run. Python's own library is all it needs; a C compiler for --embed."""
import argparse, ctypes, json, os, pathlib, platform, shutil, signal, subprocess, sys, tempfile, time

HERE = pathlib.Path(__file__).resolve().parent
SYSTEM = platform.system()
RUNAWAY = 2500  # MB: a page that holds so much is ended at once


def reader():
    """What gives a process's own memory, in MB, as its system counts it (compressed and swapped pages too), from its number."""
    if SYSTEM == 'Darwin':
        lib = ctypes.CDLL('/usr/lib/libproc.dylib')

        def held(pid):
            said = (ctypes.c_uint64 * 64)()  # rusage_info_v4: ri_phys_footprint is the ninth number after its 16 bytes of name
            return None if lib.proc_pid_rusage(pid, 4, said) else said[9] / 1048576
    elif SYSTEM == 'Windows':
        kernel, psapi = ctypes.WinDLL('kernel32'), ctypes.WinDLL('psapi')
        kernel.OpenProcess.restype = ctypes.c_void_p

        class Counters(ctypes.Structure):
            _fields_ = [('cb', ctypes.c_uint32), ('faults', ctypes.c_uint32)] + [(n, ctypes.c_size_t) for n in (
                'peak_set', 'set', 'peak_paged', 'paged', 'peak_nonpaged', 'nonpaged', 'pagefile', 'peak_pagefile', 'private')]

        def held(pid):
            process = ctypes.c_void_p(kernel.OpenProcess(0x0410, False, pid))
            if not process:
                return None
            c = Counters(cb=ctypes.sizeof(Counters))
            good = psapi.GetProcessMemoryInfo(process, ctypes.byref(c), c.cb)
            kernel.CloseHandle(process)
            return c.private / 1048576 if good else None
    else:
        def held(pid):
            try:
                lines = pathlib.Path(f'/proc/{pid}/smaps_rollup').read_text().splitlines()
            except OSError:
                return None
            return sum(int(l.split()[1]) for l in lines if l.startswith(('Private_Dirty:', 'Swap:'))) / 1024
    return held


def froglight(args, page):
    env = dict(os.environ, FROG_WINDOW_HIDDEN_ON_CREATE='1', FROGLIGHT_OCCLUDED='0')
    if args.engine:
        env['FROG_ENGINE'] = args.engine
    if args.bridge:
        env['FROG_JSBRIDGE'] = args.bridge
    return [args.froglight, '--site', str(HERE / 'pages'), '--page', page + '.html', '--app', '--size', '1280x800'], env


def embedded(args, page):
    return [args.program, str(HERE / 'pages' / (page + '.html')), str(args.seconds + 5)], dict(os.environ)


def build(folder, out):
    """embed.c, with the library of `folder`."""
    include = HERE.parents[1] / 'native' / 'lilyframe-embed' / 'include'
    compiler = os.environ.get('CC') or shutil.which('cc') or shutil.which('clang') or shutil.which('gcc')
    if not compiler:
        sys.exit('grow.py --embed needs a C compiler: none on the PATH, and CC names none')
    program = pathlib.Path(out) / ('embed.exe' if SYSTEM == 'Windows' else 'embed')
    paths = [] if SYSTEM == 'Windows' else [f'-Wl,-rpath,{folder}']
    subprocess.run([compiler, '-std=c11', '-O2', '-I', str(include), str(HERE / 'embed.c'), '-L', folder, '-llilyframe_embed', *paths, '-o', str(program)], check=True)
    if SYSTEM == 'Windows':
        os.environ['PATH'] = folder + os.pathsep + os.environ['PATH']
    return str(program)


def run(command, env, seconds, held, log):
    """The page for `seconds`: what it held, as (second, MB)."""
    kind = dict(creationflags=subprocess.CREATE_NEW_PROCESS_GROUP) if SYSTEM == 'Windows' else dict(start_new_session=True)
    began, program, seen = time.time(), subprocess.Popen(command, env=env, stdout=log, stderr=subprocess.STDOUT, stdin=subprocess.DEVNULL, **kind), []
    try:
        while (at := time.time() - began) < seconds and program.poll() is None:
            mb = held(program.pid)
            if mb:
                seen.append((at, mb))
                if mb > RUNAWAY:
                    break
            time.sleep(.1)
    finally:
        if program.poll() is None:
            program.terminate() if SYSTEM == 'Windows' else os.killpg(program.pid, signal.SIGTERM)
            try:
                program.wait(3)
            except subprocess.TimeoutExpired:
                program.kill()
                program.wait()
    return seen


def main():
    args = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    args.add_argument('--froglight'), args.add_argument('--engine'), args.add_argument('--bridge'), args.add_argument('--embed')
    args.add_argument('--pages', default=''), args.add_argument('--seconds', type=int, default=13), args.add_argument('--json')
    args = args.parse_args()
    if bool(args.froglight) == bool(args.embed):
        sys.exit('say which: --froglight <program> or --embed <folder of the library>')
    name = 'froglight' if args.froglight else 'embed'
    bounds, held = json.loads((HERE / 'bounds.json').read_text()), reader()
    pages = args.pages.split(',') if args.pages else list(bounds)
    unknown = [p for p in pages if p not in bounds]
    if unknown:
        sys.exit(f'no such page: {", ".join(unknown)}; there are {", ".join(bounds)}')
    passed, unread, kept = [], [], {}
    with tempfile.TemporaryDirectory() as out:
        if args.embed:
            args.program = build(os.path.abspath(args.embed), out)
        print(f'{"":20} {"most":>6} {"may":>5}   {"gains":>6} {"may":>4}   MB, {args.seconds} s a page, in {name}')
        for page in pages:
            command, env = (froglight if args.froglight else embedded)(args, page)
            with open(pathlib.Path(out) / 'log', 'w+', errors='replace') as log:
                seen = run(command, env, args.seconds, held, log)
                log.seek(0)
                said = log.read()
            if len(seen) < 20 and not (seen and seen[-1][1] > RUNAWAY):
                unread.append(page)
                print(f'{page:20} could not be run: {said.strip()[-300:]}', flush=True)
                continue
            # (The first second is the program's own start; what it gains is from the middle of the run to its end, the least of a second each.)
            most, half, end = max(mb for at, mb in seen if at > 1), seen[-1][0] / 2, seen[-1][0]
            least = lambda a, b: min((mb for at, mb in seen if a <= at <= b), default=0)
            gains = least(end - 1, end) - least(half, half + 1)
            may, may_gain = bounds[page][name]
            over = most > may or gains > may_gain
            passed += [page] if over else []
            kept[page] = dict(most=round(most), gains=round(gains), seen=[(round(a, 1), round(m, 1)) for a, m in seen])
            print(f'{page:20} {most:6.0f} {may:5}   {gains:6.0f} {may_gain:4}   {"PASSES ITS END" if over else "good"}', flush=True)
    if args.json:
        pathlib.Path(args.json).write_text(json.dumps(kept))
    if passed:
        print(f'{len(passed)} of {len(pages)} hold too much: {", ".join(passed)}')
    sys.exit(2 if unread else 1 if passed else 0)


if __name__ == '__main__':
    main()
