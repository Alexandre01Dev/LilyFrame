// A: the pond as it is today, under the new bar.
import { pond } from '../../home/pond/pond.js'
import { nav } from '../../nav/nav.js'
nav({ lang: 'fr', here: 'home', root: '../../' })
window.scene = await pond(document.querySelector('#pond'), { lang: 'fr' }); await scene.ready; window.done = true
