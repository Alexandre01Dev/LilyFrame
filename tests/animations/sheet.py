"""A sheet of an animation's instants, each cell the same markup stopped at its own: python3 sheet.py <name> <period ms>
<instants> <cell px> <columns>, from pages/<name>.part (its styles, a line `=====`, its markup) to pages/<name>.html. On a
colour that is in no animation: a corner left white shows (one was missed on white)."""
import pathlib
import sys

name, period, count, cell, columns = sys.argv[1], float(sys.argv[2]), int(sys.argv[3]), int(sys.argv[4]), int(sys.argv[5])
pages = pathlib.Path(__file__).resolve().parent / "pages"
css, body = (pages / f"{name}.part").read_text().split("=====\n")
out = [
    f"<!doctype html><meta charset=utf-8><title>{name}</title><style>html,body{{margin:0;background:#0a6e5c}}"
    f".sheet{{display:grid;grid-template-columns:repeat({columns},{cell}px);grid-auto-rows:{cell}px}}"
    ".cell{position:relative;overflow:hidden}",
    css,
    ".cell *,.cell *::before,.cell *::after{animation-play-state:paused!important;animation-delay:var(--at)!important}"
    "</style><div class=sheet>",
]
out += [f'<div class=cell style="--at:-{round(period * i / count, 3):g}ms">{body.strip()}</div>' for i in range(count)]
(pages / f"{name}.html").write_text("\n".join([*out, "</div>"]))
