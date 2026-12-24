# Animations against Chromium

WPT asks what a box is at rest. These pages ask what it is while it moves: the same page, the same steps, in Chromium 152 and in
Unbound's own browser, and a script that tells the answers that differ. The figures are in `docs/browser-tests.md`, "Animations,
instant by instant".

- `pages/values.html`: 172 properties, an animation of each stopped at 30 %, and what `getComputedStyle` says. `compare-values.py`.
- `pages/changes.html`: 60 cases of a style that changes under a transition. `compare-changes.py`.
- `pages/aliases.html`: which old names of properties are read (`steps/aliases.cjs`, 162; `steps/aliases2.cjs`, 62). `compare-names.py`.
- `pages/percent.html`: sizes in motion between pixels and percentages.
- `pages/offscreen.html`: boxes that move out of the window, measured by a script.
- `pages/caps.html`: names of animations with capitals. `pages/pslist.html`: the animations of pseudo-elements, as scripts get them.
- `pages/wheel.part`, `pages/paper.part`: made into a sheet of their instants, on a colour, by `sheet.py`: YouTube's loading wheel,
  and characters that leave their box.
- `steps/siteanim.cjs`: on a real site, the animations and hover transitions the page runs, each stopped at four instants.
  `compare-sites.py`.

A steps file exports `async ({ run, sleep, say, move, wheel, … }) => {}`: `run(code)` runs the body of an async function in the page and
gives what it returns, `say` writes a line of the answers. What opens the page and gives these is not here: it is a few lines on the
DevTools protocol for Chromium, and on `unbound-electron`'s `webContents` for ours.
