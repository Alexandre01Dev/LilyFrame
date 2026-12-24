// Puts the lines of JOIN.md into a copy of the game:  node join.mjs <folder>        (add --look to only see whether every place is still there)
// Every "find" must be there exactly once; if one is not, its name is written here and no file is touched.
import { readFileSync, writeFileSync } from 'node:fs'
import path from 'node:path'
const [folder, look] = process.argv.slice(2), here = path.dirname(new URL(import.meta.url).pathname), files = {}, wrong = [], plain = (s) => s.replace(/\\\n$/, '')
if (!folder) { console.log('node join.mjs <folder> [--look]'); process.exit(1) }
const all = [...readFileSync(path.join(here, 'JOIN.md'), 'utf8').matchAll(/\*\*(.+?)\*\*[^\n]*\n\n```\w+ find (\S+)\n([\s\S]*?)```\n```\w+ put\n([\s\S]*?)```\n/g)]
for (const [, title, file, a, b] of all) {
  try { files[file] ??= readFileSync(path.join(folder, file), 'utf8') } catch { wrong.push(`${file} is not there`); continue }
  const find = plain(a), put = plain(b), n = files[file].split(find).length - 1; if (files[file].includes(put)) { console.log(`already there: ${file}, ${title}`); continue }
  if (n !== 1) wrong.push(`${file}, "${title}" found ${n} times`); else files[file] = files[file].replace(find, () => put)
}
if (wrong.length) console.log(`${wrong.length} of ${all.length} places need a hand, nothing was written:\n  ${wrong.join('\n  ')}`); else if (look) console.log(`all ${all.length} places are there`); else { for (const f in files) writeFileSync(path.join(folder, f), files[f]); console.log(`${all.length} places joined in ${Object.keys(files).length} files`) }
