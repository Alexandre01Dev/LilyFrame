// B: a window of the pond opens its page.
import { pond } from '../../home/pond/pond.js'
import { nav } from '../../nav/nav.js'
nav({ lang: 'fr', here: 'home', root: '../../' })
const root = document.querySelector('#pond')
root.addEventListener('click', e => { const b = e.target.closest('.pond-open'), w = b && window.scene?.wins.find(w => w.b === b); if (!w) return; e.stopImmediatePropagation(); location.href = `../../${w.app.url}?lang=fr` }, true)
window.scene = await pond(root, { lang: 'fr' }); await scene.ready
await Promise.all([...root.querySelectorAll('.door img')].map(i => i.decode().catch(() => 0)))
root.style.paddingBottom = '1px'; window.done = true // the row takes the sizes of these windows
