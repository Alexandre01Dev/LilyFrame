const D=document,C=console,
S=D.querySelector("script[data-froglet]"),
A=n=>S&&S.getAttribute("data-"+n),
on=(t,f)=>D.addEventListener(t,f,!0);
{const r=D.documentElement;r.setAttribute("data-platform","web");r.setAttribute("data-form-factor",matchMedia("(hover: none) and (pointer: coarse)").matches?Math.min(screen.width,screen.height)>=600?"tablet":"mobile":"desktop")}
let L;
const W=globalThis.froglet={channel:null,message:(c,p)=>L&&(L.__froglet?V(L.__froglet.message,""+c,""+p):V(L.message,""+c,""+p))},
V=(f,...a)=>{if(!f)return;let t;try{t=f(...a)}catch(e){return C.error("froglet: "+(e&&e.message||e))}
};
try{L=await import(new URL(A("froglet")||"logic.js",D.baseURI||(S?S.src:location.href)))}catch(e){C.error("froglet: the logic's top-level code failed: "+(e&&e.message||e))}
L&&(L.start?V(L.start):C.error("froglet: the logic exports no start"));
export default W;
