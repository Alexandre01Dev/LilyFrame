# reference.py                       all of it: edge.js, edge-gen.js, edge-fam.js, edge-known.js, edge-written.js, edge-drawn.png, edge-names.js, edge-forms.js
# reference.py known|written|drawn|names|forms   that part alone, the others left as they are
# The page itself opened in Edge, without a window and with a profile of its own.
import json, re, subprocess, os, html, sys, tempfile, shutil, time
EDGE = r'C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe'
ici = os.path.dirname(os.path.abspath(__file__))
def edge(page, *how, temps='400000'):
    d = tempfile.mkdtemp(prefix='edge-controle-')
    try: return subprocess.run([EDGE, '--headless=new', '--disable-gpu', '--no-first-run', '--allow-file-access-from-files', '--hide-scrollbars', '--force-device-scale-factor=1', '--user-data-dir=' + d, '--virtual-time-budget=' + temps, *how, 'file:///' + ici.replace('\\', '/') + '/' + page], capture_output=True, timeout=900).stdout
    finally: shutil.rmtree(d, ignore_errors=True)
def ecrit(f, tete, nom, v): open(os.path.join(ici, f), 'w', encoding='utf-8').write('// ' + tete + '\nwindow.' + nom + ' = ' + json.dumps(v, ensure_ascii=False, separators=(',', ':')) + ';\n')
def dit(page, nom):
    t = html.unescape(edge(page, '--window-size=1280,860', '--dump-dom').decode('utf-8', 'replace')); m = re.search(nom + r'(\{.*\})FIN' + nom, t, re.S)
    if not m: raise SystemExit(page + ': Edge said nothing')
    return json.loads(m[1])
def dit_tout_seul(page):
    # (With transitions that run: in real time, the page says itself what it read, to a server of this folder.)
    import functools, http.server, threading
    dits = []
    class Site(http.server.SimpleHTTPRequestHandler):
        def log_message(self, *a): pass
        def do_POST(self): dits.append(self.rfile.read(int(self.headers['Content-Length']))); self.send_response(204); self.end_headers()
    serveur = http.server.ThreadingHTTPServer(('127.0.0.1', 0), functools.partial(Site, directory=ici)); threading.Thread(target=serveur.serve_forever, daemon=True).start()
    d = tempfile.mkdtemp(prefix='edge-controle-'); p = subprocess.Popen([EDGE, '--headless=new', '--disable-gpu', '--no-first-run', '--window-size=1280,860', '--user-data-dir=' + d, f'http://127.0.0.1:{serveur.server_port}/{page}'], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    for _ in range(1200):
        if dits: break
        time.sleep(.1)
    subprocess.run(['taskkill', '/PID', str(p.pid), '/T', '/F'], capture_output=True); serveur.shutdown(); time.sleep(.5); shutil.rmtree(d, ignore_errors=True)
    if not dits: raise SystemExit(page + ': Edge said nothing')
    return json.loads(dits[0])
def known():
    k = dit_tout_seul('index.html#texte-known'); a = dit_tout_seul('leaves.html?say'); k['cas'] += ['Between two documents|' + c for c, _ in a]; k['valeurs'] += [v for _, v in a]
    ecrit('edge-known.js', k['agent'], 'EDGE_KNOWN', k); print('known :', len(k['cas']), 'cas, dont', sum(v.startswith('error') for v in k['valeurs']), 'erreurs')
def written():
    k = dit('index.html#texte-written', 'ECRITS'); ecrit('edge-written.js', k['agent'], 'EDGE_WRITTEN', k); print('written :', len(k['props']), 'proprietes,', k['cas'], 'cas')
DRAWN = [4080, 960, 4440] # How high each part of drawn.html is: six cells of 120 pixels in a row.
def drawn():
    for part, tall in enumerate(DRAWN):
        p = os.path.join(ici, f'edge-drawn{f"-{part}" if part else ""}.png'); edge(f'drawn.html#{part}', f'--window-size=960,{tall}', '--screenshot=' + p, temps='3000'); print('drawn :', os.path.getsize(p) // 1024, 'Ko')
def names():
    k = dit_tout_seul('names.html?say'); ecrit('edge-names.js', k['agent'], 'EDGE_NAMES', k); print('names :', sum(k['known'].values()), 'connus sur', len(k['known']))
def forms():
    k = dit_tout_seul('forms.html?say'); ecrit('edge-forms.js', k['agent'], 'EDGE_FORMS', k); print('forms :', len(k['cases']), 'cas, dont', sum(v.startswith('error') for _, v in k['cases']), 'erreurs')
for part in sys.argv[1:]: {'known': known, 'written': written, 'drawn': drawn, 'names': names, 'forms': forms}[part]()
if len(sys.argv) > 1: sys.exit()
known(); written(); drawn(); names(); forms()
for f in ('edge.js', 'edge-gen.js', 'edge-fam.js'):
    if os.path.exists(os.path.join(ici, f)): os.remove(os.path.join(ici, f))
t = html.unescape(edge('index.html#texte', '--window-size=1280,860', '--dump-dom').decode('utf-8', 'replace')); m = re.search(r'RESULTAT(\{.*\})FINIGENERE', t, re.S)
j = json.loads(m[1]); v = j['resultat']
ecrit('edge.js', j['agent'], 'EDGE', v)
print(j['agent'].split(' ')[-1], len(v), 'cases ;', sum(x[0] for x in v.values()), 'acceptees par Edge')
non = {}
for k, x in v.items():
    if not x[0]: g, p, f = k.split('|', 2); non.setdefault((g, p), []).append(f)
for (g, p), f in non.items(): print('  non', g, '|', p, '|', ', '.join(f) if len(f) < 28 else 'aucune facon')
g = json.loads(re.search(r'FINIGENERE(\{.*\})FINGEN', t, re.S)[1])
ecrit('edge-gen.js', g['agent'], 'EDGE_GEN', g)
print('generateur :', len(g['props']), 'proprietes,', g['couples'], 'cas, dont', g['pris'], 'acceptes par Edge ;', len(g['textes']), 'textes,', os.path.getsize(os.path.join(ici, 'edge-gen.js')) // 1024, 'Ko')
f = json.loads(re.search(r'FINGENFAMILLES(\{.*\})FINFAM', t, re.S)[1])
ecrit('edge-fam.js', f['agent'], 'EDGE_FAM', f)
print('familles :', len(f['cas']), 'cas,', len(set(f['cas'])), 'noms')
if g['sans']: print('  sans valeur calculee :', ', '.join(g['sans']))
