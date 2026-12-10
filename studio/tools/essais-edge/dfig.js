// Le Design façon Figma, comme un utilisateur : calques, poignées, cadres aimantés, barre d'outils.
const {chromium}=require('playwright-core');const D=(process.env.CAPTURES||'H:/lf-build/studio-maquettes/captures/v3')+'/design-figma-';
const ok=(n,c,x='')=>console.log((c?'OK  ':'FAIL')+' '+n+(x?' — '+String(x).slice(0,110):''));
(async()=>{const b=await chromium.launch({channel:'msedge'});const p=await b.newPage({viewport:{width:1440,height:900}});
p.on('pageerror',e=>console.log('ERR',e.message.slice(0,200)));
// Le Studio rend après chaque action au prochain tour (pas pendant le clic) : on attend l'état réel, jamais un délai.
// (Un passage sur dix, la sélection était lue avant ce rendu : 'false' tout de suite, 'true' 400 ms plus tard.)
const att=async(f,ms=5000)=>{const t=Date.now();while(Date.now()-t<ms){try{if(await f())return true;}catch{}await p.waitForTimeout(50);}return false;};
const attr=(sel,a,v)=>att(async()=>(await p.getAttribute(sel,a,{timeout:500}))===v);
const nb=(sel,n)=>att(async()=>(await p.locator(sel).count())===n);
// Une boîte qui ne bouge plus sur trois lectures (fin d'un ressort, d'un recadrage).
const posee=async(sel)=>{let a='';let k=0;await att(async()=>{const bb=await p.locator(sel).boundingBox();const c=bb?[bb.x,bb.y,bb.width,bb.height].map(Math.round).join(','):'';k=c&&c===a?k+1:0;a=c;return k>=3;},8000);return p.locator(sel).boundingBox();};
await p.goto(''+(process.env.STUDIO||'http://127.0.0.2:8766')+'/studio-next/src/studio.html?theme=nuit#/design',{waitUntil:'load'});
await posee('#zone-detail');
// Sélection et poignées
await p.click('#zone-detail',{position:{x:30,y:20}});
ok('clic sur le détail : sélection',await attr('#calque-detail','aria-pressed','true'));
ok('huit poignées sur la sélection',await nb('#poignees i',8));
await p.screenshot({path:D+'1-poignees.png'});
// Masquer
await p.click('#oeil-indicateurs');ok('œil : les indicateurs disparaissent du cadre',await nb('#zone-indicateurs',0));
await p.click('#oeil-indicateurs');ok('œil : ils reviennent',await nb('#zone-indicateurs',1));
// Verrouiller
await p.click('#verrou-detail');await attr('#verrou-detail','aria-pressed','true');
await p.click('#calque-tableau');await attr('#calque-tableau','aria-pressed','true');
await p.click('#zone-detail',{position:{x:30,y:20}});
// Rien ne doit changer : on laisse au rendu le temps de se tromper, puis on vérifie que le tableau reste choisi.
await p.evaluate(()=>new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r))));
ok('cadenas : le détail ne se choisit plus sur le canevas',await attr('#calque-tableau','aria-pressed','true')&&(await p.getAttribute('#calque-detail','aria-pressed'))!=='true');
await p.click('#verrou-detail');await attr('#verrou-detail','aria-pressed','false');
// Cadres aimantés : Bureau + Mobile, glisser le mobile près du bas du bureau
await p.click('#format-duo');await nb('#cadre-mobile',1);
const bu=await posee('#cadre-bureau');const mo=await posee('#cadre-mobile');const e=await p.locator('#etiquette-mobile').boundingBox();
await p.mouse.move(e.x+10,e.y+5);await p.mouse.down();
// vise : le haut du mobile à 3 px écran sous le haut du bureau -> se colle au haut
await p.mouse.move(e.x+10-20,e.y+5+(bu.y-mo.y)+3,{steps:6});
let gv='';await att(async()=>(gv=await p.evaluate(()=>getComputedStyle(document.getElementById('guide-h')).display))==='block',2000);
await p.screenshot({path:D+'2-aimant.png'});
await p.mouse.up();
const mo2=await posee('#cadre-mobile');
ok('cadre déplacé à la main',Math.abs(mo2.x-mo.x)>10,`${mo.x} -> ${mo2.x}`);
ok('magnétisme : repère montré pendant le geste',gv==='block',gv);
ok('magnétisme : le haut se colle au haut du Bureau',Math.abs(mo2.y-bu.y)<1.5,`${bu.y} / ${mo2.y}`);
// Barre d'outils flottante
const g=await p.locator('#outils-poignee').boundingBox();const t0=await p.locator('#outils-dessin').boundingBox();
await p.mouse.move(g.x+8,g.y+10);await p.mouse.down();await p.mouse.move(g.x+8-200,g.y+10-80,{steps:5});await p.mouse.up();
const t1=await posee('#outils-dessin');
ok('barre d\'outils déplacée par sa poignée',Math.abs(t1.x-(t0.x-200))<3&&Math.abs(t1.y-(t0.y-80))<3,`${t0.x},${t0.y} -> ${t1.x},${t1.y}`);
await p.keyboard.press('h');
ok('H : outil Main',await attr('#outil-h','aria-pressed','true'));
const m0=await posee('#cadre-bureau');
await p.mouse.move(m0.x+100,m0.y+200);await p.mouse.down();await p.mouse.move(m0.x+160,m0.y+230,{steps:4});await p.mouse.up();
const m1=await posee('#cadre-bureau');
ok('Main : glisser sur le cadre déplace la planche',Math.abs(m1.x-m0.x-60)<3,`${m0.x} -> ${m1.x}`);
await p.keyboard.press('v');
ok('outils à venir annoncés',/lilydesign/.test(await p.getAttribute('#outil-f','title')));
await p.screenshot({path:D+'3-outils.png'});
await b.close();})();
