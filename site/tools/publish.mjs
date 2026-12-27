// Makes the folder that goes online, for Cloudflare Pages: node tools/publish.mjs <out folder> [entry page...]
// Only what the pages ask for is copied: it starts from the entry pages and follows every file they name. Then it refuses the
// folder when a file says something that must stay private, or is too large for Cloudflare Pages.
import { cpSync, existsSync, mkdirSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from 'node:fs'
import { dirname, extname, join, normalize, relative, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

const site = resolve(dirname(fileURLToPath(import.meta.url)), '..'), [out, ...asked] = process.argv.slice(2)
if (!out) { console.error('node tools/publish.mjs <out folder> [entry page...]'); process.exit(2) }
const entries = asked.length ? asked : ['home/index.html', 'computer/page/index.html']
const TEXT = new Set(['.html', '.js', '.mjs', '.css', '.svg', '.json', '.webmanifest'])
const NEVER = /(^|\/)(NOTES|JOIN|README|ENGINE|HOW-TO-WRITE|PERFORMANCE)\.md$|\.(md|py|sh|pad|lock|map)$|(^|\/)(overview|all|accueil|monde|relief|home-next|tests?|critic|tools)\//
// Folders whose files are named piece by piece in the code: all of it goes with the page.
const WHOLE = [/^home\/pond\/apps\//, /^home\/sections\/(froglet|embed\/live)\/app\//, /^home\/sections\/ai\/apps\//, /^home\/sections\/studio\/alder-mill\//, /^home\/sections\/game\/pc\/trial-all\/hud\//, /^computer\/(memory|turn|motion|night|set)\/(set|shots)\//, /^computer\/soon\/shelf\//]
const PRIVATE = [/192\.168\.\d+/, /forge\.home/, /\/Users\/(?!nour\b)[a-z]+/i /* (Nour lives in the site's stories) */, /localhost:(?!8125'\])\d{4}/, /BEGIN [A-Z ]*PRIVATE KEY/]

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
for (const e of entries) if (!known.has(e)) { console.error(`no ${e}`); process.exit(1) }
while (todo.length) {
  const file = todo.pop()
  if (kept.has(file) || (NEVER.test(file) && !entries.includes(file))) continue
  kept.add(file)
  if (!TEXT.has(extname(file)) || statSync(join(site, file)).size > 3e6) continue
  const text = readFileSync(join(site, file), 'utf8'), from = dirname(file)
  const words = [...text.matchAll(/(["'`])((?:\\.|(?!\1)[^\\\n]){1,200})\1/g)].map(m => m[2]).concat([...text.matchAll(/url\(\s*([^)"']+?)\s*\)/g)].map(m => m[1]), [...text.matchAll(/(?:src|href|srcset|poster|data-[a-z]+)=([^\s"'>]+)/g)].map(m => m[1]), [...text.matchAll(/srcset="([^"]+)"/g)].flatMap(m => m[1].split(',').map(s => s.trim().split(/\s+/)[0])))
  for (const w of words) for (const f of named(w, from)) if (!kept.has(f)) todo.push(f)
}

rmSync(out, { recursive: true, force: true })
let bytes = 0, bad = 0
for (const f of [...kept].sort()) {
  const from = join(site, f), size = statSync(from).size
  if (size > 25 * 1024 * 1024) { bad++; console.error(`too large for Cloudflare Pages: ${f}`) }
  if (TEXT.has(extname(f))) { const text = readFileSync(from, 'utf8'); for (const p of PRIVATE) { const m = text.match(p); if (m) { bad++; console.error(`private: ${f} says ${m[0]}`) } } }
  mkdirSync(join(out, dirname(f)), { recursive: true }); cpSync(from, join(out, f)); bytes += size
}
writeFileSync(join(out, '_redirects'), '/ /home/ 302\n')
writeFileSync(join(out, '_headers'), '/*\n  X-Content-Type-Options: nosniff\n  Referrer-Policy: strict-origin-when-cross-origin\n/*.woff2\n  Cache-Control: public, max-age=31536000, immutable\n')
writeFileSync(join(out, '404.html'), '<!doctype html><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>LilyFrame</title><style>body{margin:0;min-height:100vh;display:grid;place-items:center;background:#07161b;color:#eff7f2;font:20px/1.5 system-ui,sans-serif;text-align:center}a{color:#f78bb6}</style><div><p>This page is not here. Cette page n’existe pas.</p><p><a href="/home/">LilyFrame</a></p></div>')
console.log(`${kept.size + 3} files, ${(bytes / 1e6).toFixed(1)} MB, from ${every.length}`)
if (bad) { console.error(`${bad} to mend: do not put this folder online`); process.exit(1) }
