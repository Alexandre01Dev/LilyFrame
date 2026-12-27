// The last step of the joining:  node finish.mjs <folder>        (add --look to only see what is left)
// The folder is the game with its three parts: next/, then join.mjs, then hand/join.py. The names of the old story leave the code, everywhere at
// once (before that the parts would no longer find each other), and two places are corrected that only the three parts together have.
import { readFileSync, writeFileSync, readdirSync, renameSync, existsSync, statSync } from 'node:fs'
import path from 'node:path'
const [folder, look] = process.argv.slice(2); if (!folder) { console.log('node finish.mjs <folder> [--look]'); process.exit(1) }
const files = (d) => readdirSync(d).flatMap((f) => { const p = path.join(d, f); return statSync(p).isDirectory() ? files(p) : /\.(js|css|html|md)$/.test(f) ? [p] : [] })
const OLD = /boat|tide|harbour|heron|soup|bateau|marée|\bhorn\b|\bsea\b|\bisland|\bport\b/i, left = () => files(folder).flatMap((p) => readFileSync(p, 'utf8').split('\n').flatMap((l, i) => (OLD.test(l) ? [`${path.relative(folder, p)}:${i + 1} ${l.match(OLD)[0]}`] : [])))

const FIXES = [
  ['game.js', 'a message over the glass of the laptop can be pressed', 'title: t.laptop, calm, turn: sat, again: () => paint() }', 'title: t.laptop, calm, turn: sat, again: () => paint(), over: under }'],
  ['phone.js', 'the page of the phone wakes up when one comes back to it', "new IntersectionObserver(([e]) => doc.documentElement.classList.toggle('asleep', !e.isIntersecting))", "new IntersectionObserver((all) => doc.documentElement.classList.toggle('asleep', !all.at(-1).isIntersecting))"],
]
const WORDS = [ // the words that the phone and the laptop bring
  ['The harbour’s page, on the phone', 'The marsh’s page, on the phone'], ['The harbour’s page, on the laptop', 'The marsh’s page, on the laptop'], ['La page du port, sur le téléphone', 'La page du marais, sur le téléphone'], ['La page du port, sur le portable', 'La page du marais, sur le portable'],
  ['The harbour has a page. It is on your phone.', 'The marsh has a page. It is on your phone.'], ['Le port a sa page. Elle est sur votre téléphone.', 'Le marais a sa page. Elle est sur votre téléphone.'],
  ['out of sight its sea stops', 'out of sight its water stops'], ['on a crate of the second island', 'on a crate, by the second lamp'],
  // site.js: the game and its page now use the same names
  ["/** What the page hears of the game, and under which name. (The game still says `boats` and `tide`. Once it says `pads` and `water`, a plain list is enough.) */\nconst HEARD = { ground: 'ground', lamps: 'lamps', place: 'place', left: 'left', boats: 'pads', tide: 'water' }\n", "/** What the page hears of the game. */\nconst HEARD = ['ground', 'lamps', 'place', 'left', 'pads', 'water']\n"], ['if (HEARD[name]) set(HEARD[name], value) }', 'if (HEARD.includes(name)) set(name, value) }'],
]
const NAMES = [ // what the game holds, what it tells its pages, and what the card is given
  [/\bboats\b/g, 'pads'], [/\btide\b/g, 'water'], [/\bTide\b/g, 'Level'], [/\bhorn\b/g, 'hears'],
  [/harbour\/harbour\./g, 'marsh/marsh.'], [/\bharbour\.(html|css|js)\b/g, 'marsh.$1'], [/\bharbour\b/g, 'marsh'],
]
if (!look) {
  for (const [f, why, a, b] of FIXES) { const p = path.join(folder, f), s = readFileSync(p, 'utf8'); if (s.includes(b)) console.log(`already there: ${f}, ${why}`); else if (s.split(a).length !== 2) console.log(`NO PLACE in ${f}: ${why}\n  look for  ${a}\n  put       ${b}`); else writeFileSync(p, s.replace(a, () => b)) }
  for (const p of files(folder)) { const was = readFileSync(p, 'utf8'); let s = was; for (const [a, b] of WORDS) s = s.replaceAll(a, b); for (const [a, b] of NAMES) s = s.replace(a, b); if (s !== was) writeFileSync(p, s) }
  const old = path.join(folder, 'harbour'); if (existsSync(old)) { for (const f of readdirSync(old)) if (f.startsWith('harbour.')) renameSync(path.join(old, f), path.join(old, f.replace('harbour', 'marsh'))); renameSync(old, path.join(folder, 'marsh')) }
}
const all = left(); console.log(all.length ? `${all.length} lines still have an old name:\n  ${all.join('\n  ')}` : 'no old name is left')
