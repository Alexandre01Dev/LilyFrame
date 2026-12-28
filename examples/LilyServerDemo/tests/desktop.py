"""Small local launch checks on macOS, with a prebuilt desktop.sh all bundle. No concurrent traffic."""
import json
import os
import selectors
import statistics
import subprocess
import sys
import time
import urllib.parse
from http.client import HTTPConnection
from pathlib import Path

root = Path(sys.argv[1]).resolve() if len(sys.argv) > 1 else Path(__file__).resolve().parents[1] / "build"
server = root / "NotesServer"
app = root / "Notes.app/Contents/MacOS/Notes"
client = root / "NotesClient.app/Contents/MacOS/NotesClient"
local = root / "NotesLocal.app/Contents/MacOS/NotesLocal"
clock = time.perf_counter
env = dict(os.environ, LILY_EXPECT_TEXT="0 notes on this server")


def window(path, *args):
    start = clock()
    result = subprocess.run([path, "--check-window", *args], env=env, text=True, timeout=20,
                            stdout=subprocess.PIPE, stderr=subprocess.STDOUT, check=True)
    assert env["LILY_EXPECT_TEXT"] in result.stdout, result.stdout
    return (clock() - start) * 1000


def probe():
    start = clock()
    process = subprocess.Popen([server], stdout=subprocess.PIPE, text=True)
    try:
        with selectors.DefaultSelector() as selector:
            selector.register(process.stdout, selectors.EVENT_READ)
            assert selector.select(5), "NotesServer did not start"
        origin = process.stdout.readline().strip()
        url = urllib.parse.urlsplit(origin)
        assert url.hostname == "127.0.0.1" and url.port and process.poll() is None, origin
        http = HTTPConnection(url.hostname, url.port, timeout=3)
        http.request("GET", "/health")
        response = http.getresponse()
        assert response.status == 200 and json.loads(response.read()) == {"ok": True}
        ready = (clock() - start) * 1000
        http.close()
        rss = int(subprocess.check_output(["ps", "-o", "rss=", "-p", str(process.pid)]))
        return ready, rss, window(client, origin)
    finally:
        if process.poll() is None:
            process.terminate()
        process.wait(timeout=5)
        process.stdout.close()


for program in [server, client, app]:
    print(program.name, program.stat().st_size, "bytes")
trials = [probe() for _ in range(5)]
for title, values in zip(["first healthy response (ms)", "server RSS (KiB)", "split window check (ms)"], zip(*trials)):
    print(title, "median", round(statistics.median(values), 2), "samples", [round(v, 2) for v in values])
checks = [window(app) for _ in range(5)]
print("embedded window check (ms) median", round(statistics.median(checks), 2), "samples", [round(v, 2) for v in checks])
if local.exists():
    capture = Path.cwd() / "native-test.bmp"
    subprocess.run([local, "--click", "250,286", "--type-text", "Bonjour", "--wait", "120",
                    "--click", "605,286", "--wait", "180", "--capture", capture],
                   check=True, timeout=20, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    print("Inspect the saved note in", capture)
