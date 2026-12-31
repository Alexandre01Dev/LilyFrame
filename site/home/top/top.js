// The top of the home page is a Froglet app (build.sh): main.js holds its templates and the app itself, which takes the place of the still first screen.
// Its pictures, whole and between quotes, for tools/publish.mjs, which follows the files that a page names: 'mirrors.webp' 'map-wide.jpg' 'map-tall.jpg' 'game-lit.webp' 'game-dark.webp'
await import('./main.js')
// GitHub and Discord, in the bar that has just come
import('../../nav/social.js').then(s => s.dress(document.querySelector('header[data-nav]')))
// the whole apps, on the devices that one opens
import('./apps.js').catch(e => console.warn('top:', e))
