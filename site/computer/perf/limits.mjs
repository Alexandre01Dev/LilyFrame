// Feed the JSON lines written by bench.mjs on standard input.
import {readFileSync} from 'node:fs'
const seen=new Set()
for (const line of readFileSync(0,'utf8').trim().split('\n')) {
  const {spec,blank,open,end,fps,rest,check,state,errors}=JSON.parse(line)
  const [page,lang,level]=spec.split(':')
  const key=[page==='home'?'home-next':page,lang,level].join(':')
  if(seen.has(key))throw Error('Duplicate '+key)
  seen.add(key)
  const fail=[]
  if(check && (check.lang!==lang||check.fonts.length||check.hidden.length||!check.bottom))fail.push('language, font, section or scroll')
  if(blank<=0||open[1]<=0||end[1]<open[1]||state[1]!==level||state[2]>1366||state[4]||errors.length)fail.push('measurement, content or layout')
  const ids=page==='computer/page'?['script','scalpel','depth','browser','motion','soon','begin']:['pond','weights','froglet','game','embed','ai','studio','start']
  if(ids.some(id=>!state[3].includes(id)))fail.push('missing section')
  // top samples are in MiB. The limit in the brief is 150 million bytes.
  if(level==='light'&&Math.max(open[0],end[0])*1024**2>=150_000_000)fail.push('memory (150 MB)')
  if(!(fps[0]>=60))fail.push('cadence, opening scroll')
  if(rest&&!(rest[0]>=60))fail.push('cadence, rest of page')
  console.log(spec,fail.join(', ')||'OK')
  if(fail.length)process.exitCode=1
}
for(const page of ['home-next','computer/page'])for(const lang of ['fr','en'])for(const level of ['still','light','high'])if(!seen.has([page,lang,level].join(':'))) throw Error('Incomplete matrix')
