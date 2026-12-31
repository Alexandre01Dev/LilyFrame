// The reduced Fira Sans says what it is. Its licence (OFL 1.1) keeps the name "Fira" for the font as its authors made it: with signs taken out it is
// another version, which has a name of its own, their copyright and their licence. The letters, their widths and everything else stay byte for byte.
//   node names.mjs            the three files of ../, named; it changes nothing when they are already
import {readFileSync,writeFileSync} from 'node:fs'
import {brotliCompressSync,brotliDecompressSync,constants} from 'node:zlib'
import {decode} from './woff2.mjs'

export const FAMILY='LilyFrame Sans'
// (WOFF2's table names, by their number: section 4.1 of the specification.)
const KNOWN='cmap head hhea hmtx maxp name OS/2 post cvt  fpgm glyf loca prep CFF  VORG EBDT EBLC gasp hdmx kern LTSH PCLT VDMX vhea vmtx BASE GDEF GPOS GSUB EBSC JSTF MATH CBDT CBLC COLR CPAL SVG  sbix acnt avar bdat bloc bsln cvar fdsc feat fmtx fvar gvar hsty just lcar mort morx opbd prop trak Zapf Silf Glat Gloc Feat Sill'.match(/.{4} ?/g).map(t=>t.slice(0,4))

/** The names a font's `name` table holds for Windows in English: { id: text }. */
export function names(ttf){
  const v=new DataView(ttf.buffer,ttf.byteOffset,ttf.byteLength),out={}
  for(let i=0,n=v.getUint16(4);i<n;i++){
    const at=12+16*i
    if(String.fromCharCode(...ttf.subarray(at,at+4))!=='name')continue
    const t=v.getUint32(at+8),texts=t+v.getUint16(t+4)
    for(let r=0,m=v.getUint16(t+2);r<m;r++){
      const e=t+6+12*r,[platform,,language,id,length,from]=[0,2,4,6,8,10].map(o=>v.getUint16(e+o))
      if(platform===3&&language===0x409)out[id]=Buffer.from(ttf.subarray(texts+from,texts+from+length)).swap16().toString('utf16le')
    }
  }
  return out
}
function table(said){
  const ids=Object.keys(said).map(Number).sort((a,b)=>a-b),texts=ids.map(id=>Buffer.from(said[id],'utf16le').swap16())
  const head=Buffer.alloc(6+12*ids.length);head.writeUInt16BE(ids.length,2);head.writeUInt16BE(head.length,4)
  let from=0
  ids.forEach((id,i)=>{[3,1,0x409,id,texts[i].length,from].forEach((n,k)=>head.writeUInt16BE(n,6+12*i+2*k));from+=texts[i].length})
  return Buffer.concat([head,...texts])
}
const base128=n=>{const out=[n&127];while(n>>>=7)out.unshift(n&127|128);return out}

/** A WOFF2's tables, as they lie in it: some of them transformed. */
function opened(file){
  const count=file.readUInt16BE(12),old=file.readUInt32BE(20),tables=[]
  let at=48,put=0
  const number=()=>{let n=0,b;do{b=file[at++];n=n*128+(b&127)}while(b&128);return n}
  for(let i=0;i<count;i++){
    const flags=file[at++],tag=(flags&63)===63?file.toString('latin1',at,at+=4):KNOWN[flags&63],length=number()
    // (`glyf` and `loca` are transformed unless their version is 3, any other table when it is not 0.)
    const moved=/glyf|loca/.test(tag)?flags>>6!==3:flags>>6!==0,held=moved?number():length
    tables.push({flags,tag,length,moved,held,from:put});put+=held
  }
  const data=brotliDecompressSync(file.subarray(at,at+old))
  if(data.length!==put)throw new Error('its tables are not as long as it says')
  return {count,tables,data}
}
/** What a font file says of itself, WOFF2 or not. */
export function namesOf(file){
  if(file.toString('latin1',0,4)!=='wOF2')return names(file)
  const {tables,data}=opened(file),t=tables.find(t=>t.tag==='name'),head=Buffer.alloc(28)
  if(!t)return{}
  head.writeUInt16BE(1,4);head.write('name',12,'latin1');head.writeUInt32BE(28,20);head.writeUInt32BE(t.held,24)
  return names(Buffer.concat([head,data.subarray(t.from,t.from+t.held)]))
}

/** `file`, a WOFF2, with `said` for names and nothing else changed. */
export function renamed(file,said){
  const {count,tables,data}=opened(file)
  const named=table(said),body=[],directory=[]
  let size=12+16*count
  for(const t of tables){
    const bytes=t.tag==='name'?named:data.subarray(t.from,t.from+t.held),length=t.tag==='name'?named.length:t.length
    directory.push(t.flags,...(t.flags&63)===63?Buffer.from(t.tag,'latin1'):[],...base128(length),...t.moved?base128(t.held):[])
    body.push(bytes);size+=length+3&~3
  }
  const packed=brotliCompressSync(Buffer.concat(body),{params:{[constants.BROTLI_PARAM_MODE]:constants.BROTLI_MODE_FONT,[constants.BROTLI_PARAM_QUALITY]:11,[constants.BROTLI_PARAM_LGWIN]:24}})
  const head=Buffer.from(file.subarray(0,48)),made=Buffer.concat([head,Buffer.from(directory),packed]),whole=Buffer.concat([made,Buffer.alloc(-made.length&3)])
  whole.writeUInt32BE(whole.length,8);whole.writeUInt32BE(size,16);whole.writeUInt32BE(packed.length,20)
  return whole
}

/** What the reduced `style` says of itself, from the names of the whole one. */
export const saidOf=(style,whole)=>({0:whole[0],1:style==='Medium'?`${FAMILY} Medium`:FAMILY,2:style==='Italic'?'Italic':'Regular',3:`${whole[5].replace('Version ','')};${FAMILY.replace(' ','')}-${style}`,4:`${FAMILY} ${style}`.replace(' Regular',''),5:whole[5],
  6:`${FAMILY.replace(' ','')}-${style}`,9:whole[9],10:'The signs a site needs of a font by Mozilla, Telefonica, Carrois and Edenspiekermann, reduced for LilyFrame. They had no part in it.',13:whole[13],14:whole[14],...style==='Medium'?{16:FAMILY,17:'Medium'}:{}})

if(process.argv[1]===new URL(import.meta.url).pathname)for(const style of ['Regular','Medium','Italic']){
  const at=new URL(`../FiraSans-${style}.woff2`,import.meta.url),file=readFileSync(at),before=decode(file).ttf
  const made=renamed(file,saidOf(style,names(decode(readFileSync(new URL(`../../../polices/FiraSans-${style}.woff2`,import.meta.url))).ttf)))
  console.log(style,JSON.stringify(names(before)).slice(0,120),'->',names(decode(made).ttf)[4],file.length,'->',made.length)
  if(names(before)[1]?.startsWith(FAMILY))continue
  writeFileSync(at,made)
}
