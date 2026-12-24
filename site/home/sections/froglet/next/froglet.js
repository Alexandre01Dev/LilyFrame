// "Written in Froglet": one file on the night, and the window it makes beside it, running. They are the same thing seen twice: point at
// one, its place in the other lights up; use the window, and the values beside the code change; change the code, and the window follows.
//   froglet(root, { lang }) fills the empty section `root` and gives { pause, resume }.
// The code shown is the file itself (app/<lang>/record.fletx and record.moss), fetched; the window is what frog wrote from it (app/build.sh).
import { paint } from '../../../code.js'

const SITE = '/', FILES = ['record.fletx', 'record.moss'], FIRST = 1 // the track the arm settles on when one arrives
export const strings = {
  en: {
    title: ['Written in', 'Froglet.'], learn: 'Learn Froglet', back: 'Back to the start', hint: 'Change this 4',
    lead: 'This file is this application. Point at a line to see the part it makes, or click a track to put the needle on it. Change a value underlined in green: the window follows.',
    touch: 'This file is this application. Touch a line to see the part it makes, or a track to put the needle on it. Change a value underlined in green: the window follows.',
    others: 'Your program is in {}? It can open a Froglet page too, on macOS for now.', or: ' or ', from: '{} opens hud.fletx, a health bar and a bag written in Froglet.',
    soon: ['C#, Rust, Swift, Avalonia and Godot\u00a0.NET\u00a0too.', 'Unity and Unreal Engine\u00a05: written, not tried in the editor yet.'],
    // said aloud only
    files: 'The two files of the application', keys: 'the up and down arrows light the part of the window each line makes',
    window: 'The application, running: a record and its five tracks', minutes: 'minutes', name: 'the name of the record',
  },
  fr: {
    title: ['Écrit en', 'Froglet.'], learn: 'Apprendre Froglet', back: 'Revenir au début', hint: 'Changez ce 4',
    lead: 'Ce fichier est cette application. Passez sur une ligne pour voir ce qu’elle dessine, ou cliquez sur un morceau pour y poser l’aiguille. Changez une valeur soulignée en vert\u00a0: la fenêtre suit.',
    touch: 'Ce fichier est cette application. Touchez une ligne pour voir ce qu’elle dessine, ou un morceau pour y poser l’aiguille. Changez une valeur soulignée en vert\u00a0: la fenêtre suit.',
    others: 'Votre programme est en {}\u00a0? Il peut aussi ouvrir une page Froglet, sur macOS pour l’instant.', or: ' ou ', from: '{} ouvre hud.fletx, une barre de vie et un sac écrits en Froglet.',
    soon: ['C#, Rust, Swift, Avalonia et Godot\u00a0.NET\u00a0aussi.', 'Unity et Unreal Engine\u00a05\u00a0: écrit, pas encore essayé dans l’éditeur.'],
    files: 'Les deux fichiers de l’application', keys: 'les flèches haut et bas éclairent la partie de la fenêtre que dessine chaque ligne',
    window: 'L’application en marche\u00a0: un disque et ses cinq morceaux', minutes: 'minutes', name: 'le nom du disque',
  },
}

// ---- the parts of the window each line makes: the first rule that fits. A line is read with the head of its block before it:
// "style arm     ::before {". A track is named by its own title.
const BAND = /{for|s\.band|before\(track\)|s\.groove|track\.title|<\/button>}/
const MAKES = {
  'record.fletx': [
    [/Track\(title: "/, null],
    [/state spin/, ['playing', 'arm']],
    [/state needle|--needle|s\.arm/, ['arm']],
    [/derived now/, ['playing']],
    [/derived time|setInterval|s\.time/, ['time']],
    [/s\.lamp/, ['lamp']],
    [/s\.label|s\.name/, ['label']],
    [/^(record|const|fun before)|s\.light/, ['tracks']],
    [BAND, ['tracks']],
    [/s\.deck/, ['window', 'deck']],
    [/\S/, ['window']],
  ],
  'record.moss': [
    [/^tokens .*vinyl:/, ['silent']],
    [/^tokens .*play:/, ['playing']],
    [/^tokens .*paper:/, ['label']],
    [/^tokens .*(size|\/\/)/, ['tracks']],
    [/^page +(button|b) |^style circle/, ['tracks', 'label']],
    [/^style band .*variant/, ['playing']],
    [/^style (band|groove|light)/, ['tracks']],
    [/^style lamp/, ['lamp']],
    [/^style (label|name)/, ['label']],
    [/^style time/, ['time']],
    [/^style arm/, ['arm']],
    [/^page +body|^style deck/, ['window', 'deck']],
    [/\S/, ['window']],
  ],
}

// ---- other colours for the three of the sheet; the first one is the file's own
const POTS = {
  vinyl: ['#1A1F4E', '#0B4152', '#0C3F35', '#5B1226', '#3D1446', '#2A2C34'],
  play: ['#FFC24D', '#FF8A5B', '#FF9CC2', '#8FD8FF', '#8FE3A8', '#F4EFE4'],
  paper: ['#F78BB6', '#FF7A59', '#FFD84F', '#9BE0C0', '#BFD0FF', '#F4EFE4'],
}

// ---- the other languages: lines of the repository's examples as they are, their common margin taken off. All five open bindings/examples/hud.fletx.
const HOSTS = [
  { name: 'Python', language: 'python', path: 'bindings/python/examples/bag.py', lines: String.raw`with lilyframe.Page.open(HERE.parents[1] / "examples" / "hud.fletx", 292, 170, scale=2, transparent=True) as hud:
    # What the page may ask of this program.
    hud.define("price", lambda item: PRICES[item])
    hud.define("use", lambda item: print("the player uses:", item))

    # What this program gives the page.
    hud.set("health", 25)
    hud.set("items", [{"name": "Sword", "count": 1, "rank": "epic"}, {"name": "Potion", "count": 5, "rank": "common"}])
    hud.wait()` },
  { name: 'C++', language: 'c', path: 'bindings/c/examples/hud.cpp', lines: String.raw`auto hud = lilyframe::Page::open(argv[1], {292, 170, 2});

// What the page may ask of this program.
hud.define("price", [&](std::string item) { return prices.at(item); });
hud.define("use", [&](std::string name) {
    std::cout << "the player uses " << name << "\n";
    for (Item &item : bag) item.count -= item.name == name;
    hud.set("items", bag);
});
hud.on_change("health", [](int now) { std::cout << "health is " << now << "\n"; });` },
  { name: 'C', language: 'c', path: 'bindings/c/example.c', lines: String.raw`must(lfe_view_create(LFE_ABI_VERSION, &options, &hud));
must(lfe_view_open(hud, argv[1]));
must(lfe_view_define(hud, "price", price, NULL));
must(lfe_view_define(hud, "use", use, &used));

/* What this program gives the page: a whole number, and a list of records in JSON. */
const char *items = "[{\"name\": \"Sword\", \"count\": 1, \"rank\": \"epic\"}, {\"name\": \"Potion\", \"count\": 5, \"rank\": \"common\"}]";
must(lfe_view_set_int(hud, "health", 25));
must(lfe_view_set(hud, "items", items, (uint32_t)strlen(items)));` },
  { name: 'Java', language: 'java', path: 'bindings/java/example/Hud.java', lines: String.raw`LilyFramePanel panel = new LilyFramePanel(pages.resolve("hud.fletx"), new Page.Options(292, 260).transparent().watch());
Page hud = panel.page();
Bag bag = new Bag();
hud.define("price", bag::price);
hud.define("use", (String name) -> {
    bag.take(name);
    hud.set("items", bag.items);
    hud.set("health", Math.min(100, hud.get("health", Integer.class) + 20));
});
hud.set("items", bag.items);` },
  { name: 'Node', language: 'js', path: 'bindings/node/examples/hud.mjs', lines: String.raw`using hud = await Page.open(new URL('../../examples/hud.fletx', import.meta.url), { width: 292, height: 170, scale: 2, transparent: true });

// What the page may ask of this program.
hud.define('price', (name) => prices[name]);
hud.define('use', (name) => {
  take(name);
  hud.set('items', bag);
  hud.send('heal', 20);
});
hud.on('change', ({ name, value }) => console.log(` + '`${name} is now ${value}`));' },
]

// ---- a change of the code, made in what frog wrote, at the very place where frog writes it from the source
// Numbers: the instruction that loads the minutes of a track is given a constant of its own.
export function withMinutes(js, minutes) {
  const from = js.indexOf('run({') + 4, to = js.lastIndexOf('});') + 1, program = JSON.parse(js.slice(from, to))
  const { ops, records, consts, code } = program, op = name => ops.indexOf(name)
  const track = records.findIndex(([name]) => name === 'Track'), fields = records[track][1], last = fields.length - fields.indexOf('minutes')
  let k = 0
  for (let i = 0; i < code.length; i += 3) if (code[i] === op('MakeRecord') && code[i + 1] === track) {
    const held = code[i - 3 * last + 1] // the global this field was kept in
    let j = i
    while (code[j] !== op('StoreGlobal') || code[j + 1] !== held) j -= 3
    while (code[j] !== op('LoadConstant')) j -= 3
    if (consts[code[j + 1]] !== minutes[k]) code[j + 1] = consts.push(minutes[k]) - 1
    k++
  }
  return js.slice(0, from) + JSON.stringify(program) + js.slice(to)
}
// Colours: every place where the sheet's compiler wrote one of them, all in one pass.
export function withColours(css, was, is) {
  const by = Object.fromEntries(Object.keys(was).map(k => [was[k].toLowerCase(), is[k].toLowerCase()]))
  return css.replace(/#[0-9a-f]{6}\b/g, colour => by[colour] ?? colour)
}

// Froglet's colours, with three rules the shared code.js has not yet: a tag closed right after a word, `class` in a tag, accents
const screen = source => paint(source, 'froglet')
  .replace(/<span class="c-op">&lt;<\/span><span class="c-op">\/<\/span>(\w+)/g, '<span class="c-tg">&lt;/$1</span>')
  .replace(/<span class="c-kw">class<\/span>(?=<span class="c-op">=)/g, '<span class="c-at">class</span>')
  .replace(/<span class="c-op">([À-ÿ’])<\/span>/g, '$1')
const text = url => fetch(url).then(r => { if (!r.ok) throw Error(`${url}: ${r.status}`); return r.text() })
const wait = ms => new Promise(ok => setTimeout(ok, ms))

export function froglet(root, { lang = 'en' } = {}) {
  if (!strings[lang]) lang = 'en'
  const t = strings[lang], base = new URL(`app/${lang}/`, import.meta.url).href
  const hosts = HOSTS.map(({ name }, i) => `<button type="button" aria-expanded="false" data-host="${i}">${name}</button>`)
  root.classList.add('froglet-section')
  root.innerHTML = `<div class="stage"><svg class="beams" aria-hidden="true"></svg>
<div class="head"><h2>${t.title[0]} <b>${t.title[1]}</b></h2><p class="lead">${matchMedia('(hover:none)').matches ? t.touch : t.lead}</p><a class="learn" href="${SITE}${lang}/index.html">${t.learn}</a></div>
<div class="file"><div class="tabs"><div role="tablist" aria-label="${t.files}">${FILES.map(f => `<button type="button" role="tab"><span>${f}</span></button>`).join('')}</div>
<button type="button" class="again" hidden>${t.back}</button></div>
${FILES.map(f => `<pre class="code" tabindex="0" role="group" aria-label="${f}: ${t.keys}"></pre>`).join('')}</div>
<div class="glow"></div><div class="app"><iframe title="${t.window}"></iframe><svg class="shade" aria-hidden="true"><mask id="froglet-open"><rect width="100%" height="100%" fill="#fff"/><path fill-rule="evenodd"/><path/></mask><rect width="100%" height="100%" mask="url(#froglet-open)"/></svg><i></i></div></div>
<div class="others"><p>${t.others.replace(/\{\}(\s?\?)/, (_, mark) => hosts.slice(0, -1).join(', ') + t.or + `<span class="keep">${hosts.at(-1)}${mark}</span>`)}</p>
<div class="fold"><div><p></p><pre></pre></div></div><p class="soon">${t.soon.join('<br>')}</p></div><p class="aloud" aria-live="polite"></p>`

  const $ = s => root.querySelector(s), $$ = s => [...root.querySelectorAll(s)]
  const stage = $('.stage'), app = $('.app'), frame = $('iframe'), beams = $('.beams'), [rings, shapes] = $$('.shade path'), again = $('.again')
  const files = $$('.code').map((pre, i) => ({ name: FILES[i], pre, tab: $$('[role=tab]')[i], lines: [] })), wide = matchMedia('(min-width:1180px)')
  let file = files[0]               // the file one reads
  let view, doc, page               // the running window: its window, its document, the <main> of the program
  let built, wanted                 // what the files say, and what the code says now
  let lifted = '', plate            // the class of the arm while it is lifted, as the program opens; the name on the label, in the page's template
  let target = null, caret = null   // what is pointed at now, and where the light stays afterwards
  let awake = true, seen = false, finger = false, leaving = 0
  let mouse = '', from = NaN        // where the mouse was last; where the page was when one pointed at a line, for scrolling puts that light out

  // ---- the code: each line is painted, knows the parts it makes, and holds what can be changed
  function field(kind, key, value, label) {
    const number = kind === 'minutes' ? ` inputmode="numeric" aria-valuenow="${value}" aria-valuemin="1"` : ''
    return `<span class="edit c-${kind === 'name' ? 'pl' : 'nu'}" contenteditable="plaintext-only" spellcheck="false" autocapitalize="off" autocorrect="off"`
      + ` enterkeyhint="done" role="${number ? 'spinbutton' : 'textbox'}"${number} aria-label="${label}" data-kind="${kind}" data-key="${key}">${value}</span>`
  }
  const pot = (key, colour, k) => `<button type="button" role="radio" aria-checked="${!k}" aria-label="${colour}" tabindex="${k ? -1 : 0}"`
    + ` data-token="${key}" data-colour="${colour}"><i style="background:${colour}"></i></button>`
  function write(f, source) {
    const moss = f.name.endsWith('.moss'), painted = (moss ? paint(source, 'moss') : screen(source)).split('\n')
    let block = ''
    f.lines = source.replace(/\n$/, '').split('\n').map((line, i) => {
      if (/^\w/.test(line)) block = line.replace(/ ?{.*/, ' ')
      const full = line.trim() && block + line, rule = MAKES[f.name].find(([rule]) => rule.test(full)), indent = line.match(/^ */)[0].length
      const track = line.match(/Track\(title: "(.+?)".*minutes: (\d+)/), name = line.match(/s\.name}>([^<]+)/), value = line.match(/(?:state|derived) (\w+)/), token = moss && line.match(/^ +(\w+): (#\w{6})$/)
      let html = painted[i].slice(indent), beside = ''
      if (track) html = html.replace(`<span class="c-nu">${track[2]}</span>`, field('minutes', track[1], track[2], `${track[1]}, ${t.minutes}`)).replace('minutes', '<span class="keep">minutes') + '</span>'
      if (name) html = html.replace(`</span>${name[1]}<`, `</span>${field('name', 'name', name[1], t.name)}<`)
      if (token) html = html.replace(/<span class="c-nu">(<i[^>]*><\/i>)[^<]*<\/span>/, (_, chip) => chip.replace('<i', `<i data-chip="${token[1]}"`) + field('colour', token[1], token[2], token[1]))
      else html = html.replace(/<i class="c-chip"[^>]*><\/i>/g, '') // light and shade have no colour worth a chip
      if (token) beside = `<span class="aside pots" role="radiogroup" aria-label="${token[1]}">${POTS[token[1]].map((colour, k) => pot(token[1], colour, k)).join('')}</span>`
      if (value) beside = `<span class="aside now" data-value="${value[1]}"></span>`
      const el = document.createElement('span'); el.className = 'line'; el.style.setProperty('--in', indent)
      el.innerHTML = `<span class="ink">${indent ? `<span class="in">${' '.repeat(indent)}</span>` : ''}<span class="src">${html}</span>${beside}</span>\n`
      return { el, ink: el.firstChild, text: line, full, makes: rule ? rule[1] ?? [track[1]] : [] }
    })
    f.pre.replaceChildren(...f.lines.map(l => l.el))
    for (const el of f.pre.querySelectorAll('.edit')) if (el.contentEditable !== 'plaintext-only') el.contentEditable = 'true' // (an older browser)
  }

  // ---- the window: where each part is now, and the colour of the light it gives. The circles of the record have one centre, under the window.
  const bands = () => [...page.querySelectorAll('button')].slice(0, -1), label = () => [...page.querySelectorAll('button')].at(-1)
  const clock = () => page.firstElementChild, light = () => label().previousElementSibling, arm = () => page.lastElementChild
  const titleOf = band => band.querySelector('b').textContent, given = (el, name) => +el.style.getPropertyValue(name) // a number the program gives its sheet
  const turning = () => arm().className !== lifted, needle = () => given(doc.body, '--needle')
  const under = () => bands().findLastIndex(b => given(b, '--at') <= needle()) // the track where the needle is
  const W = () => app.clientWidth, H = () => app.clientHeight, radius = el => parseFloat(view.getComputedStyle(el).width) / 2
  const height = r => H() * 1.25 - Math.sqrt(Math.max(0, r * r - W() ** 2 / 4)) // where a circle meets the left edge
  function places(part) {
    const all = bands(), edges = [...all, label()].map(radius), now = turning() ? under() : -1
    if (part === 'time') { const { left, right, top, bottom } = clock().getBoundingClientRect(); return [{ left: left - 10, right: right + 10, top: top - 6, bottom: bottom + 6, light: 'deck' }] }
    if (part === 'deck') return [{ top: 0, bottom: height(edges[0]), light: 'deck' }]
    if (part === 'arm' || part === 'lamp') return [{ part }] // (they are at the far side: no beam)
    const ring = (from, to, light) => ({ from, to, top: height(from), bottom: Math.min(H(), height(to)), light })
    if (part === 'label') return [ring(edges.at(-1), 0, 'paper')]
    const which = { tracks: () => true, playing: k => k === now, silent: k => k !== now }[part] ?? (k => titleOf(all[k]) === part)
    return all.map((_, k) => which(k) && ring(edges[k], edges[k + 1], k === now ? 'play' : 'vinyl')).filter(Boolean).reduce((list, r) => { // neighbours of one colour make one
      const last = list.at(-1)
      if (last?.to === r.from && last.light === r.light) Object.assign(last, { to: r.to, bottom: r.bottom }); else list.push(r)
      return list
    }, [])
  }
  // The openings of the shade: rings are cut one out of the other, the rest are plain shapes.
  const circle = r => r ? `M${W() / 2 - r} ${H() * 1.25}a${r} ${r} 0 1 1 ${2 * r} 0a${r} ${r} 0 1 1 ${-2 * r} 0Z` : ''
  const spot = (r, degrees) => `${W() / 2 + r * Math.sin(degrees * Math.PI / 180)} ${H() * 1.25 - r * Math.cos(degrees * Math.PI / 180)}`
  function corners(style, around = new DOMMatrix()) { // a box as its sheet turns it, 4 px larger, and the turn itself for what it holds
    const [left, top, width, height] = ['left', 'top', 'width', 'height'].map(name => parseFloat(style[name])), [x, y] = style.transformOrigin.split(' ').map(parseFloat)
    const turn = around.translate(left + x, top + y).multiply(new DOMMatrix(style.transform)).translate(-x, -y)
    const at = (x, y) => { const p = turn.transformPoint({ x, y }); return `${p.x} ${p.y}` }
    return { turn, path: `M${at(-4, -4)}L${at(width + 4, -4)}L${at(width + 4, height + 4)}L${at(-4, height + 4)}Z` }
  }
  function shape({ part, left, right, top, bottom }) {
    if (part === 'arm') { const head = corners(view.getComputedStyle(arm())); return head.path + corners(view.getComputedStyle(arm(), '::before'), head.turn).path }
    if (part === 'lamp') { const R = radius(bands()[0]), r = radius(label()); return `M${spot(R, 9)}A${R} ${R} 0 0 1 ${spot(R, 31)}L${spot(r, 31)}A${r} ${r} 0 0 0 ${spot(r, 9)}Z` }
    return `M${left} ${top}H${right}V${bottom}H${left}Z`
  }
  function partAt({ target: el, clientX: x, clientY: y }) {
    const button = el.closest('button'), time = clock().getBoundingClientRect()
    return button === label() ? 'label' : button ? titleOf(button) : x < time.right + 10 && y < time.bottom + 6 ? 'time' : 'deck'
  }
  function linesOf(part) { // the lines that answer for a part of the window
    const track = bands().some(b => titleOf(b) === part), maker = file === files[0] ? BAND : /^style band/
    return file.lines.filter(l => l.makes.includes(part) || track && maker.test(l.full))
  }
  const lineOf = el => file.lines.find(l => l.el.contains(el)), partsOf = line => { // while it is stopped, no track plays and the arm is away
    const parts = line.makes.filter(part => turning() || part !== 'playing' && part !== 'arm'); return parts.length ? parts : ['window']
  }

  // ---- pointing: a line lights its parts, a part lights its lines
  function point(next) {
    stay(); if (next !== target) from = NaN
    target = next
    const line = next?.line, whole = !!line && partsOf(line)[0] === 'window', changing = !!line?.el.contains(document.activeElement) // one wants to see the window whole
    const lit = !next ? [] : line ? [line] : linesOf(next.part)
    if (next && !whole) caret = next
    for (const l of file.lines) l.el.classList.toggle('lit', lit.includes(l))
    file.pre.classList.toggle('pointing', !!next)
    for (const [name, on] of Object.entries({ pointed: next, whole, shaded: line && !whole && !changing })) stage.classList.toggle(name, !!on)
    draw()
  }
  const rest = () => { const line = $('.edit:focus') && lineOf(document.activeElement); point(line ? { line } : null) } // back to what is being typed
  const show = next => { point(next); from = scrollY }
  const stay = () => { clearTimeout(leaving); leaving = 0 }, leave = () => { leaving ||= setTimeout(rest, 150) } // time to go from a line to the window

  // the shade over the window, open at the parts; and one beam from each part to each run of lines, behind their text
  const paths = []
  function draw() {
    const now = target ?? caret; if (!page || !now) return
    const lines = now.part ? linesOf(now.part) : [now.line], parts = now.part ? [now.part] : partsOf(now.line), lit = parts[0] === 'window' ? [] : parts.flatMap(places)
    if (target?.line) { rings.setAttribute('d', lit.map(p => circle(p.from) + circle(p.to)).join('')); shapes.setAttribute('d', lit.filter(p => !p.from).map(shape).join('')) }
    if (!wide.matches) return
    const area = stage.getBoundingClientRect(), win = app.getBoundingClientRect(), edge = win.left - area.left, runs = []; let k = 0
    for (const l of lines) {
      const r = l.el.getBoundingClientRect(), top = r.top - area.top, bottom = r.bottom - area.top, right = l.ink.getBoundingClientRect().right - area.left + 14, last = runs.at(-1)
      if (last && Math.abs(last.bottom - top) < 2) { last.bottom = bottom; last.right = Math.max(last.right, right) } else runs.push({ top, bottom, right })
    }
    for (const run of runs) for (const b of lit.filter(b => b.light && b.bottom - b.top > 1)) {
      const top = win.top - area.top + b.top, bottom = win.top - area.top + b.bottom, x = Math.min(run.right, edge - 24), bend = (edge - x) * .56
      const path = paths[k] ??= beams.appendChild(document.createElementNS('http://www.w3.org/2000/svg', 'path')); k++
      path.setAttribute('d', `M-16 ${run.top}H${x}C${x + bend} ${run.top} ${edge - bend} ${top} ${edge + 1} ${top}V${bottom}C${edge - bend} ${bottom} ${x + bend} ${run.bottom} ${x} ${run.bottom}H-16Z`)
      path.setAttribute('fill', `url(#froglet-${b.light})`)
    }
    for (; k < paths.length; k++) paths[k].setAttribute('d', '')
  }
  // the light is strong at the window and fades to the margin; its colours are those of the sheet
  function lamps() {
    const stops = [[0, 0], [.2, .075], [.66, .1], [.86, .2], [1, .58]], colours = { play: 'var(--play)', paper: 'var(--paper)', vinyl: 'color-mix(in srgb,var(--vinyl) 45%,#C6D6FF)', deck: '#D5E0E2' }
    paths.length = 0
    beams.innerHTML = `<defs>${Object.entries(colours).map(([name, colour]) => `<linearGradient id="froglet-${name}" gradientUnits="userSpaceOnUse" x1="0" y1="0" x2="${app.offsetLeft}" y2="0">${
      stops.map(([at, opacity]) => `<stop offset="${at}" style="stop-color:${colour};stop-opacity:${opacity}"/>`).join('')}</linearGradient>`).join('')}</defs>`
  }

  // ---- the values of now, read from the running window
  let heard = ''
  function read() {
    const k = under(), turns = turning(), [minutes, seconds] = clock().textContent.split(':')
    bands().forEach((b, i) => b.setAttribute('aria-pressed', turns && i === k)); label().setAttribute('aria-pressed', turns) // for those who listen to the page
    const values = { spin: turns, needle: needle(), now: titleOf(bands()[k]), time: minutes * 60 + +seconds }
    for (const el of $$('.now')) {
      const value = String(values[el.dataset.value]), was = el.textContent; if (was === value) continue
      el.textContent = value; el.classList.remove('new'); if (was && +value !== +was + 1) { void el.offsetWidth; el.classList.add('new') } // (a second that goes by is not news)
    }
    const now = `${turns} ${k}`; if (now === heard) draw(); else { heard = now; point(target) }
  }
  const same = () => [wanted.name, wanted.minutes, Object.values(wanted.colours)].join() === [built.name, built.minutes, Object.values(built.colours)].join()
  const watcher = new MutationObserver(read), watch = () => watcher.observe(page, { subtree: true, childList: true, characterData: true, attributes: true, attributeFilter: ['class'] })

  // ---- the window follows the code
  // A colour changes the sheet alone: the application goes on.
  let sheet
  function dress() {
    const link = doc.querySelector('link[href="record.css"]')
    if (!sheet) { sheet = doc.createElement('style'); link.after(sheet) }
    sheet.textContent = withColours(built.css, built.colours, wanted.colours); link.disabled = true
    for (const [key, colour] of Object.entries(wanted.colours)) root.style.setProperty(`--${key}`, colour)
    for (const chip of $$('[data-chip]')) chip.style.background = wanted.colours[chip.dataset.chip]
    for (const el of $$('[data-token]')) el.setAttribute('aria-checked', el.dataset.colour === wanted.colours[el.dataset.token])
    again.hidden = same(); draw()
  }
  // The name is written once: in the page's template, and on the label. The record goes on.
  function rename(name) {
    plate.textContent = label().querySelector('b').textContent = name
    wanted.name = name; again.hidden = same()
  }
  // A number starts the program again, out of sight. What one had done is done again in it: the track pressed, its seconds gone by, the label.
  // Then its page takes the place of the first one, with the sizes that one had, and goes to its own: one sees the band widen.
  let busy = null, asked = false
  const numbers = () => ({ side: given(page, '--side'), needle: needle(), at: bands().map(b => given(b, '--at')) })
  function lay({ side, needle, at }) { // the page of the program with other numbers: what it holds of each track keeps its place in it
    const is = numbers(), put = (el, name, value) => el.style.setProperty(name, value), end = ({ at, side }, k) => at[k + 1] ?? side
    put(page, '--side', side); put(doc.body, '--needle', needle)
    bands().forEach((b, k) => { for (const el of [b, ...b.querySelectorAll('i')]) put(el, '--at', at[k] + (given(el, '--at') - is.at[k]) * (end({ at, side }, k) - at[k]) / (end(is, k) - is.at[k])) })
  }
  function restart(told) {
    asked = true
    return busy ??= (async () => {
      for (; asked; told = null) {
        asked = false
        const was = numbers(), old = page, { track, time, spin } = told ?? { track: under(), time: was.needle - was.at[under()], spin: turning() }
        const turn = new DOMMatrix(view.getComputedStyle(light()).transform), angle = (Math.atan2(turn.b, turn.a) / Math.PI / 2 + 1) % 1
        const script = doc.createElement('script'), ran = new Promise(ok => view.addEventListener('ran', ok, { once: true })), own = view.setInterval; let second
        for (let id = view.setTimeout(String, 0); id; id--) view.clearInterval(id) // the clock of the program that goes
        view.setInterval = (f, ms) => { second = f; return own.call(view, f, ms) }
        script.type = 'module'; script.textContent = withMinutes(built.js, wanted.minutes) + '\ndispatchEvent(new Event("ran"))'
        watcher.disconnect(); doc.documentElement.classList.add('swap'); doc.body.append(script); await ran
        page = [...doc.querySelectorAll('main')].at(-1); view.setInterval = own; void view.getComputedStyle(light()).transform
        const next = () => wait(0) // the program writes its page at the next turn
        bands()[track].click(); await next()
        for (let k = Math.min(time, wanted.minutes[track] * 60 - 1); k > 0; k--) second()
        const turns = light().getAnimations().find(a => a.transitionProperty === 'transform'); if (turns) turns.currentTime = angle * 12000 // twelve seconds a turn: the light goes on from where it was
        if (!spin) { await next(); label().click() }
        await next()
        const is = numbers(), all = [page, ...page.querySelectorAll('[style]')], written = all.map(el => el.style.cssText)
        lay(was); old.remove(); script.remove(); watch(); void page.offsetHeight
        doc.documentElement.classList.remove('swap'); all.forEach((el, k) => { el.style.cssText = written[k] }); doc.body.style.setProperty('--needle', is.needle)
      }
      busy = null; again.hidden = same(); heard = ''; read(); keep()
    })()
  }

  // ---- the places that can be changed: only what the program can hold is kept, and it is applied as it is typed
  const KEEP = {
    minutes: s => s.replace(/\D/g, '').slice(0, 2), name: s => s.replace(/[<>{}&\n"]/g, '').slice(0, 11),
    colour: s => ('#' + s.replace(/[^0-9a-f]/gi, '').slice(0, 6)).toUpperCase(),
  }
  const valueIn = (code, { kind, key }) => kind === 'minutes' ? String(code.minutes[built.tracks.indexOf(key)]) : kind === 'name' ? code.name : code.colours[key]
  function apply(el, value) {
    const { kind, key } = el.dataset; if (value === valueIn(wanted, el.dataset)) return
    $('.hint')?.remove()
    if (kind === 'colour') { wanted.colours[key] = value; return dress() }
    if (kind === 'name') return rename(value)
    wanted.minutes[built.tracks.indexOf(key)] = +value; el.setAttribute('aria-valuenow', value); restart()
  }
  const change = (el, value) => { el.textContent = value; apply(el, value); if (el === document.activeElement) getSelection().selectAllChildren(el) }
  let held = '' // what stood there before one began to type: a place left empty gets it back
  const tidy = () => { for (const el of $$('.edit')) if (el !== document.activeElement) el.textContent = valueIn(wanted, el.dataset) }
  root.addEventListener('input', e => {
    const el = e.target.closest?.('.edit'); if (!el || !built) return
    const { kind } = el.dataset, typed = el.textContent, kept = KEEP[kind](typed)
    if (kept !== typed) {
      const at = getSelection().focusOffset + kept.length - typed.length
      el.textContent = kept; if (kept) getSelection().collapse(el.firstChild, Math.max(0, Math.min(at, kept.length)))
    }
    if (kind === 'name') apply(el, kept); else if (kind === 'minutes' ? +kept : kept.length === 7) apply(el, kind === 'minutes' ? String(+kept) : kept)
  })

  // ---- the keyboard: in the code the arrows move the light; in a number they count; among the pots and the two files they choose
  root.addEventListener('focusin', e => {
    const el = e.target.closest('.edit'), line = lineOf(e.target)
    if (el) { held = el.textContent; requestAnimationFrame(() => getSelection().selectAllChildren(el)) }
    if (line) point({ line })
  })
  root.addEventListener('focusout', e => {
    if (!built || !e.target.closest('.code')) return
    const el = e.target.closest('.edit'); if (el && !el.textContent.trim() && el.dataset.kind !== 'colour') apply(el, held)
    tidy(); if (!e.relatedTarget?.closest?.('.code')) leave()
  })
  root.addEventListener('keydown', e => {
    const el = e.target.closest('.edit'), row = e.target.closest('[role=radiogroup],[role=tablist]')
    const step = { ArrowDown: 1, ArrowRight: 1, ArrowUp: -1, ArrowLeft: -1 }[e.key], upright = /Up|Down/.test(e.key)
    if (el) {
      if (e.key === 'Enter') { e.preventDefault(); el.blur() }
      if (e.key === 'Escape') { change(el, valueIn(built, el.dataset)); el.blur() }
      if (step && upright && el.dataset.kind === 'minutes') { e.preventDefault(); change(el, String(Math.min(99, Math.max(1, valueIn(wanted, el.dataset) - step)))) }
    } else if (row && step) {
      const all = [...row.querySelectorAll('button')], next = all[(all.indexOf(e.target) + step + all.length) % all.length]
      e.preventDefault(); next.focus(); next.click()
    } else if (step && upright && e.target === file.pre) {
      const full = file.lines.filter(l => l.makes.length), at = full.indexOf(target?.line ?? caret?.line), line = full[at < 0 ? 0 : Math.min(full.length - 1, Math.max(0, at + step))]
      e.preventDefault(); point({ line }); line.el.scrollIntoView({ block: 'nearest' }); $('.aloud').textContent = line.text.trim()
    } else if (e.key === 'Escape' && target) point(null)
  })

  // ---- the mouse and the finger. The text of a line answers, not the empty space after it: on the way to the window the light stays.
  // A page that scrolls under a mouse at rest changes nothing: only a mouse that moves points.
  const moves = e => { const here = `${e.screenX} ${e.screenY}`, moved = here !== mouse; mouse = here; return moved && e.pointerType !== 'touch' }
  root.addEventListener('pointermove', e => {
    if (!moves(e)) return
    const ink = e.target.closest('.ink'), line = ink && lineOf(ink)
    if (!line) { if (target?.line) leave() } else { stay(); if (line.makes.length && line !== target?.line) show({ line }) }
  })
  root.addEventListener('pointerleave', e => { if (e.pointerType !== 'touch') leave() })
  const down = e => { finger = e.pointerType === 'touch' }
  root.addEventListener('pointerdown', down)
  root.addEventListener('click', e => {
    const tab = e.target.closest('[role=tab]'), pot = e.target.closest('[data-token]'), host = e.target.closest('[data-host]')
    if (tab) open(files.find(f => f.tab === tab))
    else if (pot && built) { pot.focus({ preventScroll: true }); change($(`.edit[data-key="${pot.dataset.token}"]`), pot.dataset.colour); for (const p of pot.parentNode.children) p.tabIndex = p === pot ? 0 : -1 }
    else if (host) unfold(host)
    else if (e.target.closest('.again')) begin()
    else if (e.target.closest('.hint')) lineOf(e.target).el.querySelector('.edit').focus()
    else if (finger && !e.target.closest('.edit')) { const line = e.target.closest('.line') && lineOf(e.target); show(line?.makes.length && line !== target?.line ? { line } : null) }
  })
  root.addEventListener('copy', e => { // the code goes out as it is in the file, without the editor's remarks
    const range = getSelection().rangeCount && getSelection().getRangeAt(0); if (!range || !range.intersectsNode(file.pre)) return
    const part = range.cloneContents(); for (const aside of part.querySelectorAll('.aside')) aside.remove()
    e.clipboardData.setData('text/plain', part.textContent); e.preventDefault()
  })

  function open(next) { // one of the two files; the light waits on one line of it
    file = next
    for (const f of files) { f.pre.hidden = f !== file; f.tab.setAttribute('aria-selected', f === file); f.tab.tabIndex = f === file ? 0 : -1 }
    const line = file.lines.find(l => /play:/.test(l.text) || l.makes[0] === built?.tracks[FIRST]); caret = line ? { line } : null; point(null)
  }
  function unfold(host) {
    const closing = host.getAttribute('aria-expanded') === 'true', { language, path, lines } = HOSTS[host.dataset.host]
    for (const other of $$('[data-host]')) other.setAttribute('aria-expanded', other === host && !closing)
    $('.fold').classList.toggle('open', !closing); if (closing) return
    $('.fold pre').innerHTML = paint(lines, language); $('.fold p').textContent = t.from.replace('{}', path)
  }
  async function begin() { // back to the start: the code of the file, the application as it opens
    file.tab.focus({ preventScroll: true })
    wanted = { name: built.name, minutes: [...built.minutes], colours: { ...built.colours } }; stopped = false
    tidy(); dress(); rename(built.name); await restart({ track: FIRST, time: 0, spin: true }); open(file)
  }

  // ---- the files and the window, once the section comes near
  async function load() {
    const [fletx, moss, js, css] = await Promise.all(['record.fletx', 'record.moss', 'record.js', 'record.css'].map(f => text(base + f)))
    write(files[0], fletx); write(files[1], moss)
    const tracks = [...fletx.matchAll(/Track\(title: "(.+?)".*?minutes: (\d+)/g)], colours = Object.fromEntries([...moss.matchAll(/^ +(\w+): (#\w{6})$/gm)].map(m => [m[1], m[2]]))
    files[1].tab.insertAdjacentHTML('beforeend', Object.entries(colours).map(([key, colour]) => `<i data-chip="${key}" style="background:${colour}"></i>`).join(''))
    files[0].lines.find(l => l.makes[0] === tracks[FIRST][1]).ink.insertAdjacentHTML('beforeend', `<span class="aside hint">${t.hint}</span>`)

    await new Promise(ok => { frame.addEventListener('load', ok, { once: true }); frame.src = base + 'record.html' })
    view = frame.contentWindow; doc = frame.contentDocument
    const faces = doc.createElement('link'); faces.rel = 'stylesheet'; faces.href = new URL('app/faces.css', import.meta.url).href
    await new Promise(ok => { faces.onload = faces.onerror = ok; doc.head.append(faces) })
    while (!(page = doc.querySelector('main'))) await wait(20)
    await Promise.all(['400 20px Fira', '500 20px Fira'].map(face => doc.fonts.load(face))).catch(() => {})
    lifted = arm().className; plate = [...doc.querySelectorAll('template')].flatMap(t => [...t.content.querySelectorAll('b')]).find(b => b.textContent.trim())
    built = { js, css, colours, tracks: tracks.map(m => m[1]), minutes: tracks.map(m => +m[2]), name: titleOf(label()) }
    wanted = { name: built.name, minutes: [...built.minutes], colours: { ...colours } }

    const at = e => ({ part: partAt(e) })
    doc.addEventListener('pointermove', e => { if (!moves(e)) return; stay(); if (partAt(e) !== target?.part) point(at(e)) })
    doc.documentElement.addEventListener('pointerleave', e => { if (e.pointerType !== 'touch') leave() })
    doc.addEventListener('pointerdown', down); doc.addEventListener('click', e => { if (finger && e.isTrusted) show(at(e)) })
    doc.addEventListener('focusin', e => { if (e.target.matches(':focus-visible')) point(at(e)) }); doc.addEventListener('focusout', leave)
    let moving = false // while a band widens, or while the arm one points at moves, the light goes with it
    const along = () => { draw(); moving = page.getAnimations({ subtree: true }).some(a => a.effect.getComputedTiming().endTime < 2000 && a.playState !== 'finished'); if (moving) requestAnimationFrame(along) }
    doc.addEventListener('transitionrun', e => { if (!moving && (e.propertyName === 'width' || target?.line?.makes.includes('arm') && /left|top/.test(e.propertyName))) { moving = true; requestAnimationFrame(along) } })
    lamps(); watch(); read(); open(file); app.classList.add('on'); keep()
    new ResizeObserver(() => { lamps(); draw() }).observe(stage); document.fonts.ready.then(draw)
  }

  // ---- the record turns only while one can see it: the arm settles when one arrives; out of view a press on the label stops it, and starts it again
  let shown = false, begun = false, stopped = false, soon = 0
  const keep = () => { clearTimeout(soon); soon = setTimeout(settle) } // the program writes its page a moment after a press: one reads it then
  function settle() {
    if (!built || busy) return
    const here = awake && shown && !document.hidden
    if (here && !begun) { begun = true; bands()[FIRST].click() }
    else if (here && stopped) { stopped = false; if (!turning()) label().click() }
    else if (!here && turning()) { stopped = true; label().click() }
  }
  document.addEventListener('visibilitychange', keep)
  new IntersectionObserver(([e]) => { shown = e.intersectionRatio > .3; keep() }, { threshold: [0, .3, .35] }).observe(app)

  // ---- in view, the light follows the scroll; scrolling to read puts out the light of a finger, or of a line
  let due = 0
  const follow = () => { due = 0; if (target && Math.abs(scrollY - from) > 60) rest(); else draw() }
  addEventListener('scroll', () => { if (awake && seen && !due) due = requestAnimationFrame(follow) }, { passive: true })
  const near = new IntersectionObserver(([e]) => { if (e.isIntersecting) { near.disconnect(); load().catch(error => console.error('Froglet section:', error)) } }, { rootMargin: '900px 0px' })
  near.observe(root)
  new IntersectionObserver(([e]) => {
    seen = e.isIntersecting; if (e.intersectionRect.height > innerHeight * .4) stage.classList.add('on')
    if (seen) draw(); else if (target) point(null)
  }, { threshold: [0, .1, .25, .4, .6] }).observe(root)
  open(file)
  return { pause() { awake = false; point(null); keep() }, resume() { awake = true; draw(); keep() } }
}
