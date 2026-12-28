// Run automatically for a full build. --complete also rejects unfinished pages.
import { readFileSync, readdirSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { join } from 'node:path'
const root = fileURLToPath(new URL('../', import.meta.url))
const read = file => readFileSync(join(root,file),'utf8')
const rows = file => read('coverage/'+file+'.tsv').split(/\r?\n/).filter(x=>x && !x.startsWith('#')).slice(1).map(x=>x.split('\t'))
const strict = process.argv.includes('--complete')
const error = what => { console.error(what); process.exitCode = 1 }
const planned = new Map(), pending = []
const menus = rows('entries').flatMap(row => row[3].split(/\s+/))
const titles = JSON.parse(read('locales/fr.json'))
for(const [id,level] of rows('pages')){
  if(planned.has(id))error('Duplicate page '+id)
  if(!['all','soon'].includes(level))error('Unknown level for '+id)
  const count = menus.filter(m=>m.endsWith('/') ? id.startsWith(m) : id===m).length
  if(count!==1)error(id+' belongs to '+count+' menus')
  if(id!=='search'&&!titles['page/'+id])error('Missing French title '+id)
  planned.set(id,level)
}
for(const [,, ,list] of rows('parts')) for(const id of list.split(/\s+/)) if(!planned.has(id))error('Unknown chapter '+id)
for(const [from,to] of rows('redirects')) if(planned.has(from)||!planned.has(to))error('Invalid redirect '+from+' to '+to)
const pages = lang => new Set(readdirSync(join(root,'content',lang),{recursive:true}).filter(x=>x.endsWith('.fletx')).map(x=>x.slice(0,-6).replaceAll('\\','/')))
const en=pages('en'),fr=pages('fr')
for(const [id,level] of planned){
  if(!en.has(id)&&level==='all')pending.push(id)
  // SearchHere draws its text directly from locales in both languages.
  if(id!=='search'&&en.has(id)!==fr.has(id))error('Missing counterpart '+id)
}
for(const [lang,files] of [['fr',fr],['en',en]])for(const id of files){
  if(!planned.has(id))error('Unlisted page '+lang+'/'+id)
  const source=read('content/'+lang+'/'+id+'.fletx')
  for(const [,to] of source.matchAll(/<Xref\b[^>]*\bpage="([^"#]+)/g)){
    if(!planned.has(to)||strict&&!en.has(to))error('Unknown link '+id+' -> '+to)
  }
}
console.log(en.size+' English pages, '+fr.size+' French files and shared search, '+pending.length+' pending')
if(pending.length){console.log(pending.join(', '));if(strict)process.exitCode=1}

// Compare both printed indexes to the source catalogue and, when provided, to parse() itself.
const options = read('coverage/froglight.tsv').split(/\r?\n/).filter(x=>x&&!x.startsWith('#')).flatMap(row=>row.split('\t')[2].split(' '))
const index = new Map(options.map(spec=>['--'+spec.split('=')[0],spec.includes('=')]))
if(index.size!==options.length) error('Duplicate FrogLight option')
for (const lang of ['en','fr']) {
  const page = read('content/'+lang+'/froglight/options.fletx')
  for(const name of index.keys()) if(!page.includes('<code>'+name+'</code>'))error(lang+' omits '+name)
}
const sourcePath = process.argv.find(a=>a.startsWith('--source='))?.slice(9)
if(sourcePath){
  const source=readFileSync(sourcePath,'utf8').split('fn parse() ->')[1]?.split('\n}')[0]
  if(!source)throw Error('Missing FrogLight parser')
  const seen=new Set()
  const arms = [...source.matchAll(/^\s*("--[\w-]+"(?:\s*\|\s*"--[\w-]+")*)\s*=>/gm)]
  for(const [i,arm] of arms.entries()){
    const needsValue=source.slice(arm.index,arms[i+1]?.index).includes('value(&mut i)')
    for(const [name] of arm[1].matchAll(/--[\w-]+/g)){
      seen.add(name)
      if(!index.has(name))error('New FrogLight option '+name)
      else if(index.get(name)!==needsValue)error('Check argument of '+name)
    }
  }
  for(const name of index.keys()) if(!seen.has(name))error('Missing from parser '+name)
  console.log(seen.size+' options in the FrogLight parser')
}
if(sourcePath){
  const folder = join(sourcePath,'..','..','..')
  const host = readFileSync(join(folder,'lilyframe-host/src/grants.rs'),'utf8')
  const names = new Map(Array.from(host.matchAll(/pub const (\w+): &str = "([\w-]+)";/g),m=>[m[1],m[2]]))
  const grants = host.match(/pub const NAMES:[^=]+= \[([^\]]+)\]/)[1].split(',').map(s=>names.get(s.trim()))
  const tests = readFileSync(join(folder,'froglight/src/pwtest.rs'),'utf8')
  const methods = (from,to) => {
    const start=tests.indexOf(from),end=tests.indexOf(to,start+1)
    if(start<0||end<=start)throw Error('Missing test parser section '+from)
    return Array.from(tests.slice(start,end).matchAll(/^\s*((?:"[a-zA-Z]+"\s*\|\s*)*"[a-zA-Z]+")\s*=>/gm)).flatMap(m=>m[1].match(/[a-zA-Z]+/g))
  }
  const testsList=[...methods('"locator" =>','_ => break'), ...methods('"click" => Outcome::Done(vec![Do::Click(cx', 'fn expect('),...methods('fn expect(', 'expect(locator).')]
  const bridge=readFileSync(join(folder,'lilyframe-jsbridge/src/dom/js/09-host.js'),'utf8')
  const begin=bridge.indexOf('lilyframeObject = Object.freeze')
  const members=Array.from(bridge.slice(begin,bridge.indexOf('));',begin)).matchAll(/\{ (\w+) \}/g),m=>m[1])
  for(const [id,items] of [['permissions',grants],['tests',testsList],['host',members]]){
    if(!items.length)error('Empty inventory '+id)
    for(const lang of ['en','fr']){
      const text=read('content/'+lang+'/reference/'+id+'.fletx')
      for(const name of new Set(items))if(!text.includes(id==='host'?'<h2>'+name+'</h2>':'<code>'+name+'</code>'))error('Missing '+name+' from '+lang+'/'+id)
    }
    console.log(items.length+' names for '+id)
  }
}

// Every name of features.tsv (inventory.mjs reads them in the engine) stands in <code> on a page of its family, in both languages.
// "node coverage/check.mjs --family css-property" lists what is missing, and "--page reference/css/flex" what a page holds.
const homes = { 'css-': 'reference/css/', 'html-element': 'reference/html/', 'web-interface': 'reference/web/', 'host-member': 'reference/host/', 'c-': 'embed/', 'inspector-message': 'froglight/', 'package:': 'packages/' }
const features = rows('features').filter(([family]) => family !== 'family')
const family = process.argv[process.argv.indexOf('--family') + 1]
const missing = new Map()
for (const lang of ['en', 'fr']) {
  const said = new Map(Object.values(homes).map(home => [home, new Set()]))
  for (const id of lang === 'en' ? en : fr) {
    const home = Object.values(homes).find(h => id.startsWith(h))
    if (!home || id.startsWith('reference/') && id.endsWith('/index')) continue   // a list from A to Z explains nothing
    for (const [, code] of read('content/' + lang + '/' + id + '.fletx').matchAll(/<code>([\s\S]*?)<\/code>/g))
      for (const name of code.replaceAll('&lt;', ' ').replaceAll('&gt;', ' ').replace(/\{"([^"]*)"\}/g, '$1').match(/(?:::?|@)?[A-Za-z_][\w.-]*/g) ?? []) {
        said.get(home).add(name.replace(/[.-]+$/, ''))
        if (home === 'reference/html/') said.get(home).add(name.toLowerCase())
      }
  }
  for (const [kind, name] of features) {
    const home = homes[Object.keys(homes).find(k => kind.startsWith(k))]
    const names = said.get(home)
    if (!names.has(name) && !names.has('lilyframe.' + name)) missing.set(kind, [...(missing.get(kind) ?? []), lang + ' ' + name])
  }
}
const owed = [...missing.values()].reduce((sum, list) => sum + list.length, 0)
console.log(features.length + ' names of the engine, ' + (owed ? owed + ' times one is missing: ' + [...missing].map(([kind, list]) => kind + ' ' + list.length).join(', ') : 'all of them in both languages'))
if (process.argv.includes('--family')) console.log((missing.get(family) ?? ['nothing is missing']).join('\n'))
if (strict && owed) process.exitCode = 1
