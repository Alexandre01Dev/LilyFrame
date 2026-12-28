// Opening a poster imports the application only once. The high quality water needs all six live surfaces.
// ?classic restores the former four apps. ?next=… and ?draft still work for side-by-side testing.
const ids = ['notebook', 'heat', 'talk', 'run', 'drive', 'charge']
const posters = new Set(['notebook', 'heat', 'drive', 'charge'])
const params = new URLSearchParams(location.search)
const trial = params.has('draft') ? ids : (params.get('next') ?? '').split(',')
const from = id => new URL('./apps/' + id, import.meta.url).href
// A file lost on the way is asked for once more.
const load = path => once(path).catch(() => new Promise(ok => setTimeout(ok, 600)).then(() => once(path, '?1')))
async function once(path, again = '') {
  const sheet = new Promise((ok, no) => {
    const link = document.createElement('link')
    link.rel = 'stylesheet'
    link.href = path + '.css'
    link.onload = ok
    link.onerror = () => { link.remove(); no(Error('Missing sheet: ' + link.href)) }
    document.head.append(link)
  })
  const [module] = await Promise.all([import(path + '.js' + again), sheet])
  return module.default
}
export const SIX = await Promise.all(ids.map(async id => {
  const rich = trial.includes(id) || (posters.has(id) && !params.has('classic'))
  const full = () => load(from((rich ? 'next/' : '') + id))
  if (!posters.has(id) || trial.includes(id) || document.documentElement.dataset.level === 'high') return full()
  const poster = await load(from('poster/' + id))
  return { ...poster, full }
}))
