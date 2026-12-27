// For the trial only (run.trial.html): six.js as it will be once the run has taken its place, with its list changed. Not part of the site.
const IDS = ['notebook', 'heat', 'talk', 'run', 'drive', 'charge'], params = new URLSearchParams(location.search), next = params.has('draft') ? IDS : ['run', ...(params.get('next') ?? '').split(',')], from = id => new URL(`../${next.includes(id) ? 'next/' : ''}${id}`, import.meta.url).href
const sheet = href => new Promise(ok => document.head.append(Object.assign(document.createElement('link'), { rel: 'stylesheet', href, onload: ok, onerror: ok })))
const [apps] = await Promise.all([Promise.all(IDS.map(id => import(from(id) + '.js').then(m => m.default))), ...IDS.map(id => sheet(from(id) + '.css'))])
export const SIX = apps
