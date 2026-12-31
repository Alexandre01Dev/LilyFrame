// The bar of the built documentation: GitHub's star and Discord at its right end, both at the top of its menu, « Docs » beside LilyFrame's name.
// node site/tools/social.mjs <folder that goes online> — after tools/publish.mjs. Every page of docs/ holds its own bar: each is changed, then compared, so that nothing else moves.
// The words, the drawings and the style are those of nav/social.js, which the other bars of the site use as they are. Run again, it changes nothing.
import { readFileSync, readdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { FACE, pair, rows } from '../nav/social.js'

const root = process.argv[2]; if (!root) { console.error('node site/tools/social.mjs <folder>'); process.exit(2) }
const ICON = /<a class="community-icon"[^>]*><\/a>/, SCRIPT = '<script type="module">import{stars}from"/nav/social.js";stars()</script>'
let done = 0, same = 0
const look = dir => { for (const e of readdirSync(dir, { withFileTypes: true })) { const f = join(dir, e.name); if (e.isDirectory()) look(f); else if (f.endsWith('.html')) change(f) } }
function change(file) {
  const was = readFileSync(file, 'utf8'), from = was.indexOf('<header class="site-bar">'); if (from < 0) return
  const to = was.indexOf('</header>', from), bar = was.slice(from, to); if (bar.includes('class="social"')) { same++; return }
  const lang = was.match(/<html[^>]*\blang="([^"]+)"/)[1], two = pair(lang), menu = rows(lang), panel = '<div class="panel" id="menu">'
  if (!bar.includes(panel) || !/<a class="docs"[^>]*>Documentation<\/a>/.test(bar)) throw new Error(`${file}: another bar`)
  const now = bar.replace(ICON, '').replace(panel, panel + menu).replace(/(<a class="docs"[^>]*>)Documentation(<\/a>)/, '$1Docs$2') + two
  const end = was.lastIndexOf('</body>'); if (end < to) throw new Error(`${file}: no end`)
  const out = was.slice(0, from) + now + was.slice(to, end) + SCRIPT + was.slice(end)
  // put back what was changed: it must be the page as it was, to the letter
  const back = out.replace(SCRIPT, '').replace(two, bar.match(ICON)?.[0] ?? '').replace(menu, '').replace(/(<a class="docs"[^>]*>)Docs(<\/a>)/, '$1Documentation$2')
  if (back !== was) throw new Error(`${file}: something else moved`)
  writeFileSync(file, out); done++
}
look(join(root, 'docs'))
const css = join(root, 'community.css'), sheet = readFileSync(css, 'utf8'), MARK = '/* nav/social.js */'
writeFileSync(css, sheet.split(MARK)[0].trimEnd() + `\n${MARK}\n${FACE}\n`)
console.log(`${done} pages of the documentation changed, ${same} already were`)
