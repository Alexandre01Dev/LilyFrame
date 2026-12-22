// The frame shared by every section: bar, navigation, sheet.
Object.assign(G,{
 code:'<path d="M5.5 4L2 8l3.5 4M10.5 4L14 8l-3.5 4"/>',wire:'<circle cx="3.6" cy="4" r="1.9"/><circle cx="12.4" cy="12" r="1.9"/><path d="M5.5 4H8v8h2.5"/>',server:'<path d="M2.5 3h11v4h-11zM2.5 9h11v4h-11zM5 5h.01M5 11h.01"/>',
 test:'<path d="M2.5 4.2l1.3 1.3 2.2-2.6M2.5 11.2l1.3 1.3 2.2-2.6M8.8 4.5h5M8.8 11.5h5"/>',lib:'<path d="M2.5 2.5h4.6v4.6H2.5zM8.9 8.9h4.6v4.6H8.9zM2.5 8.9h4.6v4.6H2.5zM11.2 2l2.6 2.6-2.6 2.6-2.6-2.6z"/>',gear:'<path d="M2 4.5h7M12.5 4.5H14M2 11.5h1.5M7 11.5h7"/><circle cx="10.7" cy="4.5" r="1.7"/><circle cx="5.2" cy="11.5" r="1.7"/>',
 plug:'<path d="M5.5 2v3M10.5 2v3M3.5 5h9v2.6a4.5 4.5 0 0 1-9 0zM8 12.1V14.4"/>',clock:'<circle cx="8" cy="8" r="5.8"/><path d="M8 4.6V8l2.4 1.5"/>',arrow:'<path d="M3 8h9.5M9.3 4.8L12.6 8l-3.3 3.2"/>',spec:'<path d="M3.5 2h9v12h-9zM6 5.2h4M6 8h4M6 10.8h2.4"/>'});
const NAV=[["page","Page","box"],["theme","Thème","theme"],["lib","Bibliothèque","lib"],0,["code","Code","code"],["wire","Câblage","wire"],["server","Serveur","server"],0,["spec","Spec","spec"],["test","Tests","test"],["run","Exécuter","play"]];
function shell(at,crumb,body){document.body.className=new URLSearchParams(location.search).get("t")==="dark"?"dark":"";
document.head.insertAdjacentHTML("beforeend","<style>"+siteCSS+"</style>");
document.body.innerHTML=`<header class="bar"><div class="logo">${mark(26)}</div><div class="proj">Alder Mill ${ic("down",13,1.6)}</div><div class="crumb">${crumb}</div><div class="sp"></div>
<span class="b saved">Enregistré</span><button class="b" title="Annuler">${ic("undo",17)}</button><button class="b" title="Rétablir">${ic("redo",17)}</button><button class="b" title="Historique">${ic("clock",17)}</button><button class="b pre">${ic("eye",16)}Aperçu</button><button class="b pub">Publier</button></header>
<nav class="nav">${NAV.map((n,k)=>n?`<button class="${n[0]===at?"on":""} ${k?"":"first"}">${ic(n[2],21,1.15)}${n[1]}</button>`:'<div class="gap"></div>').join("")}<button style="margin-top:auto">${ic("plug",21,1.15)}Extensions</button><button>${ic("gear",21,1.15)}Réglages</button></nav>
<main class="sheet ${at==="page"?"":"mid"}">${body}</main>`;}
const thumb=(w,h,sc,top,html)=>`<div class="th" style="width:${w}px;height:${h}px"><div style="transform:scale(${sc}) translateY(${-top}px)">${html}</div></div>`;
