"""Puts the phone into a version of the game, and the laptop too where the old computer is. JOIN.md says the same lines, with their reasons.

    python3.14 join.py <folder of the game>          changes its files and copies phone.js, laptop.js and hud/art/phone.svg into it
    python3.14 join.py <folder of the game> --try    changes nothing, only says what would find no place

It knows the live version, the visor's (next/), the computer's (pc/) and the two together. A line is changed only where its place is found
exactly once; every other one is printed whole, to be put in by hand. Run twice, it changes nothing more."""
import os, shutil, sys

HERE = os.path.dirname(os.path.abspath(__file__))
FILES = ['shaders.js', 'picture.js', 'world.js', 'play.js', 'strings.js', 'game.js', 'game.css']


def changes(visor, computer):
    """(file, why, what to look for, what to put there, what shows that it is done). `visor`, `computer`: what this version has already."""
    all_ = []
    def change(file, why, old, new, done=None): all_.append((file, why, old, new, done or new))

    # ---- the light of a screen on what is around it (as in the visor's version, word for word)
    change('shaders.js', 'a lit screen: where it is, its strength, its colour',
           'uniform vec4 Lamp[5], Wisp[3], Bow[5];',
           'uniform vec4 Lamp[5], Wisp[3], Bow[5], Page[3], Tint[3]; // Page: a lit screen, where and how strong; Tint: its colour, and how soon it fades', 'Page[3], Tint[3]')
    change('shaders.js', 'its light is added to the others',
           '  lit += WARM * Power * from(Hand, n, .30);\n',
           '  lit += WARM * Power * from(Hand, n, .30);\n  for (int i = 0; i < 3; i++) if (Page[i].w > 0.) lit += Tint[i].rgb * Page[i].w * from(Page[i].xyz, n, Tint[i].w);\n', 'Page[i].w > 0.')
    if computer:
        change('shaders.js', 'the light of a page on the keys: it comes from all around, not from one line (the moon of the page left a stripe on them)',
               'clamp(log2(1. + r / Pane.y * 24.), 4., 7.)', 'clamp(log2(1. + r / Pane.y * 400.), 4., 7.)')

    # ---- picture.js: things that stand in the picture (as in the visor's version)
    screens = 'const screens = extras.map((e) => e.shine?.(s, this.view)).filter(Boolean).slice(0, 3), pages = new Float32Array(12), tints = new Float32Array(12); screens.forEach((v, i) => { pages.set([...v.at, v.power], i * 4); tints.set([...v.tint, v.soon ?? 0.5], i * 4) })\n'
    if not visor and not computer:
        change('picture.js', 'the list of what stands in the picture', 'slow: 0, w: 0, h: 0 }); this.start()', 'slow: 0, w: 0, h: 0, extras: [] }); this.start()', 'extras: []')
        change('picture.js', 'what lights the world around it', '    this.view = { right, up, ahead, VP }\n', '    const { extras } = this; this.view = { right, up, ahead, VP, f }; ' + screens, 'const screens = ')
        change('picture.js', 'what one holds, last of all', '    g.bindVertexArray(null); return true\n', '    for (const e of extras) e.draw?.(this, s)\n    g.bindVertexArray(null); return true\n', 'e.draw?.(this, s)')
    if not visor:
        if computer: change('picture.js', 'what lights the world around it', 'for (const e of extras) e.shine?.(s, this.view)\n', screens, 'const screens = ')
        change('picture.js', 'its light goes to the card with the others', 'g.uniform4fv(u.Bow, bows)\n', 'g.uniform4fv(u.Bow, bows); g.uniform4fv(u.Page, pages); g.uniform4fv(u.Tint, tints)\n', 'g.uniform4fv(u.Page, pages)')
    if computer:
        change('picture.js', 'the halo of the laptop, with those of the lamps', '    if (flames.length) { g.bindBuffer(', '    for (const e of extras) e.halo?.(s, flames); if (flames.length) { g.bindBuffer(', 'e.halo?.(s, flames)')

    # ---- world.js: the solids, in the same mesh as all the rest
    change('world.js', 'the phone, the hand and the two parts of the thumb', 'export const MAP = [\n', "import { solids } from './phone.js'\n" + ("import { laptop, STAND } from './laptop.js'\n" if computer else '') + 'export const MAP = [\n', "import { solids } from './phone.js'")
    change('world.js', 'four more parts of the mesh', '  const packed = mesh.pack()\n', '  for (const [name, make] of Object.entries(solids)) add(name, () => make(mesh))\n  const packed = mesh.pack()\n', 'Object.entries(solids)')
    if computer:
        change('world.js', 'the laptop, on its crate; nobody climbs on it', 'computer(mesh); yield', 'computer(mesh); yield; laptop(mesh); top[STAND.cell[1] * WIDE + STAND.cell[0]] = STAND.stop; yield', 'laptop(mesh)')
        change('world.js', 'the shade under that crate', '(x, z) => (ROOM.cells.some((c) => c[0] === x && c[1] === z) ? ROOM.table : high(x, z))', '(x, z) => (ROOM.cells.some((c) => c[0] === x && c[1] === z) ? ROOM.table : x === STAND.cell[0] && z === STAND.cell[1] ? STAND.table : high(x, z))', 'STAND.table : high(x, z)')

    # ---- play.js: what was in the hand goes down when the phone comes up, and the lantern lights less
    change('play.js', '`stow` is set by the phone, from 0 to 1', 'this.held = this.bag[kind] ? { kind, at: [0.6 + 0.012 * this.sway * cos(this.way * 2.1), down[kind] - this.lift * 0.5 +', 'const stow = this.stow || 0; this.held = this.bag[kind] && stow < 0.97 ? { kind, at: [0.6 + 0.012 * this.sway * cos(this.way * 2.1), down[kind] - (this.lift + stow * 1.8) * 0.5 +', '(this.lift + stow * 1.8)')
    change('play.js', 'the lantern put down lights less', "this.glow = (kind === 'lantern' ? 2.5 : 1.15) *", "this.glow = (1.15 + (kind === 'lantern' ? 1.35 * (1 - stow) : 0)) *", '1.35 * (1 - stow)')

    # ---- strings.js
    lid = ["", ""] if not computer else [" laptop: 'The harbour’s page, on the laptop',", " laptop: 'La page du port, sur le portable',"]
    change('strings.js', 'the keys, the small button, the names of the frames', "1 to 5 for the objects.', use: 'Use',", "1 to 5 for the objects, T for the phone.', use: 'Use', pocket: 'Take the phone out, or put it away', phone: 'The harbour’s page, on the phone'," + lid[0], 'T for the phone.')
    change('strings.js', 'the same in French', "1 à 5 pour les objets.', use: 'Agir',", "1 à 5 pour les objets, T pour le téléphone.', use: 'Agir', pocket: 'Sortir ou ranger le téléphone', phone: 'La page du port, sur le téléphone'," + lid[1], 'T pour le téléphone.')
    change('strings.js', 'Lily says once that it is there', "        orange: { who: 'ines', text: 'I have oranges.", "        phone: { who: 'lily', text: 'The harbour has a page. It is on your phone.', replies: [{ text: 'Show me' }] },\n        orange: { who: 'ines', text: 'I have oranges.", 'It is on your phone.')
    change('strings.js', 'the same in French', "        orange: { who: 'ines', text: 'J’ai des oranges.", "        phone: { who: 'lily', text: 'Le port a sa page. Elle est sur votre téléphone.', replies: [{ text: 'La regarder' }] },\n        orange: { who: 'ines', text: 'J’ai des oranges.", 'Elle est sur votre téléphone.')
    if not computer:
        change('strings.js', 'what a friend answers when one calls (as in the computer’s version)', '      horn: (wind) => `I hear you!', "      calls: { nour: 'I hear you.', basile: 'The anchor holds. A little too well.', ines: 'I have a whole crate. Where is my lamp?', theo: 'No wind left at all. I am rowing.', mint: 'It is raining here, and it is lovely.' },\n      horn: (wind) => `I hear you!", "calls: { nour: 'I hear you.'")
        change('strings.js', 'the same in French', '      horn: (wind) => `Je vous entends !', "      calls: { nour: 'Je vous entends.', basile: 'L’ancre tient bien. Un peu trop.', ines: 'J’ai toute une caisse. Où est ma lampe ?', theo: 'Plus un souffle de vent. Je rame.', mint: 'Il pleut ici, et c’est très bien.' },\n      horn: (wind) => `Je vous entends !", "calls: { nour: 'Je vous entends.'")

    # ---- game.js
    g = 'game.js'
    change(g, 'the files', "import { html, rule, css } from './lines.js'\n", "import { html, rule, css } from './lines.js'\nimport { Phone } from './phone.js'\n" + ("import { LAPTOP, several, shining } from './laptop.js'\n" if computer else "import { site } from './harbour/site.js'\n"), "import { Phone } from './phone.js'")
    change(g, 'the small button of a touch screen', '<button type="button" class="leave" aria-label="${t.leave}">', '<button type="button" class="pocket" aria-label="${t.pocket}"><img alt="" src="${here}hud/art/phone.svg"></button><button type="button" class="leave" aria-label="${t.leave}">', 'class="pocket"')
    change(g, 'the names' + ('' if computer else ' (`desk` is the old computer; without it the name stays empty)'), '  let world, picture, play, page,', '  let phone, world, picture, play, page,' if computer else '  let phone, desk, harbour, world, picture, play, page,', '  let phone,')
    change(g, 'the cross puts the phone away first', "$('.leave').addEventListener('click', () => into('away'))", "$('.leave').addEventListener('click', () => { if (phone?.out) hold(false); else into('away') })")
    change(g, 'the answer to Lily opens it', "page.define('answer', (what, n) => play.answer(what, n))", "page.define('answer', (what, n) => { if (what === 'phone') hold(true); else play.answer(what, n) })")
    change(g, 'it goes back in the pocket when one begins or leaves. (Before `mode` changes: `given` must not ask for the pointer then)', '    mode = m; ', "    if (phone && m !== 'alone') phone.out = false; mode = m; ")
    if computer: change(g, 'this line goes: the one below does the same, and never asks twice', '  const lock = () => { try { canvas.requestPointerLock()?.catch?.(() => {}) } catch {} }\n', '', 'let asked = false; const lock')
    change(g, 'the pointer: `lock` takes it, `hold` takes the phone out or puts it away, `given` is told of it', '  const take = (touch) => {', """  // (While the phone is out the pointer is its page's. The keys still walk, and one drags beside it to turn the head.)
  let asked = false; const lock = () => { if (asked || document.pointerLockElement === canvas) return; asked = true; const end = () => { asked = false }; let p; try { p = canvas.requestPointerLock() } catch {} if (p?.then) p.then(end, end); else setTimeout(end, 200) } // (asked for twice, a browser says that the pointer is lost)
  const hold = (on) => { if (phone) phone.out = on && !play.over }
  const given = (out) => { if (mode !== 'yours' || stage.classList.contains('touch')) return; if (!out) { canvas.focus({ preventScroll: true }); setTimeout(() => { if (mode === 'yours' && !phone.out && !desk?.on) lock() }) } else if (document.pointerLockElement === canvas) document.exitPointerLock() }
  const take = (touch) => {""", 'let asked = false; const lock')
    if not computer: change(g, '`take` uses it too', 'if (!touch) try { canvas.requestPointerLock()?.catch?.(() => {}) } catch {} }\n', 'if (!touch) lock() }\n')
    if computer: change(g, 'one sits down: the phone goes back in the pocket', '  const sat = (on) => { ', '  const sat = (on) => { if (on) hold(false); ')
    change(g, 'the pointer given to the phone does not stop the game', '&& !dragging', '&& !dragging && !phone?.out')
    change(g, 'the key T', "'KeyE', 'KeyF', 'KeyG',", "'KeyE', 'KeyF', 'KeyG', 'KeyT',")
    change(g, 'Escape puts it away first', "if (e.code === 'Escape') { into('away'); return }", "if (e.code === 'Escape') { if (phone?.out) hold(false); else into('away'); return }")
    change(g, 'T; and taking an object puts it away', "if (e.code.startsWith('Digit')) play.take(+e.code[5] - 1)", "if (e.code === 'KeyT') hold(!phone?.out); if (e.code.startsWith('Digit')) { hold(false); play.take(+e.code[5] - 1) }")
    change(g, 'acting puts it away, and acts only when there is something to act on', 'act = () => { if (play.over', 'act = () => { if (phone?.out) { hold(false); if (!play.aim()) return } if (play.over')
    change(g, 'the same for an object of the bag', 'if (li) { play.take(', 'if (li) { hold(false); play.take(')
    change(g, 'a press takes the pointer again when the browser had refused it', '} else dragging = { x: e.clientX, y: e.clientY, far: 0 }\n', '} else { dragging = { x: e.clientX, y: e.clientY, far: 0 }; if (!phone?.out) lock() }\n')
    change(g, 'a press beside the phone puts it away', '  const lets = (e) => {', '  const tap = (e) => { if (!phone?.out) { act(); return } const r = canvas.getBoundingClientRect(); if (!phone.holds(e.clientX - r.left, e.clientY - r.top)) hold(false) }\n  const lets = (e) => {')
    change(g, '(the two places where a press ends)', 'e.timeStamp - v.at < 260) act() } else if (dragging) { if (dragging.far < 6) act(); dragging = null } }', 'e.timeStamp - v.at < 260) tap(e) } else if (dragging) { if (dragging.far < 6) tap(e); dragging = null } }')
    change(g, 'the wheel is its page’s', 'rolled += e.deltaMode', 'if (phone?.out) { phone.scroll(e.deltaY); return } rolled += e.deltaMode')
    change(g, 'the small button', "$('.act').addEventListener('pointerdown', (e) => { e.preventDefault(); act() })", "$('.act').addEventListener('pointerdown', (e) => { e.preventDefault(); act() }); $('.pocket').addEventListener('pointerdown', (e) => { e.preventDefault(); hold(!phone?.out) })")
    change(g, 'in the lifted view it comes out again; with reduced motion it is simply there, then simply gone', "show('aim') }", "show('aim'); if (phone) phone.owed = true } if (phone && calm) setTimeout(() => { phone.out = on; phone.step(1, play); play.step(0.001); paint() }, 60);", 'phone.owed = true')
    if visor: change(g, 'on a touch screen its page hides the HUD: no glass then', 'now.clear ? visor.panes() : []', "now.clear && !(phone?.out && stage.classList.contains('touch')) ? visor.panes() : []")
    change(g, 'one step of time, just before the game’s', 'play.step(dt); if (play.again)', 'phone?.step(dt, play); play.step(dt); if (play.again)')
    if not computer: change(g, 'the site stands between the game and its HUD, and hears what concerns it', 'play = new Play(world, page, t.game)', 'harbour = site(t.game); play = new Play(world, harbour.over(page), t.game); harbour.play = play')
    change(g, 'the phone', 'play.step(1 / 60);', "if (picture) { phone = new Phone({ picture, stage, deck: $('.deck'), " + ('' if visor else "before: $('.glass'), ") + "src: `${here}harbour/harbour.html?lang=${lang}`, title: t.phone, calm, turn: given }); picture.extras.push(phone); harbour.show(phone.frame) }\n    play.step(1 / 60);", 'phone = new Phone(')
    if computer: change(g, 'the laptop: from here on `desk` is both screens', 'harbour.show(desk.frame) }', "harbour.show(desk.frame)\n      const lid = shining(new Screen({ ...LAPTOP, picture, canvas, src: `${here}harbour/harbour.html?lang=${lang}`, title: t.laptop, calm, turn: sat, again: () => paint() })); picture.extras.push(lid); harbour.show(lid.frame); desk = several(desk, lid)\n    }", 'desk = several(desk, lid)')
    change(g, 'for the tests', 'get test() { return { play, picture, page, world,', 'get test() { return { play, picture, page, world, phone,' + ('' if computer else ' harbour,'))

    # ---- game.css
    c, before = 'game.css', '/* what one presses */\n' if visor else '/* four threads between the corners'
    change(c, 'the frame of the phone', before, """/* the phone in the hand: its page is laid on the glass by a matrix (phone.js), and never leaves the picture */
.game-section .phone{position:absolute;inset:0;overflow:hidden;border-radius:12px;pointer-events:none}.game-section .phone div{position:absolute;left:0;top:0;transform-origin:0 0;overflow:hidden;background:#0B1216;pointer-events:auto}.game-section .phone iframe{pointer-events:auto;border-radius:0}.game-section .lifted .phone{transform:translateZ(1px)}
.game-section .playing.reading .picture{cursor:grab}.game-section .playing.reading .picture:active{cursor:grabbing}
""" + ('\n' if visor else '') + before, '/* the phone in the hand')
    change(c, 'the small button', '.game-section .leave{position:absolute;', '.game-section .pocket{position:absolute;right:26px;bottom:194px;width:56px;height:56px;border-radius:50%;display:none;place-items:center;background:#ffffffe6}.game-section .pocket img{width:34px}.game-section .touch.playing .pocket{display:grid}.game-section .touch.reading :is(.act,.pocket){display:none}.game-section .leave{position:absolute;', '.game-section .pocket{')
    change(c, 'on a small screen (in the block `max-width:860px`): the cross in the corner, and no HUD over the site', '  .game-section .about{left:18px;right:18px;', '  .game-section .touch.reading .leave{left:auto;right:6px;top:6px;margin:0}' + ('.game-section .stage>iframe{transition:opacity .25s}.game-section .touch.reading>iframe{opacity:0}' if visor else '.game-section .glass{transition:transform var(--slow),background-color .6s,box-shadow .6s,opacity .25s}.game-section .touch.reading .glass{opacity:0}') + '\n  .game-section .about{left:18px;right:18px;', '.touch.reading .leave{')
    return all_


def join(folder, write=True, say=print):
    texts = {f: open(os.path.join(folder, f), encoding='utf-8').read() for f in FILES}
    visor, computer = 'new Visor(' in texts['game.js'], 'new Screen(' in texts['game.js']
    if any('phone.js' in texts[f] for f in ['game.js', 'world.js']): say('(the phone is already in this folder: only what is missing is added)')
    done = there = lost = 0
    for file, why, old, new, sign in changes(visor, computer):
        s = texts[file]
        if (new and sign in s) or (not new and old not in s): there += 1; continue
        if s.count(old) != 1: lost += 1; say(f'NO PLACE in {file} ({s.count(old)} found): {why}\n  look for  {old!r}\n  put       {new!r}'); continue
        texts[file] = s.replace(old, new); done += 1
    if write:
        for f, s in texts.items(): open(os.path.join(folder, f), 'w', encoding='utf-8').write(s)
        for f in ['phone.js', 'laptop.js', 'hud/art/phone.svg']:
            if (f != 'laptop.js' or computer) and os.path.abspath(folder) != HERE: shutil.copyfile(os.path.join(HERE, f), os.path.join(folder, f))
    say(f'{done} changes, {there} already there, {lost} without a place (visor: {visor}, old computer: {computer})')
    return lost


if __name__ == '__main__':
    if len(sys.argv) < 2: print(__doc__); sys.exit(1)
    sys.exit(1 if join(sys.argv[1], '--try' not in sys.argv) else 0)
