#!/bin/bash
# Builds the page and the script of this section for the web, in place, then adds what LilyFrame does and a browser lacks:
#   a call to the program's own function (`extern "app"`), which the web's machine refuses, goes to window.program;
#   the colours given by tokens stay variables, so that `set_style` can change them;
#   the script's `store` can be written from outside, as `set` does;
#   what a program holds of an open page, window.held: { call } and, for the script, { call, set }.
#     bash build.sh [frog]
set -e
frog=${1:-$HOME/build/site-frog/frog}
cd "$(dirname "$0")"
"$frog" build --target web --keep-all lamp.fletx -o .
"$frog" build --target web --keep-all rules.fletx -o .
/opt/homebrew/bin/python3.14 - <<'P'
import json, re
def put(name, *changes):
    text = open(name).read()
    for old, new in changes: assert text.count(old) == 1, (name, old); text = text.replace(old, new)
    open(name, 'w').write(text)
put('froglet-vm.js',
    ('default:$E("FLET3301"', 'default:if(OPS[o]=="CallExtern"){const v=S.splice(S.length-b,b),r=globalThis.program[F.n](...v);S.push(r===undefined?null:r);break}$E("FLET3301"'),
    ('const G=[];', 'const G=M.held=[];'))
put('lamp.html', ('<link rel="stylesheet" href="lamp.css">', '<link rel="stylesheet" href="faces.css"><link rel="stylesheet" href="lamp.css">'))
css = open('lamp.css').read(); root = re.search(r':root\{.*?\}', css)[0]
for name, colour in re.findall(r'(--[\w-]+):(#[0-9a-f]+);', root): css = css.replace(root, '\0').replace(colour, f'var({name})').replace('\0', root)
open('lamp.css', 'w').write(css)
# The first values written are the script's own, in the order of its lines.
js = open('rules.js').read(); names = re.findall(r'^store var (\w+)', open('evening.flet').read(), re.M)
ops, code = (json.loads(re.search(rf'"{key}":(\[.*?\])', js, re.S)[1]) for key in ('ops', 'code'))
at = [code[i + 1] for i in range(0, len(code), 3) if ops[code[i]] == 'StoreGlobal'][:len(names)]
put('rules.js', ('export const {call} = run({', 'const M = {'), (']});', f"]}}\nexport const {{call}} = run(M), at = {json.dumps(dict(zip(names, at)))}, set = (name, value) => {{ M.held[at[name]].v = value }}\nglobalThis.held = {{ call, set }}"))
open('lamp.js', 'a').write('\nglobalThis.held = { call }\n')
P
