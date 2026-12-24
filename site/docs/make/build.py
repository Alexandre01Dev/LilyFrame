# build.py [page…]: writes the pages of docs/ai from pages/, and puts in them the files of files/ and the recorded answers of answers/.
# In a page: <<run story-en-1>> a whole answer, <<part watch-css "event" 2>> its first two lines that hold a word, <<file en/AGENTS.md>> a file,
# <<asked en inspect_tree>> what the inspector was asked, <<short rules en>> its answer with fewer fields, <<again>> how many times the tests of the finished page were played.
import html, json, pathlib, re, sys
HERE = pathlib.Path(__file__).resolve().parent; OUT = HERE.parent / 'ai'
read = lambda path: (HERE / path).read_text(encoding='utf-8').rstrip('\n')

# ---- answers. The first two lines say which command was run and when; FrogLight's own log is left out, and two words that it still prints in French are put in English
LOG = re.compile(r"ENGINE|Metal|WINDOW|RT\]|^scripts: |compiled in the process|captured scrolled|, opened in |^click: editing|system's memory pressure")
def answer(name):
    lines = read(f'answers/{name}.txt').split('\n')[2:]
    return '\n'.join(l for l in lines if not LOG.search(l)).replace('ÉCHEC', 'FAIL').replace(' : obtenu ', ' : got ')
def part(name, word, count):
    return '\n'.join([l for l in answer(name).split('\n') if word in l][:int(count)])
def short(what, lang):
    say = lambda x: json.dumps(x, ensure_ascii=False); lines = read(f'answers/points-{lang}.txt').split('\n')
    asked = lambda call: json.loads([lines[i + 1] for i, l in enumerate(lines) if l.startswith('>> ' + call)][-1])
    if what == 'tree':
        return '[' + ',\n '.join('{ ' + ', '.join(f'"{k}": {say(n[k])}' for k in ('node', 'tag', 'attrs', 'children', 'text') if n.get(k)) + ' }' for n in asked('inspect_tree ')) + ']'
    d = asked('inspect_describe {"selector":"#what"}')
    declaration = lambda q: '        { "property": %s, "value": %s, "overridden": %s }' % (say(q['property']), say(q['value']), say(q['overridden']))
    rule = lambda r: '    { "selectors": %s, "specificity": %s, "declarations": [\n%s ] }' % (say(r['selectors']), say(r['specificity']), ',\n'.join(map(declaration, r['declarations'][:2])))
    return '{ "label": %s,\n  "box": { "rect": %s, "width": %s, "height": %s },\n  "rules": [\n%s ] }' % (say(d['label']), say(d['box']['rect']), d['box']['width'], d['box']['height'], ',\n'.join(rule(r) for r in d['rules'] if r['origin'] == 'author'))
def asked(lang, tool):
    return json.dumps(json.loads(re.findall(rf'^>> {tool} (\{{.*?\}}) ', read(f'answers/points-{lang}.txt'), re.M)[-1]))
def points(script):
    # the answers of the page "see", written in ai/points.js; a picture has no colour of its own
    def rows(lang):
        lines = read(f'answers/points-{lang}.txt').split('\n')
        for question, answer in zip(lines, lines[1:]):
            if question.startswith('>> inspect_paint_at '):
                at = json.loads(re.search(r'\{.*?\}', question)[0]); items = [[i['kind'], i.get('label', ''), '' if i['kind'] == 'image' else i['rgba'][:7].upper(), i['rect']] for i in json.loads(answer)['items']]
                yield f"    {{ x: {at['x']}, y: {at['y']}, items: {json.dumps(items)} }},\n".replace('"', "'")
    return re.sub(r'(?<=const answers = \{\n)[\s\S]*?(?=\n\}\n)', lambda m: '\n'.join(f'  {l}: [\n{"".join(rows(l))}  ],' for l in ('en', 'fr')), script, count=1)
def again():
    # the four runs that the pages quote, then those of the lists: "before" is the page as it was before its form could wrap
    return str(4 + sum(len(read(f'answers/again-{which}-{l}.txt').rstrip('\n').split('\n')) - 2 for which in ('before', 'pizza') for l in ('en', 'fr')))
def fill(m):
    kind, *args = m[1].split()
    text = {'run': answer, 'part': part, 'short': short, 'again': again, 'asked': asked, 'file': lambda path: read(f'files/{path}')}[kind](*args)
    return text.replace('&', '&amp;').replace('<', '&lt;')

# ---- the example and its four states: as it was written first; the number mended; the rule for narrow screens added; then two styles changed, for the comparison of pictures.
# The corrections are those that the page "index" shows
def changes(lang):
    article = re.search(rf'<article lang="{lang}">([\s\S]*?)</article>', read('pages/index.html'))[1]
    for block in re.findall(r'<pre class="change"[^>]*>([\s\S]*?)</pre>', article):
        lines = html.unescape(block).split('\n'); yield '\n'.join(l[1:] for l in lines if l[0] in ' -'), '\n'.join(l[1:] for l in lines if l[0] in ' +')
def swap(text, was, now): assert text.count(was) == 1, f'{text.count(was)} times: {was}'; return text.replace(was, now)
def states(lang):
    page = read(f'files/{lang}/pizza/index.html') + '\n'; yield page
    for was, now in changes(lang): page = swap(page, was, now); yield page
    yield swap(swap(page, 'background: #152B45; color: #F9FCFD', 'background: #D1382A; color: #F9FCFD'), 'align-items: flex-end; gap: 10px', 'align-items: flex-end; gap: 12px')

# ---- French: a no-break space before ; : ! ? and inside « », and between a number and what it counts. Code is left alone
NB = '\u00a0'
def french(text):
    text = re.sub(r' ([;:!?»])', NB + r'\1', text).replace('« ', '«' + NB).replace('19 h 30', f'19{NB}h{NB}30')
    return re.sub(r'(?<![\w#.])(\d+(?:,\d+)?) (?=(?:pixels?|millisecondes|secondes?|images?|parts?|décembre|outils|essais|h\b|%))', r'\1' + NB, text)
def spaces(m):
    parts = re.split(r'(<pre[\s\S]*?</pre>|<code>[\s\S]*?</code>|<[^>]+>)', m[0])
    return ''.join(p if i % 2 else french(p) for i, p in enumerate(parts))

FRAME = """<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>{title}, LilyFrame</title>
<link rel="icon" href="data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 20 20'%3E%3Cpath fill='%234FB36B' d='M10 1.5a8.5 8.5 0 1 0 8.5 8.5H10z'/%3E%3Ccircle fill='%23F78BB6' cx='14.4' cy='5.6' r='2.9'/%3E%3C/svg%3E">
<link rel="stylesheet" href="../../commun.css"><link rel="stylesheet" href="../docs.css"><link rel="stylesheet" href="ai.css">{styles}
<script>document.documentElement.lang = new URLSearchParams(location.search).get('lang') === 'fr' ? 'fr' : 'en'</script>
<noscript><style>article{{visibility:visible!important}}</style></noscript>
</head>
<body>
<main>

{articles}
</main>
<script type="module" src="../docs.js"></script>{modules}
</body>
</html>
"""
def build(name):
    # the first line of a page may name what it needs besides the shared files: <!-- modules: live.js; styles: ../driver/driver.css -->
    text = read(f'pages/{name}.html'); first = re.match(r'<!-- (.*?) -->\n', text); needs = dict(x.split(': ') for x in first[1].split('; ')) if first else {}
    text = re.sub(r'<<([^<>]+)>>', fill, text[first.end():] if first else text); text = re.sub(r'<article lang="fr">[\s\S]*?</article>', spaces, text)
    return FRAME.format(title=re.search(r'<h1>(.*?)</h1>', text)[1], articles=text, modules=''.join(f'\n<script type="module" src="{m}"></script>' for m in needs.get('modules', '').split()), styles=''.join(f'<link rel="stylesheet" href="{m}">' for m in needs.get('styles', '').split()))

if __name__ == '__main__':
    for name in sys.argv[1:] or sorted(p.stem for p in (HERE / 'pages').glob('*.html')):
        page = build(name); (OUT / f'{name}.html').write_text(page, encoding='utf-8'); print(name, len(page))
        if name == 'see': script = (OUT / 'points.js').read_text(encoding='utf-8'); (OUT / 'points.js').write_text(points(script), encoding='utf-8')
