// The first side: one application in Froglet, and the files that draw it. The half of the window on the left is drawn by the file under it, and so is the right one.
// A tag one points at is outlined in the window; what one points at in the window lights its tag. The code shown is read from the files that run (app/<lang>/).
import { paint } from '../../../code.js'

// Each side has its screen and its style. Of a screen one sees its first function, or its first two; of a style, its first six styles. The rest unfolds.
const SIDES = [{ files: ['lamp.fletx', 'lamp.moss'], shown: [1, 6] }, { files: ['lights.fletx', 'lights.moss'], shown: [2, 6] }]
const TAG = /<[A-Za-z][^<>]*>|\{glow\}/g, LEVEL = 73, wait = time => new Promise(done => setTimeout(done, time))
const attribute = s => s.replace(/&/g, '&amp;').replace(/"/g, '&quot;').replace(/</g, '&lt;')

export async function own(root, { lang, w, still, shade }) {
  const place = name => new URL(`app/${lang}/${name}`, import.meta.url).href, text = {}
  await Promise.all(SIDES.flatMap(side => side.files).map(async name => { text[name] = (await (await fetch(place(name))).text()).trimEnd().split('\n') }))

  root.innerHTML = `<p class="embed-say">${w.both}</p><div class="embed-window"><div class="embed-bar"><i></i><i></i><i></i><b>${w.app}</b></div>
      <iframe class="embed-house" src="${place('lights.html')}" title="${w.house}"></iframe><div class="embed-mark" hidden><span></span></div></div>
    <div class="embed-files">${SIDES.map(({ files }, i) => `<div class="embed-side"><div class="embed-tabs" role="radiogroup" aria-label="${w.file}">${files.map((name, k) => `<label><input type="radio" name="embed-file-${i}" value="${name}"${k ? '' : ' checked'}><span>${name}</span></label>`).join('')}</div>
      <pre lang="en" translate="no"></pre><button type="button" class="embed-more"></button></div>`).join('')}</div>`
  const $ = s => root.querySelector(s), frame = $('.embed-house'), mark = $('.embed-mark'), sides = [...root.querySelectorAll('.embed-side')]
  let page, call, turn = 0 // turn: a movement that is no longer wanted sees that this has changed

  // ---- the code
  const tagged = line => { let out = '', at = 0; for (const { 0: tag, index } of line.matchAll(TAG)) { out += paint(line.slice(at, index), 'froglet') + `<span class="embed-tag${tag.length < 34 ? ' embed-whole' : ''}" data-tag="${attribute(tag)}">${paint(tag, 'froglet')}</span>`; at = index + tag.length } return out + paint(line.slice(at), 'froglet') }
  const row = (line, inside, more = '') => `<span class="embed-row${line ? '' : ' blank'}" style="--in:${line.search(/\S|$/) + 2}ch"${more}>${inside}</span>`
  // A line of style that is too long is cut between two declarations.
  const declared = html => html.replace(/<span class="c-pr">[\w-]+<\/span><span class="c-pu">:<\/span>.*?(?:<span class="c-pu">;<\/span>|(?: <span class="c-pu">}<\/span>)+|$)/g, one => one.replace(/<[^>]*>/g, '').length < 36 ? `<span class="embed-whole">${one}</span>` : one)
  function write(side, open) {
    const node = sides[side], name = node.querySelector(':checked').value, lines = text[name], style = name.endsWith('.moss')
    const first = lines.findIndex(line => /^(export fun|style)/.test(line)), ends = lines.flatMap((line, i) => i >= first && /^(}|style .*})$/.test(line) ? [i] : [])
    const from = open ? 0 : first, to = open ? lines.length : ends[SIDES[side].shown[+style] - 1] + 1
    const colours = style ? paint(lines.join('\n'), 'moss').split('\n') : []
    node.querySelector('pre').innerHTML = lines.map((line, i) => i < from || i >= to ? '' : style ? row(line, declared(colours[i]), / style |^style /.test(line) ? ` data-tag="${attribute(line.match(/style (\w+)/)?.[0] ?? '')}"` : '')
      : /^ +((lamp|glow)\.style|const dark)/.test(line) ? row(line, paint(line, 'froglet') + (/light\(\)/.test(line) ? `<output data-of="${line.includes('colour') ? 'colour' : 'level'}"></output>` : ''), ` data-tag="{${line.includes('lamp.') ? 'lamp' : 'glow'}}"`)
      : row(line, tagged(line))).join('')
    const more = node.querySelector('.embed-more'); more.textContent = open ? w.fold : w.more(lines.length - to + from); more.ariaExpanded = !!open
    const line = node.querySelector('[data-tag^="<Lamp"]')
    if (line) { line.classList.add('embed-line'); line.style.setProperty('--n', line.textContent.length); if (page) line.insertAdjacentHTML('afterend', `<button type="button" class="embed-put"></button>`); put(root.dataset.lamp !== 'out') }
    said()
  }

  // ---- from a tag to what it draws, and back
  const NAMES = { Lamp: '.moss-lamp', Street: '.moss-street', Walls: '.moss-walls', Hand: '.moss-hand', '{lamp}': '.moss-lamp', '{glow}': '.moss-glow' }
  function drawn(tag) {
    const style = tag.match(/class=\{s\.(\w+)|^style (\w+)/), room = tag.match(/name="(.*?)"/)?.[1], name = tag.match(/^<(\w+)|^\{\w+\}/)
    if (room) return [...page.querySelector('.moss-house').querySelectorAll('.moss-room')].find(node => node.textContent.trim() === room)
    if (name?.[1] === 'Words') return page.querySelector(tag.includes(' lit') ? '.moss-glow>.moss-words' : '.moss-lamp>.moss-words')
    const box = style ? '.moss-' + (style[1] ?? style[2]) : NAMES[name?.[1] ?? name?.[0]] ?? '.none'; return page.matches(box) ? page : page.querySelector(box)
  }
  const called = tag => tag.match(/class=\{(s\.\w+)/)?.[1] ?? tag.match(/^style (\w+)/)?.[1] ?? tag.match(/^<\w+/)?.[0].concat('>') ?? tag.slice(1, -1)
  function outline(tag) {
    const node = tag && page && drawn(tag); mark.hidden = !node; if (!node) return
    const boxes = (node.matches('.moss-words') ? [...node.children] : [node]).map(n => n.getBoundingClientRect()), { offsetWidth: wide, offsetHeight: tall, offsetTop: bar } = frame
    let left = Math.min(...boxes.map(b => b.left)), top = Math.min(...boxes.map(b => b.top)), right = Math.max(...boxes.map(b => b.right)), bottom = Math.max(...boxes.map(b => b.bottom))
    if (node.matches('.moss-glow')) top = bottom - (bottom - top) * level() / 100
    const edge = node.closest('.moss-street')?.getBoundingClientRect().left ?? 0 // the trees go on behind the lamp, and are not seen there
    left = Math.max(left - 3, edge); top = Math.max(top - 3, 0); right = Math.min(right + 3, wide); bottom = Math.min(bottom + 3, tall)
    mark.style.cssText = `left:${left}px;top:${top + bar}px;width:${right - left}px;height:${bottom - top}px`; mark.classList.toggle('inside', bottom > tall - 26); mark.firstChild.textContent = called(tag)
  }
  const light = node => root.querySelectorAll('[data-tag]').forEach(tag => tag.classList.toggle('on', !!node && drawn(tag.dataset.tag) === node))

  // ---- what the lamp holds, beside the two lines that give it to the page
  const level = () => +page.querySelector('.moss-hand').getAttribute('aria-valuenow')
  function said() {
    if (!page) return
    const colour = '#' + (page.querySelector('.moss-lamp').style.color.match(/\d+/g) ?? [255, 194, 77]).slice(0, 3).map(n => (+n).toString(16).padStart(2, '0')).join('').toUpperCase()
    root.style.setProperty('--lamp', colour); shade(colour)
    root.querySelectorAll('output').forEach(out => { out.innerHTML = out.dataset.of === 'level' ? level() + w.percent : `<i class="c-chip" style="background:${colour}"></i>${colour}` })
  }

  // ---- the line that puts the lamp in the house: taken away, put back; and once, when one comes, written under one's eyes
  function put(there) { root.dataset.lamp = there ? 'in' : 'out'; page?.classList.toggle('without', !there); const button = $('.embed-put'); if (button) button.textContent = there ? w.out : w.back }
  const rise = (to, time) => new Promise(done => { const mine = turn, from = level(), start = performance.now()
    const step = now => { if (mine !== turn) return done(); const t = Math.min(1, (now - start) / time); call('set', Math.round(from + (to - from) * (1 - (1 - t) ** 3))); t < 1 ? requestAnimationFrame(step) : done() }; requestAnimationFrame(step) })
  let first = !still.matches
  async function come() { if (!first) return; first = false; const mine = turn; await wait(500); if (mine !== turn) return; put(true); await wait(1150); if (mine === turn) await rise(LEVEL, 1200); if (mine === turn) settle() }
  // Whoever touches it before the end has it whole at once.
  function settle() { if (root.dataset.come === 'done') return; root.dataset.come = 'done'; turn++; first = false; put(true); if (level() < LEVEL) call('set', LEVEL) }

  sides.forEach((node, i) => { node.addEventListener('change', () => write(i)); node.querySelector('.embed-more').addEventListener('click', e => write(i, e.target.ariaExpanded !== 'true')) })
  root.addEventListener('click', e => { if (e.target.matches('.embed-put')) { const there = root.dataset.lamp === 'in'; settle(); put(!there); outline() } else if (e.target.closest('[data-tag]')) outline(e.target.closest('[data-tag]').dataset.tag) })
  root.addEventListener('pointerover', e => { if (e.pointerType === 'mouse') outline(e.target.closest('[data-tag]')?.dataset.tag) })
  root.addEventListener('pointerleave', () => outline())

  await new Promise((done, fail) => { frame.addEventListener('load', done, { once: true }); frame.addEventListener('error', fail, { once: true }) })
  // Where a page cannot be reached from the outside (LilyFrame's own engine, for now), the window and its files are there, and nothing ties them.
  if (!frame.contentWindow.held) { write(0); write(1); put(true); return { alone: true, pause() {} } }
  const inside = frame.contentWindow, sheet = frame.contentDocument.createElement('style'), away = '.without>.moss-lamp{flex-grow:0}'; call = inside.held.call
  sheet.textContent = away + '*{transition:none!important}'; frame.contentDocument.head.append(sheet); frame.contentDocument.documentElement.lang = lang
  for (let i = 0; i < 100 && !(page = inside.document.querySelector('.moss-app')); i++) await wait(30)
  const seen = new MutationObserver(said); seen.observe(page.querySelector('.moss-lamp'), { attributes: true, attributeFilter: ['style'] }); seen.observe(page.querySelector('.moss-hand'), { attributes: true, attributeFilter: ['aria-valuenow'] })
  page.addEventListener('pointerover', e => light(e.target.closest('.moss-house:not(.moss-mirror *) .moss-room,.moss-plate,.moss-hand,.moss-street'))); page.addEventListener('pointerleave', () => light())
  for (const hand of ['pointerdown', 'keydown', 'click']) page.addEventListener(hand, settle, true)
  if (first) { call('set', 0); put(false) } else { put(true); root.dataset.come = 'done' }
  write(0); write(1)
  await wait(30); sheet.textContent = away + '.moss-lamp{transition:flex-grow .95s cubic-bezier(.6,0,.15,1)}' // (what is there first is there at once)
  if (first) new IntersectionObserver(([e], look) => { if (e.isIntersecting) { look.disconnect(); come() } }, { threshold: .55 }).observe(frame)

  // ---- the lights of the house, as the other side has them: take gives them, give puts them back. A light is a record of lights.fletx: its fields in order, in v
  const kept = i => call('find', w.rooms[i])
  return {
    pause: () => { if (!first && root.dataset.come !== 'done') settle() },
    take() { settle(); return { at: w.rooms.indexOf(call('here').v[0]), lamps: w.rooms.map((_, i) => { const [, light, colour] = kept(i).v; return { light, colour } }) } },
    give({ at, lamps }) { settle(); lamps.forEach(({ light, colour }, i) => { const old = kept(i); call('change', new old.constructor(old.d, [w.rooms[i], light, colour])) }); page.querySelector('.moss-house').querySelectorAll('.moss-room').forEach(room => { if (room.textContent.trim() === w.rooms[at]) room.click() }); said(); outline() },
  }
}
