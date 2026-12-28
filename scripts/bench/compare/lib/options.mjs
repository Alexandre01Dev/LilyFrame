// The command line. Every word it does not know is an error, never a guess.
export const ENGINES = ['froglet', 'v8', 'quickjs', 'electron', 'tauri', 'cef']
export const MEASURES = ['memory', 'disk', 'response', 'start', 'spikes']
export const PAGES = ['chat', 'lantern']
const PLACES = ['froglight', 'engine', 'v8', 'quickjs', 'electron', 'tauri', 'cef']

export const HELP = `node bench.mjs [options]

  --engines <a,b>     ${ENGINES.join(', ')} (all those found by default)
  --only <a,b>        ${MEASURES.join(', ')} (all by default)
  --runs <n>          runs of each engine, taking turns (5)
  --page <name>       chat (default) or lantern, a whole team application
  --long              spikes: ten more minutes of light use for each engine, once
  --open <engine>     only open the window in one engine, to try it by hand; close it or press Ctrl+C
  --list              the engines found and the ones missing, and how to get them
  --path <what=p>     where something is: ${PLACES.map(p => p + '=').join(' ')}
  --outside           clicks and letters timed from outside with real events, for every engine, pure Froglet included;
                      needs two macOS permissions this tool never asks for (README)
  --hidden            memory with the windows hidden (the published figures are with the windows shown)
  --max-load <n>      wait while the machine's load is above this (8)
  --json <file>       where the results go; a page of the same name in .html is written beside it
  --read <file>       show a results file again, measure nothing
  --help`

const list = (name, value, known) => {
  const items = [...new Set(String(value ?? '').split(',').map(s => s.trim()).filter(Boolean))], wrong = items.filter(i => !known.includes(i))
  if (!items.length) throw new Error(`${name} needs a value: ${known.join(', ')}`)
  if (wrong.length) throw new Error(`${name}: unknown ${wrong.join(', ')} (known: ${known.join(', ')})`)
  return items
}
const one = (name, value, known) => { const items = list(name, value, known); if (items.length > 1) throw new Error(`${name} takes one value`); return items[0] }
const number = (name, value, least) => { const n = Number(value); if (value.trim() === '' || !Number.isFinite(n) || n < least) throw new Error(`${name} needs a number of ${least} at least`); return n }

export function parse(argv) {
  const o = { engines: null, only: [...MEASURES], runs: 5, page: 'chat', long: false, outside: false, open: null, list: false, paths: {}, hidden: false, maxLoad: 8, json: null, read: null, help: false }
  for (let i = 0; i < argv.length; i++) {
    const word = argv[i], cut = word.startsWith('--') ? word.indexOf('=') : -1, name = cut > 0 ? word.slice(0, cut) : word, inline = cut > 0 ? word.slice(cut + 1) : undefined
    const value = () => { const v = inline ?? argv[++i]; if (v === undefined || (inline === undefined && v.startsWith('--'))) throw new Error(`${name} needs a value`); return v }
    if (name === '--engines') o.engines = list(name, value(), ENGINES)
    else if (name === '--only') o.only = list(name, value(), MEASURES)
    else if (name === '--runs') { o.runs = number(name, value(), 1); if (!Number.isInteger(o.runs)) throw new Error('--runs needs a whole number') }
    else if (name === '--page') o.page = one(name, value(), PAGES)
    else if (name === '--open') o.open = one(name, value(), ENGINES)
    else if (name === '--max-load') o.maxLoad = number(name, value(), 0.1)
    else if (name === '--json') o.json = value()
    else if (name === '--read') o.read = value()
    else if (name === '--path') { const v = value(), at = v.indexOf('='), what = v.slice(0, Math.max(0, at)); if (!PLACES.includes(what) || !v.slice(at + 1)) throw new Error(`--path needs <what>=<path>, what being ${PLACES.join(', ')}`); o.paths[what] = v.slice(at + 1) }
    else if (['--list', '--hidden', '--long', '--outside', '--help'].includes(name) && inline === undefined) o[name.slice(2)] = true
    else if (name === '-h') o.help = true
    else throw new Error(`unknown option ${word} (node bench.mjs --help)`)
  }
  return o
}
