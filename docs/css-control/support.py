"""Everything of CSS that MDN knows, in our engine beside Chrome, Safari and Firefox: css-support.md.

    python support.py <data.json> [folder of a build] [where the page is written]

`data.json` is that of the npm package @mdn/browser-compat-data (CC0): what Chrome, Safari and Firefox have comes from it. Our
engine and Edge are asked themselves (support.html, some 4,000 questions made by support-questions.cjs); Edge only to know which
questions are good ones: where it answers otherwise than MDN says of it, the question proves nothing and is not counted.
Edge's answers and ours are kept in CSS_CONTROL_OUT/support."""
import functools, http.server, json, os, shutil, subprocess, sys, tempfile, threading, time
import ours
HERE = os.path.dirname(os.path.abspath(__file__)); FOLDER = os.path.join(ours.OUT, 'support')
EDGE = r'C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe'
def edge():
    said = []
    class Site(http.server.SimpleHTTPRequestHandler):
        def log_message(self, *a): pass
        def do_POST(self): said.append(self.rfile.read(int(self.headers['Content-Length']))); self.send_response(204); self.end_headers()
    server = http.server.ThreadingHTTPServer(('127.0.0.1', 0), functools.partial(Site, directory=HERE)); threading.Thread(target=server.serve_forever, daemon=True).start()
    profile = tempfile.mkdtemp(prefix='edge-support-')
    process = subprocess.Popen([EDGE, '--headless=new', '--disable-gpu', '--no-first-run', '--user-data-dir=' + profile, f'http://127.0.0.1:{server.server_port}/support.html#say'], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    for _ in range(600):
        if said: break
        time.sleep(.1)
    subprocess.run(['taskkill', '/PID', str(process.pid), '/T', '/F'], capture_output=True); server.shutdown(); time.sleep(.5); shutil.rmtree(profile, ignore_errors=True)
    if not said: raise SystemExit('Edge said nothing')
    return json.loads(said[0])
def here(build):
    address, end = ours.site()
    try: process = ours.start(address.replace('index.html', 'support.html'), 'support-run', 'window.support || null', 60, build); ours.wait(process, 90)
    finally: end()
    file = os.path.join(ours.OUT, 'support-run', 'result.json')
    if not os.path.exists(file): raise SystemExit(f'our engine said nothing (see {os.path.dirname(file)})')
    return json.load(open(file, encoding='utf-8'))
if __name__ == '__main__':
    if len(sys.argv) < 2: raise SystemExit(__doc__)
    data, build, to = sys.argv[1], sys.argv[2] if len(sys.argv) > 2 else None, sys.argv[3] if len(sys.argv) > 3 else os.path.join(HERE, 'css-support.md')
    os.makedirs(FOLDER, exist_ok=True)
    subprocess.run(['node', os.path.join(HERE, 'support-questions.cjs'), data], check=True)
    for name, answers in (('edge', edge), ('here', lambda: here(build))):
        said = answers(); json.dump(said, open(os.path.join(FOLDER, name + '.json'), 'w', encoding='utf-8'))
        print(name, said['answers'].count('1'), 'yes', said['answers'].count('0'), 'no', said['answers'].count('?'), 'failed', flush=True)
    subprocess.run(['node', os.path.join(HERE, 'support-page.cjs'), data, os.path.join(FOLDER, 'edge.json'), os.path.join(FOLDER, 'here.json'), to], check=True)
