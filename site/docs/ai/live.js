// The page of the story, running: its first and its last version, in a frame one can make narrower.
const lang = document.documentElement.lang, t = {
  en: { version: 'Version', first: 'The first version', last: 'The last version', width: 'Width of the frame', px: n => `${n} pixels wide`, title: 'Saturday’s soup' },
  fr: { version: 'Version', first: 'La première version', last: 'La dernière version', width: 'Largeur du cadre', px: n => `${n}\u00a0pixels de large`, title: 'La soupe de samedi' },
}[lang]
for (const box of document.querySelectorAll('.live')) {
  box.innerHTML = `<div class="live-bar"><div class="choice" role="radiogroup" aria-label="${t.version}">${['first', 'last'].map(v => `<label><input type="radio" name="version" value="${v}"${v === 'first' ? ' checked' : ''}><span>${t[v]}</span></label>`).join('')}</div>
<label class="width"><output></output><input type="range" min="320" step="1" aria-label="${t.width}"></label></div><div class="live-page"><iframe title="${t.title}" src="${box.dataset.first}"></iframe></div>`
  const frame = box.querySelector('iframe'), page = box.querySelector('.live-page'), range = box.querySelector('[type=range]'), says = box.querySelector('output')
  let chosen = 0 // the width asked for; 0: all the room there is
  const fit = () => {
    const room = box.clientWidth; range.max = room; range.hidden = room < 420; if (!chosen) range.value = room
    const w = Math.min(+range.value, room); page.style.width = w + 'px'; says.textContent = t.px(w); range.style.setProperty('--done', (w - 320) / Math.max(1, room - 320))
    const inside = frame.contentDocument?.querySelector('main'); if (inside) frame.style.height = Math.max(420, Math.ceil(inside.getBoundingClientRect().height) + 80) + 'px'
  }
  frame.addEventListener('load', () => { fit(); const list = frame.contentDocument.querySelector('ul'); list && new MutationObserver(fit).observe(list, { childList: true }) })
  range.addEventListener('input', () => { chosen = +range.value; fit(); requestAnimationFrame(fit) })
  box.addEventListener('change', e => { if (e.target.name === 'version') frame.src = box.dataset[e.target.value] })
  new ResizeObserver(fit).observe(box); fit()
}
