// One of the home page's sections, on a page of its own: its script, its sheet, and a rest when it is out of view.
export async function host(root, at, name, options) {
  const sheet = new Promise((ok, no) => document.head.append(Object.assign(document.createElement('link'), { rel: 'stylesheet', href: new URL(at + '.css', import.meta.url).href, onload: ok, onerror: no })))
  const [m] = await Promise.all([import(at + '.js'), sheet]), it = await m[name](root, options) ?? {}
  let seen = false; const turn = () => it[seen && !document.hidden ? 'resume' : 'pause']?.()
  new IntersectionObserver(l => { seen = l.at(-1).isIntersecting; turn() }).observe(root); document.addEventListener('visibilitychange', turn)
  return it
}
