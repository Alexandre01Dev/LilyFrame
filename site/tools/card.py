"""Puts the card of the tech demo (home/card/) in the home page of a folder, between the first screen and « Zero surprises »: python3 site/tools/card.py <site folder>.
In the folder that is online it takes the place of the band and of the two links that led to FrogLight. Run again, it only refreshes the card."""
import pathlib, re, shutil, sys
here, root = pathlib.Path(__file__).resolve().parent.parent, pathlib.Path(sys.argv[1]).resolve()
card = (here / 'home/card/card.html').read_text().strip(); (root / 'home/card').mkdir(exist_ok=True)
if root != here: shutil.copyfile(here / 'home/card/card.css', root / 'home/card/card.css')
p = root / 'home/index.html'; s = p.read_text(); BAND = re.compile(r'<div class="kit-link">.*?</div>\n', re.S); OLD = re.compile(r'<div class="demo-card">.*?</div></div>\n(?=<section id="same">)', re.S); PLACE = '<section id="same"></section>'
s = OLD.sub('', BAND.sub('', s)); assert s.count(PLACE) == 1 and s.count('</head>') == 1
s = s.replace(PLACE, card + '\n' + PLACE); link = '<link rel="stylesheet" href="card/card.css">'
p.write_text(s if link in s else s.replace('</head>', link + '</head>'))
LINKS = {'home/home.js': r"<p><a class=\"community-text\" href=\"\$\{lang === 'fr' \? '/froglight/fr/' : '/froglight/'\}\">.*?</a></p>", 'home/start.js': r"<a href=\"\$\{lang === 'fr' \? '/froglight/fr/' : '/froglight/'\}\">.*?</a>"}
for f, what in LINKS.items():
    p = root / f; s = p.read_text(); out, n = re.subn(what, '', s); p.write_text(out); print(f, n, 'link taken out')
