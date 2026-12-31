// The licence of each font beside it: the OFL asks for its text with every copy. A folder of fonts that has none gets it, by the names its files say.
//   node site/tools/font-licences.mjs [--check]     --check writes nothing, and fails when one lacks
import {execFileSync} from 'node:child_process'
import {copyFileSync,readFileSync,readdirSync} from 'node:fs'
import {dirname,join} from 'node:path'
import {fileURLToPath} from 'node:url'
import {namesOf} from '../home/fonts/source/names.mjs'

const root=fileURLToPath(new URL('../../',import.meta.url)),check=process.argv.includes('--check')
const TEXTS={
  'LilyFrame Sans':'site/polices/FiraSans-LICENSE.txt',
  'Fira Sans':'site/polices/FiraSans-LICENSE.txt',
  'JetBrains Mono':'site/polices/JetBrainsMono-OFL.txt',
  Newsreader:'site/polices/Newsreader-OFL.txt',
  Inter:'scripts/bench/compare/pages/Inter-LICENSE.txt',
}
const fonts=execFileSync('git',['ls-files','--','*.woff2','*.woff','*.ttf','*.otf'],{cwd:root,encoding:'utf8',maxBuffer:1<<26}).split('\n').filter(Boolean)
let lacking=0
for(const folder of new Set(fonts.map(dirname))){
  let there
  try{there=readdirSync(join(root,folder))}catch{continue} // (not checked out here)
  // (One text for all, or one a family, `Inter-LICENSE.txt`: here, or in the folder that holds this one.)
  const texts=[...there,...readdirSync(join(root,dirname(folder)))].filter(f=>/ofl|licen[sc]e|notice/i.test(f)),families=new Set()
  if(texts.some(f=>/^(ofl|licen[sc]e|notices?)\b/i.test(f)))continue
  for(const file of fonts.filter(f=>dirname(f)===folder)){
    const said=namesOf(readFileSync(join(root,file))),family=Object.keys(TEXTS).find(name=>(said[16]||said[1]||'').startsWith(name))
    if(family)families.add(family)
    else if(said[1]){ // (one without a name was made for a test)
      console.log(`${file}: whose licence? it says "${said[1]}"`);lacking++
    }
  }
  for(const family of families){
    const name=TEXTS[family].split('/').pop()
    if(texts.some(f=>f===name||f.toLowerCase().startsWith(family.replace(/ /g,'').toLowerCase())))continue
    console.log(`${folder}: ${name}`);lacking++
    if(!check)copyFileSync(join(root,TEXTS[family]),join(root,folder,name))
  }
}
console.log(lacking?`${lacking} ${check?'lacking':'put'}`:'each folder of fonts has its licences')
process.exitCode=check&&lacking?1:0
