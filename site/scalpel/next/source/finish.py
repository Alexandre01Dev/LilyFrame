"""finish.py <built folder> <window folder>: what the build leaves to do by hand, so that the window runs in a page.

Scalpel's sources are not touched. Four host functions are given to the Froglet machine (its web version has none of
them), the machine's own message channel is made reachable, and the page loads host.js first."""
import re, sys
from pathlib import Path

built, window = map(Path, sys.argv[1:3])

vm = (built / "froglet-vm.js").read_text()
natives = "const NATIVE={"
end = "return{call:(name,...a)=>"
assert vm.count(natives) == 1 and vm.count(end) == 1
vm = vm.replace(natives, natives + '"nativesystem.available":()=>true,"nativesystem.ask":(verb,argument)=>globalThis.machine.ask(verb,argument),"nativeunbound.available":()=>false,"nativeunbound.ask":()=>"",')
vm = vm.replace(end, "globalThis.froglet.message=(channel,payload)=>$fl.message(channel,payload);" + end)
(window / "froglet-vm.js").write_text(vm)

# The compiler takes any function named `start` as the page's beginning (std.unbound has one): begin with App.
main = (built / "main.js").read_text()
main, found = re.subn(r'("app":\d+,"start":)\d+,', r"\g<1>-1,", main, count=1)
assert found == 1
(window / "main.js").write_text(main)


def blocks(text):
    """The rules of a style sheet, or of one of its layers, each whole."""
    out, depth, start = [], 0, 0
    for i, c in enumerate(text):
        if c == "{": depth += 1
        elif c == "}":
            depth -= 1
            if depth == 0:
                out.append(text[start:i + 1].strip())
                start = i + 1
        elif c == ";" and depth == 0:
            out.append(text[start:i + 1].strip())
            start = i + 1
    return out

# The compiler writes some rules of the light theme after the same ones of the dark theme, which they then cover (every
# `:not-first`, one `::after`): white lines in a dark window. Each is put back before its dark versions.
DARK = (":where(:root[data-theme=dark]) ", ":where(:root:not([data-theme])) ")
def ordered(layer):
    if not layer.startswith("@layer") or "{" not in layer: return layer
    name, rules = layer[:layer.index("{") + 1], blocks(layer[layer.index("{") + 1:-1])
    first = {}
    out = []
    for rule in rules:
        inner = rule[rule.index("{") + 1:] if rule.startswith("@media (prefers-color-scheme:dark)") else rule
        selector = inner[:inner.index("{")].strip()
        dark = next((selector[len(d):] for d in DARK if selector.startswith(d)), None)
        if dark: first.setdefault(dark, len(out))
        if not dark and selector in first and not rule.startswith("@"):
            at = first.pop(selector)
            out.insert(at, rule)
            first = {k: v + (v >= at) for k, v in first.items()}
        else: out.append(rule)
    return name + "\n".join(out) + "}"
(window / "scalpel.css").write_text("\n".join(ordered(b) for b in blocks((built / "scalpel.css").read_text())) + "\n")

page = (built / "index.html").read_text()
page = page.replace("<html>", '<html lang="en">', 1)
page = re.sub(r'<link rel="stylesheet"[^>]*>', "", page)
head = '<meta name="viewport" content="width=device-width, initial-scale=1"><meta name="robots" content="noindex"><link rel="stylesheet" href="scalpel.css"><link rel="stylesheet" href="page.css"></head>'
assert page.count("</head>") == 1
page = page.replace("</head>", head, 1)
page, found = re.subn(r'<script type="module"[^>]*src="[^"]*main\.js"[^>]*></script>', '<script type="module" src="host.js"></script><script type="module" src="main.js"></script>', page, count=1)
if not found:
    page, found = re.subn(r'<script type="module">[^<]*</script>', '<script type="module" src="host.js"></script><script type="module" src="main.js"></script>', page, count=1)
assert found == 1, page[-400:]
(window / "index.html").write_text(page)
