// One program for six platforms: what is shared is written once, and each platform adds its part. One picks a device, and the part that it uses lights up;
// one forgets a telephone, and frog refuses the program. The files, what frog answers and what the program prints come from facts.js, which tools/multi.mjs writes.
import { choice } from '../../../design/choice/choice.js'
import { FACTS } from './facts.js'
import { strings } from './words.js'

const safe = s => s.replace(/[&<>]/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;' })[c])
const MARKS = /("(?:[^"\\\n]|\\.)*")|(@\w+)|\b(import|export|extern|abstract|fun|return|const|if|else|true|false|public|static|func|guard|val|object|in)\b|\b(vibrate|tap|buzz)\b/g, KINDS = ['str', 'tag', 'key', 'call']
const colour = s => { let out = '', at = 0; for (const m of s.matchAll(MARKS)) { const k = m.slice(1).findIndex(Boolean); out += safe(s.slice(at, m.index)) + `<i class="${KINDS[k]}">${safe(m[0])}</i>`; at = m.index + m[0].length } return out + safe(s.slice(at)) }
/** One function of a file, with what is around it left out: from the line that names it to the brace that closes it. */
const only = (text, name) => { const l = text.split('\n'), i = l.findIndex(x => new RegExp(`fun[c]? ${name}\\(`).test(x)), deep = l[i].search(/\S/), j = l.findIndex((x, k) => k > i && x.search(/\S/) === deep && x.trim() === '}'); return l.slice(i, j + 1).map(x => x.slice(deep)).join('\n') }
const FAMILY = { macos: 'desktop', windows: 'desktop', linux: 'desktop' }, uses = (part, os) => part.match(/@platform\(([^)]*)\)/)?.[1].split(/,\s*/).some(p => p === os || p === FAMILY[os])
const LOTUS = '<svg viewBox="0 0 120 78" aria-hidden="true"><ellipse cx="60" cy="63" rx="50" ry="11" fill="#2A7D50"/><ellipse cx="60" cy="61" rx="50" ry="11" fill="#4FB36B"/><g fill="#F78BB6"><path d="M60 62C36 62 20 48 14 32c20 0 38 10 46 30z"/><path d="M60 62c24 0 40-14 46-30-20 0-38 10-46 30z"/></g><g fill="#FFA9CA"><path d="M60 62C42 54 34 34 36 16c16 8 26 26 24 46z"/><path d="M60 62c18-8 26-28 24-46-16 8-26 26-24 46z"/></g><path d="M60 62C48 46 48 22 60 6c12 16 12 40 0 56z" fill="#FFD0E2"/><circle cx="60" cy="56" r="5" fill="#FFCF6B"/></svg>'

export function multi(root, { lang = 'en' } = {}) {
  const t = strings[lang] ?? strings.en, calm = matchMedia('(prefers-reduced-motion:reduce)').matches || document.documentElement.dataset.level === 'still', F = FACTS, main = F.main[lang] ?? F.main.en, names = Object.keys(t.devices)
  const parts = F.haptics.split('\n\n'), native = { ios: ['Haptics.swift', only(F.swift, 'tap')], android: ['Haptics.kt', only(F.kotlin, 'buzz')] }
  // what the program prints: here with the words it really printed, and on a telephone with the other branch of the same `if`
  const felt = t.drawing + main.match(/if \(felt\) name \+ "([^"]*)"/)[1], printed = os => native[os] ? felt : F.prints[lang] ?? F.prints.en
  root.classList.add('multi')
  root.innerHTML = `<header><h2>${t.title} <small>${t.under}</small></h2><div><p class="lead">${t.lead}</p><p class="links"><a href="../docs/${lang}/platforms/index.html">${t.docs}</a></p></div></header>
  <div class="choice" role="radiogroup" aria-label="${t.pick}">${names.map((n, i) => `<button type="button" role="radio" data-v="${n}" aria-checked="${!i}">${t.devices[n]}</button>`).join('')}</div>
  <div class="panel" data-os="ios">
    <div class="side"><div class="sheet shared"><p><b>main.flet</b> ${t.shared}</p><pre>${colour(main)}</pre></div>
    <div class="sheet says"><pre aria-live="polite"></pre><button type="button" class="forget"></button></div></div>
    <div class="side"><div class="sheet parts"><p><b>haptics.flet</b> ${t.own}</p>${parts.map((p, i) => `<pre data-part="${i}">${colour(p)}</pre>`).join('')}</div><div class="sheet native"></div></div>
    <div class="place"><div class="device"><div class="top" aria-hidden="true"><i></i><i></i><i></i><span></span></div><div class="screen"><p>${t.app}</p>${LOTUS}<b>${t.drawing}</b><button type="button">${t.save}</button><output></output></div><span class="off">${t.off}</span></div></div>
  </div>
  <div class="small"><p>${t.note}</p></div>`
  const $ = s => root.querySelector(s), panel = $('.panel'), device = $('.device'), out = $('.device output'), save = $('.screen button'), forget = $('.forget'), says = $('.says pre'); let os = 'ios', lost = false, wait = 0
  const press = () => { if (lost) return; out.textContent = printed(os); if (calm) return; device.classList.remove('pressed'); void device.offsetWidth; device.classList.add('pressed') }
  const show = play => {
    clearTimeout(wait); panel.dataset.os = os; panel.classList.toggle('lost', lost); const own = native[os]
    root.querySelectorAll('[data-part]').forEach((e, i) => { const on = !i || uses(parts[i], os); e.classList.toggle('on', on); e.classList.toggle('gone', lost && i > 0 && on) })
    $('.native').classList.toggle('gone', lost); $('.native').innerHTML = own ? `<p><b>${own[0]}</b> ${t.native[os]}</p><pre>${colour(own[1])}</pre>` : `<p class="none">${t.none(t.where[os])}</p>`
    says.innerHTML = lost ? `<i class="off">$</i> frog check\n<i class="bad">${safe(F.lost[os])}</i>` : names.map(n => `<span class="${n === os ? 'on' : ''}"><i class="off">$</i> frog check --platform ${n}\n<i class="good">${safe(F.says[n])}</i>\n</span>`).join('')
    forget.hidden = !own; forget.textContent = lost ? t.back : t.forget[os]; out.textContent = ''; save.disabled = lost; device.classList.remove('pressed')
    if (play && !lost) { if (calm) press(); else wait = setTimeout(press, 850) }
  }
  choice($('.choice'), v => { os = v; lost = false; show(true) }, os)
  forget.addEventListener('click', () => { lost = !lost; show(true) }); save.addEventListener('click', () => { clearTimeout(wait); press() })
  show(calm); if (!calm) new IntersectionObserver((l, eye) => { if (l.some(e => e.isIntersecting)) { eye.disconnect(); wait = setTimeout(press, 1100) } }, { threshold: .6 }).observe(device)
  return {}
}
