// Give a *copy* of a LilyFrame home export its title, text, water and two links before module startup.
// node home-first.mjs <built home directory> <new directory>
import { readFileSync, writeFileSync, cpSync, realpathSync, existsSync } from 'node:fs'
import { join, resolve, dirname, sep } from 'node:path'
const input=realpathSync(process.argv[2]),output=resolve(process.argv[3])
const parent=realpathSync(dirname(output))
if(existsSync(output)||input===parent||parent.startsWith(input+sep))throw Error('Use a new folder beside the export')
const html=readFileSync(join(input,'index.html'),'utf8'), pond=readFileSync(join(input,'pond/pond.js'),'utf8')
const empty='<section id="pond"></section>'
if(html.split(empty).length!==2||!html.includes('</head>'))throw Error('Expected the original empty pond')
const esc=s=>s.replaceAll('&','&amp;').replaceAll('<','&lt;').replaceAll('>','&gt;')
const words=['fr','en'].map(lang=>{
  // Only accept literal strings in this version of pond.js. Never evaluate source code.
  const row=pond.split('\n').find(line=>line.trimStart().startsWith(lang+': { title:'))
  const say=key=>{
    const value=row?.match(new RegExp(key+": '([^'\\\\]*)',"))?.[1]
    if(!value)throw Error('Missing literal '+lang+'.'+key)
    return esc(value)
  }
  return `<div class="pond-words" data-copy="${lang}"><h1>${say('title')}</h1><div><p>${say('text')}</p><p class="pond-links"><a class="first" href="../docs/${lang}/learn/index.html">${say('learn')}</a><a href="#weights">${say('weigh')}</a></p></div></div>`
})
const water=`<picture class="pond-still" aria-hidden="true"><source media="(max-width:859px)" srcset="pond/still/narrow.webp"><source media="(min-width:1500px),(min-resolution:1.5dppx)" srcset="pond/still/wide-2.webp"><img src="pond/still/wide.webp" alt="" fetchpriority="high" style="width:100%;height:100%;object-fit:cover"></picture>`
const css='<style>html[lang=fr] #pond [data-copy=en],html[lang=en] #pond [data-copy=fr]{display:none}</style>'
const result=html.replace('</head>',css+'</head>').replace(empty,()=>'<section id="pond" class="pond">'+water+words.join('')+'</section>')
cpSync(input,output,{recursive:true,force:false,errorOnExist:true})
writeFileSync(join(output,'index.html'),result)
console.log('First screen in HTML, added bytes',Buffer.byteLength(result)-Buffer.byteLength(html))
