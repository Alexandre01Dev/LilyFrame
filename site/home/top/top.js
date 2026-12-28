// The top of the home page is a Froglet app (build.sh): its markup first, then the app itself, which takes the place of the still first screen.
// Its pictures, whole and between quotes, for tools/publish.mjs, which follows the files that a page names: 'mirrors.webp' 'map-wide.jpg' 'map-tall.jpg'
const markup = await fetch(new URL('markup.html', import.meta.url)); if (!markup.ok) throw Error('no markup')
const templates = document.createElement('div'); templates.hidden = true; templates.innerHTML = await markup.text(); document.body.append(templates)
await import('./main.js')
