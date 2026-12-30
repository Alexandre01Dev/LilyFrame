// The first page: one writes it on the left, it opens on the right, in its window, on the water.
const T = {
  en: { title: 'Start with a page.', text: 'One <b data-strong>HTML</b> file is enough. Edit this file to update the browser preview.', file: 'hello.html', back: 'Put the text back', about: 'The file hello.html', learn: 'Follow the first lesson', reference: 'See the reference', who: 'Who draws it', browser: 'In your browser', froglight: 'FrogLight image', preview: 'See the result', edit: 'Back to the code', here: 'Your browser draws this preview.', there: 'The same file, drawn by LilyFrame on a Mac. This is a picture.', first: 'The original file, drawn by LilyFrame on a Mac. This is a picture.', hello: 'Hello', say: 'Say hello', thanks: 'Thank you!' },
  fr: { title: 'Commencez par une page.', text: 'Un seul fichier <b data-strong>HTML</b> suffit. Modifiez-le pour voir le résultat dans le navigateur.', file: 'bonjour.html', back: 'Remettre le texte', about: 'Le fichier bonjour.html', learn: 'Suivre la première leçon', reference: 'Voir la référence', who: 'Qui la dessine', browser: 'Dans votre navigateur', froglight: 'Image FrogLight', preview: 'Voir le résultat', edit: 'Retour au code', here: 'Votre navigateur dessine cet aperçu.', there: 'Le même fichier, dessiné par LilyFrame sur un Mac. C’est une image.', first: 'Le fichier d’origine, dessiné par LilyFrame sur un Mac. C’est une image.', hello: 'Bonjour', say: 'Dites bonjour', thanks: 'Merci !' },
}
const first = t => `<style>
  body { background: #F78BB6 }
  h1 { font-size: 58px }
</style>

<h1>${t.hello}</h1>
<button
  onclick="this.innerText = '${t.thanks}'">
  ${t.say}
</button>
`
const safe = s => s.replace(/&/g, '&amp;').replace(/</g, '&lt;'), WORDS = /(<!--[\s\S]*?-->)|(<\/?[a-zA-Z][\w-]*|\/?>)|("[^"\n]*"|'[^'\n]*')|(#[0-9a-fA-F]{3,8}\b|\b\d[\d.]*(?:px|em|rem|%|s)?\b)|([\w-]+)(?=\s*[:=])/g
const colour = s => { let r = '', i = 0; for (const m of s.matchAll(WORDS)) { r += safe(s.slice(i, m.index)) + `<span class="${m[1] ? 'c' : m[2] ? 'm' : m[3] ? 't' : m[4] ? 'n' : 'f'}">${safe(m[0])}</span>`; i = m.index + m[0].length } return r + safe(s.slice(i)) + '\n' }
const BASE = '<!doctype html><meta charset="utf-8"><style>html{height:100%}body{margin:0;min-height:100%;box-sizing:border-box;padding:26px;display:flex;flex-direction:column;align-items:center;justify-content:center;text-align:center;font:18px/1.4 system-ui,sans-serif;background:#fff;color:#2B0918}h1{margin:0 0 18px;letter-spacing:-.03em;line-height:1.05}button{font:600 18px system-ui;padding:12px 20px;border:0;border-radius:12px;background:#3B0B22;color:#fff;cursor:pointer}button:focus-visible{outline:3px solid #FFCF5C}</style>'
// the reflection is the same page, upside down: it gets the same clicks
const LINK = `<script>addEventListener('click',e=>{const a=[...document.querySelectorAll('*')].indexOf(e.target);if(e.isTrusted)parent.postMessage({click:a},'*')});addEventListener('message',e=>{if(e.source===parent&&e.data&&e.data.click>=0){const n=document.querySelectorAll('*')[e.data.click];n&&n.click&&n.click()}})<\/script>`

/** The same file in FrogLight, 27 December 2026: `froglight --site <folder> --size 400x310 --capture`. */
const SHOT = lang => new URL(`start/froglight-${lang}.png`, import.meta.url).href

// The page as it is before anyone changes it is drawn here, without an iframe: it is ours, and an iframe that keeps strangers' code apart costs a whole process.
const drawn = (host, text) => { const s = host.shadowRoot ?? host.attachShadow({ mode: 'open' }); s.innerHTML = '<div class="html" style="all:initial;display:block;height:100%">' + (BASE.replace(/^.*?(?=<style>)/, '').replace('height:100%}body{', 'height:100%}body{height:100%;') + text).replace(/(<style>)([^]*?)(<\/style>)/g, (_, x, css, y) => x + css.replace(/\bhtml\b/g, '.html').replace(/\bbody\b/g, '.body') + y).replace(/(<\/style>\s*)(?=<h1)/, '$1<div class="body">') + '</div></div>'; return s }

import { choice } from '../design/choice/choice.js'
export function start(root, { lang = 'en' } = {}) {
  const t = T[lang] ?? T.en, FIRST = first(t); root.classList.add('start')
  root.innerHTML = `<div class="grid"><div><h2>${t.title}</h2><p class="lead">${t.text}</p><div class="file"><header>${t.file}<button type="button" class="back">${t.back}</button></header><div class="field"><pre class="colours" aria-hidden="true"></pre><textarea spellcheck="false" autocapitalize="off" autocomplete="off" aria-label="${t.about}"></textarea></div></div><p class="links"><button type="button" class="see-result">${t.preview}</button><a class="first" href="../docs/${lang}/learn/01-window.html">${t.learn}</a><a href="../docs/${lang}/reference/index.html">${t.reference}</a></p></div>
  <div class="side"><button class="edit-again" type="button">${t.edit}</button><div class="who"><div class="choice" role="radiogroup" aria-label="${t.who}"><button type="button" role="radio" data-v="browser" aria-checked="true">${t.browser}</button><button type="button" role="radio" data-v="froglight" aria-checked="false">${t.froglight}</button></div><p aria-live="polite">${t.here}</p></div><div class="afloat"><div class="page" role="group" aria-label="${t.file}"></div><div class="mirror" aria-hidden="true" inert></div>${['page', 'mirror'].map(c => `<img class="${c} shot" src="${SHOT(lang)}" width="400" height="310" alt="${c === 'page' ? t.there : ''}" loading="lazy" decoding="async">`).join('')}</div></div></div>`
  const $ = s => root.querySelector(s), text = $('textarea'), paint = $('.colours'), back = $('.back'), float = $('.afloat'), ours = [$('.page'), $('.mirror')]; let wait = 0, frames = null
  $('.see-result').addEventListener('click', () => {
    const current = $('.who [aria-checked="true"]')
    current.focus({ preventScroll: true })
    $('.side').scrollIntoView({ block: 'center' })
  })
  $('.edit-again').addEventListener('click', () => {
    text.focus({ preventScroll: true })
    text.scrollIntoView({ block: 'center' })
  })
  const calm = () => { frames?.forEach(f => f.remove()); frames = null; const [page, mirror] = ours.map(e => drawn(e, FIRST)); float.append(...ours); page.querySelector('button').addEventListener('click', e => { mirror.querySelector('button').textContent = e.target.textContent }) }
  /** The visitor's own page: in two frames kept apart from the site. What was there stays until they are ready. */
  const show = () => {
    back.disabled = text.value === FIRST; if (back.disabled) return calm(); const page = BASE + LINK + text.value; if (frames) return frames.forEach(f => { f.srcdoc = page })
    frames = ['page', 'mirror'].map((name, i) => Object.assign(document.createElement('iframe'), { className: name + ' waits', title: i ? '' : t.file, srcdoc: page })); frames.forEach((f, i) => { f.setAttribute('sandbox', 'allow-scripts'); if (i) { f.ariaHidden = 'true'; f.tabIndex = -1 } f.addEventListener('load', () => { f.classList.remove('waits'); if (f.isConnected) ours[i].remove() }, { once: true }) }); float.append(...frames)
  }
  const roll = () => { paint.scrollTop = text.scrollTop; paint.scrollLeft = text.scrollLeft }, write = () => { paint.innerHTML = colour(text.value); roll() }
  addEventListener('message', e => { if (frames && e.source === frames[0].contentWindow && e.data && Number.isInteger(e.data.click)) frames[1].contentWindow.postMessage({ click: e.data.click }, '*') })
  // who draws: the preview, or the picture of what LilyFrame draws from the file as it was at first
  const who = $('.who p'), tell = () => { who.textContent = float.classList.contains('drawn') ? text.value === FIRST ? t.there : t.first : t.here }; choice($('.who .choice'), v => { float.classList.toggle('drawn', v === 'froglight'); tell() })
  text.value = FIRST; write(); show(); text.addEventListener('input', () => { write(); tell(); clearTimeout(wait); wait = setTimeout(show, 220) }); text.addEventListener('scroll', roll); back.addEventListener('click', () => { text.value = FIRST; write(); show(); text.focus() })
  return {}
}
