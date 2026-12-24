// The second side: the same lamp, in a program one already has. On the left its page, app/<lang>/page.html, compiled by frog and running in an iframe; on the right the window of
// the program, drawn after the real one (hosts/<host>.js); under each, its own lines. What is tied stands at the same height, on both sides of one seam.
// The program is played by this file: it does to the page what its lines do to it in their own language (open, set, define, call).
import { PAGE, TIES, PROGRAMS, colours } from './programs.js'

const COLOURS = ['#FFC24D', '#F78BB6', '#5CC582', '#EFF7F2'], LAMPS = [[73, 0], [40, 3], [20, 0], [0, 1], [55, 2]]
const between = (v, a, b) => Math.min(b, Math.max(a, v)), bytes = s => new TextEncoder().encode(s).length, here = path => new URL(path, import.meta.url).href

export async function others(root, { lang, w, still, shade }) {
  const home = { at: 0, by: 10, said: [], program: PROGRAMS[0], lamps: LAMPS.map(([light, c]) => ({ light, colour: COLOURS[c], last: light || 60 })) }
  const lamp = () => home.lamps[home.at], say = text => { home.said = [...home.said, text].slice(-6) }
  let host, call, fade = 0, goal = 0, rest = 0

  root.innerHTML = `<div class="embed-names" role="radiogroup" aria-label="${w.names}">${PROGRAMS.map((p, i) => `<label${p.engine && !PROGRAMS[i - 1].engine ? ' class="embed-engines"' : ''}><input type="radio" name="embed-name" value="${i}"${i ? '' : ' checked'}><span>${i ? p.name : w.and}</span></label>`).join('')}</div>
    <div class="embed-window"><iframe class="embed-page" loading="lazy" src="${here(`app/${lang}/page.html`)}" title="${w.page}"></iframe><div class="embed-host"></div></div>
    <div class="embed-code"><p class="embed-file-name">page.fletx</p><p class="embed-program-name"></p><pre class="embed-file" lang="en" translate="no"></pre><pre class="embed-program" lang="en" translate="no"></pre></div>
    <p class="embed-foot"></p>`
  const $ = s => root.querySelector(s), $$ = s => root.querySelectorAll(s), box = $('.embed-window'), frame = $('.embed-page'), hostBox = $('.embed-host')

  // ---- the lines. What one can change is underlined: a number is pulled, a name or a colour is pressed. A line that acts is run by its bead, or by a press anywhere on it.
  const number = key => `<span class="embed-live" data-pull="${key}" role="slider" tabindex="0" aria-label="${w[key]}"></span>`
  const press = (key, chip = '') => `${chip}<button type="button" class="embed-live embed-${key}" data-run="${key}"></button>`
  const LIVE = { room: press('room'), light: number('light'), colour: press('colour', '<i class="c-chip"></i>') }
  const program = text => colours(text, home.program.paint).replace(/(?<=>)73(?=<)/, LIVE.light).replace(/(?<=>)10(?=<)/, number('by')).replace(/(?<=&quot;|["'])Salon(?=["'])/, LIVE.room).replace(/(?<=["'])#F78BB6(?=["'])/, LIVE.colour)
    .replace(/"\[10\]"/, `"[${number('by')}]"`).replace(/(?<=>)(4|5)(?=<\/span>)/, (_, n) => `<span data-bytes="${n}"></span>`)
  function lines() {
    const { lines, beside, answer = 9, name, file } = home.program, row = (i, text, inside) => `<span class="embed-row" style="--in:${text.search(/\S|$/) + 2}ch"${TIES[i] ? ` data-tie="${TIES[i]}"` : ''}>${inside}</span>`
    $('.embed-program').innerHTML = lines.map((text, i) => { const tie = TIES[i], run = w.run[tie]
      const bead = !tie ? '' : (run ? `<button type="button" class="embed-bead" data-run="${tie}" aria-label="${run}"></button>` : '<i class="embed-bead"></i>') + '<i class="embed-thread"></i>'
      return row(i, text, bead + `<span class="embed-text">${text && program(text)}</span>` + (beside?.includes(tie) ? `<span class="embed-beside">${LIVE[tie]}</span>` : '') + (i === answer ? '<output></output>' : '')) }).join('')
    $('.embed-file').innerHTML = PAGE.map((text, i) => row(i, text, `<span class="embed-text">${text.split(/(<[A-Z].*\/>)/).map((part, k) => k % 2 ? `<span class="embed-whole">${colours(part, 'froglet')}</span>` : part && colours(part, 'froglet')).join('')}</span>` + (TIES[i] === 'set' ? '<output></output>' : '') + (TIES[i] ? '<i class="embed-thread"></i>' : ''))).join('')
    $('.embed-program-name').textContent = file; $('.embed-foot').textContent = `${w.same} ${w.needs[name]}. ${w.states[name] ?? w.state}`
  }

  // ---- what is shown of the house, on both sides
  function show() {
    const { light, colour } = lamp(), room = w.rooms[home.at], held = { light, by: home.by }
    root.style.setProperty('--lamp', colour); shade(colour); host?.show(box, home)
    $$('.embed-program [data-pull]').forEach(node => { const key = node.dataset.pull; node.textContent = held[key]; for (const [name, v] of [['min', key === 'by' ? 1 : 0], ['max', key === 'by' ? 50 : 100], ['now', held[key]]]) node.setAttribute('aria-value' + name, v) })
    for (const [key, value] of [['room', room], ['colour', colour]]) $$('.embed-' + key).forEach(node => { node.textContent = value; node.ariaLabel = `${value}. ${w.run[key]}` })
    $$('[data-bytes]').forEach(node => { node.textContent = bytes(node.dataset.bytes === '4' ? `[${home.by}]` : room) })
  }
  // The line that has just acted is lit, with its wire up to the window, the way the call goes; then, calm, the one that holds the light.
  function light(tie, way, { said, pulled } = {}) {
    clearTimeout(rest)
    if (way) $$('output').forEach(out => { out.textContent = '' })
    $$('.embed-row').forEach(row => { const on = row.dataset.tie === tie; if (on && way && !pulled) { row.classList.remove('on'); void row.offsetWidth } row.classList.toggle('on', on); if (on) row.dataset.way = way ?? 'calm' })
    if (said !== undefined) $(way === 'out' ? '.embed-file output' : '.embed-program output').textContent = said
    if (tie !== 'light') rest = setTimeout(() => light('light'), 1700)
  }

  // ---- the gestures, as the program does them
  const give = () => { call?.('setRoom', w.rooms[home.at]); call?.('setLight', lamp().light); call?.('setColour', lamp().colour) }
  const set = value => { lamp().light = value; if (value) lamp().last = value; call?.('setLight', value); show() }, stop = () => { cancelAnimationFrame(fade); fade = 0 }
  const finish = () => { if (fade) { stop(); set(goal) } } // a light on its way is there at once: what comes next begins from it
  function glide(to, time) {
    stop(); goal = to; if (still.matches) return set(to); const l = lamp(), { light: from, last } = l, start = performance.now()
    const step = now => { const t = between((now - start) / time, 0, 1); set(Math.round(from + (to - from) * (1 - (1 - t) ** 3))); l.last = to || last; fade = t < 1 ? requestAnimationFrame(step) : 0 }; fade = requestAnimationFrame(step)
  }
  const choose = i => { finish(); home.at = i; give(); say(`${w.rooms[i]} ${lamp().light}`); show(); light('room', 'in') }
  const paint = colour => { lamp().colour = colour; give(); say(colour); show(); light('colour', 'in') }
  const run = {
    open() { finish(); const l = lamp(), { light: to, last } = l; say('page.fletx'); light('open', 'in'); set(100); l.last = last; glide(to, 900) }, // opened again, the page has the light of its file, 100, and the program gives it its own
    room: () => choose((home.at + 1) % 5), colour: () => paint(COLOURS[(COLOURS.indexOf(lamp().colour) + 1) % 4]),
    dim() { if (!call) return; finish(); const left = call('dim', home.by); lamp().light = left; if (left) lamp().last = left; say(`dim(${home.by}) = ${left}`); show(); light('dim', 'in', { said: left }) },
    turn() { finish(); const to = lamp().light ? 0 : lamp().last; say(`${w.rooms[home.at]} ${to}`); light('light', 'in'); glide(to, 380) },
  }

  // ---- pulled, with a finger, a mouse or the arrows: the slider of the program's window goes where one is; a number of its lines follows the distance
  const pulls = { light: { get: () => lamp().light, set(v) { stop(); set(v); light('light', 'in', { pulled: true }) }, least: 0, most: 100, page: 10, wide: 2.6 }, by: { get: () => home.by, set(v) { home.by = v; show() }, least: 1, most: 50, page: 5, wide: 9 } }
  const pull = (key, value) => { const { get, set, least, most } = pulls[key], v = between(Math.round(value), least, most); if (v !== get()) set(v) }
  root.addEventListener('pointerdown', e => {
    const node = e.target.closest('[data-pull]'); if (!node || e.button) return
    const key = node.dataset.pull, placed = hostBox.contains(node), upright = node.ariaOrientation === 'vertical', inset = +(node.dataset.inset ?? 0), from = pulls[key].get(), start = e.clientX, off = new AbortController()
    const go = e => { const r = node.getBoundingClientRect(); pull(key, !placed ? from + (e.clientX - start) / pulls[key].wide : upright ? (r.bottom - inset - e.clientY) * 100 / (r.height - 2 * inset) : (e.clientX - r.left - inset) * 100 / (r.width - 2 * inset)) }
    e.preventDefault(); node.setPointerCapture(e.pointerId); node.focus({ preventScroll: true, focusVisible: false }); if (placed) go(e)
    node.addEventListener('pointermove', go, { signal: off.signal }); for (const end of ['pointerup', 'pointercancel']) node.addEventListener(end, () => { off.abort(); if (end === 'pointercancel') pull(key, from) }, { signal: off.signal }) // cancelled: the finger was scrolling the page
  })
  root.addEventListener('keydown', e => {
    const key = e.target.closest?.('[data-pull]')?.dataset.pull; if (!key || e.defaultPrevented || e.metaKey || e.ctrlKey || e.altKey) return
    const { get, page } = pulls[key], by = { ArrowUp: 1, ArrowRight: 1, ArrowDown: -1, ArrowLeft: -1, PageUp: page, PageDown: -page, Home: -999, End: 999 }[e.key]; if (by) { e.preventDefault(); pull(key, get() + by) }
  })
  root.addEventListener('click', e => {
    if (e.target.closest('[data-pull],a')) return
    const own = e.target.closest('[data-run]'), room = hostBox.contains(e.target) && e.target.closest('[data-room]'), tie = own?.dataset.run ?? e.target.closest('.embed-program [data-tie]')?.dataset.tie
    if (room && !own) { if (+room.dataset.room !== home.at) choose(+room.dataset.room) } else if (own || getSelection().isCollapsed) run[tie]?.()
  })
  root.addEventListener('change', ({ target: { name, value } }) => { if (name === 'embed-colour') paint(value); else if (name === 'embed-name') choosing(+value) })
  root.addEventListener('pointerover', e => { if (e.pointerType === 'mouse') { const tie = e.target.closest('.embed-row')?.dataset.tie; $$('.embed-row').forEach(row => row.classList.toggle('near', !!tie && row.dataset.tie === tie)) } })

  // ---- the window of a program comes with its own drawing, the first time one asks for it
  let asked = 0
  const sheets = {}, sheet = name => sheets[name] ??= new Promise(done => { const link = Object.assign(document.createElement('link'), { rel: 'stylesheet', href: here(`hosts/${name}.css`), onload: done, onerror: done }); document.head.append(link) })
  async function choosing(i) {
    const mine = ++asked, next = PROGRAMS[i], [{ host: make }] = await Promise.all([import(`./hosts/${next.host}.js`), sheet(next.host)])
    if (mine !== asked) return // another name was pressed while this one was coming
    if (next.host !== home.program.host || !host) { host = make(w); if (frame.previousElementSibling) frame.previousElementSibling.remove(); frame.insertAdjacentHTML('beforebegin', host.frame); hostBox.innerHTML = host.html }
    home.program = next; home.said = ['page.fletx', `${w.rooms[home.at]} ${lamp().light}`]; root.dataset.host = next.host; lines(); show(); light('light')
  }

  // ---- the page comes when one is near, and has what the program holds
  frame.addEventListener('load', () => {
    const inside = frame.contentWindow; if (!inside.held) return
    frame.contentDocument.documentElement.lang = lang; call = inside.held.call
    inside.program = { set(level) { stop(); set(level); $('.embed-file output').textContent = level; light('set', 'out', { said: level, pulled: true }) } } // the finger is on the page: it asks, and the program, which has the lamp, answers
    give(); show()
  })
  await choosing(0)
  return {
    pause: finish, take: () => { finish(); return { at: home.at, lamps: home.lamps.map(({ light, colour }) => ({ light, colour })) } },
    give({ at, lamps }) { stop(); home.at = at; lamps.forEach(({ light, colour }, i) => Object.assign(home.lamps[i], { light, colour, last: light || home.lamps[i].last })); give(); show(); light('light') },
  }
}
