// macOS, Node 22+, local Chrome and preview. See ../page/PERFORMANCE.md.
import {spawn,execFileSync} from 'node:child_process'
import {mkdtempSync,rmSync,readFileSync,existsSync} from 'node:fs'
import {tmpdir} from 'node:os'
const wait=ms=>new Promise(r=>setTimeout(r,ms))
for(const spec of process.argv.slice(2)){
 const [path,lang,level]=spec.split(':')
 if(!['home','home-next','computer/page'].includes(path)||!['en','fr'].includes(lang)||!['high','light','still'].includes(level))throw Error('Use page:language:level')
 const D=mkdtempSync(tmpdir()+'/lily-')
 const ch=spawn('/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',['--headless=new','--user-data-dir='+D,'--remote-debugging-port=0','--mute-audio','--no-first-run','--disable-background-networking','about:blank'],{stdio:'ignore'})
 try{
 let l;for(let i=0;i<50&&!l;i++){await wait(250);if(!existsSync(D+'/DevToolsActivePort'))continue;const port=parseInt(readFileSync(D+'/DevToolsActivePort','utf8'));l=await fetch('http://127.0.0.1:'+port+'/json/list').then(r=>r.json()).catch(()=>0)}
 const t=l.find(x=>x.type=='page'), ws=new WebSocket(t.webSocketDebuggerUrl);await new Promise(r=>ws.onopen=r)
 let n=0,bytes=0;const p={},errors=[],urls={}
 ws.onmessage=e=>{const {id,result,method,params:a}=JSON.parse(e.data);if(id){p[id]?.(result);delete p[id];return}
 if(method==='Network.responseReceived'){urls[a.requestId]=a.response.url;if(a.response.status>=400)errors.push(a.response.url)}
 if(method==='Network.loadingFinished'&&urls[a.requestId]?.startsWith('http'))bytes+=a.encodedDataLength
 if(method==='Runtime.exceptionThrown')errors.push(a.exceptionDetails.exception?.description?.slice(0,200))
 if(method==='Runtime.consoleAPICalled'&&['warning','error'].includes(a.type)) errors.push(a.args.map(x=>x.value||x.description).join(' ').slice(0,150))}
 const c=(method,params={})=>new Promise(r=>{p[++n]=r;ws.send(JSON.stringify({id:n,method,params}))})
 const ev=async expression=>(await c('Runtime.evaluate',{expression,returnByValue:true,awaitPromise:true})).result?.value
 for(const x of ['Network','Runtime','Page'])await c(x+'.enable')
 await c('Emulation.setDeviceMetricsOverride',{width:1366,height:768,deviceScaleFactor:1,mobile:false})
 function ram(){
 const rows=execFileSync('ps',['-axo','pid=,command='],{encoding:'utf8'}).split('\n').filter(x=>x.includes(D)&&/--type=(renderer|gpu-process)/.test(x))
 if(!rows.length)throw Error('no processes')
 const mem=execFileSync('top',['-l','1',...rows.flatMap(x=>['-pid',x.trim().split(' ')[0]]),'-stats','pid,mem'],{encoding:'utf8'})
 const found=[...mem.matchAll(/^\s*\d+\s+([\d.]+)([KMG])/gm)]; if(!found.length)throw Error("No usable memory sample"); return Math.round(found.reduce((s,[,b,u])=>s+b*({K:1/1024,M:1,G:1024}[u]),0))}
 await wait(900);const blank=ram()
 const url='http://127.0.0.1:8125/lilyframe/'+path+'/?lang='+lang+'&level='+level
 await c('Page.navigate',{url});await wait(3200)
 const open=[ram()-blank,Math.round(bytes/1024)]
 const fps=await ev(`new Promise(resolve=>{let start,last,i=0,worst=0;function step(t){if(!start)start=t;else {i++;worst=Math.max(worst,t-last)}last=t;scrollBy(0,14);if(t-start>=1900)resolve([+(1000*i/(t-start)).toFixed(1),Math.round(worst)]);else requestAnimationFrame(step)}requestAnimationFrame(step)})`)
 // Sample the rest of the scroll separately, including the cost of mounting later sections.
 await ev(`(()=>{let first,prev,frames=0,worst=0,late=0,id
   function sample(t){
    if(prev){const gap=t-prev;frames++;worst=Math.max(worst,gap);if(gap>25)late++}
    first??=t;prev=t;id=requestAnimationFrame(sample)
   }
   window.finishSample=()=>{cancelAnimationFrame(id);return [+(1000*frames/(prev-first)).toFixed(1),Math.round(worst),late,frames]}
   id=requestAnimationFrame(sample)
 })()`)
 for(let i=0;i<65;i++){if(await ev('scrollBy(0,520);scrollY+innerHeight>=document.documentElement.scrollHeight-2'))break;await wait(230)}
 await wait(2200)
 const rest=await ev('finishSample()')
 const check=await ev(`({lang:document.documentElement.lang,fonts:[...document.fonts].filter(f=>f.status==='error').map(f=>f.family),hidden:[...document.querySelectorAll('main>section,.rest>section')].filter(s=>s.hidden||!s.children.length).map(s=>s.id),bottom:scrollY+innerHeight>=document.documentElement.scrollHeight-3})`)
 const state=await ev(`[document.title,document.documentElement.dataset.level,document.documentElement.scrollWidth,Object.keys(window.page||window.all?.pieces||{}),document.body.innerText.match(/samedi|saturday|pizza|\\bNour\\b/ig),document.body.innerText.slice(-70)]`)
 console.log(JSON.stringify({spec,blank,open,fps,rest,check,end:[ram()-blank,Math.round(bytes/1024)],state,errors}));ws.close()
 }finally{ch.kill();await wait(650);rmSync(D,{recursive:true,force:true})}
}
