// The AI section: a request in people's words, the application made line after line, the tools that catch what is wrong, then the application itself.
// Everything shown is read from apps/<app>/<lang>/: the files as they were compiled, the built page, and runs.json, what the tools said (tools/record.py).
import { code } from '../../code.js'

export const strings = {
  en: {
    title: 'Your assistant can already write this.',
    why: 'LilyFrame’s pages are HTML and CSS, and it knows both. When it gets something wrong, the tools say so in one line, and it corrects itself. Pick a request.',
    asks: { timer: ['A start timer for Sunday’s race.', 'Five minutes, one minute, the horn. The boats have to read it from the water.'], crew: ['A sheet for Saturday’s crew.', 'The boat, who sits where, and the place that is left.'], log: ['A log of the repairs on Heron.', 'Plank by plank: who did it, and what still needs a coat.'] },
    group: 'Three requests', window: 'The application', making: 'The making, line by line', chapters: { page: 'Page', style: 'Style', logic: 'Logic', name: 'Wrong name', look: 'Visible fault', tests: 'Tests' },
    rails: { near: 'A name that does not exist is refused, with the nearest one.', known: 'A name that does not exist is refused, with the ones that do.', picture: 'It can look at the page it made.', inspector: 'It uses the same inspector as you, on your computer and in plain sight.', tests: 'Its tests open the page and press the buttons, as you would.' },
    faults: { timer: 'On a phone, the digits run off the screen.', crew: 'The notes under the names are too pale.', log: 'The edge of the plank cuts the name in two.' },
    yours: { timer: 'It is yours. Press 4:00: a flag goes up.', crew: 'It is yours. The tiller is free: write a name.', log: 'It is yours. Two planks still need a coat.' },
    lines: 'lines', line: 'line', of: 'of', passed: 'tests passed', pause: 'Pause', play: 'Go on', skip: 'Skip to the end', again: 'Watch again', before: 'before', after: 'after',
    note: 'The tools’ answers are their own words, from runs of 24 December 2026. The mistakes were put there on purpose.',
  },
  fr: {
    title: 'Votre assistant sait déjà écrire ça.',
    why: 'Les pages de LilyFrame sont en HTML et en CSS, et il connaît les deux. Quand il se trompe, les outils le disent en une ligne, et il se corrige. Choisissez une demande.',
    asks: { timer: ['Un chrono pour le départ de dimanche.', 'Cinq minutes, une minute, la corne. Il doit se lire depuis les bateaux.'], crew: ['Une feuille pour l’équipage de samedi.', 'Le bateau, qui est assis où, et la place qui reste.'], log: ['Le carnet des réparations de Heron.', 'Bordé par bordé : qui l’a fait, et ce qui attend encore une couche.'] },
    group: 'Trois demandes', window: 'L’application', making: 'La fabrication, ligne par ligne', chapters: { page: 'Page', style: 'Style', logic: 'Logique', name: 'Nom faux', look: 'Défaut visible', tests: 'Tests' },
    rails: { near: 'Un nom qui n’existe pas est refusé, avec le plus proche.', known: 'Un nom qui n’existe pas est refusé, avec ceux qui existent.', picture: 'Il peut regarder la page qu’il a faite.', inspector: 'Il se sert du même inspecteur que vous, sur votre machine et sous vos yeux.', tests: 'Ses tests ouvrent la page et appuient sur les boutons, comme vous le feriez.' },
    faults: { timer: 'Sur un téléphone, les chiffres sortent de l’écran.', crew: 'Les notes sous les noms sont trop pâles.', log: 'Le bord du bordé coupe le nom en deux.' },
    yours: { timer: 'Elle est à vous. Appuyez sur 4:00 : un pavillon monte.', crew: 'Elle est à vous. La barre est libre : écrivez un nom.', log: 'Elle est à vous. Deux bordés attendent encore leur couche.' },
    lines: 'lignes', line: 'ligne', of: 'sur', passed: 'tests réussis', pause: 'Pause', play: 'Reprendre', skip: 'Aller à la fin', again: 'Revoir', before: 'avant', after: 'après',
    note: 'Les réponses des outils sont leurs propres mots, relevés le 24 décembre 2026. Les fautes ont été mises exprès.',
  },
}

// ---- the colours of a line: Froglet by home/code.js; HTML and CSS here, with the same classes
const put = (e, inside) => { if (e.shown !== inside) e.innerHTML = e.shown = inside }
const safe = s => s.replace(/&/g, '&amp;').replace(/</g, '&lt;'), span = (c, s) => `<span class="c-${c}">${safe(s)}</span>`
function pieces(text, re, names) {
  let out = '', at = 0
  for (const m of text.matchAll(re)) { const i = names.findIndex((_, n) => m[n + 1] !== undefined); out += safe(text.slice(at, m.index)) + (names[i] ? span(names[i], m[0]) : safe(m[0])); at = m.index + m[0].length }
  return out + safe(text.slice(at))
}
const html = s => pieces(s, /(<!doctype[^>]*>)|(<\/?[a-z][\w]*|\/?>)|([a-z-]+(?==))|("[^"]*")|(=)/gi, ['co', 'tg', 'at', 'st', 'op'])
const values = s => pieces(s, /([a-z-]+(?=:\s))|((?<![\w-])[a-z-]+(?=\())|(#[\da-f]{3,8}\b)|(-?(?:\d+\.?\d*|\.\d+)(?:px|deg|em|vw|vh|fr|s|%)?)|("[^"]*")|([{}();:,/])/gi, ['pr', 'fn', 'nu', 'nu', 'st', 'pu'])
function css(s) {
  if (/^\s*(\/\*|$)/.test(s)) return span('co', s)
  const open = s.indexOf('{'); if (open < 0) return values(s)
  return pieces(s.slice(0, open), /(@[\w-]+)|(\[[\w-]+)|("[^"]*")|(::?[\w-]+)|(\.[\w-]+)|(\b[a-z][\w]*\b)|([\]=,>()])/g, ['kw', 'at', 'st', 'at', 'ty', 'tg', 'pu']) + values(s.slice(open))
}
const PAINT = { 'index.html': html, 'style.css': css, 'main.flet': s => code(s, 'froglet') }

// ---- the story of an application, as numbers: how long each part lasts (ms), and what the tests press in the window
const PACE = { page: 1600, style: 3000, logic: 1600, name: 4100, look: 4300 }, FILES = { page: 'index.html', style: 'style.css', logic: 'main.flet' }
const LOOK = { timer: { narrow: 390, mark: '#time', words: 'picture', shape: 'tall' }, crew: { mark: '.jib', words: 'inspector', shape: 'inspector' }, log: { mark: '.name', words: 'picture', shape: 'wide' } }
const RAIL = { timer: 'near', crew: 'known', log: 'known' }, FOUND = { timer: '#time', crew: '.sheet', log: '.yard' }
const LIGHT = { timer: { ready: '#DFE8EA', yellow: '#FFC81E', peter: '#2D62CC', last: '#FFC81E', ten: '#FFC81E', race: '#22406F' }, crew: '#F4EDDF', log: '#B4402F' }
// each test: how long it lasts (ms), what it does. `fast` is the clock of the timer, which runs quicker in the last test, as the tool's own does
const ACTS = {
  timer: [[400, a => a.at('#time')], [700, a => a.press('#start')], [800, a => a.press('#four')], [800, a => a.press('#one')], [1900, a => { a.fast(8); a.press('#ten') }]],
  crew: [[600, a => a.at('#left')], [1200, a => a.type('#name', 'Ada', '#go')], [700, a => a.at('#left')], [900, a => a.press('#go')], [700, a => a.press('#go')]],
  log: [[600, a => a.at('#count')], [1200, a => a.press('#fifth')], [1200, a => a.press('#fourth')], [1400, a => a.press('#fifth')]],
}, HINT = { timer: '#four', crew: '#name', log: '#fourth' }

const APPS = Object.keys(ACTS), make = (tag, name, inside) => { const e = document.createElement(tag); if (name) e.className = name; if (inside !== undefined) e.innerHTML = inside; return e }
const ease = x => x <= 0 ? 0 : x >= 1 ? 1 : x * x * (3 - 2 * x), seconds = (from, to, t) => Math.max(0, Math.min(1, (t - from) / (to - from)))

/** The word that changes between two lines, and how it is written again: erased letter by letter, then typed. */
function change(wrong, right) {
  let a = 0, b = 0; while (wrong[a] === right[a] && a < Math.min(wrong.length, right.length)) a++
  while (b < Math.min(wrong.length, right.length) - a && wrong.at(-1 - b) === right.at(-1 - b)) b++
  const old = wrong.slice(a, wrong.length - b), now = right.slice(a, right.length - b), all = old.length + now.length
  return { before: right.slice(0, a), after: b ? right.slice(-b) : '', word: p => { const n = Math.round(p * all); return n < old.length ? old.slice(0, old.length - n) : now.slice(0, n - old.length) } }
}

const cache = new Map()
function files(app, lang) {
  const at = name => new URL(`./apps/${app}/${lang}/${name}`, import.meta.url).href, key = app + lang
  if (!cache.has(key)) cache.set(key, Promise.all(['page.html', 'style.css', 'main.flet', 'runs.json'].map(n => fetch(at(n)).then(r => { if (!r.ok) throw new Error(n + ' ' + r.status); return r.text() }))).then(([page, style, logic, runs]) => ({ page: page.trimEnd().split('\n'), style: style.trimEnd().split('\n'), logic: logic.trimEnd().split('\n'), runs: JSON.parse(runs), at })))
  return cache.get(key)
}

export function ai(root, { lang = document.documentElement.lang } = {}) {
  const t = strings[lang] ?? strings.en, tongue = strings[lang] ? lang : 'en', still = matchMedia('(prefers-reduced-motion: reduce)'), narrow = matchMedia('(max-width: 860px)'), space = tongue === 'fr' ? ' ' : ''
  root.classList.add('ai-section')
  root.innerHTML = `<h2>${t.title}</h2>
  <div class="top"><p class="why">${t.why}</p><div class="asks" role="group" aria-label="${t.group}">${APPS.map(a => `<button type="button" data-app="${a}" aria-pressed="false"><b>${t.asks[a][0]}</b> <span>${t.asks[a][1]}</span></button>`).join('')}</div></div>
  <div class="stage"><div class="desk"><div class="window"><header><i></i><i></i><i></i><b></b><span></span></header><div class="sheet"><iframe class="draft" title="${t.making}" tabindex="-1" aria-hidden="true" inert></iframe><iframe class="real" title="${t.window}" inert></iframe><div class="mark" aria-hidden="true"></div><div class="flash" aria-hidden="true"></div></div></div></div>
    <div class="stream"><div class="roll" aria-hidden="true"></div><div class="sum" hidden></div></div></div>
  <div class="times"><button type="button" class="play" aria-label="${t.pause}"><svg viewBox="0 0 20 20" width="20" height="20" aria-hidden="true"><path class="bars" d="M5 3.5h3.4v13H5zM11.6 3.5H15v13h-3.4z"/><path class="arrow" d="M6 3.2l10 6.8-10 6.8z"/></svg></button>
    <div class="track"><input type="range" min="0" step="1" value="0" aria-label="${t.making}"><div class="parts">${Object.entries(t.chapters).map(([k, v]) => `<button type="button" data-part="${k}" tabindex="-1"><i></i>${v}</button>`).join('')}</div></div>
    <button type="button" class="skip">${t.skip}</button></div>
  <p class="note">${t.note}</p><p class="aloud" aria-live="polite"></p>`
  const $ = s => root.querySelector(s), [draft, real, mark, flash, stream, roll, sum, range, sheet, desk] = ['.draft', '.real', '.mark', '.flash', '.stream', '.roll', '.sum', '.track input', '.sheet', '.desk'].map($)
  let settle = 0, hint = 0, story = null, now = 0, step = -1, playing = false, begun = false, seen = false, held = false, frame = 0, last = 0, box = null, goal = null, load = 0, player = null

  // ---- the window: the page as far as it is written, drawn from the same lines as the stream
  function stage(app, f) {
    return new Promise(done => {
      draft.onload = () => {
        const d = draft.contentDocument, first = f.page.findIndex(l => l.startsWith('<main')), body = f.page.map((l, i) => i < first || l === '</html>' ? '' : l.replace(/<([a-z]\w*)/g, `<$1 data-line="${i}"`)).join('\n')
        d.head.innerHTML = '<meta charset="utf-8">' + f.page.filter(l => l.startsWith('<link') && !l.includes('style.css')).join('') + '<style id="written"></style><style>[data-later]{display:none!important}</style>'
        d.body.innerHTML = body; done(d)
      }
      draft.src = f.at('stage.html')
    })
  }
  const page = () => (real.classList.contains('on') ? real : draft).contentDocument
  function point(target) { goal = target ? (typeof target === 'string' ? page()?.querySelector(target) : target) : null }

  // ---- what the tests do in the built page; the same steps as tests.flet, on the page the visitor will use
  function hands(app, f) {
    let ready = null, doc = null, done = 0, speed = 1, run = 0
    const fresh = (own = false) => {
      const mine = ++run; done = 0; speed = 1
      ready = new Promise(ok => { real.onload = () => { if (mine !== run) return; doc = real.contentDocument; if (!own) quicken(real.contentWindow); ok() }; real.src = f.at('index.html') })
    }
    const quicken = win => { const every = win.setInterval.bind(win); win.setInterval = (fn, ms) => { let past = 0; return every(() => { past += 50 * speed; while (past >= ms) { past -= ms; fn() } }, 50) } }
    const hand = {
      at: s => point(s), fast: n => { speed = n },
      press: s => { const e = doc.querySelector(s); if (!e) return; point(e); mark.classList.remove('press'); void mark.offsetWidth; mark.classList.add('press'); e.click() },
      type: (s, text, then) => { const e = doc.querySelector(s), mine = run; point(e); [...text].forEach((_, i) => setTimeout(() => { if (mine === run) e.value = text.slice(0, i + 1) }, story.hurry ? 0 : 120 * i)); setTimeout(() => { if (mine === run) hand.press(then) }, story.hurry ? 0 : 120 * text.length + 200) },
    }
    fresh()
    return {
      fresh, ready: () => ready, get done() { return done },
      async upTo(n) { if (n < done) fresh(); const mine = run; await ready; if (mine === run) while (done < n) ACTS[app][done++][1](hand) },
    }
  }

  // ---- the stream: one block for each line, one for each moment when a tool speaks
  function compose(app, f) {
    const blocks = [], parts = {}, r = f.runs, wrongName = change(r.name.wrong.trim(), r.name.right.trim()), wrongLook = change(r.look.wrong, r.look.right); let at = 0
    roll.textContent = ''; const add = (el, from, to, more) => { roll.append(el); blocks.push({ el, from, to, ...more }); return el }
    for (const part of ['page', 'style', 'logic']) {
      const lines = f[part], file = FILES[part], weigh = l => 16 + Math.min(60, l.length), all = lines.reduce((s, l) => s + weigh(l), 0); parts[part] = at
      add(make('p', 'file', file), at, at + 1, { part, line: -1 })
      lines.forEach((l, i) => { const from = at, faulty = part === 'logic' && l === r.name.right ? r.name : part === 'style' && l === r.look.right ? r.look : null; at += PACE[part] * weigh(l) / all; add(make('pre', 'code', PAINT[file](faulty ? faulty.wrong : l) || ' '), from, at, { part, line: i, faulty, text: l, paint: PAINT[file] }) })
      at += 200
    }
    // a wrong name
    parts.name = at
    const name = make('div', 'scene name', `<h3>${t.rails[RAIL[app]]}</h3><p class="cmd" data-on="250">frog check main.flet</p><p class="big" data-on="700" style="--n:${r.name.wrong.trim().length}"></p><p class="tool" data-on="1250"><span>${safe(r.name.code)}</span> ${safe(r.name.says)}</p>${[r.name.help.find(h => h.startsWith('write')) ?? r.name.help[0]].map(h => `<p class="tool help" data-on="1700">${safe(h)}</p>`).join('')}<p class="ok" data-on="3250">${safe(r.name.then)}</p>`)
    add(name, at, at += PACE.name, { part: 'name', show: p => {
      const w = wrongName.word(seconds(2350, 2950, p)), indent = r.name.wrong.length - r.name.wrong.trimStart().length, big = name.querySelector('.big')
      if (p < 2350) { const s = r.name.wrong, a = r.name.from, b = a + r.name.length; put(big, PAINT['main.flet'](s.slice(indent, a)) + `<u>${safe(s.slice(a, b))}</u>` + PAINT['main.flet'](s.slice(b))) }
      else put(big, PAINT['main.flet'](wrongName.before) + `<u class="${p < 2950 ? 'now' : 'good'}">${safe(w)}</u>` + PAINT['main.flet'](wrongName.after))
      name.dataset.state = p < 1250 ? '' : p < 2950 ? 'refused' : 'good'
    }, act: p => point(p > 2350 ? FOUND[app] : null) })
    // a look
    const how = LOOK[app]; parts.look = at
    const shot = (n, more = '') => `<figure${more}>${(how.shape === 'inspector' ? ['tools', 'panel'] : ['']).map(c => `<div class="${c}"><img src="${f.at(`look-${n}.png`)}" alt="${n === 1 ? t.before : t.after}"></div>`).join('')}`
    const look = make('div', 'scene look ' + how.shape, `<h3>${t.rails[how.words]}</h3><div class="shots">${[1, 2].map(n => shot(n, ` data-on="${n === 1 ? 900 : 3300}"`) + `<figcaption>${n === 1 ? t.before : t.after}</figcaption></figure>`).join('')}</div><p class="fault" data-on="1450">${t.faults[app]}</p><pre class="mend" data-on="2000"></pre>`)
    add(look, at, at += PACE.look, { part: 'look', show: p => {
      const w = wrongLook.word(seconds(2350, 3050, p)); put(look.querySelector('.mend'), css(wrongLook.before + '\u0001' + wrongLook.after).replace('\u0001', `<u class="${p < 2350 ? '' : p < 3050 ? 'now' : 'good'}">${safe(w)}</u>`))
      look.dataset.state = p < 3050 ? 'fault' : 'good'
    }, act: p => {
      desk.classList.toggle('narrow', !!how.narrow && p > 150 && p < PACE.look - 650); flash.classList.toggle('on', (p > 760 && p < 900) || (p > 3160 && p < 3300)); point(p < PACE.look - 650 ? how.mark : null); mark.classList.toggle('inspect', how.shape === 'inspector')
    }, end: () => { desk.classList.remove('narrow'); flash.classList.remove('on'); mark.classList.remove('inspect') } })
    // the tests
    parts.tests = at; let from = 350; const acts = ACTS[app].map(([last], i) => (from += i ? ACTS[app][i - 1][0] : 0)), length = from + ACTS[app].at(-1)[0] + 350
    const tests = make('div', 'scene tests', `<h3>${t.rails.tests}</h3><ul>${r.tests.map((x, i) => `<li data-on="${acts[i]}" data-ok="${acts[i] + ACTS[app][i][0] - 250}"><i>ok</i> ${safe(x.name)}</li>`).join('')}</ul>`)
    add(tests, at, at += length, { part: 'tests', show: p => tests.querySelectorAll('li').forEach(li => li.classList.toggle('done', p >= +li.dataset.ok)), act: p => player.upTo(acts.filter(a => p >= a).length) })
    // what stays: the files, and what each tool found
    const count = p => `<li><button type="button" data-file="${p}" aria-expanded="false">${FILES[p]}</button> <span>${f[p].length} ${t.lines}</span></li>`, token = (a, c) => `<u class="${c}">${safe(a)}</u>`
    sum.innerHTML = `<p class="yours">${t.yours[app]}</p><ul class="files">${['page', 'style', 'logic'].map(count).join('')}</ul><pre class="code whole" tabindex="0" role="region" hidden></pre>
      <div class="rails"><div class="rail"><h3>${t.rails[RAIL[app]]}</h3><p class="line">${token(r.name.wrong.slice(r.name.from, r.name.from + r.name.length), 'bad')} ${token(/^\w+/.exec(r.name.right.slice(r.name.from))[0], 'good')}</p></div>
      <div class="rail ${how.shape}"><h3>${t.rails[how.words]}</h3><div class="shots">${[1, 2].map(n => shot(n) + '</figure>').join('')}</div></div>
      <div class="rail"><h3>${t.rails.tests}</h3><p class="line good">${r.tests.length} ${t.passed}</p></div></div>`
    return { app, f, blocks, parts, length: at, lines: ['page', 'style', 'logic'].reduce((n, p) => n + f[p].length, 0) }
  }

  function measureBlocks() { const was = root.classList.contains('reading'); root.classList.remove('reading'); for (const b of story.blocks) if (b.show) tell(b, b.to - b.from); for (const b of story.blocks) { b.top = b.el.offsetTop; b.bottom = b.top + b.el.offsetHeight } story.room = stream.clientHeight; root.classList.toggle('reading', was) }

  // ---- the state at one instant. Everything is computed from `now`, so one can go back as easily as forward
  function draw() {
    if (!story) return
    const { blocks, f, app } = story; let i = blocks.findLastIndex(b => b.from <= now); if (i < 0) i = 0
    const b = blocks[i], at = now - b.from
    if (i !== step) {
      const ended = blocks[step]; if (ended?.end && ended !== b) ended.end(); if (ended?.show && !b.show) { point(null); player.done && player.fresh() }
      step = i; blocks.forEach((x, n) => { x.el.classList.toggle('on', n <= i); x.el.classList.toggle('now', n === i); x.el.classList.toggle('past', n < i); if (x.show && n < i) tell(x, x.to - x.from) })
      stream.classList.toggle('told', !!b.show); write(b); chapters(b)
    }
    if (b.show) { tell(b, at); b.act(at); if (b.part === 'look') written(b) }
    const over = x => Math.max(0, x.show ? Math.min(x.top - 24, (x.top + x.bottom - story.room) / 2) : x.bottom + 46 - story.room), from = i ? over(blocks[i - 1]) : 0, y = b.show ? from + (over(b) - from) * ease(at / 700) : over(b)
    if (root.classList.contains('reading')) stream.scrollTop = y; else roll.style.transform = `translate3d(0,${-y.toFixed(1)}px,0)`; stream.classList.toggle('high', y > 4)
    if (document.activeElement !== range || playing) range.value = Math.round(now); root.style.setProperty('--at', (now / story.length).toFixed(4))
  }
  function tell(b, at) { for (const e of b.el.querySelectorAll('[data-on]')) e.classList.toggle('on', at >= +e.dataset.on); b.show(at) }
  function chapters(b) { for (const e of root.querySelectorAll('.parts button')) { const on = e.dataset.part === b.part; e.classList.toggle('now', on); if (on) e.setAttribute('aria-current', 'step'); else e.removeAttribute('aria-current') } range.setAttribute('aria-valuetext', `${t.chapters[b.part]}${b.line >= 0 ? `, ${t.line} ${b.line + 1} ${t.of} ${story.f[b.part].length}` : ''}`) }
  /** The page as far as this block: the elements that are written, the rules that are written, and the box on what is being made. */
  function write(b) {
    const { f, blocks, app } = story, d = draft.contentDocument, reach = part => { const order = ['page', 'style', 'logic', 'name', 'look', 'tests'], a = order.indexOf(b.part), c = order.indexOf(part); return c < a ? f[part].length : c > a ? 0 : b.line + 1 }
    const n = reach('page'); for (const e of d.querySelectorAll('[data-line]')) e.toggleAttribute('data-later', +e.dataset.line >= n)
    const title = f.page.findIndex(l => l.startsWith('<title')); root.querySelector('.window header b').textContent = title < n ? f.page[title].replace(/<[^>]*>/g, '') : ''
    written(b, reach('style')); if (b.show) { for (const x of blocks) if (x.faulty === f.runs.name) put(x.el, x.paint(b.part === 'name' ? x.faulty.wrong : x.text)) } else for (const x of blocks) if (x.faulty) put(x.el, x.paint(x.faulty.wrong))
    const isReal = b.part === 'tests'; if (real.classList.contains('on') !== isReal) { real.classList.toggle('on', isReal) }
    if (b.show) return; const line = f[b.part][b.line] ?? ''
    if (b.part === 'page') point([...d.querySelectorAll(`[data-line="${b.line}"]`)].at(0) ?? null)
    else if (b.part === 'style') { const s = /^[^@/\s][^{]*(?=\{)/.exec(line)?.[0].split(',')[0].replace(/::?[\w-]+(\([^)]*\))?/g, '').trim(); if (s) { let e = null; try { e = d.querySelector(s) ?? d.querySelector(s.replace(/\[[^\]]*\]/g, '')) } catch {} point(e) } }
    else { const id = /page\.([a-zA-Z]+)/.exec(line)?.[1]; if (id && id !== 'HtmlButton') point(d.getElementById(id)) }
  }
  function written(b, n = Infinity) {
    const { f } = story, cured = b.part === 'tests' || (b.part === 'look' && now - b.from >= 3050), text = f.style.slice(0, n).map(l => l === f.runs.look.right && !cured ? f.runs.look.wrong : l).join('\n'), style = draft.contentDocument.getElementById('written'); if (style && style.textContent !== text) style.textContent = text
  }

  // ---- the box around what is being made, looked at or pressed: it glides, it does not jump
  function follow(dt) {
    const e = goal, r = e?.isConnected ? e.getBoundingClientRect() : null, W = sheet.clientWidth, H = sheet.clientHeight, ok = r && r.width > 1 && r.height > 1
    if (ok) { const x = Math.max(1, r.left - 3), y = Math.max(1, r.top - 3), aim = [x, y, Math.min(W - 1, r.right + 3) - x, Math.min(H - 1, r.bottom + 3) - y], k = 1 - Math.exp(-dt / 55); box = box && mark.classList.contains('on') ? box.map((v, i) => v + (aim[i] - v) * k) : aim; mark.style.transform = `translate(${box[0].toFixed(1)}px,${box[1].toFixed(1)}px)`; mark.style.width = Math.max(0, box[2]).toFixed(1) + 'px'; mark.style.height = Math.max(0, box[3]).toFixed(1) + 'px' }
    mark.classList.toggle('on', !!ok); const size = `${W} × ${H}`, tag = $('.window header span'); if (tag.textContent !== size) tag.textContent = size; glow()
  }
  let shone = ''; function glow() { if (!story) return; const l = LIGHT[story.app], s = typeof l === 'string' ? l : l[page()?.querySelector('.board')?.dataset.signal] ?? '#DFE8EA', n = story.blocks[step], bare = !n || n.part === 'page'; const c = bare ? '#FFFFFF' : s; if (c !== shone) desk.style.setProperty('--glow', shone = c) }

  // ---- time
  function tick(time) {
    frame = 0; const dt = Math.min(50, time - (last || time)); last = time
    if (playing && story) { now = Math.min(story.length, now + dt); draw(); if (now >= story.length) finish() }
    follow(dt); if (hint && time > hint) { hint = 0; point(null) } if (busy() || (seen && time < settle)) frame = requestAnimationFrame(tick); else last = 0
  }
  const busy = () => seen && !held && !document.hidden && playing, wake = () => { if (!frame && seen && !held && !document.hidden) frame = requestAnimationFrame(tick) }
  function go(on) { playing = on; root.classList.toggle('playing', on); if (on) read(false); else if (!root.classList.contains('ended')) read(true); $('.play').setAttribute('aria-label', on ? t.pause : t.play); wake() }
  /** Stopped, the stream can be read: it scrolls. While it plays it does not, so the page's own scroll is never caught. */
  function read(on) { if (!story || root.classList.contains('reading') === on) return; root.classList.toggle('reading', on); if (on) roll.style.transform = ''; else stream.scrollTop = 0; draw() }
  function seek(to) { if (!story) return; open(false); now = Math.max(0, Math.min(story.length - 1, to)); story.hurry = true; draw(); story.hurry = false; settle = performance.now() + 900; wake() }
  /** The end: the page is loaded afresh, and belongs to the visitor. */
  async function finish() {
    const mine = story; open(true); go(false); read(false); now = story.length; const b = story.blocks.at(-1); if (step !== story.blocks.length - 1) { step = story.blocks.length - 1; story.blocks[step - 1].end?.(); desk.classList.remove('narrow'); written(b); write(b); chapters(b) }
    range.value = Math.round(now); root.style.setProperty('--at', 1); point(null); mark.classList.remove('on', 'inspect', 'press'); real.classList.remove('on'); player.fresh(true); await player.ready(); if (mine !== story || !root.classList.contains('ended')) return
    real.classList.add('on'); real.inert = false; watch(); $('.aloud').textContent = t.yours[story.app]; if (!still.matches) { box = null; point(HINT[story.app]); hint = performance.now() + 2600; settle = hint + 400; wake() }
  }
  function open(ended) { root.classList.toggle('ended', ended); sum.hidden = !ended; $('.skip').textContent = ended ? t.again : t.skip; if (!ended) { real.inert = true; $('.aloud').textContent = '' } }
  let looking = null; function watch() { looking?.disconnect(); const board = real.contentDocument?.querySelector('.board'); if (board) { looking = new MutationObserver(glow); looking.observe(board, { attributes: true }) } glow() }

  async function pick(app, { run = !still.matches, wait = false } = {}) {
    const mine = ++load; begun ||= !wait; go(false); for (const b of root.querySelectorAll('.asks button')) b.setAttribute('aria-pressed', b.dataset.app === app)
    root.dataset.app = app; root.classList.add('changing')
    try {
      const f = await files(app, tongue); if (mine !== load) return
      story = null; step = -1; now = 0; goal = null; box = null; mark.classList.remove('on', 'inspect'); real.classList.remove('on'); desk.classList.remove('narrow'); looking?.disconnect(); await stage(app, f); if (mine !== load) return
      player = hands(app, f); story = compose(app, f); range.max = Math.round(story.length); root.querySelectorAll('.parts button').forEach((e, i, all) => { const next = all[i + 1], a = story.parts[e.dataset.part], b = next ? story.parts[next.dataset.part] : story.length; e.style.flexGrow = (b - a).toFixed(0) })
      root.classList.remove('changing'); measureBlocks(); open(false); if (run || wait) draw(); if (begun ? run : false) go(true); else if (!wait || still.matches) finish()
    } catch (e) { root.classList.remove('changing'); console.error('ai section', e) }
  }

  // ---- hands
  root.querySelector('.asks').addEventListener('click', e => { const b = e.target.closest('button'); if (!b) return; pick(b.dataset.app); if (narrow.matches) $('.stage').scrollIntoView({ behavior: still.matches ? 'auto' : 'smooth', block: 'nearest' }) })
  $('.parts').addEventListener('click', e => { const b = e.target.closest('button'); if (!b || !story) return; const own = story.blocks.filter(x => x.part === b.dataset.part); if (still.matches) seek(own.at(-1).to - 60); else { seek(own[0].from + 1); go(true) } })
  // a file, to read it: it opens in the place of the summary, and the application keeps what the visitor did in it
  sum.addEventListener('click', e => {
    const b = e.target.closest('[data-file]'), whole = sum.querySelector('.whole'); if (!b) return; const file = b.dataset.file, shut = b.getAttribute('aria-expanded') === 'true'
    for (const x of sum.querySelectorAll('[data-file]')) x.setAttribute('aria-expanded', x === b && !shut)
    whole.hidden = shut; sum.querySelector('.rails').hidden = !shut; whole.setAttribute('aria-label', FILES[file]); whole.innerHTML = story.f[file].map(PAINT[FILES[file]]).join('\n'); whole.scrollTop = 0
  })
  $('.play').addEventListener('click', () => { if (!story) return pick('timer', { run: true }); if (now >= story.length) { seek(0); go(true) } else go(!playing) })
  $('.skip').addEventListener('click', () => { if (!story) return; if (root.classList.contains('ended')) { seek(0); go(true) } else finish() })
  range.addEventListener('input', () => { const to = +range.value; go(false); if (story && to >= story.length - 1) finish(); else seek(to) })
  range.addEventListener('keydown', e => {
    if (!story) return; const way = { ArrowRight: 1, ArrowUp: 1, ArrowLeft: -1, ArrowDown: -1 }[e.key]
    if (way) { e.preventDefault(); go(false); const i = Math.max(0, Math.min(story.blocks.length, (root.classList.contains('ended') ? story.blocks.length : step) + way)); if (i >= story.blocks.length) finish(); else { const b = story.blocks[i]; seek(b.show ? b.to - 60 : b.to - 1) } }
    else if (e.key === ' ' || e.key === 'Enter') { e.preventDefault(); $('.play').click() }
  })
  const measure = new ResizeObserver(() => { if (story) { measureBlocks(); draw(); settle = performance.now() + 100; wake() } }); measure.observe(stream); measure.observe(sheet)
  new IntersectionObserver((es, o) => { if (es.some(e => e.isIntersecting)) { o.disconnect(); if (!load) pick('timer', { wait: true }) } }, { rootMargin: '900px 0px' }).observe(root)
  new IntersectionObserver(es => { const e = es.at(-1); seen = e.isIntersecting; if (!begun && (e.intersectionRatio > .55 || e.intersectionRect.height > innerHeight * .6)) { begun = true; if (!story) { if (!load) pick('timer') } else if (!still.matches) go(true) } wake() }, { threshold: [0, .2, .3, .4, .56, .8] }).observe($('.stage'))
  document.addEventListener('visibilitychange', wake); still.addEventListener('change', () => { if (still.matches && playing) finish() })
  return { pause() { held = true }, resume() { held = false; wake() }, pick, seek, finish, get now() { return now }, get length() { return story?.length }, get parts() { return story?.parts } }
}
