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

(window / "scalpel.css").write_text((built / "scalpel.css").read_text())

page = (built / "index.html").read_text()
page = page.replace("<html>", '<html lang="en">', 1)
page = re.sub(r'<link rel="stylesheet"[^>]*>', "", page)
head = '<meta name="viewport" content="width=device-width, initial-scale=1"><meta name="robots" content="noindex"><link rel="stylesheet" href="scalpel.css"></head>'
assert page.count("</head>") == 1
page = page.replace("</head>", head, 1)
page, found = re.subn(r'<script type="module"[^>]*src="[^"]*main\.js"[^>]*></script>', '<script type="module" src="host.js"></script><script type="module" src="main.js"></script>', page, count=1)
if not found:
    page, found = re.subn(r'<script type="module">[^<]*</script>', '<script type="module" src="host.js"></script><script type="module" src="main.js"></script>', page, count=1)
assert found == 1, page[-400:]
(window / "index.html").write_text(page)
