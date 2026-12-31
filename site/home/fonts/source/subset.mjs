import {decode,encode} from './woff2.mjs'
import {names,renamed,saidOf} from './names.mjs'
import {readFileSync,writeFileSync} from 'node:fs'
import {execFileSync} from 'node:child_process'
const root=new URL('../',import.meta.url)
for(const style of ['Regular','Medium','Italic']){
  const name='FiraSans-'+style+'.woff2'
  const original=readFileSync(new URL('../../polices/'+name,root))
  const {ttf}=decode(original)
  const data=execFileSync('hb-subset',['-','--unicodes=0000-024F,0300-036F,1E00-1EFF,2000-206F,20A0-20CF,2100-214F,2190-21FF,2200-22FF,FEFF,FFFD','--output-file=-'],{input:ttf})
  // The transformed Medium table round-trips here but Chromium rejects it.
  // Use the untransformed glyph and advance tables for that face.
  const {file}=encode(data,style==='Medium'?'plain':'best')
  decode(file)
  // Reduced, it is another version, and says so.
  writeFileSync(new URL(name,root),renamed(file,saidOf(style,names(ttf))))
  console.log(name,original.length,file.length)
}
