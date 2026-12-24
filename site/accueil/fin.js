// La premiere page : on l'ecrit a gauche, elle s'ouvre a droite, dans sa fenetre.
const $ = (s, e = document) => e.querySelector(s), ech = t => t.replace(/&/g, '&amp;').replace(/</g, '&lt;')
export const DEPART = `<style>
  body { background: #F78BB6; color: #3B0B22 }
  h1 { font-size: 58px }
</style>

<h1>Bonjour</h1>
<button onclick="this.textContent = 'Merci !'">
  Dites bonjour
</button>
`
const R = /(<!--[\s\S]*?-->)|(<\/?[a-zA-Z][\w-]*|\/?>)|("[^"\n]*"|'[^'\n]*')|(#[0-9a-fA-F]{3,8}\b|\b\d[\d.]*(?:px|em|rem|%|s)?\b)|([\w-]+)(?=\s*[:=])/g
const colore = t => { let r = '', i = 0; for (const m of t.matchAll(R)) { r += ech(t.slice(i, m.index)) + `<span class="${m[1] ? 'c' : m[2] ? 'm' : m[3] ? 't' : m[4] ? 'n' : 'f'}">${ech(m[0])}</span>`; i = m.index + m[0].length } return r + ech(t.slice(i)) + '\n' }
const BASE = '<!doctype html><meta charset="utf-8"><style>html{height:100%}body{margin:0;min-height:100%;box-sizing:border-box;padding:26px;display:flex;flex-direction:column;align-items:center;justify-content:center;text-align:center;font:18px/1.4 system-ui,sans-serif;background:#fff;color:#111}h1{margin:0 0 18px;letter-spacing:-.03em;line-height:1.05}button{font:600 18px system-ui;padding:12px 20px;border:0;border-radius:12px;background:#3B0B22;color:#fff;cursor:pointer}button:focus-visible{outline:3px solid #FFCF5C}</style>'
export function fin(racine) {
  const t = $('textarea', racine), p = $('.couleurs', racine), f = [...racine.querySelectorAll('iframe')], remet = $('.remet', racine); let h = 0
  // le reflet est la meme page, retournee : elle recoit les memes clics
  const LIEN = `<script>addEventListener('click',e=>{const a=[...document.querySelectorAll('*')].indexOf(e.target);if(e.isTrusted)parent.postMessage({clic:a},'*')});addEventListener('message',e=>{if(e.source===parent&&e.data&&e.data.clic>=0){const n=document.querySelectorAll('*')[e.data.clic];n&&n.click&&n.click()}})<\/script>`
  const montre = () => { for (const x of f) x.srcdoc = BASE + LIEN + t.value; remet.disabled = t.value === DEPART }, peint = () => { p.innerHTML = colore(t.value); p.scrollTop = t.scrollTop; p.scrollLeft = t.scrollLeft }
  addEventListener('message', e => { if (e.source === f[0].contentWindow && e.data && Number.isInteger(e.data.clic)) f[1].contentWindow.postMessage({ clic: e.data.clic }, '*') })
  t.value = DEPART; peint(); montre(); t.addEventListener('input', () => { peint(); clearTimeout(h); h = setTimeout(montre, 220) }); t.addEventListener('scroll', () => { p.scrollTop = t.scrollTop; p.scrollLeft = t.scrollLeft }); remet.onclick = () => { t.value = DEPART; peint(); montre() }
}
