// The six applications of the pond. They share one manner: one frank colour, one thing to see, hardly any words. Each is a real page with
// two layouts: `small`, as it stands in the row, and `device`, on the screen of its device (`device`: its name in devices.js). What the two
// have in common carries data-key, so that it glides from one to the other (see morph.js). `mount` gives { shape, grow, pause, resume, glow }.
// Each one is in apps/, with its own sheet; for the tests, ?next=tide,heat takes those from apps/next/ instead, and ?draft all of them.
const IDS = ['notebook', 'heat', 'talk', 'tide', 'drive', 'charge'], params = new URLSearchParams(location.search), next = params.has('draft') ? IDS : (params.get('next') ?? '').split(','), from = id => new URL(`./apps/${next.includes(id) ? 'next/' : ''}${id}`, import.meta.url).href
const sheet = href => new Promise(ok => document.head.append(Object.assign(document.createElement('link'), { rel: 'stylesheet', href, onload: ok, onerror: ok })))
const [apps] = await Promise.all([Promise.all(IDS.map(id => import(from(id) + '.js').then(m => m.default))), ...IDS.map(id => sheet(from(id) + '.css'))])
export const SIX = apps
