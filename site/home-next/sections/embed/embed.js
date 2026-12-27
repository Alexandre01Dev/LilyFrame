// "In your own program": one page and one program, tied. On the left the page, app/lamp.fletx, compiled for the web by frog and running in an
// iframe; on the right a program around it, and under each its own lines. What is tied stands at the same height, on both sides of one seam.
//   embed(root, { lang }) fills the empty section `root` and gives { pause, resume }.
// The program is played by this file: it does to the page what the lines shown do to it in their own language (open, set, define, call, set_style).
import { WORDS } from './words.js'
import { PAGES, PROGRAMS, colours } from './programs.js'
import { HOSTS, COLOURS } from './hosts.js'

const LAMPS = [[73, COLOURS[0]], [40, COLOURS[3]], [0, COLOURS[0]], [20, COLOURS[1]], [0, COLOURS[2]]], AT_HOME = [true, true, false, false, false], RULES = { dusk: 18, night: 23, low: 20 }
const app = name => new URL('app/' + name, import.meta.url).href, between = (v, a, b) => Math.min(b, Math.max(a, v)), bytes = s => new TextEncoder().encode(s).length

export function embed(root, { lang }) {
  const w = WORDS[lang], still = matchMedia('(prefers-reduced-motion:reduce)')
  const home = { at: 0, by: 10, colour: COLOURS[1], hour: 21, rules: { ...RULES }, lamps: LAMPS.map(([light, colour]) => ({ light, colour, last: light || 60 })), said: [PAGES.lamp.file, `${w.rooms[0]} 73`], program: PROGRAMS[0] }
  const lamp = () => home.lamps[home.at], say = text => { home.said = [...home.said, text].slice(-4) }
  let face = 'lamp', host, call, script, rules, fade = 0, wait = 0, goal = 73, rest = 0, asked = false, arrived = false

  const choice = (name, said, items) => `<div class="embed-${name}s" role="radiogroup" aria-label="${said}">${items.map(([value, text], i) => `<label><input type="radio" name="embed-${name}" value="${value}"${i ? '' : ' checked'}><span>${text}</span></label>`).join('')}</div>`
  root.innerHTML = `<div class="embed">
    <h2 class="embed-title"><span>${w.title[0]}</span> <span>${w.title[1]}</span></h2>
    <p class="embed-lead">${w.lead}</p>
    ${choice('name', w.names, PROGRAMS.map((p, i) => [i, p.name]))}
    <div class="embed-window"><div class="embed-bar"><i></i><i></i><i></i><span></span><span></span></div>
      <iframe class="embed-page" loading="lazy" src="${app('lamp.html')}" title="${w.page}"></iframe>
      <div class="embed-slide" data-pull="light" role="slider" tabindex="0" aria-orientation="vertical" aria-label="${w.light}"><b></b></div>
      <div class="embed-host"></div></div>
    <div class="embed-code">
      ${choice('tab', w.faces, Object.entries(PAGES).map(([key, { file }]) => [key, `${w.tabs[key]} <i>${file}</i>`]))}<p class="embed-program-file"></p>
      <pre class="embed-program" lang="en" translate="no"></pre><pre class="embed-file" lang="en" translate="no"></pre></div>
    <div class="embed-foot"><p class="embed-note"></p><p><span class="embed-state"></span> <a class="embed-door" href="#">${w.docs}</a></p></div></div>`
  const box = root.firstElementChild, $ = s => box.querySelector(s), $$ = s => box.querySelectorAll(s), frame = $('.embed-page'), hostBox = $('.embed-host')

  // ---- the lines. What a visitor can change is underlined: a number is pulled, a name or a colour is pressed. A line that acts is run by its bead, or by a press anywhere on it.
  const number = key => `<span class="embed-live" data-pull="${key}" role="slider" tabindex="0" aria-label="${w[key] ?? w.rule[key]}"></span>`
  const press = (key, chip = '') => `${chip}<button type="button" class="embed-live embed-${key}" data-run="${key}" aria-label="${w.run[key]}"></button>`, ROOM = press('room'), COLOUR = press('style', '<i class="c-chip"></i>')
  const program = text => colours(text, home.program.paint)
    .replace(/(?<=>)73(?=<)/, number('light')).replace(/(?<=[>[])10(?=[\]<])/, number('by')).replace(/(?<=[> ])21(?=[\]<])/, number('hour'))
    .replace(/(?<=\((?:<\/span>)?)(?=<span class="c-st">["']ui\/)/, '<wbr>') // on a phone the file's name goes to the next line whole
    .replace('#F78BB6', COLOUR).replace('Salon', ROOM).replace(/(?<=>)(4|5|13)(?=<\/span>)/, n => `<span data-bytes="${n}"></span>`)
  const rule = text => /^store/.test(text) ? colours(text, 'froglet').replace(/\d+(?=<\/span>$)/, number(text.match(/var (\w+)/)[1])) : colours(text, 'froglet')
  function lines() {
    const { ties, lines, other } = PAGES[face], { program: { [face]: mine, beside, answer, name, file, script: second = file } } = home
    const row = (i, text, inside) => `<span class="embed-row${text ? '' : ' blank'}${ties[i] ? ` tied" data-tie="${ties[i]}` : ''}" style="--in:${text.search(/\S|$/) + 2}ch">${inside}</span>`, words = html => `<span class="embed-text">${html}</span>`
    $('.embed-program').innerHTML = mine.map((text, i) => { const tie = ties[i], run = w.run[tie]
      const bead = !tie ? '' : (run && tie !== 'room' ? `<button type="button" class="embed-bead" data-run="${tie}" aria-label="${run}"></button>` : '<i class="embed-bead"></i>') + '<i class="embed-thread"></i>'
      const after = face === 'lamp' && beside?.includes(tie) ? tie === 'room' ? ROOM : number(tie) : ''
      return row(i, text, bead + words(text && program(text)) + after + (/dim|level/.test(tie) && !answer || i === answer ? '<output></output>' : '')) }).join('')
    $('.embed-file').innerHTML = lines.map((text, i) => row(i, text, words(text && (face === 'rules' ? rule(text) : colours(text, i === 12 ? 'moss' : 'froglet'))) + (other?.[i] ? `<span class="embed-other">${other[i]}</span>` : '') + (/turn|someone/.test(ties[i]) ? '<output></output>' : '') + (ties[i] && ties[i] !== 'open' ? '<i class="embed-thread"></i>' : ''))).join('')
    $('.embed-program-file').textContent = face === 'rules' ? second : file; $('.embed-state').textContent = `${w.needs[name]}. ${w.state}`; $('.embed-note').innerHTML = w.foot[face]; box.dataset.face = face
  }

  // ---- what is shown of the house, on both sides
  function show() {
    const { light, colour } = lamp(), room = w.rooms[home.at], held = { light, by: home.by, hour: home.hour, ...home.rules }
    box.style.setProperty('--light', light); box.style.setProperty('--lamp', colour); box.style.setProperty('--next', home.colour)
    $$('[data-pull]').forEach(node => { const key = node.dataset.pull; if (!node.matches('.embed-slide')) node.textContent = held[key]; for (const [name, v] of [['min', pulls[key].least ?? 0], ['max', pulls[key].most], ['now', held[key]]]) node.setAttribute('aria-value' + name, v) })
    $$('.embed-room').forEach(node => node.textContent = room); $$('.embed-style').forEach(node => node.textContent = home.colour)
    $$('[data-bytes]').forEach(node => node.textContent = bytes({ 4: `[${home.by}]`, 5: room, 13: `["${room}", ${home.hour}]` }[node.dataset.bytes]))
    const [one, two] = $$('.embed-bar span'), terminal = home.program.host === 'terminal', name = face === 'rules' ? w.clock(home.hour) : w.app
    one.textContent = terminal ? home.program.picture : name; two.textContent = terminal ? w.terminal : ''; host.show(hostBox, home)
  }
  // The line that has just acted is lit, with its wire up to the window, in the way the call goes; then, calm, the one that holds the light.
  // What was said stands at the end of the line that said it: the page's when the page calls, the program's when the page answers.
  function light(tie, way, said, { pulled, then } = {}) {
    clearTimeout(rest); const calm = face === 'lamp' ? 'light' : 'level'
    if (way && !then) $$('output').forEach(o => o.textContent = '')
    $$('.embed-row').forEach(row => { const on = row.dataset.tie === tie
      if (on && way && !pulled) { row.classList.remove('on'); void row.offsetWidth } // pressed twice, the wire is drawn twice
      row.classList.toggle('on', on); if (on) row.dataset.way = way ?? 'calm' })
    if (said !== undefined) { const line = $(`.embed-${way === 'out' ? 'file' : 'program'} [data-tie=${tie}]`), out = line?.querySelector('output') ?? line?.nextElementSibling?.querySelector('output'); if (out) out.textContent = said }
    if (tie !== calm) rest = setTimeout(() => light(calm), 1700)
  }

  // ---- the five gestures, as the program does them
  const give = () => { call?.('setRoom', w.rooms[home.at]); call?.('setLight', lamp().light); frame.contentDocument?.documentElement.style.setProperty('--lf-color-lamp', lamp().colour) }
  const set = value => { lamp().light = value; call?.('setLight', value); show() }, keep = () => { if (lamp().light) lamp().last = lamp().light } // the switch gives back the last light
  // Opened again, the page has the light its file says, 100, and the program gives it its own; the script has the numbers of its file.
  function open() {
    settle(); say(PAGES[face].file)
    if (face === 'rules') { home.rules = { ...RULES }; for (const name in RULES) rules?.set(name, RULES[name]); show(); light('open', 'in'); clearTimeout(rest); rest = setTimeout(level, 600); return }
    const to = lamp().light; light('open', 'in'); set(100); if (still.matches) return set(to)
    goal = to; frame.style.visibility = 'hidden'; wait = setTimeout(glide, 260, to, 900)
  }
  function choose(i) { settle(); home.at = i; give(); say(`${w.rooms[i]} ${lamp().light}`); show(); if (face === 'rules') level(); else light('room', 'in') }
  function dim() { if (!call) return; settle(); const left = call('dim', home.by); lamp().light = left; keep(); say(`dim(${home.by}) = ${left}`); show(); light('dim', 'in', left) }
  function style(colour) { home.colour = lamp().colour = colour; give(); say(`color.lamp ${colour}`); show(); light('style', 'in') }
  const turn = on => { say(`turn(${on})`); light('turn', 'out', on); glide(on ? lamp().last : 0, 420) } // the page asks; the program, which has the lamp, answers
  // The program asks the rules for every lamp; for some hours the rules ask it back who is there.
  function level(pulled) {
    if (!rules) return
    stop(); const all = w.rooms.map(name => { asked = false; return [rules.call('level', name, home.hour), asked] }), [now, heard] = all[home.at]
    home.lamps.forEach((l, i) => { l.light = all[i][0]; if (l.light) l.last = l.light }); if (!pulled) say(`level(${home.hour}) = ${now}`); give(); show()
    if (!heard || pulled) return light('level', 'in', now, { pulled })
    light('someone', 'out', AT_HOME[home.at]); clearTimeout(rest); rest = setTimeout(() => light('level', 'in', now, { then: true }), 700)
  }
  function stop() { arrived = true; cancelAnimationFrame(fade); clearTimeout(wait); fade = wait = 0; frame.style.visibility = '' }
  function settle() { const moving = fade || wait; stop(); if (moving) set(goal) } // what the program holds is where the light was going
  function glide(to, time) {
    stop(); goal = to; if (still.matches) return set(to); const from = lamp().light, start = performance.now()
    const step = now => { const t = between((now - start) / time, 0, 1); set(Math.round(from + (to - from) * (1 - (1 - t) ** 3))); fade = t < 1 ? requestAnimationFrame(step) : 0 }; fade = requestAnimationFrame(step)
  }

  // ---- pulled, with a finger, a mouse or the arrows: the slider, and the numbers of the lines
  const pulls = {
    light: { get: () => lamp().light, set(v) { stop(); set(v); keep(); if (face === 'lamp') light('light', 'in', undefined, { pulled: true }) }, most: 100, page: 10 },
    by: { get: () => home.by, set(v) { home.by = v; show() }, least: 1, most: 50, page: 5 },
    hour: { get: () => home.hour, set(v) { home.hour = v; show(); level(true) }, most: 23, page: 3 },
    ...Object.fromEntries(Object.keys(RULES).map(name => [name, { get: () => home.rules[name], set(v) { home.rules[name] = v; rules?.set(name, v); show(); level(true) }, most: name === 'low' ? 100 : 24, page: 3 }])),
  }
  const pull = (key, value) => { const { get, set, least = 0, most } = pulls[key], v = between(Math.round(value), least, most); if (v !== get()) set(v) }
  box.addEventListener('pointerdown', e => {
    const node = e.target.closest('[data-pull]'); if (!node || e.button) return
    const key = node.dataset.pull, upright = node.matches('.embed-slide'), off = new AbortController(), on = (type, act) => node.addEventListener(type, act, { signal: off.signal }), end = () => off.abort(); on('pointercancel', end)
    if (upright && e.target === node) { // on the track the light goes where one presses; a finger may only be scrolling the page, so it is heard when it leaves
      const to = e => pull(key, 100 - (e.clientY - node.getBoundingClientRect().top) * 100 / node.offsetHeight); if (e.pointerType === 'touch') return on('pointerup', e => { to(e); end() }); to(e)
    }
    const { clientX: x, clientY: y } = e, from = pulls[key].get(), wide = pulls[key].most > 50 ? 2.6 : 9
    e.preventDefault(); node.setPointerCapture(e.pointerId); node.focus({ preventScroll: true })
    on('pointerup', end); on('pointermove', e => pull(key, from + (upright ? (y - e.clientY) * 100 / node.offsetHeight : (e.clientX - x) / wide)))
  })
  box.addEventListener('keydown', e => {
    const key = e.target.dataset?.pull; if (!key || e.metaKey || e.ctrlKey || e.altKey) return
    const { get, page } = pulls[key], by = { ArrowUp: 1, ArrowRight: 1, ArrowDown: -1, ArrowLeft: -1, PageUp: page, PageDown: -page, Home: -999, End: 999 }[e.key]; if (by) { e.preventDefault(); pull(key, get() + by) }
  })
  // The colour's line sets the colour it shows; when the lamp has it already, the next one.
  const run = { open, dim, level: () => level(), room: () => choose((home.at + 1) % 5), style: () => style(lamp().colour === home.colour ? COLOURS[(COLOURS.indexOf(home.colour) + 1) % 4] : home.colour), turn: () => { asks(true); setTimeout(asks, 1500) } }
  box.addEventListener('click', e => {
    const room = e.target.closest('.embed-plan [data-room]'); if (room && !room.querySelector('input')) return choose(+room.dataset.room)
    const own = e.target.closest('[data-run]'), tie = own?.dataset.run ?? e.target.closest('.embed-program .tied')?.dataset.tie
    if (!e.target.closest('[data-pull]') && (own || getSelection().isCollapsed) && !(tie === 'room' && !own)) run[tie]?.()
  })
  box.addEventListener('change', ({ target: { name, value } }) => ({ 'embed-room': () => choose(+value), 'embed-colour': () => style(value), 'embed-name': () => choosing(+value), 'embed-tab': () => turnTo(value) })[name]?.())
  // A line one points at shows its wire; and the page shows the switch that calls `turn`.
  const asks = on => frame.contentDocument?.documentElement.classList.toggle('asks', on === true)
  const near = tie => { $$('.embed-row').forEach(row => row.classList.toggle('near', !!tie && row.dataset.tie === tie)); asks(tie === 'turn') }
  box.addEventListener('pointerover', e => { if (e.pointerType === 'mouse') near(e.target.closest('.embed-row')?.dataset.tie) }); box.addEventListener('pointerleave', () => near())

  function choosing(i) {
    const before = home.program; home.program = PROGRAMS[i]; box.dataset.host = home.program.host; box.dataset.kit = home.program.kit ?? ''
    if (!host || before.host !== home.program.host) { host = HOSTS[home.program.host](w); hostBox.innerHTML = host.html }
    lines(); show(); light(face === 'lamp' ? 'light' : 'level')
  }
  // The rules have no page: their machine comes in a frame that is not shown, the first time one looks at them.
  const scripts = () => script ??= new Promise(done => {
    const held = Object.assign(document.createElement('iframe'), { src: app('rules.html'), hidden: true, title: PAGES.rules.file })
    held.onload = () => { held.contentWindow.program = { someone: name => { asked = true; return AT_HOME[w.rooms.indexOf(name)] } }; rules = held.contentWindow.held; done() }; box.append(held)
  })
  async function turnTo(next) { face = next; lines(); show(); if (face === 'lamp') return light('light'); await scripts(); if (face === 'rules') level() }

  // ---- the page comes when one is near; the first time it is in view, its light goes from 100 to 73
  const look = new IntersectionObserver(([e]) => { if (!e.isIntersecting) return; look.disconnect(); if (!arrived) { light('light', 'in'); glide(73, 1400) } }, { threshold: .6 })
  frame.addEventListener('load', () => {
    const { held } = frame.contentWindow; if (!held) { if (!arrived) { lamp().light = 100; show() } return } // where a page cannot reach into its frame, both sides at least say what the file says
    frame.contentDocument.documentElement.lang = lang; frame.contentWindow.program = { turn }; call = held.call
    if (!arrived && !still.matches) lamp().light = 100; give(); show(); look.observe(frame)
  })
  choosing(0)
  return { pause() { if (fade || wait) settle() }, resume() {} }
}
