#!/bin/bash
# Builds the lamp and the house for the web, in place, in both languages; then adds what LilyFrame does and a browser lacks:
#   a call to the program's own function (`extern "app"`), which the web's machine refuses, goes to window.program;
#   what a program holds of an open page, window.held.call; the name of a phone, for `@mobile` in lamp.moss (this frog asks for data-lily-platform, a later one for data-form-factor, which the page has).
# The French files are the English ones with their words changed.
#     bash build.sh [frog]
set -e
frog=${1:-$HOME/build/site-frog/frog}
cd "$(dirname "$0")"
/opt/homebrew/bin/python3.14 - <<'P'
import pathlib
words = {
    'lights.fletx': [('Living room', 'Salon'), ('Kitchen', 'Cuisine'), ('Hall', 'Entrée'), ('Bedroom', 'Chambre'), ('Study', 'Bureau'), ('Evening', 'Soirée'), ('Movie', 'Film'), ('Night', 'Nuit'), ('Gold', 'Or'), ('Pink', 'Rose'), ('Green', 'Vert'), ('White', 'Blanc'),
        ('// The lights of a house: the lamp one chooses, in large, and the house beside it.', '// Les lumières d’une maison\u00a0: la lampe choisie, en grand, et la maison à côté.'),
        ('// A room is its window: press it, and its lamp comes in large.', '// Une pièce, c’est sa fenêtre\u00a0: on la touche, et sa lampe vient en grand.'),
        ('// The water shows the house a second time, upside down.', '// L’eau montre la maison une deuxième fois, à l’envers.')],
    'lamp.fletx': [('// One lamp, for any screen: it is given a light, and says when a finger changes it.', '// Une lampe, pour n’importe quel écran\u00a0: on lui donne une lumière, elle dit quand un doigt la change.'),
        ('// Shown twice: in the dark, and in the light that covers it.', '// Montrés deux fois\u00a0: dans le noir, et dans la lumière qui le couvre.'),
        ('// A finger, a mouse or the arrows pull the light up and down.', '// Un doigt, une souris ou les flèches tirent la lumière, en haut, en bas.')],
    'page.fletx': [('// The same lamp in a page of its own, for a program written in another language.', '// La même lampe dans sa propre page, pour un programme écrit dans un autre langage.')],
    'house.fletx': [('// What the house has that nobody presses: its walls, its roof, two trees, and the cat of the living room.', '// Ce que la maison a et que personne ne touche\u00a0: ses murs, son toit, deux arbres, et le chat du salon.')],
    'lamp.moss': [('// On a phone, the finger scrolls on the rest of the lamp.', '// Sur un téléphone, le doigt fait défiler sur le reste de la lampe.'),
        ('// What one holds: a line over the edge of the light, and one under it.', '// Ce que l’on tient\u00a0: un trait au-dessus du bord de la lumière, un autre au-dessous.')],
    'lights.moss': [('// The night, the ground, and the water in front of the house. Every size below follows this one.', '// La nuit, le sol, et l’eau devant la maison. Toutes les tailles plus bas suivent celle-ci.'),
        ('// the bar of the window', '// le montant de la fenêtre'), ('// the light passes above the door, and around it', '// la lumière passe au-dessus de la porte, et autour'),
        ('// It is calm under the buttons, and shows the living room beside them.', '// Elle est calme sous les boutons, et montre le salon à côté.')],
}
for name, pairs in words.items():
    text = pathlib.Path('en', name).read_text(encoding='utf-8')
    for old, new in pairs: assert old in text, (name, old); text = text.replace(old, new)
    pathlib.Path('fr', name).write_text(text, encoding='utf-8')
P
# Both languages at once; in one folder, one page after the other: they share froglet-vm.js.
for lang in en fr; do (cd $lang && for page in lights page; do "$frog" build --target web --keep-all $page.fletx -o . || touch failed; done) & done; wait
if ls */failed 2>/dev/null; then rm -f en/failed fr/failed; exit 1; fi
/opt/homebrew/bin/python3.14 - <<'P'
import pathlib
def put(path, *changes):
    text = path.read_text(encoding='utf-8')
    for old, new in changes: assert text.count(old) == 1, (path, old); text = text.replace(old, new)
    path.write_text(text, encoding='utf-8')
for lang in ('en', 'fr'):
    put(pathlib.Path(lang, 'froglet-vm.js'), ('default:$E("FLET3301"', 'default:if(OPS[o]=="CallExtern"){const v=S.splice(S.length-b,b),r=globalThis.program[F.n](...v);S.push(r===undefined?null:r);break}$E("FLET3301"'))
    for page in ('lights', 'page'):
        put(pathlib.Path(lang, page + '.html'), (f'<link rel="stylesheet" href="{page}.css">', f'<link rel="stylesheet" href="../faces.css"><link rel="stylesheet" href="{page}.css"><script>if (matchMedia("(pointer:coarse)").matches) document.documentElement.dataset.lilyPlatform = "mobile"</script>'))
        with open(f'{lang}/{page}.js', 'a', encoding='utf-8') as f: f.write('\nglobalThis.held = { call }\n')
P
