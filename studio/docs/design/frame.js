// The icons, the marks and the frame every section shares.
const I=(d,s=16,w=1.3)=>`<svg class="i" width="${s}" height="${s}" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="${w}" stroke-linecap="square" stroke-linejoin="miter">${d}</svg>`;
const G={
 frame:'<path d="M4.5 1.5v13M11.5 1.5v13M1.5 4.5h13M1.5 11.5h13"/>',box:'<path d="M2.5 2.5h11v11h-11z"/>',text:'<path d="M3 4.5V3h10v1.5M8 3v10M6.2 13h3.6"/>',
 image:'<path d="M2.5 2.5h11v11h-11zM2.5 11l3.2-3.2 2.4 2.4 1.9-1.9 3.5 3.5"/><circle cx="10.3" cy="5.7" r=".9"/>',link:'<path d="M6.8 9.2l2.4-2.4M7.3 4.9l1.3-1.3a2.7 2.7 0 0 1 3.8 3.8l-1.3 1.3M8.7 11.1l-1.3 1.3a2.7 2.7 0 0 1-3.8-3.8l1.3-1.3"/>',
 row:'<path d="M2.5 3.5h3v9h-3zM6.5 3.5h3v9h-3zM10.5 3.5h3v9h-3z"/>',col:'<path d="M3.5 2.5h9v3h-9zM3.5 6.5h9v3h-9zM3.5 10.5h9v3h-9z"/>',list:'<path d="M2.5 4h11M2.5 8h11M2.5 12h11"/>',comp:'<path d="M8 1.8L14.2 8 8 14.2 1.8 8z"/>',
 move:'<path d="M3 2.2l9.6 4.3-4.2 1.4-1.6 4.2z"/>',hand:'<path d="M4.5 8.5V4.8a1 1 0 0 1 2 0V7M6.5 7V3a1 1 0 0 1 2 0v4M8.5 7V3.6a1 1 0 0 1 2 0V7.6M10.5 7.4V5.2a1 1 0 0 1 2 0v4.6c0 2.3-1.5 4-3.8 4-2 0-2.9-.8-3.8-2.4L3.2 8.9a1 1 0 0 1 1.3-.8z"/>',
 plus:'<path d="M8 2.5v11M2.5 8h11"/>',play:'<path d="M4.5 2.8l8 5.2-8 5.2z"/>',down:'<path d="M4.5 6.2L8 9.8l3.5-3.6"/>',right:'<path d="M6.2 4.5L9.8 8l-3.6 3.5"/>',check:'<path d="M3 8.4l3.2 3.2L13 4.6"/>',x:'<path d="M3.8 3.8l8.4 8.4M12.2 3.8l-8.4 8.4"/>',
 al:'<path d="M2.5 2v12M5 4.5h8v2.6H5zM5 9h5v2.6H5z"/>',ac:'<path d="M8 2v12M3.5 4.5h9v2.6h-9zM5 9h6v2.6H5z"/>',ar:'<path d="M13.5 2v12M3 4.5h8v2.6H3zM6 9h5v2.6H6z"/>',at:'<path d="M2 2.5h12M4.5 5h2.6v8H4.5zM9 5h2.6v5H9z"/>',am:'<path d="M2 8h12M4.5 3.5h2.6v9H4.5zM9 5h2.6v6H9z"/>',ab:'<path d="M2 13.5h12M4.5 3h2.6v8H4.5zM9 6h2.6v5H9z"/>',
 page:'<path d="M3.5 1.5h6l3 3v10h-9z"/>',theme:'<circle cx="8" cy="8" r="5.8"/><path d="M8 2.2v11.6M8 5h4.9M8 8h5.8M8 11h4.9"/>',send:'<path d="M8 13V3.5M4 7.3L8 3.3l4 4"/>',eye:'<path d="M1.6 8S4 3.8 8 3.8 14.4 8 14.4 8 12 12.2 8 12.2 1.6 8 1.6 8z"/><circle cx="8" cy="8" r="1.8"/>',undo:'<path d="M5.5 3L2.5 6l3 3M3 6h6.5a3.5 3.5 0 0 1 0 7H7"/>',redo:'<path d="M10.5 3l3 3-3 3M13 6H6.5a3.5 3.5 0 0 0 0 7H9"/>'};
const ic=(n,s,w)=>I(G[n],s,w);
Object.assign(G,{
 code:'<path d="M5.5 4L2 8l3.5 4M10.5 4L14 8l-3.5 4"/>',wire:'<circle cx="3.6" cy="4" r="1.9"/><circle cx="12.4" cy="12" r="1.9"/><path d="M5.5 4H8v8h2.5"/>',server:'<path d="M2.5 3h11v4h-11zM2.5 9h11v4h-11zM5 5h.01M5 11h.01"/>',
 test:'<path d="M2.5 4.2l1.3 1.3 2.2-2.6M2.5 11.2l1.3 1.3 2.2-2.6M8.8 4.5h5M8.8 11.5h5"/>',lib:'<path d="M2.5 2.5h4.6v4.6H2.5zM8.9 8.9h4.6v4.6H8.9zM2.5 8.9h4.6v4.6H2.5zM11.2 2l2.6 2.6-2.6 2.6-2.6-2.6z"/>',gear:'<path d="M2 4.5h7M12.5 4.5H14M2 11.5h1.5M7 11.5h7"/><circle cx="10.7" cy="4.5" r="1.7"/><circle cx="5.2" cy="11.5" r="1.7"/>',
 plug:'<path d="M5.5 2v3M10.5 2v3M3.5 5h9v2.6a4.5 4.5 0 0 1-9 0zM8 12.1V14.4"/>',clock:'<circle cx="8" cy="8" r="5.8"/><path d="M8 4.6V8l2.4 1.5"/>',arrow:'<path d="M3 8h9.5M9.3 4.8L12.6 8l-3.3 3.2"/>',spec:'<path d="M3.5 2h9v12h-9zM6 5.2h4M6 8h4M6 10.8h2.4"/>'});
// The mark: LilyFrame's own water lily (examples/AppIdentity), drawn flat so it stays sharp at 20 pixels. Its colours are
// the plant's; nothing else in the interface uses them.
const lily=(s=30)=>{const petal=(c,a,l,w)=>`<path class="${c}" d="M0 0C${-w} ${-l*.36} ${-w*.78} ${-l*.76} 0 ${-l}C${w*.78} ${-l*.76} ${w} ${-l*.36} 0 0Z" transform="translate(16 21.6) rotate(${a})"/>`;
return `<svg class="lily" width="${s}" height="${s}" viewBox="0 0 32 32" role="img" aria-label="LilyFrame Studio"><path class="leaf" d="M16 22.4L30.4 24.6C29 28 23.2 30.2 16 30.2C7.6 30.2 1.2 27.2 1.2 23.4C1.2 19.6 7.6 16.8 16 16.8C23.4 16.8 29.6 18.9 30.7 22Z"/>
${petal("p1",-66,14.5,5)}${petal("p1",66,14.5,5)}${petal("p2",-35,17.5,5.4)}${petal("p2",35,17.5,5.4)}${petal("p3",0,20,5.6)}<ellipse class="heart" cx="16" cy="20.6" rx="2.9" ry="2.2"/></svg>`};
// The assistant's mark: a drop, the shape of its pins on the canvas.
const drop=(s=16)=>`<svg class="i drop" width="${s}" height="${s}" viewBox="0 0 16 16"><path d="M8 1.2C10.6 4.4 13 7 13 10A5 5 0 0 1 3 10C3 7 5.4 4.4 8 1.2Z" fill="currentColor"/></svg>`;
const NV=[["page","Page","box"],["theme","Thème","theme"],["lib","Bibliothèque","lib"],0,["code","Code","code"],["wire","Câblage","wire"],["server","Serveur","server"],0,["spec","Spec","spec"],["test","Tests","test"],["run","Exécuter","play"]];
Object.assign(G,{space:'<path d="M2.5 2.5h11M2.5 13.5h11M8 5v6M6.4 6.4L8 4.8l1.6 1.6M6.4 9.6L8 11.2l1.6-1.6"/>',anim:'<path d="M2 12c3.5 0 3.5-8 7-8h5M11.5 1.8L14 4l-2.5 2.2"/>'});
function shell(at,body){document.body.className=new URLSearchParams(location.search).get("t")==="dark"?"dark":"";
document.head.insertAdjacentHTML("beforeend","<style>"+siteCSS+"</style>");
document.body.innerHTML=`<header class="bar"><div class="logo">${lily(32)}</div><div class="proj">Alder Mill ${ic("down",13,1.6)}</div><span class="saved">Enregistré</span><div class="sp"></div>
<button class="ib" title="Annuler">${ic("undo",17)}</button><button class="ib" title="Rétablir">${ic("redo",17)}</button><button class="ib" title="Historique">${ic("clock",17)}</button><button class="pre">Aperçu</button><button class="pub">Publier</button></header>
<nav class="nav">${NV.map((n,k)=>n?`<button class="${n[0]===at?"on":""} ${k?"":"first"}">${ic(n[2],21,1.2)}${n[1]}</button>`:'<div class="gap"></div>').join("")}<button style="margin-top:auto">${ic("plug",21,1.2)}Extensions</button><button>${ic("gear",21,1.2)}Réglages</button></nav>
<main class="sheet ${at==="page"?"first":""}">${body}</main>`;}
