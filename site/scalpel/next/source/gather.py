"""gather.py <Scalpel's tools folder> <work folder>: a copy of Scalpel v4's sources, ready to be compiled for a page.

Scalpel is only read. In the copy, the window keeps its own main process (driver.flet), as on a computer, and receives
the few changes written below, each one checked: if Scalpel's sources move, this stops instead of guessing."""
import re, shutil, sys
from pathlib import Path

tools, work = map(Path, sys.argv[1:3])
v4 = tools / "scalpel-window" / "v4"
shutil.copytree(v4 / "src", work / "src")
shutil.copytree(v4 / "styles", work / "styles")
shutil.copy(v4 / "project.pad", work / "project.pad")
# The report reader's modules, without its tests.
for module in (tools / "scalpel-report").glob("*.flet"):
    if not module.name.endswith("_test.flet"):
        shutil.copy(module, work / "src" / module.name)

def change(name, *pairs):
    file = work / "src" / name
    text = file.read_text()
    for was, now in pairs:
        assert text.count(was) == 1, f"{name}: {text.count(was)} times: {was[:70]}"
        text = text.replace(was, now)
    file.write_text(text)

# 1. The web has no SortedSet yet: the texts once each, sorted.
sorted_set = ("    const set = SortedSet<String>();\n    for (t in texts) { set.add(t); }\n",
              "    const set: List<String> = [];\n    for (t in texts) {\n        if (!set.contains(t)) { set.add(t); }\n    }\n    set.sort();\n")
change("model/tree_model.flet", sorted_set)
change("model/detail.flet", sorted_set)

# 2. `o` opens the recording without the notice that a file cannot be chosen: there is no file to choose here.
text = (work / "src/model/model.flet").read_text()
notice = re.search(r'const sorry = s with \{ message: tr\(c, "This window cannot choose a file[^"]*"\) \};', text)
change("model/model.flet", (notice.group(0), "const sorry = s with { message: null };"))
# No file to write either: `s` says nothing (its button is hidden by ../window/page.css).
change("platform/driver.flet", ('} else if (e.kind == "open-report" || e.kind == "save") {', '} else if (e.kind == "open-report") {'))

# 3. A sample every 2 seconds, one of the intervals the window offers, instead of 5.
change("platform/driver.flet", ("system: systemName(), files: false });", "system: systemName(), files: false, every: 2 });"))

# 4. The native window's source, with the reader in the page: a recording gets its time line, as on Scalpel's site.
(work / "src/platform/source.native.fletx").replace(work / "src/platform/source.fletx")
change("platform/source.fletx",
    ("include native_example as example;", "include scalpel_report as reader;\ninclude recordings as example;\nimport platform.tracyviz.{TracyViz, hasTrace, resetTracy};"),
    ('        if (shape != "") { reportNodes(pane, out); }', '''        if (shape != "") {
            var parts: List<Node> = [];
            reportNodes(pane, parts);
            for (i in 0..parts.length) {
                out.add(parts[i]);
                if (i == 0 && hasTrace()) { out.add(<TracyViz/>); }
            }
        }'''),
    ("    if (tracy) {\n        const said", "    resetTracy();\n    if (tracy) {\n        const said"),
    ("fromReader(example.tracyReport(), said)", "fromReader(reader.open(example.captureNames(), example.captureTexts()), said)"),
    ("fromReader(example.exampleReport(), said)", "fromReader(reader.open(example.boxNames(), example.boxTexts()), said)"))

# 5. The time line counts from the start of its trace (a trace on its logs' clock starts in 1970), and it is said in
# French: its texts are the only ones Scalpel has not translated.
change("platform/tracyviz.fletx",
    ('fun timeText(us: Int): String { return "+" + (Float(us) / 1000000.0).toFixed(3) + " s"; }',
     '/// Where the trace starts, in microseconds.\nvar origin = 0;\n\nfun timeText(us: Int): String { return "+" + (Float(us - origin) / 1000000.0).toFixed(3) + " s"; }'),
    ("export fun hasTrace(): Bool { return load(0, 0).zones > 0; }",
     "export fun hasTrace(): Bool {\n    const all = load(0, 0);\n    origin = all.first;\n    return all.zones > 0;\n}"),
    ("    var t = (from / step) * step;\n", "    var t = origin + ((from - origin) / step) * step;\n"))

FRENCH = {
    "All": "Tout", "Earlier": "Plus tôt", "Later": "Plus tard", "Zoom in": "Agrandir", "Zoom out": "Réduire",
    "The whole trace": "Toute la trace", "The whole trace: press to move the window": "Toute la trace : cliquez pour déplacer la fenêtre",
    "Point at a block": "Pointez un bloc",
    "Press a frame to zoom to it, or the overview to move the window.": "Cliquez une image pour l'agrandir, ou la vue d'ensemble pour déplacer la fenêtre.",
    "a frame or a zone": "une image ou une zone",
    "a slow frame (three times the median); dashed line: that limit": "une image lente (trois fois la médiane) ; en pointillés, cette limite",
    "one zone as long as a whole median frame": "une zone aussi longue que toute une image médiane",
    "many zones too short to tell apart": "beaucoup de zones, trop courtes pour être distinguées",
    "zones together": "zones ensemble", "frame at": "image à", "first": "la première",
    "median frame": "image médiane", "slowest frame": "image la plus lente", "slow frames": "images lentes", "slow limit": "limite",
}
said = "".join(f'        out["{en}"] = "{fr}";\n' for en, fr in FRENCH.items())
change("i18n/i18n.flet", ("        i = i + 1;\n    }\n    return out;\n}\n\n/// The characters a placeholder", "        i = i + 1;\n    }\n    if (code == \"fr\") {\n" + said + "    }\n    return out;\n}\n\n/// The characters a placeholder"))

# 6. The memory card between 600 and 1100 pixels: its sentence never wrapped, and pushed the legend and the trend out.
change("../styles/scalpel.moss",
       ("style total {\n    flex: none\n    min-width: 150px\n    variant narrow { min-width: 0 }\n}",
        "style total {\n    flex: none\n    min-width: 150px\n    max-width: 250px\n    variant narrow { min-width: 0 }\n    variant compact { max-width: none }\n}"),
       ("style trendcol {\n    flex: none\n    width: 260px", "style trendcol {\n    flex: none\n    width: 290px"))
change("panes/tree.fletx", ("<div class={s.total(narrow: place.narrow)}>", "<div class={s.total(narrow: place.narrow, compact: place.compact)}>"))

# 7. The window opens on the application that stands beside it, not on the list of what runs: the list is one step back.
# It has been looking for a while already, so that its curves have a past: the same machine, asked about times gone by.
change("platform/driver.flet",
    ("fun listed(pane: Int, table: List<Process>) {\n",
     "var opened = false;\n/// How long the window has been looking when it appears, in seconds (0 once it has).\nvar past = 48;\n\nfun listed(pane: Int, table: List<Process>) {\n"),
    ("tm.findTrees(found, system.pid(), noElectron), rates)));\n}",
     "tm.findTrees(found, system.pid(), noElectron), rates)));\n    if (!opened) {\n        opened = true;\n        dispatch(pane, md.openInput(4120));\n    }\n}"),
    ("            const sample = withHardware(e.pid, sl.collect(e.pid, picks, e.except, null));\n",
     """            while (past > 0) {
                system.keep("ago", str(past));
                const then = withHardware(e.pid, sl.collect(e.pid, picks, e.except, null));
                held = md.update(current(), e.pane, md.sampleInput(e.slot, e.pid, then, nowMs()));
                past = past - 2;
                if (past == 0) { system.keep("ago", "0"); }
            }
            const sample = withHardware(e.pid, sl.collect(e.pid, picks, e.except, null));
"""))
# Its tables wait for their key (t): the tree, where the answer is, comes sooner.
change("model/model.flet", ('open: [""], tables: true,', 'open: [""], tables: false,'))

# 8. An application on unbound-electron has the name of its own folder ("reed-logbook 4120"), not its launcher's; the
# summary no longer says that folder a second time.
change("model/trees_model.flet",
    ('    if (kind == "unbound-electron") { return "unbound-electron " + str(pid); }\n',
     '    if (kind == "unbound-electron") {\n        const app = lastPart(unboundScript(command));\n        if (app != "") { return app + " " + str(pid); }\n        return "unbound-electron " + str(pid);\n    }\n'))
change("panes/tree.fletx", ('    if ((t.label ?? "") != "") { said = said + " · " + (t.label ?? ""); }\n', ""))
change("panes/trees.fletx", ('text = text + " · " + m.tr("CPU:', 'text = text + ". " + m.tr("CPU:'))

# 9. This site writes commas where Scalpel puts a middle dot between two things; its texts and their translations alike.
for file in [*(work / "src").rglob("*.flet"), *(work / "src").rglob("*.fletx")]:
    text = file.read_text()
    if "·" in text: file.write_text(re.sub(r" +· +", ", ", text))

# 10. What only the other targets use.
for other in ("platform/source.web.fletx", "platform/driver.web.flet", "scalpel.fletx", "scalpel.native.fletx"):
    (work / "src" / other).unlink()
