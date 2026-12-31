#!/usr/bin/env python3
"""Does what a stranger does with the published examples, and prints a table: to run before each public update.

    python3 scripts/try-public-examples.py                     a fresh copy of the public repository
    python3 scripts/try-public-examples.py --from . --keep     this checkout's last commit, before it is published
    python3 scripts/try-public-examples.py --only Data

A copy of its own, an empty home folder, the frog of get.froglet.run, and the commands each page gives. Nothing is installed, no window
is opened. What a missing tool (go, dotnet, node) keeps from running is told apart. Exit code 0 when nothing fails."""
import argparse
import hashlib
import os
from pathlib import Path
import platform
import re
import shutil
import subprocess
import sys
import tempfile

PUBLIC = 'https://github.com/Alexandre01Dev/LilyFrame.git'
# Folder, the tool it needs besides frog, then the commands of its page.
EXAMPLES = [
    ('examples/LilyServerDemo', 'node', ['bash build.sh dev', 'bash tests/check.sh']),
    ('examples/LilyDataDemo', 'go', ['bash build.sh', 'bash tests/check.sh --prebuilt']),
    ('examples/LilyAppDemo', '', ['frog install --allow-capability fs', 'frog run tools/lily.flet -- gen', 'frog build --target web src/demo.fletx -o OUT']),
    ('examples/LilyAppNative', '', ['frog install --allow-capability fs', 'frog check src/app.flet', 'frog run src/main.flet --entry main', 'python3 tools/parity.py']),
    ('examples/LilyRouterDemo', '', ['frog install', 'frog test ../../packages/lily.router', 'frog build --target web src -o OUT', 'frog build --lib src/demo.fletx --shared']),
    ('examples/FrogletPageLogic', '', ['frog build --lib site/logic.flet -o site/.lily/froglet', 'frog build --target web site -o OUT']),
    ('packages/lilyframe.graphic/examples/particles', '', ['frog build --target web main.flet -o OUT']),
    ('packages/lilyframe.willow/examples/frog', '', ['frog build --target web main.fletx -o OUT']),
    ('packages/lilyframe.willow/examples/gallery', '', ['frog build --target web main.fletx -o OUT']),
    ('examples/StaticHtmlPreview', 'dotnet', ['dotnet run -p:UseAppHost=false -- OUT']),
    ('examples/MossPreview', 'dotnet', ['dotnet run -p:UseAppHost=false -- OUT']),
    ('examples/NativePaintScene', 'dotnet', ['dotnet run -p:UseAppHost=false -- OUT/scene.json']),
]


def frog_of(channel, home):
    """The public frog for this machine, checked against its channel's SHA-256, in the empty home folder."""
    arch = {'arm64': 'arm64', 'aarch64': 'arm64'}.get(platform.machine(), 'x64')
    system = ('osx-' if sys.platform == 'darwin' else 'linux-') + arch
    get = ['curl', '--proto', '=https', '--fail', '--silent', '--show-error', '--location']
    revision, digest = subprocess.run([*get, f'{channel}/native-{system}.txt'], check=True, capture_output=True, text=True).stdout.split()
    there = Path.home() / '.frog/native'
    kept = [f for f in there.glob(revision + '-*') if (f / 'bin/frog').exists()] if there.is_dir() else []
    if kept:
        return kept[0] / 'bin', revision
    archive = home / 'frog.tar.gz'
    subprocess.run([*get, f'{channel}/frog-{revision}-{system}.tar.gz', '-o', archive], check=True)
    if hashlib.sha256(archive.read_bytes()).hexdigest() != digest:
        sys.exit('The archive of frog is not the one its channel names')
    (home / 'frog').mkdir()
    subprocess.run(['tar', '-xzf', archive, '-C', home / 'frog'], check=True)
    return home / 'frog/bin', revision


def main():
    ask = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ask.add_argument('--from', dest='source', default=PUBLIC, help='a repository, or a folder that is one')
    ask.add_argument('--only', default='', help='the names that hold this word')
    ask.add_argument('--keep', action='store_true', help='leave the copy there')
    said = ask.parse_args()
    work = Path(tempfile.mkdtemp(prefix='public-examples-'))
    home, copy = work / 'home', work / 'LilyFrame'
    home.mkdir()
    source = said.source if '://' in said.source else 'file://' + os.path.abspath(said.source)
    # (What the examples are made of, not the whole: 20 MB of some hundreds.)
    subprocess.run(['git', 'clone', '-q', '--depth', '1', '--filter=blob:none', '--sparse', source, str(copy)], check=True)
    subprocess.run(['git', 'sparse-checkout', 'set', 'examples', 'packages', 'scripts', 'src', 'LICENSES'], cwd=copy, check=True)
    frog, revision = frog_of('https://get.froglet.run', home)
    env = {'HOME': str(home), 'PATH': f'{frog}:{os.environ["PATH"]}', 'TMPDIR': str(work), 'LANG': 'en_US.UTF-8', 'DOTNET_CLI_TELEMETRY_OPTOUT': '1', 'DOTNET_NOLOGO': '1'}
    # (What was fetched once for these three is not fetched again; none of it is the example's.)
    env |= {k: os.environ[k] for k in ('GOPATH', 'GOCACHE', 'GOTOOLCHAIN', 'GOPROXY', 'NUGET_PACKAGES') if k in os.environ}
    commit = subprocess.run(['git', 'log', '-1', '--format=%h %s'], cwd=copy, capture_output=True, text=True).stdout.strip()
    print(f'{commit}\nfrog {revision[:9]}, {platform.platform()}\n')
    guides = []
    for package in sorted(p.name for p in (copy / 'packages').iterdir() if (p / 'docs/examples').is_dir()):
        manifests = ''.join((copy / 'packages' / package / f).read_text() for f in ('project.pad', 'docs/examples/project.pad'))
        allowed = ''.join(f' --allow-capability {c}' for c in sorted(set(re.findall(r'^\s*capabilit(?:y|ies) ([a-z-]+)', manifests, re.M))))
        files = sorted((f for f in (copy / 'packages' / package / 'docs/examples').glob('*.flet*')), key=lambda f: f.name, reverse=True)
        checks = [f'frog check --no-fix {"--role server " if f.read_text().startswith("role server") else ""}{f.name}' for f in files]
        guides.append((f'packages/{package}/docs/examples', '', ['frog install' + allowed, *checks]))
    failed = 0
    for folder, tool, commands in EXAMPLES + guides:
        name = folder.replace('/docs/examples', '').replace('/examples', '').split('/', 1)[1]
        if said.only.lower() not in name.lower():
            continue
        if tool and not shutil.which(tool):
            print(f'--    {name:32} not tried: no {tool} here')
            continue
        at = copy / folder
        if not at.is_dir():
            print(f'--    {name:32} not in this copy')
            continue
        if folder.endswith('/docs/examples'):
            # (As its setup page says: beside the packages.)
            at = shutil.copytree(at, copy / 'examples/guide', dirs_exist_ok=False)
        for command in commands:
            out = Path(tempfile.mkdtemp(dir=work))
            try:
                run = subprocess.run(command.replace('OUT', str(out)), shell=True, cwd=at, env=env, stdin=subprocess.DEVNULL, capture_output=True, text=True, errors='replace', timeout=600)
                code, text = run.returncode, run.stdout + run.stderr
            except subprocess.TimeoutExpired:
                code, text = 'no end after 10 minutes', ''
            if code:
                failed += 1
                lines = [line.strip()[:200] for line in text.splitlines() if line.strip()]
                print(f'FAILS {name:32} {command}   ({code})', *[line for line in lines if re.search('error|fail|refus|missing|→', line, re.I)][:3] or lines[-3:], sep='\n        ')
                break
        else:
            print(f'ok    {name}', flush=True)
        if folder.endswith('/docs/examples'):
            shutil.rmtree(at)
    if said.keep:
        print(f'\n{copy}')
    else:
        shutil.rmtree(work, ignore_errors=True)
    print(f'\n{failed} fail' if failed else '\nall that could be tried works')
    return 1 if failed else 0


if __name__ == '__main__':
    sys.exit(main())
