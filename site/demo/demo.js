// The page of the technical demo: what one sees in it, then how to install it. builds.json says what exists: for each system, the zip (address, size, SHA-256),
// the command, the script it runs and what each of its lines does. `ready: false` shows « soon »: a new build is a change in that file alone.
import { nav } from '../nav/nav.js'
import { words } from './words.js'

const tied = v => typeof v === 'string' ? v.replace(/ (?=[?!:;»›])/g, '\u00a0') : Array.isArray(v) ? v.map(tied) : Object.fromEntries(Object.entries(v).map(([k, x]) => [k, tied(x)]))
const lang = document.documentElement.lang === 'fr' ? 'fr' : 'en', t = lang === 'fr' ? tied(words.fr) : words.en, main = document.querySelector('main')
const plain = s => String(s).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;'), size = n => new Intl.NumberFormat(lang, { maximumFractionDigits: 1, minimumFractionDigits: 1 }).format(n / 1e6) + (lang === 'fr' ? '\u00a0Mo' : ' MB')
document.title = t.title
nav({ lang, here: 'demo' })

const { source, froglight, systems, play } = await (await fetch(new URL('builds.json', import.meta.url))).json(), NAMES = { macos: 'macOS', windows: 'Windows', linux: 'Linux' }, KINDS = Object.keys(NAMES)
const web = !!systems.macos.websites, shots = ['frog', 'layers', 'race', ...(web ? ['sites'] : [])], file = k => `pictures/${k}.webp`
const agent = navigator.userAgent, phone = /iPhone|iPad|Android/.test(agent) || (/Mac/.test(agent) && navigator.maxTouchPoints > 1), asked = new URLSearchParams(location.search).get('system')
const mine = KINDS.includes(asked) ? asked : /Windows/.test(agent) ? 'windows' : /Linux|X11/.test(agent) && !phone ? 'linux' : 'macos', order = [mine, ...KINDS.filter(k => k !== mine)], first = play?.ready && (phone || mine === 'linux')

// ---- one system: the plain words, the command, the script line by line; then without the terminal, how to open it again and how to remove it
const COPY = '<svg viewBox="0 0 20 20" aria-hidden="true"><rect x="7" y="7" width="10" height="10" rx="2.4"/><path d="M13 7V5.400A2.400 2.400 0 0 0 10.600 3H5.400A2.400 2.400 0 0 0 3 5.400v5.200A2.400 2.400 0 0 0 5.400 13H7"/></svg>'
const terminal = (name, code) => `<div class="term"><header><span>${name}</span><button type="button" class="copy">${COPY}<span aria-live="polite">${t.copy}</span></button></header><pre tabindex="0"><code>${plain(code)}</code></pre></div>`
const small = (title, code, says = '') => `<div class="short"><h4>${title}</h4>${says ? `<p>${says}</p>` : ''}${terminal('', code)}</div>`
function there(k) {
  const s = systems[k], v = x => x.replace('{source}', source).replace('{least}', s.least?.[lang] ?? '')
  return `<div class="say"><p>${t.plain[k]}</p><p>${v(t.unsure[k])}</p><p class="care">${s.browser ? t.careWeb : t.care}${!s.websites && t.only[k] ? ` ${t.only[k]}` : ''}</p></div>
  ${terminal(t.terminal[k], s.command)}
  <p class="facts"><span>${v(t.needs[k])}</span><span>zip, ${size(s.bytes)}</span></p>
  <details class="script" id="script" open><summary>${t.script}</summary><ol>${s.script.map(([code, en, fr]) => `<li><code>${plain(code)}</code><span>${lang === 'fr' ? tied(fr) : en}</span></li>`).join('')}</ol><p><a class="link" href="${s.scriptAddress}">${t.file}</a></p></details>
  <div class="ways"><section><h3>${t.byHand}</h3><ol class="steps">${t.hand[k].map(x => `<li>${x}</li>`).join('')}</ol><p class="get"><a class="button" href="${s.zip}">${t.get}</a><span>${size(s.bytes)}</span></p><p class="sum"><b>${t.sum}</b><code>${s.sha256}</code></p>${s.unmark ? small(t.mark, s.unmark, t.marked) : ''}</section>
  <section class="after">${small(t.again, s.open)}${small(t.remove, s.remove)}</section></div>`
}
// the same demo in the visitor's own browser: a second door, the main one where there is nothing to install
const door = (href, says, main) => `<a class="button${main ? ' main' : ''}" href="${href}">${says}</a>`, played = main => play?.ready ? door(`${play.address}?lang=${lang}`, t.play, main) : ''
const waits = k => `<div class="waits"><h3>${t.waits[k][0]}</h3><p>${t.waits[k][1]}</p><p class="doors">${played(true)}${door(froglight[lang], t.kit[k], !play?.ready)}${door(source, t.github)}</p></div>`

main.innerHTML = `<section class="top"><div class="words"><h1>${t.h1}</h1><p class="lead">${t.lead}${web ? ` ${t.sites}` : ''} ${t.drawn}</p><p class="doors">${first ? played(true) + door('#install', t.go) : door('#install', t.go, true) + (played(false) || door(source, t.source))}</p>${play?.ready ? `<p class="light">${t.light} <a class="link" href="${source}">${t.source}</a></p>` : ''}</div>
<figure class="stage"><div class="screen">${shots.map((k, i) => `<img src="${file(k)}" width="1280" height="800" alt="${t.pictures[k][1]}"${i ? ' loading="lazy"' : ' fetchpriority="high"'} decoding="async" data-at="${i}">`).join('')}</div>
<figcaption><p class="told"></p><div class="dots" role="radiogroup" aria-label="${t.scenes}">${shots.map((k, i) => `<button type="button" role="radio" aria-label="${t.pictures[k][0]}" data-v="${i}"><i></i></button>`).join('')}</div><small>${t.shown}</small></figcaption></figure></section>
<section class="install" id="install"><h2>${t.install}</h2>${phone ? `<p class="phone">${t.phone}</p>` : ''}
<div class="systems" role="tablist" aria-label="${t.system}">${order.map(k => `<button type="button" role="tab" id="tab-${k}" aria-controls="panel" data-v="${k}">${NAMES[k]}${systems[k].ready ? '' : `<small>${t.soon}</small>`}</button>`).join('')}</div>
<div id="panel" role="tabpanel"></div></section>`

/** One thing chosen in a row: a click, or the arrows. */
function row(root, sign, change) {
  const all = [...root.children], pick = (b, by) => { for (const x of all) { x.setAttribute(sign, x === b); x.tabIndex = x === b ? 0 : -1 } change(b.dataset.v, by) }
  for (const b of all) b.addEventListener('click', () => pick(b, true))
  root.addEventListener('keydown', e => { const by = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[e.key], i = all.indexOf(document.activeElement); if (!by || i < 0) return; e.preventDefault(); const b = all[(i + by + all.length) % all.length]; b.focus(); pick(b, true) })
  return i => pick(all[i], false)
}
const panel = main.querySelector('#panel'), tab = row(main.querySelector('.systems'), 'aria-selected', k => { panel.setAttribute('aria-labelledby', `tab-${k}`); panel.innerHTML = systems[k].ready ? there(k) : waits(k) })
tab(0)

// ---- copying: the button says it, then takes its word back
panel.addEventListener('click', async e => {
  const b = e.target.closest('.copy'); if (!b) return
  const code = b.closest('.term').querySelector('code'), said = b.querySelector('span'); let ok = true
  try { await navigator.clipboard.writeText(code.textContent) } catch { ok = false; const r = document.createRange(); r.selectNodeContents(code); const s = getSelection(); s.removeAllRanges(); s.addRange(r); try { ok = document.execCommand('copy') } catch {} }
  said.textContent = ok ? t.copied : t.failed; b.classList.toggle('done', ok); clearTimeout(b.back); b.back = setTimeout(() => { said.textContent = t.copy; b.classList.remove('done') }, 2400)
})

// ---- the pictures follow one another by themselves, until someone chooses one; they wait under the mouse, and while the page is out of sight
const stage = main.querySelector('.stage'), pictures = [...stage.querySelectorAll('img')], told = stage.querySelector('.told'); let now = 0, chosen = matchMedia('(prefers-reduced-motion:reduce)').matches, over = false, seen = true
const show = row(stage.querySelector('.dots'), 'aria-checked', (v, by) => { now = +v; if (by) chosen = true; for (const [i, p] of pictures.entries()) { p.classList.toggle('on', i === now); p.ariaHidden = String(i !== now) } if (Math.abs(now - pictures.length) <= pictures.length) pictures[(now + 1) % pictures.length].loading = 'eager'; told.textContent = t.pictures[shots[now]][1] })
show(0)
stage.addEventListener('pointerenter', () => { over = true }); stage.addEventListener('pointerleave', () => { over = false })
new IntersectionObserver(([e]) => { seen = e.isIntersecting }, { threshold: .4 }).observe(stage)
setInterval(() => { if (!chosen && !over && seen && !document.hidden && !stage.contains(document.activeElement)) show((now + 1) % pictures.length) }, 5200)
if (location.hash) document.querySelector(location.hash)?.scrollIntoView()
document.documentElement.dataset.there = ''
