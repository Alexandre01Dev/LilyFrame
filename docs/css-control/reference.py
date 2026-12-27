# Refait edge.js, edge-gen.js et edge-fam.js, la reference : la meme page passee dans Edge, sans fenetre et avec un profil a part.
import json, re, subprocess, os, html, tempfile, shutil
ici = os.path.dirname(os.path.abspath(__file__))
for f in ('edge.js', 'edge-gen.js', 'edge-fam.js'):
    if os.path.exists(os.path.join(ici, f)): os.remove(os.path.join(ici, f))
d = tempfile.mkdtemp(prefix='edge-controle-')
r = subprocess.run([r'C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe', '--headless=new', '--disable-gpu', '--no-first-run', '--allow-file-access-from-files', '--window-size=1280,860', '--user-data-dir=' + d, '--virtual-time-budget=400000', '--dump-dom', 'file:///' + ici.replace('\\', '/') + '/index.html#texte'], capture_output=True, timeout=600)
shutil.rmtree(d, ignore_errors=True)
t = html.unescape(r.stdout.decode('utf-8', 'replace')); m = re.search(r'RESULTAT(\{.*\})FINIGENERE', t, re.S)
ecrit = lambda f, tete, nom, v: open(os.path.join(ici, f), 'w', encoding='utf-8').write('// ' + tete + '\nwindow.' + nom + ' = ' + json.dumps(v, ensure_ascii=False, separators=(',', ':')) + ';\n')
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
