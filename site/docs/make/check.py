# check.py: reads the pages again and says what does not hold. It opens no browser and runs no command.
import html.parser, json, pathlib, re, sys
import build
HERE = build.HERE; DOCS = HERE.parent; PAGES = sorted(p.stem for p in (HERE / 'pages').glob('*.html')); faults = 0
def say(what, wrong):
    global faults; faults += len(wrong); print(('ok    ' if not wrong else 'FAULT ') + what + ''.join(f'\n        {w}' for w in wrong[:12]))
article = lambda name, lang: re.search(rf'<article lang="{lang}">([\s\S]*?)</article>', (DOCS / f'ai/{name}.html').read_text(encoding='utf-8'))[1]
sources = {n: (HERE / f'pages/{n}.html').read_text(encoding='utf-8') for n in PAGES}

# ---- nobody has changed a page by hand since it was made
say('the pages are those that build.py makes', [n for n in PAGES if (DOCS / f'ai/{n}.html').read_text(encoding='utf-8') != build.build(n)])

# ---- the command at the head of a block is the one that gave the answer under it
wrong, blocks = [], 0
for n, t in sources.items():
    for command, kind, answer in re.findall(r'<pre class="run"><kbd>(.*?)</kbd>\n<<(run|part) (\S+?)(?: [^<>]*)?>></pre>', t):
        blocks += 1; ran = build.read(f'answers/{answer}.txt').split('\n')[0][2:]
        if ran != command: wrong.append(f'{n}: "{command}" but {answer} was "{ran}"')
    bare = re.findall(r'<pre class="run"><kbd>(.*?)</kbd>(?!\n<<)', t); wrong += [f'{n}: no recorded answer for "{c}"' for c in bare]
say(f'{blocks} commands of the pages are those of their recorded answers', wrong)

# ---- the page that the reader's browser runs is the one shown, and its last version is the first one with the corrections shown
wrong = [f'{l}-{which}.html' for l in ('en', 'fr') for which, state in (('first', 0), ('last', 2)) if (DOCS / f'ai/pizza/{l}-{which}.html').read_text(encoding='utf-8') != list(build.states(l))[state]]
say('the example runs as the page shows it, and its corrections lead from the first version to the last', wrong)

# ---- the instructions: each command was run as it is written, in both languages
wrong, n = [], 0
for lang in ('en', 'fr'):
    ran = {build.read(f'answers/agents-{lang}-{i}.txt').split('\n')[0][2:] for i in range(1, 5)}
    asked = {l.strip() for l in build.read(f'files/{lang}/AGENTS.md').split('\n') if re.match(r' {7}\S', l)}; n += len(asked)
    wrong += [f'{lang}: {c}' for c in asked ^ ran]
say(f'{n} commands of AGENTS.md were run as they are written', wrong)

# ---- the messages of the page "allow" are those of the nine runs
script = (DOCS / 'ai/rights.js').read_text(encoding='utf-8').replace("\\'", "'"); wrong = []
net = "the host did not grant the 'net' capability"; known = script.replace('${none}', net)
for f in ('none', 'read', 'write'):
    for w in ('none', 'site', 'machine'):
        for line in re.findall(r'TRY \["(\w+)","(.*)"\]', build.read(f'answers/grant-{f}-{w}.txt')):
            message = re.sub(r' ?\((?:lfjs|write).*', '', line[1].replace('\\"', '"')).rstrip('.')
            if re.search(r'Error: ', message) and message not in known and not re.search(r"undefined \(reading", message): wrong.append(f'{f} {w}: {message}')
say('the messages of the page "allow" are those of its nine runs', wrong)

# ---- the points of the picture on the page "see" are the inspector's answers, and the questions shown were asked
script = (DOCS / 'ai/points.js').read_text(encoding='utf-8'); say(f'{script.count("{ x: ")} points of the page "see" are answers of the inspector', [] if script == build.points(script) else ['points.js is not what build.py writes'])

# ---- both languages have the same skeleton, and the links lead somewhere
LETTER = {'en': '/en/ai.html', 'fr': '/fr/ai.html'} # the owner's letter, served beside; it is not in this folder
class Bones(html.parser.HTMLParser):
    def __init__(self): super().__init__(); self.tags = []; self.ids = []; self.links = []
    def handle_starttag(self, tag, attrs):
        a = dict(attrs)
        if tag in ('h1', 'h2', 'h3', 'pre', 'table', 'tr', 'td', 'figure', 'li', 'p', 'img', 'div'): self.tags.append(tag)
        if 'id' in a: self.ids.append(a['id'])
        self.links += [a[k] for k in ('href', 'src', 'data-first', 'data-last', 'data-page', 'data-picture') if k in a]
def bones(n, lang): b = Bones(); b.feed(article(n, lang)); return b
wrong = [f'{n}: {len(bones(n, "en").tags)} and {len(bones(n, "fr").tags)}' for n in PAGES if bones(n, 'en').tags != bones(n, 'fr').tags or bones(n, 'en').ids != bones(n, 'fr').ids]
say('both languages have the same titles, blocks, tables and rows', wrong)
wrong = []
for n in PAGES:
    for lang in ('en', 'fr'):
        for link in bones(n, lang).links:
            if link == LETTER[lang]: continue
            path, _, place = link.partition('#'); path = path.split('?')[0]; target = (DOCS / 'ai' / path) if path else DOCS / f'ai/{n}.html'
            if target.is_dir(): target /= 'index.html'
            if not target.exists(): wrong.append(f'{n} {lang}: {link}')
            elif place and f'id="{place}"' not in target.read_text(encoding='utf-8'): wrong.append(f'{n} {lang}: no place "{place}" in {target.name}')
say('every link and every picture is there', wrong)

# ---- French spaces, outside code
wrong = []
for n in PAGES:
    text = re.sub(r'<pre[\s\S]*?</pre>|<code>[\s\S]*?</code>|<[^>]+>', '\u0001', article(n, 'fr'))
    wrong += [f'{n}: …{text[max(0, m.start() - 24):m.end() + 6]!r}' for m in re.finditer(r'[^\u00a0\u0001][;:!?»](?=\s)|«[^\u00a0]| [;:!?»]', text)]
say('no-break spaces are where French wants them', wrong)

# ---- words and signs that this site does not use, and nothing private
files = [f for f in DOCS.rglob('*') if f.is_file() and 'driver' not in f.relative_to(DOCS).parts and f.suffix in ('.html', '.js', '.css', '.md', '.py', '.txt', '.flet', '.json') and f.name != 'check.py']
shown = {n: re.sub(r'<pre[\s\S]*?</pre>', '', (DOCS / f'ai/{n}.html').read_text(encoding='utf-8')) for n in PAGES}
signs = re.compile(r'—|–|·|→|[\U0001F000-\U0001FAFF]|!(?=\s*<)|\b(?:open source|open-source|sandboxed|isolated|faster than|secure|seamless|powerful|download|accessible to all)\b', re.I)
say('no refused word or sign in the text', [f'{n}: …{t[max(0, m.start() - 30):m.end() + 10]!r}' for n, t in shown.items() for m in signs.finditer(t)])
private = re.compile(r'[\\/]Users[\\/]\w|[\\/]private[\\/]tmp|token=[0-9a-f]|[\w.]+@[\w-]+\.\w{2,}')
say(f'nothing private in {len(files)} files', [f'{f.relative_to(DOCS)}: {m[0]}' for f in files for m in private.finditer(f.read_text(encoding='utf-8'))])
print('all holds' if not faults else f'{faults} faults'); sys.exit(1 if faults else 0)
