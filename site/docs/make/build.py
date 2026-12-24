# build.py [page…]: writes the pages of docs/ai from pages/, and puts in them the files of files/ and the recorded answers of answers/.
# In a page: <<run story-en-1>> a whole answer, <<part watch-css "event" 2>> its first two lines that hold a word, <<file en/AGENTS.md>> a file,
# <<short bowls en>> an answer of the inspector with fewer fields, <<again>> how many times the tests of the finished page were played.
import json, pathlib, re, sys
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
    asked = lambda call: json.loads(next(lines[i + 1] for i, l in enumerate(lines) if l.startswith('>> ' + call)))
    if what == 'tree':
        return '[' + ',\n '.join('{ ' + ', '.join(f'"{k}": {say(n[k])}' for k in ('node', 'tag', 'attrs', 'children', 'text') if n.get(k)) + ' }' for n in asked('inspect_tree {"node":"e18"}')) + ']'
    d = asked('inspect_describe {"selector":"#bowls"}')
    declaration = lambda q: '        { "property": %s, "value": %s, "overridden": %s }' % (say(q['property']), say(q['value']), say(q['overridden']))
    rule = lambda r: '    { "selectors": %s, "specificity": %s, "declarations": [\n%s ] }' % (say(r['selectors']), say(r['specificity']), ',\n'.join(map(declaration, r['declarations'][:3])))
    return '{ "label": %s,\n  "box": { "rect": %s, "width": %s, "height": %s },\n  "rules": [\n%s ] }' % (say(d['label']), say(d['box']['rect']), d['box']['width'], d['box']['height'], ',\n'.join(rule(r) for r in d['rules'] if r['origin'] == 'author'))
def again():
    # the four runs that the pages quote, then those of the two lists
    return str(4 + sum(len(read(f'answers/again-soup-{l}.txt').split('\n')) - 2 for l in ('en', 'fr')))
def fill(m):
    kind, *args = m[1].split()
    text = {'run': answer, 'part': part, 'short': short, 'again': again, 'file': lambda path: read(f'files/{path}')}[kind](*args)
    return text.replace('&', '&amp;').replace('<', '&lt;')

# ---- French: a no-break space before ; : ! ? and inside « », and between a number and what it counts. Code is left alone
NB = '\u00a0'
def french(text):
    text = re.sub(r' ([;:!?»])', NB + r'\1', text).replace('« ', '«' + NB).replace('13 h 30', f'13{NB}h{NB}30')
    return re.sub(r'(?<![\w#.])(\d+(?:,\d+)?) (?=(?:pixels?|millisecondes|secondes?|images?|bols?|décembre|outils|essais|h\b|%))', r'\1' + NB, text)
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
