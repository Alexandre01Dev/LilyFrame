// From the code to the open app. The lines of an HTML file and of a CSS file leave their page and land, one by one, on the part of the
// interface that they are; the interface, seen in four layers, closes into one file; the file opens. One number says where one is on
// that way, `at`, from 0 to 3: a slider moves it, the four steps go to it, and it goes by itself once, from 0 to 1, on arrival.
import { FACES } from '../../weights/app.js'
import { FIGURES, strings } from './words.js'

const { min, max, round } = Math, clamp = v => max(0, min(1, v)), smooth = (v, a, b) => { const t = clamp((v - a) / (b - a)); return t * t * (3 - 2 * t) }
const safe = s => s.replace(/[&<>]/g, c => `&#${c.charCodeAt()};`), WHO = ['lily', 'moss', 'mint', 'you']
/** The two files: [the part it is, the line]. A part named in both is written by the first and painted by the second. */
const html = c => [['bar', '<header>Chat</header>'], ['room', `<h2>${c.room}</h2>`], ['people', '<img src="lily.svg"> ×4'], [, '<ol>'], ...c.said.map(([who, what], i) => ['li' + i, `  <li><b>${who}</b> ${what}</li>`]), [, '</ol>'], ['field', `<input placeholder="${c.write}">`]]
const css = [['chat', 'main', 'background', '#292623'], ['bar', 'header', 'background', '#1f1d1a'], ['room', 'h2', 'border-bottom', '1px solid #4a453f'], ['people', 'img.on', 'outline', '2px solid #f0a04b'], ['field', 'input', 'background', '#3a3631']]
const TAGS = { bar: '<header>', room: '<h2>', people: '<img>', field: '<input>', li0: '<li>', li1: '<li>', li2: '<li>', li3: '<li>' }
const ink = s => safe(s).replace(/(&#60;\/?)([a-z0-9]+)/g, '$1<i>$2</i>').replace(/(src|placeholder)=/g, '<u>$1</u>=')
const layer = (kind, i, t) => { const c = t.chat, k = (n, more = '') => `data-k="${n}" data-tag="${safe(TAGS[n])}" data-css="${css.find(r => r[0] === n)?.[3] ?? ''}"${more}`
  return `<div class="layer ${kind}" style="--i:${i}"><p>${t.layers[i]}</p><div class="small-chat" data-k="chat"><div class="bar" ${k('bar')}><i></i><i></i><i></i><b>Chat</b></div><div class="room" ${k('room')}><span>${c.room}</span><div class="people" ${k('people')}>${WHO.map((w, n) => `<em${n ? '' : ' class="on"'}><svg viewBox="0 0 40 40">${FACES[w]}</svg></em>`).join('')}</div></div><ol class="said">${c.said.map(([who, what], n) => `<li ${k('li' + n)}><b>${who}</b> ${what}</li>`).join('')}</ol><div class="form"><div class="field" ${k('field')}>${c.write}</div></div></div></div>` }

export function compile(root, { lang = 'en' } = {}) {
  const t = strings[lang] ?? strings.en, calm = matchMedia('(prefers-reduced-motion: reduce)').matches, LAST = FIGURES[1].open[1], mid = f => (f.open[0] + f.open[1]) / 2
  root.classList.add('compile')
  root.innerHTML = `<header class="words"><h2>${t.title}</h2><p>${t.lead}</p></header>
  <div class="stage" role="img" aria-label="${t.scene}"><div class="set">
    <div class="file html"><p>chat.html</p><pre>${html(t.chat).map(([k, s]) => `<span class="line"${k ? ` data-k="${k}"` : ''}>${ink(s)}</span>`).join('')}</pre></div>
    <div class="file css"><p>chat.css</p><pre>${css.map(([k, who, what, v]) => `<span class="line" data-k="${k}"><i>${who}</i> { <u>${what}</u>: <b style="--c:${v.match(/#\w+/)[0]}">${v}</b> }</span>`).join('')}</pre></div>
    <div class="view"><div class="turn">${['tree', 'paint', 'pictures', 'letters'].map((n, i) => layer(n, i, t)).join('')}<div class="cover"><svg viewBox="0 0 20 20" aria-hidden="true"><path fill="#4FB36B" d="M10 1.5a8.5 8.5 0 1 0 8.5 8.5H10z"/><circle fill="#F78BB6" cx="14.4" cy="5.6" r="2.9"/></svg><b>${t.file}</b></div></div></div>
    <div class="air"></div></div></div>
  <div class="way"><input type="range" min="0" max="300" value="${calm ? 100 : 0}" aria-label="${t.slider}"><div class="steps">${t.steps.map(([a, b]) => `<button type="button"><b>${a}</b><span>${b}</span></button>`).join('')}</div></div>
  <div class="race"><h3>${t.race}</h3><dl>${FIGURES.map((f, i) => `<div class="s${i}"><dt>${t.sides[i]}</dt><dd><i style="--long:${mid(f) / LAST}"></i><b>${f.open[0]} ${t.to} ${f.open[1]} ${t.ms}</b><span>${t.memory(f.memory)}</span></dd></div>`).join('')}</dl><p class="note">${t.note}</p><p class="js">${t.js} <a href="../computer/page/?lang=${lang}">${t.unbound}</a></p></div>`
  const $ = s => root.querySelector(s), $$ = s => [...root.querySelectorAll(s)], stage = $('.stage'), set = $('.set'), air = $('.air'), range = $('.way input'), steps = $$('.steps button')

  // ---- what flies: a copy of each line, from its file to its part, in the layer that it makes
  const flights = $$('.file .line[data-k]').map(line => { const painted = !!line.closest('.css'), e = Object.assign(document.createElement('span'), { className: 'fly ' + (painted ? 'css' : 'html'), textContent: line.textContent.trim() }); air.append(e); return { line, e, k: line.dataset.k, painted } })
  flights.forEach((f, i) => { f.from = .24 + .62 * i / flights.length; f.parts = $$(`.layer${f.painted ? '.paint' : ':not(.paint)'} [data-k="${f.k}"]`); f.aim = $(`.layer.${f.painted ? 'paint' : f.k === 'people' ? 'pictures' : 'tree'} [data-k="${f.k}"]`) })
  let at = calm ? 1 : 0, scale = 1
  const measure = () => {
    const tall = stage.clientWidth < 760; root.classList.toggle('tall', tall); const w = tall ? 360 : 1200; scale = stage.clientWidth / w; set.style.transform = `scale(${scale})`; stage.style.height = (tall ? 640 : 436) * scale + 'px'
    const o = set.getBoundingClientRect(), place = r => [(r.left - o.left) / scale, (r.top - o.top) / scale, r.width / scale, r.height / scale]
    pose(1); for (const f of flights) { f.a = place(f.line.getBoundingClientRect()); f.b = place(f.aim.getBoundingClientRect()) } pose(at)
  }
  const pose = v => {
    const open = smooth(v, 0, .2) * (1 - smooth(v, 1.12, 1.72)), cover = smooth(v, 1.6, 1.9), door = smooth(v, 2.12, 2.85)
    for (const [n, x] of [['open', open], ['cover', cover], ['door', door], ['shut', 1 - smooth(v, 2.6, 2.95)], ['away', smooth(v, 1.5, 2)]]) set.style.setProperty('--' + n, x.toFixed(4))
    for (const f of flights) {
      const s = clamp((v - f.from) / .14), landed = s >= 1; if (f.landed !== landed) { f.landed = landed; for (const p of f.parts) p.classList.toggle('in', landed); f.line.classList.toggle('gone', s > 0) }
      if (!f.a || s <= 0 || landed) { f.e.style.opacity = 0; continue }
      const e = s * s * (3 - 2 * s), [x, y, , h] = f.a, [X, Y, W, H] = f.b, k = 1 - .45 * e; f.e.style.opacity = s > .85 ? (1 - s) / .15 : 1
      f.e.style.transform = `translate(${(x + (X + W / 2 - f.e.offsetWidth * k / 2 - x) * e).toFixed(1)}px,${(y + (Y + H / 2 - h * k / 2 - y) * e - Math.sin(e * Math.PI) * 46).toFixed(1)}px) scale(${k.toFixed(3)})`
    }
    const near = round(v); steps.forEach((b, i) => i === near ? b.setAttribute('aria-current', 'step') : b.removeAttribute('aria-current')); range.setAttribute('aria-valuetext', t.steps[near][0]); range.style.setProperty('--at', v / 3)
  }
  let frame = 0
  const go = to => { cancelAnimationFrame(frame); measure(); if (calm) { at = to; range.value = at * 100; return pose(at) } const from = at, first = performance.now(), long = max(500, Math.abs(to - from) * (min(from, to) < 1 && to <= 1 ? 4200 : 1500)); const turn = now => { const s = clamp((now - first) / long); at = from + (to - from) * s; range.value = at * 100; pose(at); if (s < 1) frame = requestAnimationFrame(turn) }; frame = requestAnimationFrame(turn) }
  range.addEventListener('pointerdown', () => measure())
  range.addEventListener('input', () => { cancelAnimationFrame(frame); at = range.value / 100; pose(at) })
  steps.forEach((b, i) => b.addEventListener('click', () => go(i)))

  // ---- a line and its part: pointing at one lights both
  const light = k => { for (const e of $$('.hot')) e.classList.remove('hot'); root.classList.toggle('pointing', !!k); if (k) for (const e of $$(`[data-k="${k}"]`)) e.classList.add('hot') }
  stage.addEventListener('pointerover', e => light(e.target.closest('.line[data-k],.layer [data-k]:not(.small-chat)')?.dataset.k)); stage.addEventListener('pointerleave', () => light())

  new ResizeObserver(measure).observe(stage); document.fonts?.ready.then(measure)
  if (!calm) new IntersectionObserver((l, eye) => { if (!l.some(e => e.isIntersecting)) return; eye.disconnect(); if (at === 0) setTimeout(() => at === 0 && go(1), 700) }, { threshold: .8 }).observe(stage)
  return {}
}
