// "Written in Froglet": one file on the night, and the window it makes beside it, running. They are the same thing seen twice: point at
// one, its place in the other lights up; use the window, and the values beside the code change; change the code, and the window follows.
//   froglet(root, { lang }) fills the empty section `root` and gives { pause, resume }.
// The code shown is the file itself (app/<lang>/heron.fletx and heron.moss), fetched; the window is what frog wrote from it (app/build.sh).
import { paint } from '../../code.js'

const SITE = '/', FILES = ['heron.fletx', 'heron.moss']
export const strings = {
  en: {
    title: ['Written in', 'Froglet.'], learn: 'Learn Froglet', back: 'Back to the start', hint: 'Change this 15',
    lead: 'This file is this application. Point at a line to see the part it makes, or click a job when it is done. Change a value underlined in green: the window follows.',
    touch: 'This file is this application. Touch a line to see the part it makes, or a job when it is done. Change a value underlined in green: the window follows.',
    others: 'Your program is in {}? It can open a Froglet page too, on macOS for now.', or: ' or ', from: '{} opens hud.fletx, a health bar and a bag written in Froglet.',
    soon: ['C#, Rust, Swift, Avalonia and Godot\u00a0.NET\u00a0too.', 'Unity and Unreal Engine\u00a05: written, not tried in the editor yet.'],
    // said aloud only
    files: 'The two files of the application', keys: 'the up and down arrows light the part of the window each line makes',
    window: 'The application, running: the jobs before the launch', minutes: 'minutes', name: 'the name of the boat', jobs: n => `${n} ${n === 1 ? 'job' : 'jobs'}`,
  },
  fr: {
    title: ['Écrit en', 'Froglet.'], learn: 'Apprendre Froglet', back: 'Revenir au début', hint: 'Changez ce 15',
    lead: 'Ce fichier est cette application. Passez sur une ligne pour voir ce qu’elle dessine, ou cliquez sur une tâche quand elle est faite. Changez une valeur soulignée en vert\u00a0: la fenêtre suit.',
    touch: 'Ce fichier est cette application. Touchez une ligne pour voir ce qu’elle dessine, ou une tâche quand elle est faite. Changez une valeur soulignée en vert\u00a0: la fenêtre suit.',
    others: 'Votre programme est en {}\u00a0? Il peut aussi ouvrir une page Froglet, sur macOS pour l’instant.', or: ' ou ', from: '{} ouvre hud.fletx, une barre de vie et un sac écrits en Froglet.',
    soon: ['C#, Rust, Swift, Avalonia et Godot\u00a0.NET\u00a0aussi.', 'Unity et Unreal Engine\u00a05\u00a0: écrit, pas encore essayé dans l’éditeur.'],
    files: 'Les deux fichiers de l’application', keys: 'les flèches haut et bas éclairent la partie de la fenêtre que dessine chaque ligne',
    window: 'L’application en marche\u00a0: ce qui reste à faire avant la mise à l’eau', minutes: 'minutes', name: 'le nom du bateau', jobs: n => `${n} ${n < 2 ? 'tâche' : 'tâches'}`,
  },
}

// ---- the parts of the window each line makes: the first rule that fits. A job is named by its own name.
const MARKUP = /{for|<button|onClick|<b>|<\/button>/
const MAKES = {
  'heron.fletx': [
    [/Job\(name: "/, null],
    [/state done/, ['done']],
    [/derived left/, ['note', 'left']],
    [/derived minutes|s\.time/, ['time']],
    [/s\.note/, ['note']],
    [/s\.name/, ['name']],
    [/^(record|const|\])|fun tick|const next|next\.|done = next|^ {4}}/, ['planks']],
    [MARKUP, ['planks']],
    [/\S/, ['window']],
  ],
  'heron.moss': [ // here a line is read with the heads of its blocks before it: "style page ::after     content: …"
    [/^tokens .*paint:/, ['painted']],
    [/^tokens .*primer:/, ['left']],
    [/^tokens .*dawn:/, ['sky']],
    [/^tokens .*wood:/, ['rail', 'bow']],
    [/^tokens .*inset/, ['hull']],
    [/^style page .*(::after|afloat)/, ['water']],
    [/^style page .*(#|background)/, ['sky']],
    [/^style time/, ['time']],
    [/^style note/, ['note']],
    [/^style plank .*variant/, ['done']],
    [/^style plank .*:hover/, ['left']],
    [/^style plank/, ['planks']],
    [/^style name .*::after/, ['bow']],
    [/^style name/, ['name']],
    [/\S/, ['window']],
  ],
}

// ---- pots of paint for the three colours of the sheet; the first one is the file's own
const POTS = {
  paint: ['#1B7F54', '#5A6B2E', '#1F4E79', '#A63A2B', '#6B3F69', '#20282B'],
  primer: ['#F0E7DA', '#FFFFFF', '#F3C9A8', '#CFE0E4', '#D7DDB4', '#F2DF92'],
  dawn: ['#FFCFA3', '#FF9E7A', '#F7A8C4', '#FFE08A', '#CFE6EE', '#8FB3C4'],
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
// Numbers: the instruction that loads the minutes of a job is given a constant of its own.
export function withMinutes(js, minutes) {
  const from = js.indexOf('run({') + 4, to = js.lastIndexOf('});') + 1, program = JSON.parse(js.slice(from, to))
  const { ops, records, consts, code } = program, op = name => ops.indexOf(name)
  const job = records.findIndex(([name]) => name === 'Job'), fields = records[job][1], last = fields.length - fields.indexOf('minutes')
  let k = 0
  for (let i = 0; i < code.length; i += 3) if (code[i] === op('MakeRecord') && code[i + 1] === job) {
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
<div class="glow"></div><div class="app"><iframe title="${t.window}"></iframe><svg class="shade" aria-hidden="true"><path/></svg><i></i></div></div>
<div class="others"><p>${t.others.replace(/\{\}(\s?\?)/, (_, mark) => hosts.slice(0, -1).join(', ') + t.or + `<span class="keep">${hosts.at(-1)}${mark}</span>`)}</p>
<div class="fold"><div><p></p><pre></pre></div></div><p class="soon">${t.soon.join('<br>')}</p></div><p class="aloud" aria-live="polite"></p>`

  const $ = s => root.querySelector(s), $$ = s => [...root.querySelectorAll(s)]
  const stage = $('.stage'), app = $('.app'), frame = $('iframe'), beams = $('.beams'), hole = $('.shade path'), again = $('.again')
  const files = $$('.code').map((pre, i) => ({ name: FILES[i], pre, tab: $$('[role=tab]')[i], lines: [] })), wide = matchMedia('(min-width:1180px)')
  let file = files[0]               // the file one reads
  let view, doc, page               // the running window: its window, its document, the <main> of the program
  let built, wanted                 // what the files say, and what the code says now
  let done = [], start = []         // the jobs done now, in the order of the program, and those done as it opens
  let target = null, caret = null   // what is pointed at now, and where the light stays afterwards
  let playing = true, seen = false, finger = false, leaving = 0
  let mouse = '', from = NaN        // where the mouse was last; where the page was when one pointed at a line, for scrolling puts that light out

  // ---- the code: each line is painted, knows the parts it makes, and holds what can be changed
  function field(kind, key, value, label) {
    const number = kind === 'minutes' ? ` inputmode="numeric" aria-valuenow="${value}" aria-valuemin="0"` : ''
    return `<span class="edit c-${kind === 'name' ? 'pl' : 'nu'}" contenteditable="plaintext-only" spellcheck="false" autocapitalize="off" autocorrect="off"`
      + ` enterkeyhint="done" role="${number ? 'spinbutton' : 'textbox'}"${number} aria-label="${label}" data-kind="${kind}" data-key="${key}">${value}</span>`
  }
  const pot = (key, colour, k) => `<button type="button" role="radio" aria-checked="${!k}" aria-label="${colour}" tabindex="${k ? -1 : 0}"`
    + ` data-token="${key}" data-colour="${colour}"><i style="background:${colour}"></i></button>`
  function write(f, source) {
    const moss = f.name.endsWith('.moss'), painted = (moss ? paint(source, 'moss') : screen(source)).split('\n')
    let block = '', inner = ''
    f.lines = source.replace(/\n$/, '').split('\n').map((line, i) => {
      if (/^\w/.test(line)) { block = line.replace(/ ?{.*/, ' '); inner = '' } else if (/^ {4}::after /.test(line)) inner = '::after '
      const full = moss && line.trim() ? block + inner + line : line, rule = MAKES[f.name].find(([rule]) => rule.test(full)), indent = line.match(/^ */)[0].length
      const job = line.match(/Job\(name: "(.+?)".*minutes: (\d+)/), value = line.match(/(?:state|derived) (\w+)/), token = moss && line.match(/^ +(\w+): (#\w{6})$/)
      let html = painted[i].slice(indent), beside = ''
      if (job) html = html.replace(`<span class="c-nu">${job[2]}</span>`, field('minutes', job[1], job[2], `${job[1]}, ${t.minutes}`)).replace('minutes', '<span class="keep">minutes') + '</span>'
      if (/<h1/.test(line)) html = html.replace(/(<\/span>)([^<>]+)(<span class="c-tg">&lt;\/h1)/, (_, before, name, after) => before + field('name', 'name', name, t.name) + after)
      if (token) html = html.replace(/<span class="c-nu">(<i[^>]*><\/i>)[^<]*<\/span>/, (_, chip) => chip.replace('<i', `<i data-chip="${token[1]}"`) + field('colour', token[1], token[2], token[1]))
      if (token) beside = `<span class="aside pots" role="radiogroup" aria-label="${token[1]}">${POTS[token[1]].map((colour, k) => pot(token[1], colour, k)).join('')}</span>`
      if (value) beside = `<span class="aside now" data-value="${value[1]}"></span>`
      if (/^ {4}}/.test(line)) inner = ''
      const el = document.createElement('span'); el.className = 'line'; el.style.setProperty('--in', indent)
      el.innerHTML = `<span class="ink">${indent ? `<span class="in">${' '.repeat(indent)}</span>` : ''}<span class="src">${html}</span>${beside}</span>\n`
      return { el, ink: el.firstChild, text: line, full, makes: rule ? rule[1] ?? [job[1]] : [] }
    })
    f.pre.replaceChildren(...f.lines.map(l => l.el))
    for (const el of f.pre.querySelectorAll('.edit')) if (el.contentEditable !== 'plaintext-only') el.contentEditable = 'true' // (an older browser)
  }

  // ---- the window: where each part is now, as bands across it, and the colour of the light it gives
  const RAIL = 13, HEAD = 18 // the varnished rail is a shadow above the plank of the name; the head of the stem stands a little higher
  const planks = () => [...page.querySelectorAll('button')], nameOf = plank => plank.querySelector('b').textContent, isDone = plank => /-done\b/.test(plank.className)
  const afloat = () => /-afloat\b/.test(page.className), surface = () => page.getBoundingClientRect().bottom - (parseFloat(view.getComputedStyle(page, '::after').height) || 0)
  const band = (el, light, above = 0, below = 0) => { const r = el.getBoundingClientRect(); return { top: r.top - above, bottom: r.bottom + below, light } }
  function bands(part) {
    const [time, note] = page.querySelectorAll('p'), name = { ...band(page.querySelector('h1'), 'paint', RAIL), shape: 'hull' }
    const jobs = which => planks().filter(which).map(p => ({ ...band(p, isDone(p) ? 'paint' : 'primer'), shape: 'hull' })), all = () => true
    const found = {
      sky: () => [{ top: 0, bottom: name.top, light: 'dawn', shape: 'sky' }], time: () => [band(time, 'dawn', 6, 2)], note: () => [band(note, 'dawn', 5, 6)], name: () => [name],
      rail: () => [{ top: name.top, bottom: name.top + RAIL, light: 'wood', shape: 'hull' }], bow: () => [{ shape: 'bow' }], // (the bow is at the far side: no beam)
      water: () => [{ top: surface(), bottom: app.clientHeight, light: 'sea' }],
      planks: () => jobs(all), done: () => jobs(isDone), left: () => jobs(p => !isDone(p)), painted: () => [name, ...jobs(isDone)], hull: () => [name, ...jobs(all)],
    }[part] ?? (() => jobs(p => nameOf(p) === part))
    return found().reduce((list, b) => { // neighbours of one colour make one band
      const last = list.at(-1)
      if (last && last.light === b.light && Math.abs(last.bottom - b.top) < 2) last.bottom = b.bottom; else list.push(b)
      return list
    }, [])
  }
  // The opening of the shade over one band. The planks end at the stem, which the sheet draws as a quarter of an ellipse; beyond it is the sea.
  function opening({ top, bottom, shape }) {
    const w = app.clientWidth, h = app.clientHeight, keel = page.querySelector('h1').getBoundingClientRect().top, low = Math.min(surface(), h)
    const x = (y, k) => w * (.64 + .28 * Math.sqrt(Math.max(0, k * k - (Math.max(0, y - keel) / h / .636) ** 2))), arc = k => `A${w * .28 * k} ${h * .636 * k} 0 0`
    if (shape === 'hull') return `M0 ${top}H${x(top, 1.04)}V${Math.max(top, keel)}${arc(1.04)} 1 ${x(bottom, 1.04)} ${bottom}H0Z`
    if (shape === 'sky') return `M0 0H${w}V${low}H${x(low, 1.04)}${arc(1.04)} 0 ${x(keel, 1.04)} ${keel}V${bottom}H0Z`
    if (shape === 'bow') return `M${w} ${keel - HEAD}V${low}H${x(low, 1)}${arc(1)} 0 ${x(keel, 1)} ${keel}V${keel - HEAD}Z`
    return `M0 ${top}H${w}V${bottom}H0Z`
  }
  function partAt(el) {
    const plank = el.closest('button'), p = el.closest('p')
    return plank ? nameOf(plank) : el.closest('h1') ? 'name' : !p ? 'sky' : p.previousElementSibling ? 'note' : 'time'
  }
  function linesOf(part) { // the lines that answer for a part of the window
    const job = planks().some(p => nameOf(p) === part), maker = file === files[0] ? MARKUP : /^style plank/
    return file.lines.filter(l => l.makes.includes(part) || job && maker.test(l.full) || part === 'sky' && /s\.page/.test(l.text))
  }
  const lineOf = el => file.lines.find(l => l.el.contains(el)), partsOf = line => line.makes[0] === 'water' && !afloat() ? ['window'] : line.makes // no water yet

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
    const lines = now.part ? linesOf(now.part) : [now.line], places = (now.part ? [now.part] : partsOf(now.line)).flatMap(part => part === 'window' ? [] : bands(part))
    if (target?.line) hole.setAttribute('d', `M0 0H${app.clientWidth}V${app.clientHeight}H0Z` + places.map(opening).join(''))
    if (!wide.matches) return
    const area = stage.getBoundingClientRect(), win = app.getBoundingClientRect(), edge = win.left - area.left, runs = []; let k = 0
    for (const l of lines) {
      const r = l.el.getBoundingClientRect(), top = r.top - area.top, bottom = r.bottom - area.top, right = l.ink.getBoundingClientRect().right - area.left + 14, last = runs.at(-1)
      if (last && Math.abs(last.bottom - top) < 2) { last.bottom = bottom; last.right = Math.max(last.right, right) } else runs.push({ top, bottom, right })
    }
    for (const run of runs) for (const b of places.filter(b => b.light)) {
      const top = win.top - area.top + b.top, bottom = win.top - area.top + b.bottom, x = Math.min(run.right, edge - 24), bend = (edge - x) * .56
      const path = paths[k] ??= beams.appendChild(document.createElementNS('http://www.w3.org/2000/svg', 'path')); k++
      path.setAttribute('d', `M-16 ${run.top}H${x}C${x + bend} ${run.top} ${edge - bend} ${top} ${edge + 1} ${top}V${bottom}C${edge - bend} ${bottom} ${x + bend} ${run.bottom} ${x} ${run.bottom}H-16Z`)
      path.setAttribute('fill', `url(#froglet-${b.light})`)
    }
    for (; k < paths.length; k++) paths[k].setAttribute('d', '')
  }
  // the light is strong at the window and fades to the margin; its colours are those of the sheet
  function lamps() {
    const stops = [[0, 0], [.2, .075], [.66, .1], [.86, .2], [1, .58]], colours = { paint: 'color-mix(in srgb,var(--paint) 62%,#fff)', primer: 'var(--primer)', dawn: 'var(--dawn)', wood: '#D9964A', sea: '#8ED2D6' }
    paths.length = 0
    beams.innerHTML = `<defs>${Object.entries(colours).map(([name, colour]) => `<linearGradient id="froglet-${name}" gradientUnits="userSpaceOnUse" x1="0" y1="0" x2="${app.offsetLeft}" y2="0">${
      stops.map(([at, opacity]) => `<stop offset="${at}" style="stop-color:${colour};stop-opacity:${opacity}"/>`).join('')}</linearGradient>`).join('')}</defs>`
  }

  // ---- the values of now, read from the running window. The last job done comes last, as in the program.
  function read() {
    for (const plank of planks()) plank.setAttribute('aria-pressed', isDone(plank)) // the paint, for those who listen to the page
    const names = planks().filter(isDone).map(nameOf)
    done = [...done.filter(n => names.includes(n)), ...names.filter(n => !done.includes(n))]
    const values = { done: `[${done.map(n => `"${n}"`).join(', ')}]`, left: t.jobs(planks().length - done.length), minutes: page.querySelector('p').textContent.match(/\d+/)[0] }
    for (const el of $$('.now')) {
      const value = values[el.dataset.value], was = el.textContent; if (was === value) continue
      el.textContent = value; el.classList.remove('new'); if (was) { void el.offsetWidth; el.classList.add('new') }
    }
    again.hidden = same(); point(target)
  }
  const same = () => [wanted.name, wanted.minutes, Object.values(wanted.colours), done].join() === [built.name, built.minutes, Object.values(built.colours), start].join()
  const watcher = new MutationObserver(read), watch = () => watcher.observe(page, { subtree: true, childList: true, characterData: true, attributes: true, attributeFilter: ['class'] })

  // ---- the window follows the code
  // A colour changes the sheet alone: the application goes on.
  let sheet
  function dress() {
    const link = doc.querySelector('link[href="heron.css"]')
    if (!sheet) { sheet = doc.createElement('style'); link.after(sheet) }
    sheet.textContent = withColours(built.css, built.colours, wanted.colours); link.disabled = true
    for (const [key, colour] of Object.entries(wanted.colours)) root.style.setProperty(`--${key}`, colour)
    for (const chip of $$('[data-chip]')) chip.style.background = wanted.colours[chip.dataset.chip]
    for (const el of $$('[data-token]')) el.setAttribute('aria-checked', el.dataset.colour === wanted.colours[el.dataset.token])
    again.hidden = same(); draw()
  }
  // A name or a number starts the program again. It is told what was done, out of sight, then its page takes the place of the first one.
  let busy = null, asked = false
  function restart(jobs) {
    asked = true
    return busy ??= (async () => {
      for (; asked; jobs = null) {
        asked = false
        const told = jobs ?? (start.every((n, i) => done[i] === n) ? done.slice(start.length) : [...start, ...done]), old = page, script = doc.createElement('script')
        for (const template of doc.querySelectorAll('template')) { const h1 = template.content.querySelector('h1'); if (h1) h1.textContent = wanted.name }
        const ran = new Promise(ok => view.addEventListener('ran', ok, { once: true }))
        script.type = 'module'; script.textContent = withMinutes(built.js, wanted.minutes) + '\ndispatchEvent(new Event("ran"))'
        watcher.disconnect(); doc.documentElement.classList.add('swap'); doc.body.append(script); await ran
        page = [...doc.querySelectorAll('main')].at(-1)
        for (const name of told) planks().find(p => nameOf(p) === name).click()
        await wait(0) // the program writes its page at the next turn
        old.remove(); script.remove(); watch(); void page.offsetHeight; doc.documentElement.classList.remove('swap')
      }
      busy = null; read()
    })()
  }

  // ---- the places that can be changed: only what the program can hold is kept, and it is applied as it is typed
  const KEEP = {
    minutes: s => s.replace(/\D/g, '').slice(0, 3), name: s => s.replace(/[<>{}&\n"]/g, '').slice(0, 16),
    colour: s => ('#' + s.replace(/[^0-9a-f]/gi, '').slice(0, 6)).toUpperCase(),
  }
  const valueIn = (code, { kind, key }) => kind === 'minutes' ? String(code.minutes[built.jobs.indexOf(key)]) : kind === 'name' ? code.name : code.colours[key]
  function apply(el, value) {
    const { kind, key } = el.dataset; if (value === valueIn(wanted, el.dataset)) return
    $('.hint')?.remove()
    if (kind === 'colour') { wanted.colours[key] = value; return dress() }
    if (kind === 'name') wanted.name = value; else { wanted.minutes[built.jobs.indexOf(key)] = +value; el.setAttribute('aria-valuenow', value) }
    restart()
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
    if (kind === 'name') apply(el, kept); else if (kind === 'minutes' ? kept : kept.length === 7) apply(el, kind === 'minutes' ? String(+kept) : kept)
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
      if (step && upright && el.dataset.kind === 'minutes') { e.preventDefault(); change(el, String(Math.min(995, Math.max(0, valueIn(wanted, el.dataset) - step * 5)))) }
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
    const line = file.lines.find(l => /paint:/.test(l.text) || l.makes[0] === built?.jobs[2]); caret = line ? { line } : null; point(null)
  }
  function unfold(host) {
    const closing = host.getAttribute('aria-expanded') === 'true', { language, path, lines } = HOSTS[host.dataset.host]
    for (const other of $$('[data-host]')) other.setAttribute('aria-expanded', other === host && !closing)
    $('.fold').classList.toggle('open', !closing); if (closing) return
    $('.fold pre').innerHTML = paint(lines, language); $('.fold p').textContent = t.from.replace('{}', path)
  }
  async function begin() { // back to the start: the code of the file, the application as it opens
    file.tab.focus({ preventScroll: true })
    wanted = { name: built.name, minutes: [...built.minutes], colours: { ...built.colours } }; done = [...start]
    tidy(); dress(); await restart([]); open(file)
  }

  // ---- the files and the window, once the section comes near
  async function load() {
    const [fletx, moss, js, css] = await Promise.all(['heron.fletx', 'heron.moss', 'heron.js', 'heron.css'].map(f => text(base + f)))
    write(files[0], fletx); write(files[1], moss)
    const jobs = [...fletx.matchAll(/Job\(name: "(.+?)".*?minutes: (\d+)/g)], colours = Object.fromEntries([...moss.matchAll(/^ +(\w+): (#\w{6})$/gm)].map(m => [m[1], m[2]]))
    files[1].tab.insertAdjacentHTML('beforeend', Object.entries(colours).map(([key, colour]) => `<i data-chip="${key}" style="background:${colour}"></i>`).join(''))
    files[0].lines.find(l => l.makes[0] === jobs[1][1]).ink.insertAdjacentHTML('beforeend', `<span class="aside hint">${t.hint}</span>`)

    await new Promise(ok => { frame.addEventListener('load', ok, { once: true }); frame.src = base + 'heron.html' })
    view = frame.contentWindow; doc = frame.contentDocument
    const faces = doc.createElement('link'); faces.rel = 'stylesheet'; faces.href = new URL('app/faces.css', import.meta.url).href
    await new Promise(ok => { faces.onload = faces.onerror = ok; doc.head.append(faces) })
    while (!(page = doc.querySelector('main'))) await wait(20)
    await Promise.all(['400 20px Fira', '500 20px Fira', 'italic 20px Newsreader'].map(face => doc.fonts.load(face))).catch(() => {})
    start = planks().filter(isDone).map(nameOf)
    built = { js, css, colours, jobs: jobs.map(m => m[1]), minutes: jobs.map(m => +m[2]), name: page.querySelector('h1').textContent }
    wanted = { name: built.name, minutes: [...built.minutes], colours: { ...colours } }

    const at = e => ({ part: partAt(e.target) })
    doc.addEventListener('pointermove', e => { if (!moves(e)) return; stay(); if (partAt(e.target) !== target?.part) point(at(e)) })
    doc.documentElement.addEventListener('pointerleave', e => { if (e.pointerType !== 'touch') leave() })
    doc.addEventListener('pointerdown', down); doc.addEventListener('click', e => { if (finger && e.isTrusted) show(at(e)) })
    doc.addEventListener('focusin', e => { if (e.target.matches(':focus-visible')) point(at(e)) }); doc.addEventListener('focusout', leave)
    let rising = false // while the water lifts the hull, the light goes with it
    const along = () => { draw(); rising = page.getAnimations({ subtree: true }).some(a => a.transitionProperty === 'height'); if (rising) requestAnimationFrame(along) }
    doc.addEventListener('transitionrun', e => { if (e.propertyName === 'height' && !rising) along() })
    lamps(); watch(); read(); open(file); app.classList.add('on')
    new ResizeObserver(() => { lamps(); draw() }).observe(stage); document.fonts.ready.then(draw)
  }

  // ---- nothing runs by itself. In view, the light follows the scroll; scrolling to read puts out the light of a finger, or of a line.
  let due = 0
  const follow = () => { due = 0; if (target && Math.abs(scrollY - from) > 60) rest(); else draw() }
  addEventListener('scroll', () => { if (playing && seen && !due) due = requestAnimationFrame(follow) }, { passive: true })
  const near = new IntersectionObserver(([e]) => { if (e.isIntersecting) { near.disconnect(); load().catch(error => console.error('Froglet section:', error)) } }, { rootMargin: '900px 0px' })
  near.observe(root)
  new IntersectionObserver(([e]) => {
    seen = e.isIntersecting; if (e.intersectionRect.height > innerHeight * .4) stage.classList.add('on')
    if (seen) draw(); else if (target) point(null)
  }, { threshold: [0, .1, .25, .4, .6] }).observe(root)
  open(file)
  return { pause() { playing = false; point(null) }, resume() { playing = true; draw() } }
}
