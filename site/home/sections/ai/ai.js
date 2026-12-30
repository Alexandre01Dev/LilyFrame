// The AI section: a request in people's words, the application made line after line, the tools that catch what is wrong, then the application itself.
// Everything shown is read from apps/<app>/<lang>/: the files as they were compiled, the built page, and runs.json, what the tools said (tools/record.py).
const { code } = await import(import.meta.url.includes('/next/') ? '../../../code.js' : '../../code.js') // from its folder of work too

export const strings = {
  en: {
    title: 'Your AI assistant already knows how to write this.', ai: 'AI', quotes: ['“', '”'],
    why: 'LilyFrame’s pages are <b data-strong>HTML</b> and <b data-strong=leaf>CSS</b>, and it knows both. Froglet is new to it, so the compiler guides it. Pick a request.',
    asks: {
      timer: ['A timer for my lily pad delivery.', 'Eight minutes, and it says where the pad is. I want to read it from across the pond.'],
      table: ['One pad for five.', 'Who sits where, and one more slice when somebody sits down.'],
      snake: ['A Snake.'],
    },
    you: 'You', group: 'Requests', window: 'The application', making: 'The making, line by line', chapters: { page: 'Page', style: 'Style', logic: 'Logic', name: 'Wrong name', look: 'Visible fault', tests: 'Tests' },
    rails: {
      near: 'A name that does not exist is refused, and the nearest one is given.', known: 'A name that does not exist is refused, and the ones that do are given.',
      picture: 'It can look at the page it made.', inspector: 'It can use your inspector, on your computer only, and you see what it selects.',
      tests: 'Its tests open the page and press the buttons, as you would.',
    },
    faults: { timer: ['On a phone, the digits run off the screen.', 'Now they fit.'], table: ['The names are too pale to read.', 'Now they can be read.'], snake: ['A black shape is stuck to the snake.', 'Now there is only the snake.'] },
    yours: { timer: 'Your turn. Press 3:00: it gets cut in five.', table: 'Your turn. One seat is free: write your name, and the pad is cut again.', snake: 'Your turn. Touch the game, then steer with the arrows or a finger.' },
    lines: 'lines', line: 'line', of: 'of', passed: 'tests passed', pause: 'Pause', play: 'Go on', skip: 'Try it now', again: 'Watch again', before: 'before', after: 'after',
    note: 'These three applications were written beforehand by an AI assistant, and your browser plays them back here. The tools’ answers are their own words, from runs of 24 December 2026. The mistakes were put in on purpose.',
  },
  fr: {
    title: 'Votre assistant IA sait déjà écrire ça.', ai: 'IA', quotes: ['« ', ' »'],
    why: 'Les pages de LilyFrame sont en <b data-strong>HTML</b> et en <b data-strong=leaf>CSS</b>, qu’il connaît. Froglet est nouveau pour lui : le compilateur le guide. Choisissez une demande.',
    asks: {
      timer: ['Un minuteur pour ma livraison de nénuphar.', 'Huit minutes, et il dit où elle en est. Il doit se lire depuis l’autre bout de l’étang.'],
      table: ['Un nénuphar pour cinq.', 'Qui est assis où, et une part de plus quand quelqu’un s’assied.'],
      snake: ['Un Snake.'],
    },
    you: 'Vous', group: 'Demandes', window: 'L’application', making: 'La fabrication, ligne par ligne', chapters: { page: 'Page', style: 'Style', logic: 'Logique', name: 'Nom faux', look: 'Défaut visible', tests: 'Tests' },
    rails: {
      near: 'Un nom qui n’existe pas est refusé, et le plus proche est proposé.', known: 'Un nom qui n’existe pas est refusé, et ceux qui existent sont donnés.',
      picture: 'Il peut regarder la page qu’il a faite.', inspector: 'Il peut se servir de votre inspecteur, sur votre machine seulement, et vous voyez ce qu’il sélectionne.',
      tests: 'Ses tests ouvrent la page et appuient sur les boutons, comme vous le feriez.',
    },
    faults: { timer: ['Sur un téléphone, les chiffres sortent de l’écran.', 'Maintenant, ils y tiennent.'], table: ['Les noms sont écrits trop pâles.', 'Maintenant, ils se lisent.'], snake: ['Une tache noire colle au serpent.', 'Maintenant, il n’y a plus que le serpent.'] },
    yours: { timer: 'À vous. Appuyez sur 3:00 : on le coupe en cinq.', table: 'À vous. Il reste une place : écrivez votre nom, et on recoupe le nénuphar.', snake: 'À vous. Touchez le jeu, puis dirigez avec les flèches ou le doigt.' },
    lines: 'lignes', line: 'ligne', of: 'sur', passed: 'tests réussis', pause: 'Pause', play: 'Reprendre', skip: 'L’essayer', again: 'Revoir', before: 'avant', after: 'après',
    note: 'Ces trois applications ont été écrites à l’avance par un assistant IA, et votre navigateur les rejoue ici. Les réponses des outils sont leurs propres mots, relevés le 24 décembre 2026. Les fautes ont été mises exprès.',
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
const values = s => pieces(s, /([a-z-]+(?=:\s))|([a-z-]+(?=\())|(#[\da-f]{3,8}\b)|(-?(?:\d+\.?\d*|\.\d+)(?:px|deg|em|vw|vh|fr|s|%)?)|("[^"]*")|([{}();:,/])/gi, ['pr', 'fn', 'nu', 'nu', 'st', 'pu'])
function css(s) {
  if (/^\s*(\/\*|$)/.test(s)) return span('co', s)
  const open = s.indexOf('{'), rule = /^\s*@[\w-]+/.exec(s)?.[0]; if (rule && open > 0) return span('kw', rule) + values(s.slice(rule.length, open + 1)) + css(s.slice(open + 1)); if (open < 0) return values(s)
  return pieces(s.slice(0, open), /(@[\w-]+)|(\[[\w-]+)|("[^"]*")|(::?[\w-]+)|(\.[\w-]+)|(\b[a-z][\w]*\b)|([\]=,>()])/g, ['kw', 'at', 'st', 'at', 'ty', 'tg', 'pu']) + values(s.slice(open))
}
const PAINT = { 'index.html': html, 'style.css': css, 'main.flet': s => code(s, 'froglet') }

// ---- the story of an application, as numbers (ms): how long each part lasts, then, inside the two moments that matter most, when each thing comes
const FILES = { page: 'index.html', style: 'style.css', logic: 'main.flet' }, PACE = { page: 1200, style: 2600, logic: 1200, name: 6500, look: 6000 }
const NAME = { command: 750, refused: 1300, help: 2300, mend: 4000, mended: 4700, agreed: 5000 } // the line comes out of the code; the compiler refuses it; it is corrected; the compiler agrees
const SEEN = { first: 700, fault: 1200, line: 2200, mend: 2900, mended: 3700, second: 4000 }    // a picture; its fault; the line corrected; a second picture
const RAIL = { timer: 'near', table: 'known', snake: 'near' }, FOUND = { timer: '#time', table: '.table', snake: '.snake' }
const LOOK = {
  timer: { narrow: true, mark: '#time', words: 'picture', shape: 'tall', ratio: '390/600' }, table: { mark: 'li:nth-child(4) .card', words: 'inspector', shape: 'inspector', said: ['1.69 : 1', '12.38 : 1'] },
  snake: { mark: '.snake', words: 'picture', shape: 'wide', ratio: '700/500' },
}
const LIGHT = { timer: { ready: '#DFE8EA', picked: '#F78BB6', cut: '#FFC81E', sent: '#5CC582', ten: '#5CC582', here: '#F78BB6' }, table: '#2C7A64', snake: '#FFC58F' }
// each test: how long it lasts, what it does. `fast` is the page's own clock: the timer's last test runs quicker, as it does in the tool; the snake goes a little slower than for a player, so that one has the time to read
const ACTS = {
  timer: [[600, a => a.at('#time')], [1300, a => a.press('#start')], [1300, a => a.press('#three')], [1300, a => a.press('#one')], [2000, a => { a.fast(8); a.press('#ten') }]],
  table: [[600, a => a.at('#left')], [1300, a => a.type('#name', a.you, '#go')], [1000, a => a.at('#left')], [900, a => a.press('#go')], [800, a => a.press('#go')]],
  snake: [[600, a => a.at('#say')], [550, a => { a.fast(.7); a.key('ArrowRight') }], [450, a => a.at('#apple')], [450, a => a.key('ArrowLeft')], [1900, a => a.key('ArrowDown')]],
}, HINT = { timer: '#three', table: '#name', snake: '.snake' }
const starts = app => { let at = 350; return ACTS[app].map(([ms]) => (at += ms) - ms) }

const make = (tag, name, inside) => { const e = document.createElement(tag); if (name) e.className = name; if (inside !== undefined) e.innerHTML = inside; return e }
const ease = x => x <= 0 ? 0 : x >= 1 ? 1 : x * x * (3 - 2 * x), share = (from, to, t) => Math.max(0, Math.min(1, (t - from) / (to - from)))

/** The word that changes between two lines, and how it is written again: erased letter by letter as far as needed, then typed. */
function change(wrong, right) {
  let a = 0, b = 0, same = 0; while (wrong[a] === right[a] && a < Math.min(wrong.length, right.length)) a++
  while (b < Math.min(wrong.length, right.length) - a && wrong.at(-1 - b) === right.at(-1 - b)) b++
  while (/[\w#]/.test(right[a - 1] ?? '')) a--
  const old = wrong.slice(a, wrong.length - b), now = right.slice(a, right.length - b); while (old[same] === now[same] && same < Math.min(old.length, now.length)) same++
  const off = old.length - same, all = off + now.length - same
  return { before: right.slice(0, a), after: b ? right.slice(-b) : '', word: p => { const n = Math.round(p * all); return n <= off ? old.slice(0, old.length - n) : now.slice(0, same + n - off) } }
}

/** The timers of a page, taken over: they follow `time` and wait to be asked, so a page that nobody looks at does nothing. After an absence they make up ten minutes at most.
 *  The beats of a game (`live`, and closer than 20 ms) go one for each picture and are never made up: it slows down on a slow machine, it does not leap. */
function timers(win, time, added, live) {
  const jobs = new Map(); let id = 0, at = null // `at`: while one of them runs, the moment it was due, so that the next one is counted from there
  const first = () => { let j = null; for (const x of jobs.values()) if (!j || x.at < j.at) j = x; return j }
  const add = again => (fn, ms) => { const every = Math.max(4, +ms || 0); jobs.set(++id, { id, fn, at: (at ?? time()) + every, every: again && every }); added(); return id }
  win.setTimeout = add(false); win.setInterval = add(true); win.clearTimeout = win.clearInterval = n => { jobs.delete(n) }
  return {
    get next() { return first()?.at ?? Infinity },
    beat() { for (let j; (j = first()) && j.at <= time();) { at = Math.max(j.at, time() - 6e5); if (live && j.every && j.every < 20) j.at = time() + 12; else if (j.every) j.at = at + j.every; else jobs.delete(j.id); try { j.fn() } finally { at = null } } },
  }
}

const cache = new Map()
function files(app, lang) {
  const at = name => new URL(`./apps/${app}/${lang}/${name}`, import.meta.url).href, key = app + lang, rows = s => s.trimEnd().split('\n')
  if (!cache.has(key)) cache.set(key, Promise.all(['page.html', 'style.css', 'main.flet', 'runs.json'].map(n => fetch(at(n)).then(r => { if (!r.ok) throw new Error(n + ' ' + r.status); return r.text() }))).then(([page, style, logic, runs]) => { for (const [, font] of style.matchAll(/url\(([^)]+\.woff2)\)/g)) fetch(new URL(font, at('style.css'))).catch(() => {}); return { page: rows(page), style: rows(style), logic: rows(logic), runs: JSON.parse(runs), at } }).catch(e => { cache.delete(key); throw e }))
  return cache.get(key)
}

export function ai(root, { lang = document.documentElement.lang, apps = ['timer', 'table', 'snake'] } = {}) {
  const t = strings[lang] ?? strings.en, tongue = strings[lang] ? lang : 'en', still = matchMedia('(prefers-reduced-motion: reduce)'), narrow = matchMedia('(max-width: 860px)')
  root.classList.add('ai-section')
  root.innerHTML = `<h2>${t.title}</h2><p class="why">${t.why}</p>
  <div class="asks" role="group" aria-label="${t.group}">${apps.map(a => `<button type="button" data-app="${a}" aria-pressed="false">${t.quotes[0]}<b>${t.asks[a][0]}</b>${t.asks[a][1] ? `<span> ${t.asks[a][1]}</span>` : ''}${t.quotes[1]}</button>`).join('')}</div>
  <div class="desk"><div class="window"><header><i></i><i></i><i></i><b></b><span></span></header><div class="sheet"><iframe class="draft" title="${t.making}" tabindex="-1" aria-hidden="true" inert></iframe><iframe class="real" title="${t.window}" inert></iframe><div class="mark" aria-hidden="true"><b>${t.ai}</b></div><div class="flash" aria-hidden="true"></div></div></div></div>
  <div class="stream"><div class="roll" aria-hidden="true"></div><div class="answers" aria-hidden="true"></div><div class="sum" hidden></div></div>
  <div class="times"><button type="button" class="play" aria-label="${t.pause}"><svg viewBox="0 0 20 20" width="20" height="20" aria-hidden="true"><path class="bars" d="M5 3.5h3.4v13H5zM11.6 3.5H15v13h-3.4z"/><path class="arrow" d="M6 3.2l10 6.8-10 6.8z"/></svg></button>
    <div class="track"><input type="range" min="0" step="1" value="0" aria-label="${t.making}"><div class="parts">${Object.entries(t.chapters).map(([k, v]) => `<button type="button" data-part="${k}" tabindex="-1"><i></i>${v}</button>`).join('')}</div></div>
    <button type="button" class="skip">${t.skip}</button></div>
  <p class="note">${t.note}</p><p class="aloud" aria-live="polite"></p>`
  const $ = s => root.querySelector(s), [draft, real, mark, flash, stream, roll, answers, sum, range, sheet, desk] = ['.draft', '.real', '.mark', '.flash', '.stream', '.roll', '.answers', '.sum', '.track input', '.sheet', '.desk'].map($)
  let story = null, player = null, now = 0, step = -1, playing = false, begun = false, seen = false, held = false, load = 0, over = false // `over`: it was told to its end, the window is the visitor's
  let frame = 0, last = 0, settle = 0, hint = 0, alarm = 0, picture = 0, inside = true, told = -1e9, box = null, goal = null, room = 3 // `told`: when the story came to its end
  const show = (e, url) => e.contentWindow.location.replace(url) // and not `src`, which would leave a step in the browser's history each time

  // ---- the window: the page as far as it is written, drawn from the same lines as the stream
  function stage(app, f) {
    return new Promise(done => {
      draft.onload = () => {
        const d = draft.contentDocument, first = f.page.findIndex(l => l.startsWith('<main')), body = f.page.map((l, i) => i < first || l === '</html>' ? '' : l.replace(/<([a-z]\w*)/g, `<$1 data-line="${i}"`)).join('\n')
        d.head.innerHTML = '<meta charset="utf-8">' + f.page.filter(l => l.startsWith('<link') && !l.includes('style.css')).join('') + '<style id="written"></style><style>[data-later]{display:none!important}</style>'
        d.body.innerHTML = body; done(d)
      }
      show(draft, f.at('stage.html'))
    })
  }
  const page = () => (real.classList.contains('on') ? real : draft).contentDocument
  function point(target) { goal = target ? (typeof target === 'string' ? page()?.querySelector(target) : target) : null; room = 3 + (goal?.ownerSVGElement ? thick(goal) : 0); settle = Math.max(settle, performance.now() + 400); wake() }
  /** The box of a drawing knows where its lines pass, not how thick they are: half of the thickest is added around it. */
  const thick = e => Math.max(0, ...[e, ...e.querySelectorAll('*')].map(x => { const s = getComputedStyle(x); return s.stroke === 'none' ? 0 : parseFloat(s.strokeWidth) / 2 })) * e.getScreenCTM().a

  // ---- what the tests do in the built page: the steps of tests.flet, on the page the visitor will use. Its state depends on the story's time alone, so one can go back in it too
  function hands(app, f) {
    const acts = ACTS[app], from = starts(app); let ready = null, doc = null, own = null, run = 0, done = 0, was = 0, past = 0, speed = 1, rush = false
    const fresh = given => {
      const mine = ++run; done = was = past = 0; speed = 1; own = null; real.classList.remove('on')
      ready = new Promise(ok => { real.onload = () => { if (mine !== run) return; doc = real.contentDocument; own = timers(real.contentWindow, given ? () => performance.now() : () => past, arm, given); ok() }; show(real, f.at('index.html')) })
    }
    const hand = {
      you: t.you, at: s => point(s), fast: n => { speed = n }, key(k) { point('#head'); doc.dispatchEvent(new real.contentWindow.KeyboardEvent('keydown', { key: k, bubbles: true, cancelable: true })) },
      press(s) { const e = doc.querySelector(s); point(e); mark.classList.remove('press'); if (!rush) { void mark.offsetWidth; mark.classList.add('press') } e.click() },
      type(s, text, then) {
        const e = doc.querySelector(s), win = real.contentWindow, write = n => { e.value = text.slice(0, n); e.dispatchEvent(new win.Event('input', { bubbles: true })) }; point(e)
        if (rush || !text) { write(text.length); if (then) hand.press(then); return }
        for (let n = 1; n <= text.length; n++) win.setTimeout(() => write(n), 120 * n - 119); if (then) win.setTimeout(() => hand.press(then), 120 * text.length + 200)
      },
    }
    fresh()
    return {
      fresh, ready: () => ready, get next() { return own?.next ?? Infinity }, beat() { own?.beat() },
      /** The page as it is `p` ms into the tests. `quick`: one jumps there, nothing is typed letter by letter. */
      async at(p, quick) {
        if (p < was) fresh(); const mine = run; await ready; if (mine !== run) return; real.classList.add('on')
        while (was < p) {
          const to = Math.min(p, from[done] ?? p); past += (to - was) * speed; was = to; own.beat()
          if (from[done] <= was) { rush = quick || p - was > 400; acts[done++][1](hand) }
        }
      },
    }
  }

  // ---- the stream: one block for each line, which roll by, and one for each moment when a tool speaks, always in the same place
  function compose(app, f) {
    const blocks = [], parts = {}, r = f.runs, wrongName = change(r.name.wrong.trim(), r.name.right.trim()), wrongLook = change(r.look.wrong, r.look.right), how = LOOK[app]; let at = 0
    roll.textContent = answers.textContent = ''; const add = (el, from, to, more) => { (more.show ? answers : roll).append(el); blocks.push({ el, from, to, ...more }); return el }
    for (const part of ['page', 'style', 'logic']) {
      const lines = f[part], file = FILES[part], weigh = l => 16 + Math.min(60, l.length), all = lines.reduce((s, l) => s + weigh(l), 0); parts[part] = at
      add(make('p', 'file', file), at, at + 1, { part, line: -1 })
      lines.forEach((l, i) => { const from = at, faulty = part === 'logic' && l === r.name.right ? r.name : part === 'style' && l === r.look.right ? r.look : null; at += PACE[part] * weigh(l) / all; add(make('pre', 'code', PAINT[file](faulty ? faulty.wrong : l) || ' '), from, at, { part, line: i, faulty, text: l, paint: PAINT[file] }) })
      at += 200
    }
    // a wrong name: its line comes out of the code, and grows
    parts.name = at; const indent = r.name.wrong.length - r.name.wrong.trimStart().length, help = r.name.help.find(h => h.startsWith('write')) ?? r.name.help[0]
    const name = make('div', 'scene name', `<h3 data-on="400">${t.rails[RAIL[app]]}</h3><p class="big" style="--n:${r.name.wrong.trim().length}"></p><p class="cmd" data-on="${NAME.command}">frog check main.flet</p><p class="tool" data-on="${NAME.refused}"><span>${safe(r.name.code)}</span> ${safe(r.name.says)}</p><p class="tool help" data-on="${NAME.help}">${safe(help)}</p><p class="ok" data-on="${NAME.agreed}">${safe(r.name.then)}</p>`), big = name.querySelector('.big')
    add(name, at, at += PACE.name, { part: 'name', show: p => {
      if (p < NAME.mend) { const s = r.name.wrong, a = r.name.from, b = a + r.name.length; put(big, PAINT['main.flet'](s.slice(indent, a)) + `<u>${safe(s.slice(a, b))}</u>` + PAINT['main.flet'](s.slice(b))) }
      else put(big, PAINT['main.flet'](wrongName.before) + `<u class="${p < NAME.mended ? 'now' : 'good'}">${safe(wrongName.word(share(NAME.mend, NAME.mended, p)))}</u>` + PAINT['main.flet'](wrongName.after))
      name.dataset.state = p < NAME.refused ? '' : p < NAME.mended ? 'refused' : 'good'
      const k = 1 - ease(p / 650), way = story?.way; big.style.transform = k && way ? `translate(${(way.x * indent * k).toFixed(1)}px,${(way.y * k).toFixed(1)}px) scale(${1 + (way.size - 1) * k})` : ''
    }, act: p => point(p > NAME.mend ? FOUND[app] : null) })
    // a look
    parts.look = at; const shot = (n, more = '') => `<figure${more}>${(how.said ? ['tools', 'panel'] : ['']).map(c => `<div class="${c}"><img decoding="async" data-shot="${f.at(`look-${n}.png`)}" alt="${n === 1 ? t.before : t.after}"></div>`).join('')}`
    const look = make('div', 'scene look ' + how.shape, `<h3>${t.rails[how.words]}</h3><div class="shots" style="--ratio:${how.ratio}">${[1, 2].map(n => shot(n, ` data-on="${n === 1 ? SEEN.first : SEEN.second}"`) + `<figcaption>${n === 1 ? t.before : t.after}</figcaption></figure>`).join('')}</div><p class="fault" data-on="${SEEN.fault}"></p><pre class="mend" data-on="${SEEN.line}"></pre>`)
    add(look, at, at += PACE.look, { part: 'look', show: p => {
      put(look.querySelector('.fault'), t.faults[app][p < SEEN.second ? 0 : 1])
      put(look.querySelector('.mend'), css(wrongLook.before + '\u0001' + wrongLook.after).replace('\u0001', `<u class="${p < SEEN.mend ? '' : p < SEEN.mended ? 'now' : 'good'}">${safe(wrongLook.word(share(SEEN.mend, SEEN.mended, p)))}</u>`))
      look.dataset.state = p < SEEN.mended ? 'fault' : 'good'
    }, act: p => {
      const looks = p > 150 && p < PACE.look - 650, taken = [SEEN.first, SEEN.second].some(s => p > s - 140 && p < s)
      desk.classList.toggle('narrow', !!how.narrow && looks); flash.classList.toggle('on', taken); point(looks ? how.mark : null); mark.classList.toggle('inspect', !!how.said)
    }, end: () => { desk.classList.remove('narrow'); flash.classList.remove('on'); mark.classList.remove('inspect') } })
    // the tests
    parts.tests = at; const from = starts(app), end = i => from[i] + ACTS[app][i][0]
    const tests = make('div', 'scene tests', `<h3>${t.rails.tests}</h3><ul>${r.tests.map((x, i) => `<li data-on="${from[i]}" data-ok="${end(i) - 200}"><i>ok</i> ${safe(x.name)}</li>`).join('')}</ul>`)
    add(tests, at, at += end(from.length - 1) + 400, { part: 'tests', show: p => tests.querySelectorAll('li').forEach(li => li.classList.toggle('done', p >= +li.dataset.ok)), act: (p, quick) => player.at(p, quick) })
    // what stays: the files, and what each tool found; each of these leads back to its moment
    const swap = (a, b) => `<s>${safe(a)}</s> <b>${safe(b)}</b>`, right = /^[\w-]+/.exec(r.name.right.slice(r.name.from))[0]
    const proofs = { name: [swap(r.name.wrong.slice(r.name.from, r.name.from + r.name.length), right), t.rails[RAIL[app]]], look: [how.said ? swap(...how.said) : `<span class="shots" style="--ratio:${how.ratio}">${[1, 2].map(n => `<img decoding="async" data-shot="${f.at(`look-${n}.png`)}" alt="${n === 1 ? t.before : t.after}">`).join('')}</span>`, t.rails[how.words]], tests: [`<b>${r.tests.length} ${t.passed}</b>`, t.rails.tests] }
    sum.innerHTML = `<p class="yours">${t.yours[app]}</p><ul class="files">${['page', 'style', 'logic'].map(p => `<li><button type="button" data-file="${p}" aria-expanded="false">${FILES[p]}</button> <span>${f[p].length} ${t.lines}</span></li>`).join('')}</ul><pre class="code whole" tabindex="0" role="region" hidden></pre>
      <ul class="proofs">${Object.entries(proofs).map(([part, [proof, words]]) => `<li class="${part} ${part === 'look' ? how.shape : ''}"><button type="button" data-part="${part}"><span class="proof">${proof}</span><span class="words">${words}</span></button></li>`).join('')}</ul>`
    const shots = [...root.querySelectorAll('img[data-shot]')]
    const pictures = () => {
      for (const image of shots.splice(0)) image.src = image.dataset.shot
    }
    return { app, f, blocks, parts, length: at, pictures }
  }

  /** Where each line is, and the way the wrong one goes from the code to its place among the tools' answers. */
  function measure() {
    const was = root.classList.contains('reading'), { blocks, f } = story; root.classList.remove('reading')
    for (const b of blocks) if (!b.show) { b.top = b.el.offsetTop; b.bottom = b.top + b.el.offsetHeight } story.room = stream.clientHeight
    const line = blocks.find(b => b.faulty === f.runs.name), next = blocks.findIndex(b => b.show), big = blocks[next].el.querySelector('.big'), size = e => parseFloat(getComputedStyle(e).fontSize)
    story.way = { x: size(line.el) * .6, y: Math.max(0, line.top - place(blocks[next - 1])) - big.offsetTop, size: size(line.el) / size(big) }; root.classList.toggle('reading', was)
  }
  /** How far the code is rolled when a line is the last one: it stays near the foot. */
  const place = b => Math.max(0, b.bottom + 46 - story.room)

  // ---- the state at one instant. Everything is computed from `now`, so one can go back as easily as forward
  function draw(quick = false) {
    if (story && now >= story.parts.look - 1500) story.pictures()
    if (!story || over) return // at the end the window belongs to the visitor: nothing here touches it any more
    const { blocks } = story, i = Math.max(0, blocks.findLastIndex(b => b.from <= now)), b = blocks[i], at = now - b.from, reading = root.classList.contains('reading')
    if (i !== step) {
      const left = blocks[step]; left?.end?.(); if (left?.show && !b.show) point(null); step = i
      blocks.forEach((x, n) => { x.el.classList.toggle('on', n <= i); x.el.classList.toggle('now', n === i) }); stream.classList.toggle('told', !!b.show); write(b); chapters(b)
    }
    if (b.show) { tell(b, at); b.act(at, quick); if (b.part === 'look') written(b) }
    else { const y = place(b); if (!reading) roll.style.transform = `translate3d(0,${-y.toFixed(1)}px,0)`; stream.classList.toggle('high', y > 4) }
    if (reading) stream.scrollTop = b.show ? 0 : place(b)
    if (document.activeElement !== range || playing) range.value = Math.round(now); range.parentElement.style.setProperty('--at', (now / story.length).toFixed(4))
  }
  function tell(b, at) { for (const e of b.el.querySelectorAll('[data-on]')) e.classList.toggle('on', at >= +e.dataset.on); b.show(at) }
  function chapters(b) {
    for (const e of root.querySelectorAll('.parts button')) { const on = e.dataset.part === b.part; e.classList.toggle('now', on); if (on) e.setAttribute('aria-current', 'step'); else e.removeAttribute('aria-current') }
    range.setAttribute('aria-valuetext', `${t.chapters[b.part]}${b.line >= 0 ? `, ${t.line} ${b.line + 1} ${t.of} ${story.f[b.part].length}` : ''}`)
  }
  /** The page as far as this block: the elements that are written, the rules that are written, and the box on what is being made. */
  function write(b) {
    const { f, blocks } = story, d = draft.contentDocument, order = Object.keys(t.chapters), reach = part => { const a = order.indexOf(b.part), c = order.indexOf(part); return c < a ? f[part].length : c > a ? 0 : b.line + 1 }
    const n = reach('page'); for (const e of d.querySelectorAll('[data-line]')) e.toggleAttribute('data-later', +e.dataset.line >= n)
    const title = f.page.findIndex(l => l.startsWith('<title')); $('.window header b').textContent = title < n ? f.page[title].replace(/<[^>]*>/g, '') : ''
    written(b, reach('style')); for (const x of blocks) if (x.faulty) put(x.el, x.paint(!b.show || (b.part === 'name' && x.faulty === f.runs.name) ? x.faulty.wrong : x.text))
    story.bare = getComputedStyle(d.querySelector('main')).backgroundColor === 'rgba(0, 0, 0, 0)'
    if (b.part !== 'tests') real.classList.remove('on'); if (b.show) return
    const line = f[b.part][b.line] ?? ''
    if (b.part === 'page') point(d.querySelector(`[data-line="${b.line}"]`))
    else if (b.part === 'style') { const s = /^[^@/\s][^{]*(?=\{)/.exec(line)?.[0].split(',')[0].replace(/::?[\w-]+(\([^)]*\))?/g, '').trim(); if (s) { let e = null; try { e = d.querySelector(s) ?? d.querySelector(s.replace(/\[[^\]]*\]/g, '')) } catch {} point(e) } }
    else { const id = /page\.([a-zA-Z]+)/.exec(line)?.[1], e = id && d.getElementById(id); if (e) point(e.closest('defs') ? d.querySelector(`use[href="#${id}"]`) : e) } // a line kept to be drawn several times is shown where it is drawn
  }
  function written(b, n = Infinity) {
    const { f } = story, cured = b.part === 'tests' || (b.part === 'look' && now - b.from >= SEEN.mended), text = f.style.slice(0, n).map(l => l === f.runs.look.right && !cured ? f.runs.look.wrong : l).join('\n'), style = draft.contentDocument.getElementById('written'); if (style && style.textContent !== text) style.textContent = text
  }

  // ---- the box around what is being made, looked at or pressed: it glides, it does not jump
  function follow(dt) {
    const r = goal?.isConnected ? goal.getBoundingClientRect() : null, W = sheet.clientWidth, H = sheet.clientHeight, ok = !!r && r.width > 1 && r.height > 1
    if (ok) {
      const x = Math.max(1, r.left - room), y = Math.max(1, r.top - room), aim = [x, y, Math.min(W - 1, r.right + room) - x, Math.min(H - 1, r.bottom + room) - y], k = 1 - Math.exp(-dt / 55); box = box && mark.classList.contains('on') ? box.map((v, i) => v + (aim[i] - v) * k) : aim
      mark.style.cssText = `transform:translate(${box[0].toFixed(1)}px,${box[1].toFixed(1)}px);width:${Math.max(0, box[2]).toFixed(1)}px;height:${Math.max(0, box[3]).toFixed(1)}px`; mark.classList.toggle('inside', box[1] < 24)
    }
    mark.classList.toggle('on', ok); const size = `${W} × ${H}`, tag = $('.window header span'); if (tag.textContent !== size) tag.textContent = size; glow()
  }
  /** The light the window throws around it is the light of what it shows: white as long as the page has no colour. */
  let shone = ''; function glow() {
    if (!story) return; const main = page()?.querySelector('main'), l = LIGHT[story.app], c = story.bare && !over ? '#FFFFFF' : l[main?.dataset.step] ?? (typeof l === 'string' ? l : l.ready)
    if (c !== shone) desk.style.setProperty('--glow', shone = c)
  }

  // ---- time
  function tick(time) {
    frame = 0; const gone = time - (last || time), dt = Math.min(50, gone); last = time
    if (playing && story) { now = Math.min(story.length, now + dt); draw(); if (now >= story.length) finish() }
    follow(gone); if (hint && time > hint) { hint = 0; point(null) } if (busy() || (awake() && time < settle)) frame ||= requestAnimationFrame(tick); else if (!frame) last = 0 // point() may have asked for the next picture already: asked twice, they double at every picture
  }
  const awake = () => seen && !held && !document.hidden, busy = () => awake() && playing, wake = () => { if (!frame && awake()) frame = requestAnimationFrame(tick) }
  /** Once the application is the visitor's, its own clock is the real one: it wakes for its next beat only, and only while it is seen. */
  function arm() {
    clearTimeout(alarm); cancelAnimationFrame(picture); if (!over || !awake() || player.next === Infinity) return
    const wait = player.next - performance.now(), go = () => { player.beat(); arm() }; if (wait < 20) picture = requestAnimationFrame(go); else alarm = setTimeout(go, wait)
  }
  /** A game is stopped by the loss of the keys: it is told so when it goes out of sight. Once it waits, and the pointer is elsewhere, the keys are the page's again. */
  function leave() { if (!over) return; if (!awake()) real.contentWindow.dispatchEvent(new Event('blur')); if (!inside && page()?.querySelector('[data-game=wait]')) real.blur() }
  function go(on) { playing = on; root.classList.toggle('playing', on); if (on) read(false); else if (!over) read(true); $('.play').setAttribute('aria-label', on ? t.pause : over ? t.again : t.play); wake() }
  /** Stopped, the stream can be read: it scrolls. While it plays it does not, so the page's own scroll is never caught. */
  function read(on) { if (!story || root.classList.contains('reading') === on) return; root.classList.toggle('reading', on); if (on) roll.style.transform = ''; else stream.scrollTop = 0; draw() }
  function seek(to) { if (!story) return; open(false); now = Math.max(0, Math.min(story.length - 1, to)); draw(true); settle = performance.now() + 900; wake() }
  /** To a part of the story, which goes on from there. Without motion, to its end. */
  function jump(part) { if (!story) return; const own = story.blocks.filter(b => b.part === part); if (still.matches) seek(own.at(-1).to - 60); else { seek(own[0].from + 1); go(true) } }
  /** The end: the page is loaded afresh, and belongs to the visitor. */
  async function finish(touched) {
    if (!story || over) return; const mine = story, { blocks, app } = story, b = blocks.at(-1); if (step !== blocks.length - 1) { blocks[step]?.end?.(); step = blocks.length - 1; now = story.length; write(b); chapters(b) }
    story.pictures(); now = story.length; told = performance.now(); open(true); go(false); read(false); range.value = Math.round(now); range.parentElement.style.setProperty('--at', 1); point(null); mark.classList.remove('on', 'inspect', 'press'); player.fresh(true); await player.ready(); if (mine !== story || !over) return
    real.classList.add('on'); real.inert = false; if (touched) real.contentWindow.focus(); watch(); $('.aloud').textContent = t.yours[app]; if (!still.matches) { box = null; point(HINT[app]); hint = performance.now() + 2600; settle = hint + 400; wake() }
  }
  /** From the story to the visitor's turn, or back. On a phone the window then comes up under the controls, and what the tools found goes below it: it slides there. */
  function open(ended) {
    const was = desk.getBoundingClientRect().top, back = over && !ended; over = ended; root.classList.toggle('ended', ended); sum.hidden = !ended; $('.skip').textContent = ended ? t.again : t.skip
    if (!ended) { real.inert = true; looking?.disconnect(); clearTimeout(alarm); cancelAnimationFrame(picture); $('.aloud').textContent = '' } if (back && story) { measure(); player.fresh() }
    const by = was - desk.getBoundingClientRect().top; if (Math.abs(by) > 1 && !still.matches) desk.animate([{ transform: `translateY(${by}px)` }, { transform: 'none' }], { duration: 480, easing: 'cubic-bezier(.3,.1,.2,1)' })
  }
  let looking = null; function watch() { const main = real.contentDocument.querySelector('main'); looking?.disconnect(); looking = new MutationObserver(() => { glow(); leave() }); looking.observe(main, { attributes: true }); glow(); for (const touched of ['pointerdown', 'keydown']) real.contentWindow.addEventListener(touched, () => { hint &&= 1; wake() }, { once: true }) }

  function chosen(app) { root.dataset.app = app; for (const b of root.querySelectorAll('.asks button')) b.setAttribute('aria-pressed', b.dataset.app === app) }
  async function pick(app, { run = !still.matches, wait = false } = {}) {
    const mine = ++load; begun ||= !wait; go(false); chosen(app); root.classList.add('changing')
    try {
      const f = await files(app, tongue); if (mine !== load) return
      story?.blocks[step]?.end?.(); story = null; step = -1; now = 0; goal = null; box = null; mark.classList.remove('on', 'inspect'); real.classList.remove('on'); open(false); await stage(app, f); if (mine !== load) return
      player = hands(app, f); story = compose(app, f); range.max = Math.round(story.length); root.querySelectorAll('.parts button').forEach((e, i, all) => { const next = all[i + 1]; e.style.flexGrow = ((next ? story.parts[next.dataset.part] : story.length) - story.parts[e.dataset.part]).toFixed(0) })
      root.classList.remove('changing'); measure(); if (run || wait) draw(); if (begun ? run : false) go(true); else if (!wait || still.matches) finish()
    } catch (e) { if (mine !== load) return; root.classList.remove('changing'); console.error('ai section', e); if (story) { chosen(story.app); if (now < story.length) go(true) } } // it could not be read: the one before goes on
  }

  // ---- hands
  const again = e => e.detail > 1 || e.timeStamp < told + 500 // the second click of a double click, or a press made as the story came to its end by itself: what was wanted is done
  const face = () => { if (narrow.matches) $('.times').scrollIntoView({ behavior: still.matches ? 'auto' : 'smooth', block: 'start' }) } // on a phone, the finger is not where the story is told
  $('.asks').addEventListener('click', e => { const b = e.target.closest('button'); if (b) { pick(b.dataset.app); face() } })
  $('.parts').addEventListener('click', e => { const b = e.target.closest('button'); if (b) jump(b.dataset.part) })
  sheet.addEventListener('click', () => { if (story && !over) finish(true) }) // whoever reaches for the application gets it, and its keys
  sheet.addEventListener('pointerenter', () => { inside = true }); sheet.addEventListener('pointerleave', () => { inside = false; leave() })
  // a file, to read it: it opens in the place of what the tools found, and the application keeps what the visitor did in it
  sum.addEventListener('click', e => {
    const b = e.target.closest('button'), whole = sum.querySelector('.whole'); if (!b) return; if (b.dataset.part) { jump(b.dataset.part); return face() } const file = b.dataset.file, shut = b.getAttribute('aria-expanded') === 'true'
    for (const x of sum.querySelectorAll('[data-file]')) x.setAttribute('aria-expanded', x === b && !shut)
    whole.hidden = shut; sum.querySelector('.proofs').hidden = !shut; whole.setAttribute('aria-label', FILES[file]); whole.innerHTML = story.f[file].map(PAINT[FILES[file]]).join('\n'); whole.scrollTop = 0
  })
  $('.play').addEventListener('click', e => { if (again(e)) return; if (!story) return root.classList.contains('changing') ? undefined : pick(root.dataset.app ?? apps[0], { run: true }); if (over) { seek(0); go(true) } else go(!playing) })
  $('.skip').addEventListener('click', e => { if (!story || again(e)) return; if (over) { seek(0); go(true) } else finish() })
  range.addEventListener('input', () => { const to = +range.value; go(false); if (story && to >= story.length - 1) finish(); else seek(to) })
  range.addEventListener('keydown', e => {
    if (!story) return; const way = { ArrowRight: 1, ArrowUp: 1, ArrowLeft: -1, ArrowDown: -1 }[e.key], { blocks } = story
    if (way) { e.preventDefault(); go(false); const i = Math.max(0, Math.min(blocks.length, (over ? blocks.length : step) + way)); if (i >= blocks.length) finish(); else { const b = blocks[i]; seek(b.show ? b.to - 60 : b.to - 1) } }
    else if (e.key === ' ' || e.key === 'Enter') { e.preventDefault(); $('.play').click() }
  })
  new ResizeObserver(() => { if (story && !over) { measure(); draw() } }).observe(stream)
  new ResizeObserver(() => { settle = Math.max(settle, performance.now() + 400); wake() }).observe(sheet)
  new IntersectionObserver((es, o) => { if (es.some(e => e.isIntersecting)) { o.disconnect(); if (!load) pick(apps[0], { wait: true }) } }, { rootMargin: '900px 0px' }).observe(root)
  new IntersectionObserver(es => { const e = es.at(-1); seen = e.isIntersecting; if (!begun && (e.intersectionRatio > .55 || e.intersectionRect.height > innerHeight * .6)) { begun = true; if (!story) { if (!load) pick(apps[0]) } else if (!still.matches) go(true) } wake(); arm(); leave() }, { threshold: [0, .2, .3, .4, .56, .8] }).observe(desk)
  document.addEventListener('visibilitychange', () => { wake(); arm(); leave() }); still.addEventListener('change', () => { if (still.matches && playing) finish() })
  return { pause() { held = true; arm(); leave() }, resume() { held = false; wake(); arm() }, pick, seek, finish, get now() { return now }, get length() { return story?.length }, get parts() { return story?.parts } }
}
