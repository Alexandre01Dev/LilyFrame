"""Puts the small card of the technical demo (home/ask/) in the home page of a folder: python3 site/tools/ask.py <site folder>. Run again, it changes nothing."""
import pathlib, shutil, sys
here, root = pathlib.Path(__file__).resolve().parent.parent, pathlib.Path(sys.argv[1]).resolve()
if root != here:
    (root / 'home/ask').mkdir(exist_ok=True)
    for f in ('ask.js', 'ask.css'): shutil.copyfile(here / 'home/ask' / f, root / 'home/ask' / f)
def put(file, before, text):
    p = root / file; s = p.read_text()
    if text in s: return
    assert s.count(before) == 1, (file, before)
    p.write_text(s.replace(before, text + before))
put('home/index.html', '\n</head>', "\n<link rel=\"stylesheet\" href=\"ask/ask.css\"><script>try { if (!localStorage.getItem('lilyframe-demo-closed')) document.documentElement.classList.add('demo-asks') } catch {} // (the words of the first screen keep a place for the card)</script>") if '\n</head>' in (root / 'home/index.html').read_text() else put('home/index.html', '</head>', "<link rel=\"stylesheet\" href=\"ask/ask.css\"><script>try { if (!localStorage.getItem('lilyframe-demo-closed')) document.documentElement.classList.add('demo-asks') } catch {}</script>")
put('home/home.js', 'await rest()\nfor (const id in WHERE)', "import('./ask/ask.js').then(a => a.ask($('#pond'), { lang })).catch(e => console.warn('ask: not shown,', e))\n")
