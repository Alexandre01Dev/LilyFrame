// Makes the folder that goes online, for Cloudflare Pages: node tools/publish.mjs <out folder> [--docs <built documentation>] [entry page...]
// Without an entry page, it starts from every page that nav/pages.js calls ready. --docs: the folder that documentation/build.sh writes, which goes to docs/.
// Only what the pages ask for is copied: it starts from the entry pages and follows every file they name. Then it refuses the
// folder when a file says something that must stay private, or is too large for Cloudflare Pages.
import { cpSync, existsSync, mkdirSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from 'node:fs'
import { dirname, extname, join, normalize, relative, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

const site = resolve(dirname(fileURLToPath(import.meta.url)), '..'), [out, ...asked] = process.argv.slice(2)
if (!out) { console.error('node tools/publish.mjs <out folder> [--docs <built documentation>] [entry page...]'); process.exit(2) }
const at = asked.indexOf('--docs'), docs = at < 0 ? null : resolve(asked.splice(at, 2)[1])
globalThis.location ??= { search: '' } // (nav/pages.js reads ?plan in the address)
const { PAGES } = await import('../nav/pages.js')
const entries = asked.length ? asked : [...new Set(Object.values(PAGES).filter(p => p.ready && !/^docs\//.test(p.url) && !/^https?:/.test(p.url)).map(p => p.url.endsWith('/') ? p.url + 'index.html' : p.url)), 'demo/index.html'] // (the demo's page is named by the home's small card alone, not by the bar)
const TEXT = new Set(['.html', '.js', '.mjs', '.css', '.svg', '.json', '.webmanifest'])
const NEVER = /(^|\/)(NOTES|JOIN|README|ENGINE|HOW-TO-WRITE|PERFORMANCE)\.md$|\.(md|py|sh|pad|lock|map)$|(^|\/)(overview|all|accueil|monde|relief|home-next|critic|tools)\/|\/tests?\/|^tests\/make\/|^demo\/builds\.mjs$/ // (tests/ at the top is a page of the site: Test your app)
// Folders whose files are named piece by piece in the code: all of it goes with the page.
const WHOLE = [/^home\/share\.jpg$/, /^home\/pond\/apps\//, /^home\/sections\/(froglet|embed\/live)\/app\//, /^home\/sections\/froglet\/froglet\.(js|css)$/, /^home\/sections\/game\/pc\/trial-all\/[^/]+\.(js|css|jpg)$/, /^create\/app\/(en|fr)\//, /^home\/sections\/ai\/apps\//, /^home\/sections\/studio\/alder-mill\//, /^home\/sections\/game\/pc\/trial-all\/hud\//, /^computer\/(memory|turn|motion|night|set)\/(set|shots)\//, /^computer\/soon\/shelf\//]
const PRIVATE = [/192\.168\.\d+/, /forge\.home/, /\/Users\/(?!nour\b)[a-z]+/i /* (Nour lives in the site's stories) */, /localhost:(?!8125'\])\d{4}/, /BEGIN [A-Z ]*PRIVATE KEY/]

// (A page that is not ready is named by the list of the bar, and stays home; so do the sections of the home page, alone for whoever works on them.)
const WAITS = new Set([...Object.values(PAGES).filter(p => !p.ready).map(p => p.url + 'index.html'), 'home/sections/ai/index.html', 'home/sections/ai/next/index.html', 'home/sections/studio/index.html'])
const every = [], walk = d => { for (const e of readdirSync(join(site, d), { withFileTypes: true })) { const p = join(d, e.name); e.isDirectory() ? walk(p) : every.push(p) } }
walk('.')
const known = new Set(every), kept = new Set(), missing = new Map()
/** The files a quoted text may name, from the folder of the file that says it; `${…}` stands for anything but a slash. */
function named(text, from) {
  const clean = text.replace(/[?#].*$/s, '').trim()
  if (!clean || clean.length > 200 || /[\s<>{}|"'`]/.test(clean.replace(/\$\{[^}]*\}/g, '')) || /^[a-z]+:/i.test(clean) || clean.startsWith('//')) return []
  const whole = clean.startsWith('/lilyframe/') ? clean.slice(11) : clean, bases = clean.startsWith('/') && !clean.startsWith('/lilyframe/') ? [] : [normalize(join(clean.startsWith('/') ? '.' : from, whole))]
  return bases.flatMap(b => {
    if (b.startsWith('..')) return []
    const tries = [b, b + '.js', b + '.css', join(b, 'index.html')]
    if (!b.includes('${')) return tries.filter(t => known.has(t))
    const like = tries.map(t => new RegExp('^' + t.split(/\$\{[^}]*\}/).map(s => s.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')).join('[^/]*') + '$'))
    return b.replace(/\$\{[^}]*\}/g, '').replace(/[^a-z0-9]/gi, '').length < 3 ? [] : every.filter(f => like.some(l => l.test(f)))
  })
}
const todo = [...entries, ...(asked.length ? [] : every.filter(f => WHOLE.some(w => w.test(f)) && !/\/tests?\//.test(f)))]
// Nano is reserved (LICENSES/EXCLUSIONS.md). Its author authorised this public demonstration on 30 December 2026: the page and these files, nothing else of Nano.
const NANO = new Set(['index.html', 'nano.css', 'nano.js', 'chip.js', 'house.js', 'thing.js', 'travel.js', 'words.js', 'thermostat.wasm', 'thermostat-en.wasm'].map(f => 'nano/' + f)), closed = f => f.startsWith('nano/') && !NANO.has(f)
for (const e of entries) if (closed(e)) throw new Error(`${e}: Nano requires separate authorisation.`)
for (const e of entries) if (!known.has(e)) { console.error(`no ${e}`); process.exit(1) }
while (todo.length) {
  const file = todo.pop()
  if (closed(file) || kept.has(file) || WAITS.has(file) || (NEVER.test(file) && !entries.includes(file))) continue
  kept.add(file)
  if (!TEXT.has(extname(file)) || statSync(join(site, file)).size > 3e6) continue
  const text = readFileSync(join(site, file), 'utf8'), from = dirname(file)
  const words = [...text.matchAll(/(["'`])((?:\\.|(?!\1)[^\\\n]){1,200})\1/g)].map(m => m[2]).concat([...text.matchAll(/url\(\s*([^)"']+?)\s*\)/g)].map(m => m[1]), [...text.matchAll(/(?:src|href|srcset|poster|data-[a-z]+)=([^\s"'>]+)/g)].map(m => m[1]), [...text.matchAll(/srcset="([^"]+)"/g)].flatMap(m => m[1].split(',').map(s => s.trim().split(/\s+/)[0])))
  for (const w of words) for (const f of named(w, from)) if (!kept.has(f)) todo.push(f)
}

// The editable script fetches this file relative to order.{lang}.html, not to words.js.
if (kept.has('computer/page/script/words.js')) kept.add('computer/page/script/order/pond.json')

// The demo loads these resources indirectly. Keep their notices with the exact files.
if ([...kept].some(file => file.endsWith('.woff2'))) {
  for (const notice of ['FiraSans-LICENSE.txt', 'JetBrainsMono-OFL.txt', 'Newsreader-OFL.txt']) kept.add('polices/' + notice)
}
if (kept.has('unbound/gl/engine.wasm.gz')) {
  for (const notice of ['engine.LICENSE.txt', 'engine.RUST.txt', 'fonts/OFL.txt']) kept.add('unbound/gl/' + notice)
  console.warn('Check the WebAssembly build and its corresponding source against unbound/gl/engine.PROVENANCE.md before distribution.')
}

rmSync(out, { recursive: true, force: true })
let bytes = 0, bad = 0
for (const f of [...kept].sort()) {
  const from = join(site, f), size = statSync(from).size
  if (size > 25 * 1024 * 1024) { bad++; console.error(`too large for Cloudflare Pages: ${f}`) }
  if (TEXT.has(extname(f))) { const text = readFileSync(from, 'utf8'); for (const p of PRIVATE) { const m = text.match(p); if (m) { bad++; console.error(`private: ${f} says ${m[0]}`) } } }
  mkdirSync(join(out, dirname(f)), { recursive: true }); cpSync(from, join(out, f)); bytes += size
}
if (docs) {
  cpSync(docs, join(out, 'docs'), { recursive: true })
  if (existsSync(join(docs, 'llms.txt'))) cpSync(join(docs, 'llms.txt'), join(out, 'llms.txt'))
  rmSync(join(out, 'docs', 'robots.txt'), { force: true })
  const page = /\.html$/, look = d => { for (const e of readdirSync(join(out, d), { withFileTypes: true })) { const f = join(d, e.name); if (e.isDirectory()) { look(f); continue } const size = statSync(join(out, f)).size; bytes += size
    if (size > 25 * 1024 * 1024) { bad++; console.error(`too large for Cloudflare Pages: ${f}`) }
    if (page.test(f)) for (const p of PRIVATE) { const m = readFileSync(join(out, f), 'utf8').match(p); if (m && !/^\/Users\/(you|vous)\b/i.test(m[0]) && !/^localhost:\d+$/.test(m[0])) { bad++; console.error(`private: ${f} says ${m[0]}`) } } } }
  look('docs')
}
// What search engines read: the pages of the site in both languages, then the map that the documentation makes of itself.
const HOME = 'https://lilyframe.dev', pages = entries.filter(e => !/\d{3}\.html$/.test(e)).map(e => e.replace(/index\.html$/, ''))
const at2 = (p, lang) => `${HOME}/${p}?lang=${lang}`, both = p => ['en', 'fr'].map(l => `<xhtml:link rel="alternate" hreflang="${l}" href="${at2(p, l)}"/>`).join('')
writeFileSync(join(out, 'pages.xml'), `<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9" xmlns:xhtml="http://www.w3.org/1999/xhtml">\n${pages.flatMap(p => ['en', 'fr'].map(l => `<url><loc>${at2(p, l)}</loc>${both(p)}</url>`)).join('\n')}\n</urlset>\n`)
writeFileSync(join(out, 'sitemap.xml'), `<?xml version="1.0" encoding="UTF-8"?>\n<sitemapindex xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">\n<sitemap><loc>${HOME}/pages.xml</loc></sitemap>\n${docs ? `<sitemap><loc>${HOME}/docs/sitemap.xml</loc></sitemap>\n` : ''}</sitemapindex>\n`)
writeFileSync(join(out, 'robots.txt'), `User-agent: *\nAllow: /\n\nSitemap: ${HOME}/sitemap.xml\n`)
writeFileSync(join(out, '_redirects'), '/ /home/ 302\n/docs /docs/en/learn/ 302\n/docs/ /docs/en/learn/ 302\n/docs/en/ /docs/en/learn/ 302\n/docs/fr/ /docs/fr/learn/ 302\n')
writeFileSync(join(out, '_headers'), '/*\n  X-Content-Type-Options: nosniff\n  Referrer-Policy: strict-origin-when-cross-origin\n/*.woff2\n  Cache-Control: public, max-age=31536000, immutable\n')
writeFileSync(join(out, '404.html'), '<!doctype html><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>LilyFrame</title><style>body{margin:0;min-height:100vh;display:grid;place-items:center;background:#07161b;color:#eff7f2;font:20px/1.5 system-ui,sans-serif;text-align:center}a{color:#f78bb6}</style><div><p>This page is not here. Cette page n’existe pas.</p><p><a href="/home/">LilyFrame</a></p></div>')
console.log(`${kept.size + 3} files, ${(bytes / 1e6).toFixed(1)} MB, from ${every.length}`)
if (bad) { console.error(`${bad} to mend: do not put this folder online`); process.exit(1) }
