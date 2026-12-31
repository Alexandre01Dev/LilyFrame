"""python3 first-only.py <page.html>: takes out of its sheets the rules an earlier sheet has already given.

MOSS gives one class to one declaration, and every sheet that uses it writes it again, in the same layer. A later sheet then wins over the breakpoint of an earlier one:
world.css, that said `flex-direction: column-reverse` once more, undid board.css's `@media … row`. Each plain rule of `@layer lf-base` is kept in the first sheet that has it;
nothing inside an @media is touched. To be taken away the day Froglet writes them once. (31 December 2026)
"""
import pathlib, re, sys

page = pathlib.Path(sys.argv[1]); seen, gone = set(), 0
RULE = re.compile(r'\.lf-[0-9a-f]+\{[^{}]*\}')

def end_of(text, at):
    """The place after the brace that closes the one at `at`."""
    depth = 0
    for i in range(at, len(text)):
        depth += {'{': 1, '}': -1}.get(text[i], 0)
        if depth == 0: return i + 1
    raise SystemExit(f'first-only: a brace is not closed in {page}')

for name in re.findall(r'<link[^>]*href="([^":]+\.css)"', page.read_text(encoding='utf-8')):
    sheet = page.parent / name; text = sheet.read_text(encoding='utf-8'); out, at, own = [], 0, set()
    for layer in re.finditer(r'@layer lf-base\{', text):
        stop = end_of(text, layer.end() - 1); out.append(text[at:layer.end()]); i = layer.end()
        while i < stop - 1:
            rule = RULE.match(text, i)
            if rule:
                if rule.group() in seen: gone += 1
                else: out.append(rule.group()); own.add(rule.group())
                i = rule.end(); continue
            # (anything else, an @media with all it holds, a :hover, stays as it is)
            brace = text.index('{', i); j = end_of(text, brace); out.append(text[i:j]); i = j
        at = stop - 1
    out.append(text[at:]); seen |= own; new = ''.join(out)
    if new != text: sheet.write_text(new, encoding='utf-8')
print(f'first-only: {gone} repeated rules taken out')
