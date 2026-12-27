// "Written in Froglet": one file on the night, and the pond it makes beside it, running. They are the same thing seen twice: a pad is a
// line of a list. Point at one, its place in the other lights up; touch a pad, the frog goes there and the light goes to its line; change
// the code, and the pond follows.
//   froglet(root, { lang }) fills the empty section `root` and gives { pause, resume }.
// The code shown is the file itself (app/<lang>/pond.fletx and pond.moss), fetched; the pond is what frog wrote from it (app/build.sh).
import { paint } from '../../code.js'

const SITE = '/', RIBBIT = '/ribbit-kit/', FILES = ['pond.fletx', 'pond.moss'], PICTURES = ['frog.svg', 'jump.svg', 'veins.svg', 'glints.svg']
const WALK = [2, 4, 1] // the pads the frog goes to by itself when one arrives; after that it waits for the visitor
export const strings = {
  en: {
    title: ['Written in', 'Froglet.'], learn: 'Learn Froglet', back: 'Back to the start', hint: 'Change this {}', add: 'One more pad', ribbit: 'Open in Ribbit',
    lead: 'This file is this pond. Click a lily pad, or change what is underlined in green.',
    touch: 'This file is this pond. Touch a lily pad, or change what is underlined in green.',
    others: 'Your program is in {}? It can open a Froglet page too, on macOS for now.', or: ' or ', from: '{} opens hud.fletx, a health bar and a bag written in Froglet.',
    soon: ['C#, Rust, Swift, Avalonia and Godot\u00a0.NET\u00a0too.', 'Unity and Unreal Engine\u00a05: coming soon.'],
    // said aloud only
    files: 'The two files of the application', keys: 'the up and down arrows light the part of the pond each line makes',
    window: 'The application, running: a pond, its lily pads and a frog', pad: 'Lily pad', jump: 'height of the jump',
  },
  fr: {
    title: ['Écrit en', 'Froglet.'], learn: 'Apprendre Froglet', back: 'Revenir au début', hint: 'Changez ce {}', add: 'Un nénuphar de plus', ribbit: 'Ouvrir dans Ribbit',
    lead: 'Ce fichier est cet étang. Cliquez sur un nénuphar, ou changez ce qui est souligné en vert.',
    touch: 'Ce fichier est cet étang. Touchez un nénuphar, ou changez ce qui est souligné en vert.',
    others: 'Votre programme est en {}\u00a0? Il peut aussi ouvrir une page Froglet, sur macOS pour l’instant.', or: ' ou ', from: '{} ouvre hud.fletx, une barre de vie et un sac écrits en Froglet.',
    soon: ['C#, Rust, Swift, Avalonia et Godot\u00a0.NET\u00a0aussi.', 'Unity et Unreal Engine\u00a05\u00a0: bientôt.'],
    files: 'Les deux fichiers de l’application', keys: 'les flèches haut et bas éclairent la partie de l’étang que dessine chaque ligne',
    window: 'L’application en marche\u00a0: un étang, ses nénuphars et une grenouille', pad: 'Nénuphar', jump: 'hauteur du saut',
  },
}

// ---- the parts of the pond each line makes: the first rule that fits. A line is read with the head of its block before it:
// "style pad     variant low {". The line of a pad makes that pad.
const MAKES = {
  'pond.fletx': [
    [/Pad\(x:/, null],
    [/s\.ring/, 'here'],
    [/flower}|flower\)|petal|--n|in \[-/, 'flowers'],
    [/^(record|const|])|for \(pad|s\.(pad|edge|leaf)|veins|--size|<\/button>/, 'pads'],
    [/state|fun hop|back = |here = |up = |^ {4}}|effect|setAttribute|s\.frog|jump\.svg/, 'frog'],
    [/\S/, 'pond'],
  ],
  'pond.moss': [
    [/^tokens .*leaf:|^style (pad|disc|leaf|edge)/, 'pads'],
    [/^tokens .*petal:|^style (flower|petal)/, 'flowers'],
    [/^tokens .*jump:|^style frog/, 'frog'],
    [/^style ring/, 'here'],
    [/^style spot/, 'spots'],
    [/\S/, 'pond'],
  ],
}

// ---- what the visitor can add and choose: free places on the water, and other colours for the three of the sheet (the first is the file's own)
const FREE = [{ x: 54, y: 60, size: 18, flower: true }, { x: 88, y: 58, size: 16, flower: false }, { x: 66, y: 87, size: 26, flower: true }, { x: 12, y: 49, size: 16, flower: false }, { x: 90, y: 88, size: 22, flower: false }]
const POTS = {
  water: ['#0F5560', '#1C4A86', '#3D3678', '#5B2E57', '#4B5A2A', '#7A4A2B'],
  leaf: ['#2F9566', '#138A7A', '#6FAE33', '#3F7FBF', '#B7793A', '#8A5FC0'],
  petal: ['#F78BB6', '#FFC24D', '#FF7A59', '#9A8CFF', '#7FD6F2', '#F4EFE4'],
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

// ---- a change of the code, made in what frog wrote from it
// The list of the pads: where the program begins to make it, it goes instead to a list written after its last instruction, and comes back.
export function withPads(js, pads) {
  const from = js.indexOf('run({') + 4, to = js.lastIndexOf('});') + 1, program = JSON.parse(js.slice(from, to))
  const { ops, records, consts, code } = program, op = name => ops.indexOf(name), at = name => (code[name] ?? -1)
  const pad = records.findIndex(([name]) => name === 'Pad'), fields = records[pad][1], made = []
  for (let i = 0; i < code.length; i += 3) if (code[i] === op('MakeRecord') && code[i + 1] === pad) made.push(i)
  let start = made[0]; const held = at(start - 3 * fields.length + 1) // the first field of the first pad is kept in this global until the pad is made
  while (code[start] !== op('StoreGlobal') || code[start + 1] !== held) start -= 3
  while (code[start] !== op('LoadConstant')) start -= 3
  let end = made.at(-1); while (code[end] !== op('CreateList')) end += 3
  const list = code.slice(end, end + 3), record = code.slice(made[0], made[0] + 3), constant = v => { const k = consts.indexOf(v); return k < 0 ? consts.push(v) - 1 : k }
  code.splice(start, 3, op('Jump'), code.length / 3, 0)
  for (const p of pads) { for (const f of fields) code.push(op('LoadConstant'), constant(p[f]), 0); code.push(...record) }
  list[list.lastIndexOf(made.length)] = pads.length; code.push(...list, op('Jump'), end / 3 + 1, 0)
  return js.slice(0, from) + JSON.stringify(program) + js.slice(to)
}
// The tokens: every place where the sheet's compiler wrote one of them, all in one pass.
export function withTokens(css, was, is) {
  const by = Object.fromEntries(Object.keys(POTS).map(k => [was[k].toLowerCase(), is[k].toLowerCase()]))
  return css.replace(/#[0-9a-f]{6}\b/g, colour => by[colour] ?? colour).replaceAll(`-${was.jump}rem`, `-${is.jump}rem`).replaceAll(`:${was.jump}rem;`, `:${is.jump}rem;`)
}

// Froglet's colours, with three rules the shared code.js has not yet: a tag closed right after a word, `class` in a tag, accents
const screen = source => paint(source, 'froglet')
  .replace(/<span class="c-op">&lt;<\/span><span class="c-op">\/<\/span>(\w+)/g, '<span class="c-tg">&lt;/$1</span>')
  .replace(/<span class="c-kw">class<\/span>(?=<span class="c-op">=)/g, '<span class="c-at">class</span>')
  .replace(/<span class="c-op">([À-ÿ’])<\/span>/g, '$1')
const text = url => fetch(url).then(r => { if (!r.ok) throw Error(`${url}: ${r.status}`); return r.text() })
const wait = ms => new Promise(ok => setTimeout(ok, ms))

const copy = v => JSON.parse(JSON.stringify(v)), calm = matchMedia('(prefers-reduced-motion:reduce)')

export function froglet(root, { lang = 'en' } = {}) {
  if (!strings[lang]) lang = 'en'
  const t = strings[lang], base = new URL(`app/${lang}/`, import.meta.url).href
  const hosts = HOSTS.map(({ name }, i) => `<button type="button" aria-expanded="false" data-host="${i}">${name}</button>`)
  root.classList.add('froglet-section')
  root.innerHTML = `<div class="stage"><svg class="beams" aria-hidden="true"></svg>
<div class="head"><h2>${t.title[0]} <b><a class="froglet-name" href="https://froglet.run/${lang}/" aria-label="Froglet.run">${t.title[1].slice(0, -1)}<span>.</span></a></b></h2><p class="lead">${matchMedia('(hover:none)').matches ? t.touch : t.lead}</p><a class="learn" href="${SITE}${lang}/index.html">${t.learn}</a></div>
<div class="file"><div class="tabs"><div role="tablist" aria-label="${t.files}">${FILES.map(f => `<button type="button" role="tab"><span>${f}</span></button>`).join('')}</div>
<button type="button" class="again" hidden>${t.back}</button><button type="button" class="large">${t.ribbit}</button></div>
${FILES.map(f => `<pre class="code" tabindex="0" role="group" aria-label="${f}: ${t.keys}"></pre>`).join('')}</div>
<div class="app"><iframe title="${t.window}"></iframe><svg class="shade" aria-hidden="true"><mask id="froglet-open"><rect width="100%" height="100%" fill="#fff"/><path/></mask><rect width="100%" height="100%" mask="url(#froglet-open)"/></svg></div></div>
<div class="others"><p>${t.others.replace(/\{\}(\s?\?)/, (_, mark) => hosts.slice(0, -1).join(', ') + t.or + `<span class="keep">${hosts.at(-1)}${mark}</span>`)}</p>
<div class="fold"><div><p></p><pre></pre></div></div><p class="soon">${t.soon.join('<br>')}</p></div><p class="aloud" aria-live="polite"></p>`

  const $ = s => root.querySelector(s), $$ = s => [...root.querySelectorAll(s)]
  const stage = $('.stage'), app = $('.app'), frame = $('iframe'), beams = $('.beams'), hole = $('.shade path'), again = $('.again')
  const files = $$('.code').map((pre, i) => ({ name: FILES[i], pre, tab: $$('[role=tab]')[i], lines: [] })), wide = matchMedia('(min-width:1180px)')
  let file = files[0]               // the file one reads
  let view, doc, page               // the running pond: its window, its document, the <main> of the program
  let built, wanted                 // what the files say, and what the code says now: { pads, water, leaf, petal, jump }
  let target = null, caret = null   // what is pointed at now, and where the light stays afterwards
  let awake = true, seen = false, finger = false, leaving = 0, free = false // free: the visitor has touched something, the frog is theirs
  let mouse = '', from = NaN        // where the mouse was last; where the page was when one pointed at a line, for scrolling puts that light out

  // ---- the code: each line is painted, knows the part it makes, and holds what can be changed
  function field(kind, key, value, label) {
    const paint = kind === 'flag' ? 'kw' : 'nu', common = `class="edit c-${paint}" data-kind="${kind}" data-key="${key}" aria-label="${label}"`
    if (kind === 'flag') return `<button type="button" role="switch" aria-checked="${value}" ${common}>${value}</button>`
    const number = kind === 'colour' ? 'role="textbox"' : `role="spinbutton" inputmode="decimal" aria-valuenow="${value}"`
    return `<span ${common} ${number} contenteditable="plaintext-only" spellcheck="false" autocapitalize="off" autocorrect="off" enterkeyhint="done">${value}</span>`
  }
  const pot = (key, colour, k) => `<button type="button" role="radio" aria-checked="${!k}" aria-label="${colour}" tabindex="${k ? -1 : 0}" data-token="${key}" data-colour="${colour}"><i style="background:${colour}"></i></button>`
  const padText = p => `    Pad(x: ${p.x}, y: ${p.y}, size: ${p.size}, flower: ${p.flower}),`
  function line(f, source, block, painted, k) { // k: the pad this line is, if it is one
    const full = source.trim() && block + source, rule = MAKES[f.name].find(([rule]) => rule.test(full)), indent = source.match(/^ */)[0].length
    const value = source.match(/state (\w+)/), token = block.startsWith('tokens') && source.match(/^ +(\w+): (#\w{6}|[\d.]+(?=rem))/)
    let html = painted.slice(indent), beside = ''
    if (k >= 0) {
      const keys = ['x', 'y', 'size'], name = key => `${t.pad} ${k + 1}, ${key}`
      html = html.replace(/(?:<span class="c-\w+">)?(true|false)(?:<\/span>)?/, (_, v) => field('flag', `${k}.flower`, v, name('flower'))).replace(/<span class="c-nu">(\d+)<\/span>/g, (_, v) => { const key = keys.shift(); return field('number', `${k}.${key}`, v, name(key)) })
    }
    if (token?.[1] === 'jump') html = html.replace(/<span class="c-nu">[\d.]+rem<\/span>/, field('length', 'jump', token[2], t.jump) + '<span class="c-nu">rem</span>')
    else if (token) html = html.replace(/<span class="c-nu">(<i[^>]*><\/i>)[^<]*<\/span>/, (_, chip) => chip.replace('<i', `<i data-chip="${token[1]}"`) + field('colour', token[1], token[2], token[1]))
    else html = html.replace(/<i class="c-chip"[^>]*><\/i>/g, '') // the lights and the shades have no colour worth a chip
    if (token && token[1] !== 'jump') beside = `<span class="aside pots" role="radiogroup" aria-label="${token[1]}">${POTS[token[1]].map((colour, i) => pot(token[1], colour, i)).join('')}</span>`
    if (value) beside = `<span class="aside now" data-value="${value[1]}"></span>`
    if (source === ']') beside = `<button type="button" class="aside add">${t.add}</button>`
    const el = document.createElement('span'); el.className = 'line'; el.style.setProperty('--in', indent)
    el.innerHTML = `<span class="ink">${indent ? `<span class="in">${' '.repeat(indent)}</span>` : ''}<span class="src">${html}</span>${beside}</span>\n`
    for (const edit of el.querySelectorAll('span.edit')) if (edit.contentEditable !== 'plaintext-only') edit.contentEditable = 'true' // (an older browser)
    return { el, ink: el.firstChild, text: source, full, makes: rule ? rule[1] ?? k : null }
  }
  function write(f, source) {
    const moss = f.name.endsWith('.moss'), painted = (moss ? paint(source, 'moss') : screen(source)).split('\n'); let block = '', k = 0
    f.lines = source.replace(/\n$/, '').split('\n').map((l, i) => { if (/^\w/.test(l)) block = l.replace(/ ?{.*/, ' '); return line(f, l, block, painted[i], /^ +Pad\(/.test(l) ? k++ : -1) })
    f.pre.replaceChildren(...f.lines.map(l => l.el))
  }
  const codeOf = f => f.lines.map(l => ' '.repeat(l.text.match(/^ */)[0].length) + l.el.querySelector('.src').textContent).join('\n') + '\n'

  // ---- the pond: where each part is now, as an ellipse in the window, and the colour of the light it gives
  const pads = () => [...page.querySelectorAll('button')], frog = () => page.lastElementChild, on = (el, variant) => el.className.includes('-' + variant)
  const here = () => Math.max(0, pads().findIndex(b => on(b, 'low'))), back = () => on(frog(), 'back')
  function oval(el, light, { left = 0, right = 0, top = 0, bottom = 0 } = {}) {
    const r = el.getBoundingClientRect(), x0 = r.left + r.width * left, x1 = r.right - r.width * right, y0 = r.top + r.height * top, y1 = r.bottom - r.height * bottom
    return { x: (x0 + x1) / 2, y: (y0 + y1) / 2, rx: (x1 - x0) / 2, ry: (y1 - y0) / 2, light }
  }
  function places(part) {
    const all = pads().map(b => oval(b, 'leaf')), of = { pads: () => all, here: () => [all[here()]], spots: () => [...all, ...places('frog')], flowers: () => [...page.querySelectorAll('button b')].map(f => oval(f, 'petal', { left: -.35, right: -.35, top: -.1, bottom: -.1 })),
      frog: () => [oval(frog(), 'frog', back() ? { left: .08, right: .12, top: .1 } : { left: .12, right: .08, top: .1 })] }
    return typeof part === 'number' ? [all[part]].filter(Boolean) : of[part]?.() ?? []
  }
  function partAt({ target: el, clientX: x, clientY: y }) {
    const f = places('frog')[0], pad = pads().indexOf(el.closest('button'))
    return ((x - f.x) / f.rx) ** 2 + ((y - f.y) / f.ry) ** 2 < .5 ? 'frog' : pad >= 0 ? pad : 'pond'
  }
  const linesOf = part => file.lines.filter(l => l.makes === part || file === files[1] && typeof part === 'number' && l.makes === 'pads')
  const lineOf = el => file.lines.find(l => l.el.contains(el))

  // ---- pointing: a line lights its part, a part lights its lines
  function point(next) {
    stay(); if (next !== target) from = NaN
    target = next
    const whole = next && (next.line?.makes ?? next.part) === 'pond', changing = !!next?.line?.el.contains(document.activeElement) // one wants to see the pond whole
    const lit = !next ? [] : next.line ? [next.line] : linesOf(next.part)
    for (const l of file.lines) l.el.classList.toggle('lit', lit.includes(l))
    file.pre.classList.toggle('pointing', !!lit.length)
    stage.classList.toggle('pointed', !!next); stage.classList.toggle('shaded', !!next?.line && !whole && !changing)
    draw()
  }
  const rest = () => { const l = $('.edit:focus') && lineOf(document.activeElement); point(l ? { line: l } : null) } // back to what is being typed
  const show = next => { point(next); from = scrollY }
  const stay = () => { clearTimeout(leaving); leaving = 0 }, leave = () => { leaving ||= setTimeout(rest, 150) } // time to go from a line to the pond
  // where the light stays when nothing is pointed at: on the line of the pad the frog is on
  const settle = () => { caret = file.lines.find(l => file === files[0] ? l.makes === here() : /petal:/.test(l.text)) ?? null }

  // the shade over the pond, open at the parts; and one beam from each part to each run of lines, behind their text
  const paths = [], SVG = 'http://www.w3.org/2000/svg', ring = ({ x, y, rx, ry }, more = 7) => `M${x - rx - more} ${y}a${rx + more} ${ry + more} 0 1 1 ${2 * (rx + more)} 0a${rx + more} ${ry + more} 0 1 1 ${-2 * (rx + more)} 0Z`
  function draw() {
    const l = target?.line ?? (target ? null : caret); if (!page || !seen) return
    const lines = l ? [l] : target ? linesOf(target.part) : [], lit = l ? places(l.makes) : target ? places(target.part) : []
    if (target?.line) hole.setAttribute('d', [...lit, ...l.makes === here() || l.makes === 'here' ? places('frog') : []].map(p => ring(p)).join('')) // (with the frog that stands on it)
    if (!wide.matches) return
    const area = stage.getBoundingClientRect(), win = app.getBoundingClientRect(), left = win.left - area.left, top = win.top - area.top, runs = []; let k = 0
    for (const l of lines) {
      const r = l.el.getBoundingClientRect(), y0 = r.top - area.top, y1 = r.bottom - area.top, x = l.ink.getBoundingClientRect().right - area.left + 14, last = runs.at(-1)
      if (last && Math.abs(last.y1 - y0) < 2) { last.y1 = y1; last.x = Math.max(last.x, x) } else runs.push({ y0, y1, x })
    }
    for (const run of runs) for (const b of lit) {
      const cx = left + b.x, cy = top + b.y, ax = cx - b.rx * .5, ay = b.ry * .87, x = Math.min(run.x, ax - 40), bend = (ax - x) * .5
      const { path, stops } = paths[k] ??= lamp(k); k++
      path.setAttribute('d', `M-16 ${run.y0}H${x}C${x + bend} ${run.y0} ${ax - bend} ${cy - ay} ${ax} ${cy - ay}A${b.rx} ${b.ry} 0 0 0 ${ax} ${cy + ay}C${ax - bend} ${cy + ay} ${x + bend} ${run.y1} ${x} ${run.y1}H-16Z`)
      stops.setAttribute('x2', ax); stops.style.color = `var(--light-${b.light})`
    }
    for (; k < paths.length; k++) paths[k].path.setAttribute('d', '')
  }
  function lamp(k) { // the light is strong at the pad and fades to the margin
    const stops = document.createElementNS(SVG, 'linearGradient'), path = document.createElementNS(SVG, 'path')
    for (const [name, value] of Object.entries({ id: `froglet-lamp-${k}`, gradientUnits: 'userSpaceOnUse', x1: 0, y1: 0, y2: 0 })) stops.setAttribute(name, value)
    stops.innerHTML = [[0, 0], [.2, .08], [.6, .15], [.84, .27], [1, .55]].map(([at, opacity]) => `<stop offset="${at}" stop-color="currentColor" stop-opacity="${opacity}"/>`).join('')
    path.setAttribute('fill', `url(#froglet-lamp-${k})`); beams.append(stops, path); return { path, stops }
  }

  // ---- the values of now, read from the running pond
  let heard = -1
  function read() {
    const k = here(), values = { here: `pads[${k}]`, up: on(frog(), 'up'), back: back() }
    pads().forEach((b, i) => { b.setAttribute('aria-pressed', i === k); b.setAttribute('aria-label', `${t.pad} ${i + 1}`) }) // for those who listen to the page
    for (const el of $$('.now')) {
      const value = String(values[el.dataset.value]), was = el.textContent; if (was === value) continue
      el.textContent = value; el.classList.remove('new'); if (was) { void el.offsetWidth; el.classList.add('new') }
    }
    if (heard !== k) { heard = k; settle(); if (!target) draw() }
  }
  const watcher = new MutationObserver(read), watch = () => watcher.observe(page, { subtree: true, childList: true, attributes: true, attributeFilter: ['class'] })

  // ---- the pond follows the code
  const changed = () => { again.hidden = JSON.stringify(wanted) === JSON.stringify(built.says); root.classList.toggle('changed', !again.hidden) }
  let sheet // a token changes the sheet alone: the application goes on
  function dress() {
    const link = doc.querySelector('link[href="pond.css"]')
    if (!sheet) { sheet = doc.createElement('style'); link.after(sheet) }
    sheet.textContent = withTokens(built.css, built.says, wanted); link.disabled = true
    for (const key of Object.keys(POTS)) root.style.setProperty(`--${key}`, wanted[key])
    for (const chip of $$('[data-chip]')) chip.style.background = wanted[chip.dataset.chip]
    for (const el of $$('[data-token]')) el.setAttribute('aria-checked', el.dataset.colour === wanted[el.dataset.token])
    changed()
  }
  // The list of the pads starts the program again, out of sight, with the frog on its pad and turned the same way. Then its page takes the
  // place of the first one, with the sizes that one had, and goes to its own: one sees the pad grow.
  let busy = null, asked = false, growing = 0
  function restart() {
    asked = true; changed()
    return busy ??= (async () => {
      while (asked) {
        asked = false
        const old = page, was = pads().map(b => b.style.cssText), k = Math.min(here(), wanted.pads.length - 1), spot = doc.body.getAttribute('style'), html = doc.documentElement
        const facing = back(), turn = wanted.pads.findIndex(p => facing ? p.x > wanted.pads[k].x : p.x < wanted.pads[k].x)
        const own = view.setTimeout, later = [], script = doc.createElement('script'), ran = new Promise(ok => view.addEventListener('ran', ok, { once: true }))
        script.type = 'module'; script.textContent = withPads(built.js, wanted.pads) + '\ndispatchEvent(new Event("ran"))'
        frog().setAttribute('style', spot); watcher.disconnect(); html.classList.add('swap'); view.setTimeout = f => later.push(f) // the end of a hop that nobody sees comes at once
        doc.body.append(script); await ran; page = [...doc.querySelectorAll('main')].at(-1)
        for (const i of [turn, k]) if (i >= 0) { pads()[i].click(); await wait(0) } // (the program writes its page at the next turn)
        for (const f of later) f()
        await wait(0); view.setTimeout = own
        const now = pads(), aims = now.map(b => b.style.cssText); now.forEach((b, i) => { if (was[i]) b.style.cssText = was[i]; else { b.style.cssText = aims[i]; b.style.setProperty('--size', 0) } })
        frog().setAttribute('style', spot); old.remove(); script.remove(); watch(); void page.offsetHeight
        html.classList.remove('swap'); html.classList.add('grow'); now.forEach((b, i) => { b.style.cssText = aims[i] }); frog().removeAttribute('style')
        clearTimeout(growing); growing = setTimeout(() => { html.classList.remove('grow'); draw() }, 620)
      }
      busy = null; heard = -1; read(); along(600)
    })()
  }
  let until = 0, moving = 0 // while a pad grows, or while the frog one points at flies, the light goes with it
  const along = ms => { until = performance.now() + ms; moving ||= requestAnimationFrame(function step(now) { draw(); moving = now < until ? requestAnimationFrame(step) : 0 }) }

  // ---- the places that can be changed: only what the program can hold is kept, and it is applied as it is typed
  const KEEP = { number: s => s.replace(/\D/g, '').slice(0, 2), length: s => s.replace(',', '.').replace(/[^\d.]/g, '').replace(/(\..*)\./g, '$1').slice(0, 3), colour: s => ('#' + s.replace(/[^0-9a-f]/gi, '').slice(0, 6)).toUpperCase() }
  const whole = (kind, s, key) => kind === 'colour' ? s.length === 7 : s !== '' && !isNaN(s) && (!key.endsWith('size') || +s > 0)
  const valueIn = (says, { key }) => { const [k, name] = key.split('.'); return String(name ? says.pads[k]?.[name] : says[key]) }
  function apply(el, value) {
    const { kind, key } = el.dataset, [k, name] = key.split('.'); free = true; if (value === valueIn(wanted, el.dataset)) return
    $('.hint')?.remove()
    if (name) { wanted.pads[k][name] = kind === 'flag' ? value === 'true' : +value; if (kind === 'flag') el.setAttribute('aria-checked', value); else el.setAttribute('aria-valuenow', value); return restart() }
    wanted[key] = kind === 'colour' ? value : +value; dress()
    if (key === 'jump') pads()[here()].click() // one sees how high it is
  }
  const change = (el, value) => { el.textContent = value; apply(el, value); if (el === document.activeElement && el.isContentEditable) getSelection().selectAllChildren(el) }
  const tidy = () => { for (const el of $$('.edit')) if (el !== document.activeElement) { el.textContent = valueIn(wanted, el.dataset); if (el.dataset.kind === 'flag') el.setAttribute('aria-checked', el.textContent) } }
  root.addEventListener('input', e => {
    const el = e.target.closest?.('.edit'); if (!el || !built) return
    const { kind, key } = el.dataset, typed = el.textContent, kept = KEEP[kind](typed)
    if (kept !== typed) { const at = getSelection().focusOffset + kept.length - typed.length; el.textContent = kept; if (kept) getSelection().collapse(el.firstChild, Math.max(0, Math.min(at, kept.length))) }
    if (whole(kind, kept, key)) apply(el, kind === 'colour' ? kept : String(+kept))
  })
  function add() { // one line more, one pad more
    const p = FREE[wanted.pads.length - built.says.pads.length], f = files[0], end = f.lines.findIndex(l => l.text === ']'); if (!p) return
    const source = padText(p), made = line(f, source, f.lines[end - 1].full.slice(0, -f.lines[end - 1].text.length), screen(source), wanted.pads.length)
    f.lines.splice(end, 0, made); f.lines[end + 1].el.before(made.el); made.el.classList.add('new')
    wanted.pads.push({ ...p }); $('.add').hidden = !FREE[wanted.pads.length - built.says.pads.length]; free = true
    point(null); caret = made; restart().then(() => { caret = made; along(700) }); $('.aloud').textContent = source.trim()
  }

  // ---- the keyboard: in the code the arrows move the light; in a number they count; among the pots and the two files they choose
  root.addEventListener('focusin', e => {
    const el = e.target.closest('span.edit'), l = lineOf(e.target)
    if (el) requestAnimationFrame(() => getSelection().selectAllChildren(el))
    if (l && l.makes !== null && !e.target.closest('.add')) point({ line: l })
  })
  root.addEventListener('focusout', e => { if (!built || !e.target.closest('.code')) return; tidy(); if (!e.relatedTarget?.closest?.('.code')) leave() })
  root.addEventListener('keydown', e => {
    const el = e.target.closest('span.edit'), row = e.target.closest('[role=radiogroup],[role=tablist]')
    const step = { ArrowDown: 1, ArrowRight: 1, ArrowUp: -1, ArrowLeft: -1 }[e.key], upright = /Up|Down/.test(e.key)
    if (el) {
      const { kind, key } = el.dataset
      if (e.key === 'Enter') { e.preventDefault(); el.blur() }
      if (e.key === 'Escape') { change(el, valueIn(built.says, el.dataset) === 'undefined' ? valueIn(wanted, el.dataset) : valueIn(built.says, el.dataset)); el.blur() }
      if (step && upright && kind !== 'colour') { e.preventDefault(); const by = kind === 'length' ? .5 : e.shiftKey ? 10 : 1; change(el, String(Math.min(kind === 'length' ? 9 : 99, Math.max(key.endsWith('size') ? 1 : 0, valueIn(wanted, el.dataset) - step * by)))) }
    } else if (row && step) {
      const all = [...row.querySelectorAll('button')], next = all[(all.indexOf(e.target) + step + all.length) % all.length]
      e.preventDefault(); next.focus(); next.click()
    } else if (step && upright && e.target === file.pre) {
      const full = file.lines.filter(l => l.makes !== null), at = full.indexOf(target?.line ?? caret), l = full[at < 0 ? 0 : Math.min(full.length - 1, Math.max(0, at + step))]
      e.preventDefault(); point({ line: l }); l.el.scrollIntoView({ block: 'nearest' }); $('.aloud').textContent = l.text.trim()
    } else if (e.key === 'Escape' && target) point(null)
  })

  // ---- the mouse and the finger. The text of a line answers, not the empty space after it: on the way to the pond the light stays.
  // A page that scrolls under a mouse at rest changes nothing: only a mouse that moves points.
  const moves = e => { const at = `${e.screenX} ${e.screenY}`, moved = at !== mouse; mouse = at; return moved && e.pointerType !== 'touch' }
  root.addEventListener('pointermove', e => {
    if (!moves(e)) return
    const ink = e.target.closest('.ink'), l = ink && lineOf(ink)
    if (!l) { if (target?.line) leave() } else { stay(); if (l.makes !== null && l !== target?.line) show({ line: l }) }
  })
  root.addEventListener('pointerleave', e => { if (e.pointerType !== 'touch') leave() })
  const down = e => { finger = e.pointerType === 'touch' }
  root.addEventListener('pointerdown', down)
  root.addEventListener('click', e => {
    const at = s => e.target.closest(s), tab = at('[role=tab]'), pot = at('[data-token]'), host = at('[data-host]'), flag = at('button.edit')
    if (tab) open(files.find(f => f.tab === tab))
    else if (host) unfold(host)
    else if (!built) return
    else if (pot) { pot.focus({ preventScroll: true }); change($(`.edit[data-key="${pot.dataset.token}"]`), pot.dataset.colour); for (const p of pot.parentNode.children) p.tabIndex = p === pot ? 0 : -1 }
    else if (flag) change(flag, flag.textContent === 'true' ? 'false' : 'true')
    else if (at('.add')) add()
    else if (at('.again')) begin()
    else if (at('.large')) large(e.target.closest('.large'))
    else if (at('.hint')) lineOf(e.target).el.querySelector('[data-key$=size]').focus()
    else if (finger && !at('.edit')) { const l = at('.line') && lineOf(e.target); show(l && l.makes !== null && l !== target?.line ? { line: l } : null) }
  })
  root.addEventListener('copy', e => { // the code goes out as it is in the file, without the editor's remarks
    const range = getSelection().rangeCount && getSelection().getRangeAt(0); if (!range || !range.intersectsNode(file.pre)) return
    const part = range.cloneContents(); for (const aside of part.querySelectorAll('.aside')) aside.remove()
    e.clipboardData.setData('text/plain', part.textContent); e.preventDefault()
  })

  function open(next) { // one of the two files
    file = next; for (const f of files) { f.pre.hidden = f !== file; f.tab.setAttribute('aria-selected', f === file); f.tab.tabIndex = f === file ? 0 : -1 }
    if (page) settle(); point(null)
  }
  function unfold(host) {
    const closing = host.getAttribute('aria-expanded') === 'true', { language, path, lines } = HOSTS[host.dataset.host]
    for (const other of $$('[data-host]')) other.setAttribute('aria-expanded', other === host && !closing)
    $('.fold').classList.toggle('open', !closing); if (closing) return
    $('.fold pre').innerHTML = paint(lines, language); $('.fold p').textContent = t.from.replace('{}', path)
  }
  async function begin() { // back to the start: the code of the file, the application as it opens
    file.tab.focus({ preventScroll: true }); free = true
    const more = wanted.pads.length - built.says.pads.length, f = files[0], end = f.lines.findIndex(l => l.text === ']'); for (const l of f.lines.splice(end - more, more)) l.el.remove()
    wanted = copy(built.says); $('.add').hidden = false; tidy(); dress(); await restart(); open(file)
  }
  // The two files as they are now, the pictures, and the compiler: all of it is fetched at the first press.
  let left = null
  async function large(button) {
    button.disabled = true; free = true
    try {
      const now = Object.fromEntries(files.map(f => [f.name, codeOf(f)])), said = JSON.stringify(now), at = new URL(RIBBIT, location.href).href
      const [{ ouvre }, { maker }, ...drawn] = await Promise.all([import(at + 'ribbit-ide.js'), import(at + 'maker.js'), ...PICTURES.map(name => text(base + name))])
      const all = left?.said === said ? left.files : { ...now, ...Object.fromEntries(PICTURES.map((name, i) => [name, drawn[i]])) }
      // the view of Ribbit knows the pictures a page names; the frog's is chosen by the program while it runs, so it is told those two addresses
      const known = Object.fromEntries(['frog.svg', 'jump.svg'].map(name => [name, 'data:image/svg+xml,' + encodeURIComponent(all[name])]))
      const ahead = `{ const known = ${JSON.stringify(known)}, set = Element.prototype.setAttribute; Element.prototype.setAttribute = function (name, value) { return set.call(this, name, name === 'src' && known[value] || value) } }`
      await ouvre({ files: all, actif: file.name, depuis: app, projet: 'pond', langue: lang, theme: 'dark', ...maker({ froglet: at + 'froglet/', locale: lang, ahead }), onFerme: files => { left = { said, files } } })
    } finally { button.disabled = false }
  }

  // ---- the files and the pond, once the section comes near
  async function load() {
    const [fletx, moss, js, css] = await Promise.all([...FILES, 'pond.js', 'pond.css'].map(f => text(base + f)))
    write(files[0], fletx); write(files[1], moss)
    const says = { pads: [...fletx.matchAll(/Pad\(x: (\d+), y: (\d+), size: (\d+), flower: (\w+)\)/g)].map(m => ({ x: +m[1], y: +m[2], size: +m[3], flower: m[4] === 'true' })), ...Object.fromEntries([...moss.matchAll(/^ {4}(\w+): (#\w{6}|[\d.]+(?=rem))/gm)].slice(0, 4).map(m => [m[1], m[1] === 'jump' ? +m[2] : m[2]])) }
    files[1].tab.insertAdjacentHTML('beforeend', Object.keys(POTS).map(key => `<i data-chip="${key}" style="background:${says[key]}"></i>`).join(''))
    files[0].lines.find(l => l.makes === WALK[0]).ink.insertAdjacentHTML('beforeend', `<span class="aside hint">${t.hint.replace('{}', says.pads[WALK[0]].size)}</span>`)

    await new Promise(ok => { frame.addEventListener('load', ok, { once: true }); frame.src = base + 'pond.html' })
    view = frame.contentWindow; doc = frame.contentDocument
    const more = doc.createElement('link'); more.rel = 'stylesheet'; more.href = new URL('app/faces.css', import.meta.url).href
    await new Promise(ok => { more.onload = more.onerror = ok; doc.head.append(more) })
    while (!(page = doc.querySelector('main'))) await wait(20)
    built = { js, css, says }; wanted = copy(says)

    const at = e => ({ part: partAt(e) })
    doc.addEventListener('pointermove', e => { if (!moves(e)) return; stay(); if (!busy && partAt(e) !== target?.part) point(at(e)) })
    doc.documentElement.addEventListener('pointerleave', e => { if (e.pointerType !== 'touch') leave() })
    doc.addEventListener('pointerdown', e => { down(e); free = true; if (target && finger) point(null) })
    doc.addEventListener('focusin', e => { if (e.target.matches(':focus-visible')) point(at(e)) }); doc.addEventListener('focusout', leave)
    doc.addEventListener('transitionrun', e => { if (/^(left|margin-top)$/.test(e.propertyName) && (target?.line ?? target)?.[target.line ? 'makes' : 'part'] === 'frog') along(620) })
    watch(); read(); open(file); app.classList.add('on'); walk()
    new ResizeObserver(draw).observe(stage); document.fonts.ready.then(draw)
  }

  // ---- when one arrives the frog hops three times by itself, and rests on a pad; from then on it moves for the visitor only
  let shown = false, steps = 0, soon = 0
  function walk() {
    clearTimeout(soon); if (!built || free || calm.matches || steps >= WALK.length || !awake || !shown || document.hidden) return
    soon = setTimeout(() => { if (busy || free) return; pads()[WALK[steps++]].click(); walk() }, steps ? 2600 : 900)
  }
  document.addEventListener('visibilitychange', walk)
  new IntersectionObserver(([e]) => { shown = e.intersectionRatio > .4; walk() }, { threshold: [0, .4, .45] }).observe(app)

  // ---- while the page scrolls nothing is computed: the beam goes out, and comes back where it must be once the page is still.
  // Scrolling to read puts out the light of a finger, or of a line.
  let still = 0
  addEventListener('scroll', () => {
    if (!awake || !seen) return
    if (!still) stage.classList.add('moving')
    clearTimeout(still); still = setTimeout(() => { still = 0; if (target && Math.abs(scrollY - from) > 60) rest(); else draw(); stage.classList.remove('moving') }, 140)
  }, { passive: true })
  const near = new IntersectionObserver(([e]) => { if (e.isIntersecting) { near.disconnect(); load().catch(error => console.error('Froglet section:', error)) } }, { rootMargin: '900px 0px' })
  near.observe(root)
  new IntersectionObserver(([e]) => {
    seen = e.isIntersecting; if (e.intersectionRect.height > innerHeight * .4) stage.classList.add('on')
    if (seen) draw(); else if (target) point(null)
  }, { threshold: [0, .1, .25, .4, .6] }).observe(root)
  open(file)
  return { pause() { awake = false; clearTimeout(soon); point(null) }, resume() { awake = true; draw(); walk() } }
}
