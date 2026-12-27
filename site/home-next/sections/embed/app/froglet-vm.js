
const $E=(c,m)=>{const e=new Error(c+": "+m);e.code=c;throw e};
class $F{constructor(f){this.f=f}}
const $tn=v=>v===null?"Null":typeof v=="boolean"?"Bool":typeof v=="string"?"String":typeof v=="number"||typeof v=="bigint"?"Int":typeof v=="function"?"Function":v instanceof $F?"Float":Array.isArray(v)?"List":v instanceof Map?"Map":v.c!==undefined&&v.c.a!==undefined?v.c.n:v.d?v.d.n:typeof Node!="undefined"&&v instanceof Node?"Element":v.j!==undefined?"Json":"Any";
const $B=r=>r< -9223372036854775808n||r>9223372036854775807n?$E("FLET2003","Integer arithmetic overflow."):r>=-9007199254740991n&&r<=9007199254740991n?Number(r):r;
const $a=(a,b)=>{if(typeof a=="number"&&typeof b=="number"){const r=a+b;if(r>=-9007199254740991&&r<=9007199254740991)return r}return $B(BigInt(a)+BigInt(b))};
const $s=(a,b)=>{if(typeof a=="number"&&typeof b=="number"){const r=a-b;if(r>=-9007199254740991&&r<=9007199254740991)return r}return $B(BigInt(a)-BigInt(b))};
const $m=(a,b)=>{if(typeof a=="number"&&typeof b=="number"){const r=a*b;if(r>=-9007199254740991&&r<=9007199254740991)return r+0}return $B(BigInt(a)*BigInt(b))};
const $d=(a,b)=>{if(b==0)$E("FLET2002","Division by zero.");return typeof a=="number"&&typeof b=="number"?Math.trunc(a/b)+0:$B(BigInt(a)/BigInt(b))};
const $r=(a,b)=>{if(b==0)$E("FLET2002","Division by zero.");if(typeof a=="number"&&typeof b=="number")return a%b+0;if(a==-9223372036854775808n&&b==-1)$E("FLET2003","Integer arithmetic overflow.");return $B(BigInt(a)%BigInt(b))};
const $n=a=>typeof a=="number"?0-a:$B(-BigInt(a));
const $I=v=>typeof v=="number"||typeof v=="bigint";
const $fn=v=>v instanceof $F?v.f:typeof v=="number"?v:typeof v=="bigint"?Number(v):undefined;
const $fb=f=>new $F(f);
const $fu=v=>{const x=$fn(v);return x===undefined?$E("FLET2005",`Expected a value of type 'Float', found '${$tn(v)}'.`):x};
const $fF=v=>{const x=$fn(v);return x===undefined?$E("FLET3002",`Float expects a number, but received '${$tn(v)}'.`):x};
const $fi=v=>typeof v=="bigint"?Number(v):v;
const $fd=(a,b)=>b==0?$E("FLET2002","Division by zero."):a/b;
const $fr=(a,b)=>b==0?$E("FLET2002","Division by zero."):a%b;
const $fq=(a,b)=>{const x=$fn(a),y=$fn(b);return x!==undefined&&y!==undefined&&(x==y||Number.isNaN(x)&&Number.isNaN(y))};
const $fs=f=>{if(Number.isNaN(f))return"NaN";if(f===Infinity)return"Infinity";if(f===-Infinity)return"-Infinity";if(f===0)return 1/f<0?"-0":"0";const g=f<0?"-":"",a=Math.abs(f);
const x=a.toExponential(),p=x.indexOf("e"),d=x.slice(0,p).replace(".",""),e=+x.slice(p+1),s=e+1;
return g+(s>17||s<-3?d[0]+(d.length>1?"."+d.slice(1):"")+"E"+(e<0?"-":"+")+String(Math.abs(e)).padStart(2,"0"):s<=0?"0."+"0".repeat(-s)+d:s>=d.length?d+"0".repeat(s-d.length):d.slice(0,s)+"."+d.slice(s))};
const $fI=v=>{if(typeof v=="bigint")return v;const x=$fn(v);if(x===undefined)$E("FLET3002",`Int expects a number, but received '${$tn(v)}'.`);if(!(x>=-9223372036854775808&&x<9223372036854775808))$E("FLET2009",Number.isNaN(x)||x===Infinity||x===-Infinity?`Cannot convert ${$fs(x)} to Int.`:`Cannot convert ${$fs(x)} to Int: it is outside the Int range -9223372036854775808..9223372036854775807.`);const t=Math.trunc(x);return Number.isSafeInteger(t)?t+0:$B(BigInt(t))};
const $fc=(v,a,b)=>Number.isNaN(a)||Number.isNaN(b)||a>b?$E("FLET3002",`clamp requires minimum <= maximum, neither of them NaN, but received ${$fs(a)} and ${$fs(b)}.`):Math.min(Math.max(v,a),b);
const $rn=x=>x<0?-Math.round(-x):Math.round(x);
const $pw=(x,y)=>x===1||x===-1&&(y===Infinity||y===-Infinity)?1:Math.pow(x,y);
const $tf=(x,d)=>{if(typeof d!="number"||d<0||d>20)$E("FLET3002","toFixed expects a number of digits from 0 to 20.");if(Number.isNaN(x))return"NaN";if(x===Infinity)return"Infinity";if(x===-Infinity)return"-Infinity";if(Math.abs(x)<1e21)return x.toFixed(d);return BigInt(x).toString()+(d?"."+"0".repeat(d):"")};
const $X=(o,a,b)=>{if(o=="+"&&typeof a=="string"&&typeof b=="string")return a+b;if(a instanceof $F||b instanceof $F){const x=$fn(a),y=$fn(b);if(x===undefined||y===undefined)$E("FLET2001",`Operator '${o}' requires numeric operands, found ${$tn(a)} and ${$tn(b)}.`);return new $F(o=="+"?x+y:o=="-"?x-y:o=="*"?x*y:o=="/"?$fd(x,y):$fr(x,y))}if(!$I(a)||!$I(b))$E("FLET2001",`Operator '${o}' requires numeric operands, found ${$tn(a)} and ${$tn(b)}.`);return o=="+"?$a(a,b):o=="-"?$s(a,b):o=="*"?$m(a,b):o=="/"?$d(a,b):$r(a,b)};
const $C=(o,a,b)=>{if(a instanceof $F||b instanceof $F){const x=$fn(a),y=$fn(b);if(x!==undefined&&y!==undefined)return o=="<"?x<y:o=="<="?x<=y:o==">"?x>y:x>=y}if(!$I(a)||!$I(b))$E("FLET2001",`Operator '${o}' requires numeric operands, found ${$tn(a)} and ${$tn(b)}.`);return o=="<"?a<b:o=="<="?a<=b:o==">"?a>b:a>=b};
const $N0=a=>$I(a)?$n(a):a instanceof $F?new $F(-a.f):$E("FLET2001",`Unary '-' requires a number, found ${$tn(a)}.`);
const $t=v=>v!==null&&v!==false&&v!==0&&v!==""&&!(Array.isArray(v)?!v.length:v instanceof Map?!v.size:v instanceof $F&&v.f===0);
const $q=(a,b)=>{if(a===b)return true;if(a instanceof $F||b instanceof $F)return $fq(a,b);if(a===null||b===null||typeof a!="object"||typeof b!="object"||!a.d||a.d!==b.d||a.k!==b.k)return false;for(let i=0;i<a.v.length;i++)if(!$q(a.v[i],b.v[i]))return false;return true};
const $S=v=>v===null?"null":typeof v=="string"?v:typeof v!="object"?String(v):v instanceof $F?$fs(v.f):Array.isArray(v)?"["+v.map($S).join(", ")+"]":v instanceof Map?"{"+[...v].map(([k,x])=>$S(k)+": "+$S(x)).join(", ")+"}":v.e===1?"Error("+v.c+"): "+v.m:v.c!==undefined&&v.c.a!==undefined?v.c.n+"#"+v.i:v.k===undefined?v.d.n+"("+v.v.map($S).join(", ")+")":v.v.length?v.d.k[v.k]+"("+v.v.map($S).join(", ")+")":v.d.k[v.k];
const $P=(...a)=>{console.log(a.map($S).join(" "));return null};
const $L=v=>typeof v=="string"?v.length:Array.isArray(v)?v.length:v instanceof Map?v.size:$E("FLET2001",`len expects a String or a collection, found ${$tn(v)}.`);
const $ck=(v,p,c,n)=>p(v)?v:$E(c,`Expected a value of type '${n}', found '${$tn(v)}'.`);
const $V=c=>{c.v=(c.v|0)+1};
const $K=k=>k!==null&&typeof k=="object"?$E("FLETJS005","A Float, a record, an enum value or a collection as a Map key is not in the web build yet."):k;
const $ix=(n,i)=>{if(typeof i=="number"){if(i<0)i+=n;if(i>=0&&i<n)return i}return -1};
const $M=e=>{const m=new Map;for(const[k,x]of e)m.set($K(k),x);return m};
const $gi=(c,i)=>{if(Array.isArray(c)){const j=$ix(c.length,i);return j<0?$E("FLET2501","List index must be an Int within bounds."):c[j]}if(c instanceof Map)return c.has($K(i))?c.get(i):$E("FLET2502",`Map key '${i}' was not found.`);$E("FLET2503",`Type '${$tn(c)}' does not support indexing.`)};
const $si=(c,i,x)=>{if(Array.isArray(c)){const j=$ix(c.length,i);if(j<0)$E("FLET2501","List index must be an Int within bounds.");c[j]=x}else if(c instanceof Map)c.set($K(i),x);else $E("FLET2503",`Type '${$tn(c)}' does not support indexed assignment.`);$V(c);return x};
const $xr=(c,i)=>Array.isArray(c)||c instanceof Map?{g:()=>$gi(c,i),s:x=>$si(c,i,x)}:$E("FLET2503",`Type '${$tn(c)}' does not support indexed assignment.`);
const $la=(c,x)=>{c.push(x);$V(c);return null};
const $lr=(c,i)=>{const j=$ix(c.length,i);if(j<0)$E("FLET3002","removeAt index must be within the List bounds.");$V(c);return c.splice(j,1)[0]};
const $lc=(c,x)=>c.some(y=>$q(y,x));
const $lx=(c,x)=>c.findIndex(y=>$q(y,x));
const $lk=c=>{c.length=0;$V(c);return null};
const $lt=(c,n)=>{if(typeof n!="number"||n<0||!Number.isInteger(n))$E("FLET3002","truncate expects a length from 0 to 2147483591.");if(n<c.length){c.length=n;$V(c)}return null};
const $lp=c=>c.length?($V(c),c.pop()):$E("FLET2507","pop() requires a non-empty List.");
const $lo=(c,f)=>{const n=c.length,F=v=>v instanceof $F?v.f:v,fam=v=>typeof v=="string"?2:typeof v=="number"||typeof v=="bigint"?1:v instanceof $F&&v.f===v.f?1:0;let cmp;
if(f===undefined){for(const v of c)if(!fam(v)||fam(v)!==fam(c[0]))$E("FLET2508",`sort() orders numbers or Strings, one kind per List, and cannot order '${$tn(v)}' here; give sort a comparator.`);cmp=(a,b)=>{a=F(a);b=F(b);return a<b?-1:a>b?1:0}}
else{if(typeof f!="function")$E("FLET2028",`sort expects a function fun(a, b): Int as its comparator, but received '${$tn(f)}'.`);$cv(f,2);const v0=c.v;cmp=(a,b)=>{const r=f(a,b);if(c.v!==v0)$E("FLET2504","The List changed while sort was ordering it.");if(typeof r!="number"&&typeof r!="bigint")$E("FLET3002",`A sort comparator returns an Int, but this one returned '${$tn(r)}'.`);return r<0?-1:r>0?1:0}}
let s=c.slice(),t=new Array(n);for(let w=1;w<n;w*=2){for(let lo=0;lo<n;lo+=2*w){const m=Math.min(lo+w,n),hi=Math.min(lo+2*w,n);let i=lo,j=m,k=lo;while(i<m&&j<hi)t[k++]=cmp(s[i],s[j])<=0?s[i++]:s[j++];while(i<m)t[k++]=s[i++];while(j<hi)t[k++]=s[j++]}[s,t]=[t,s]}
for(let i=0;i<n;i++)c[i]=s[i];$V(c);return null};
const $ll=c=>c.length?c[c.length-1]:$E("FLET2507","last requires a non-empty List.");
const $nw=(()=>{let o;return()=>{const t=globalThis.performance?performance.now():Date.now();if(o===undefined)o=t;return(t-o)/1000}})();
const $mh=(c,k)=>c.has($K(k));
const $mg=(c,k,f=null)=>c.has($K(k))?c.get(k):f;
const $ms=(c,k,x)=>{c.set($K(k),x);$V(c);return x};
const $mr=(c,k)=>{const r=c.delete($K(k));if(r)$V(c);return r};
const $mk=c=>{c.clear();$V(c);return null};
const $sa=(v,m)=>typeof v=="string"?v:$E("FLET3002",m);
const $sr=(s,a,b)=>typeof a!="string"||typeof b!="string"||!a.length?$E("FLET3002","replace expects two Strings and a non-empty search value."):s.split(a).join(b);
const $ss=(s,a,n)=>{if(typeof a!="number"||a<0||a>s.length)$E("FLET3002","substring start must be within the String bounds.");if(n===undefined)return s.slice(a);if(typeof n!="number"||n<0||n>s.length-a)$E("FLET3002","substring length must remain within the String bounds.");return s.substr(a,n)};
const $st=s=>{const w=c=>c>8&&c<14||c==32||c==133||c==160||c==5760||c>8191&&c<8203||c==8232||c==8233||c==8239||c==8287||c==12288;let a=0,b=s.length;while(a<b&&w(s.charCodeAt(a)))a++;while(b>a&&w(s.charCodeAt(b-1)))b--;return s.slice(a,b)};
const $su=s=>s.replace(/[a-z]+|[^\0-\x7f]/g,c=>{const u=c.toUpperCase();return u.length==c.length?u:c});
const $sl=s=>s.replace(/[A-Z]+|[^\0-\x7f]/g,c=>{const u=c.toLowerCase();return u.length==c.length?u:c});
const $iv=c=>Array.isArray(c)||c instanceof Map?c.v|0:$E("FLET2503",`Type '${$tn(c)}' is not iterable.`);
const $ic=(c,v)=>(c.v|0)!==v?$E("FLET2504","A collection cannot be modified while it is being iterated."):Array.isArray(c)?c.length:c.size;
const $ii=(c,i,v)=>{$ic(c,v);if(Array.isArray(c))return c[i];if(c.kv!==(c.v|0)||!c.ks){c.ks=[...c.keys()];c.kv=c.v|0}return c.ks[i]};
const $iw=(c,i,v)=>c instanceof Map?c.get($ii(c,i,v)):$E("FLET2503",`Type '${$tn(c)}' has no values to iterate: for (key, value in …) takes a Map.`);
const $rs=s=>s==0?$E("FLET2505","A range step cannot be zero."):s;
const $rg=(a,b,s=1)=>{$rs(s);const l=[];if(s>0)for(let i=a;i<b;i+=s)l.push(i);else for(let i=a;i>b;i+=s)l.push(i);return l};
class $R{constructor(d,v){this.d=d;this.v=v}}
class $O{constructor(c){this.c=c;this.f=c.f();this.i=$O.n=($O.n||0)+1}}
const $sv=x=>{if(!(x instanceof $O)||!x.c.s)return x;const o=Object.create($O.prototype);o.c=x.c;o.f=x.f.map($sv);o.i=$O.n=($O.n||0)+1;return o};
const $ls=(l,a,b,s)=>{if(!Array.isArray(l))$E("FLET2503",`Type '${$tn(l)}' does not support slicing.`);for(const x of[a,b,s])if(x!==null&&typeof x!="number"&&typeof x!="bigint")$E("FLET2501","List slice bounds must be Int values.");s=s===null?1:Number(s);if(s===0)$E("FLET2506","A List slice step cannot be zero.");const n=l.length,f=s>0,N=(v,lo,hi,d)=>{if(v===null)return d;v=Number(v);if(v<0)v+=n;return Math.min(Math.max(v,lo),hi)},a0=f?N(a,0,n,0):N(a,-1,n-1,n-1),b0=f?N(b,0,n,n):N(b,-1,n-1,-1),r=[];if(f)for(let i=a0;i<b0;i+=s)r.push(l[i]);else for(let i=a0;i>b0;i+=s)r.push(l[i]);return r};
const $or=(o,i)=>({g:()=>o.f[i],s:x=>o.f[i]=x});
const $mc=(r,n,...a)=>{if(r===null||typeof r!="object"||r.c===undefined)$E("FLET2404","Method calls on Froglet objects require an object receiver.");const m=r.c.m[n];if(m===undefined)$E("FLET2404",`Class '${r.c.n}' has no method '${n}'.`);return m(r,...a)};
const $ru=(r,i,x)=>{const v=r.v.slice();v[i]=x;return new $R(r.d,v)};
class $N{constructor(d,k,v){this.d=d;this.k=k;this.v=v}}
const $ne=(d,k)=>(d.c||(d.c=[]))[k]||(d.c[k]=new $N(d,k,[]));
const $np=(x,i)=>x instanceof Object&&x.k!==undefined&&i<x.v.length?x.v[i]:$E("FLET2001","Enum payload access does not match the selected variant.");
const $mn=(a,b)=>a instanceof $F||b instanceof $F?($fn(a)===undefined||$fn(b)===undefined?$E("FLET2001",`min expects numbers, found ${$tn(a)} and ${$tn(b)}.`):new $F(Math.min($fn(a),$fn(b)))):$I(a)&&$I(b)?(b<a?b:a):$E("FLET2001",`min expects numbers, found ${$tn(a)} and ${$tn(b)}.`);
const $mx=(a,b)=>a instanceof $F||b instanceof $F?($fn(a)===undefined||$fn(b)===undefined?$E("FLET2001",`max expects numbers, found ${$tn(a)} and ${$tn(b)}.`):new $F(Math.max($fn(a),$fn(b)))):$I(a)&&$I(b)?(b>a?b:a):$E("FLET2001",`max expects numbers, found ${$tn(a)} and ${$tn(b)}.`);
const $cl=(v,a,b)=>a>b?$E("FLET3002","clamp bounds are out of order."):v<a?a:v>b?b:v;
const $er=(c,m)=>({c,m,e:1});
const $th=v=>v!==null&&typeof v=="object"&&v.e===1?$E(v.c,v.m):$E("FLET2005","Only an Error can be thrown.");
const $as=(c,m)=>c===true?null:$E("FLET2011",m===undefined?"Assertion failed":m);
const $pf=()=>typeof matchMedia=="function"&&matchMedia("(hover: none) and (pointer: coarse)").matches?Math.min(screen.width,screen.height)>=600?"tablet":"mobile":"desktop";
const $tr=(()=>{
const P=()=>{try{const p=globalThis.performance;return p&&typeof p.mark=="function"?p:null}catch(x){return null}};
return{
mark(n,d){const p=P();if(p)try{p.mark(n,{detail:d===undefined?"":d})}catch(x){}return null},
measure(n,f){const b=$cv(f,0),p=P();let t=0;if(p)try{t=typeof p.now=="function"?p.now():0;p.mark(n)}catch(x){}
try{b()}finally{if(p&&typeof p.measure=="function")try{p.measure(n,{start:t,end:typeof p.now=="function"?p.now():t})}catch(x){}}return null},
plot(n,v){const p=P();if(p)try{p.mark(n,{detail:v instanceof $F?v.f:typeof v=="bigint"?Number(v):v})}catch(x){}return null},
frame(n){const p=P();if(p)try{p.mark(n===undefined||n===""?"frame":n)}catch(x){}return null},
report(r){return false}}})();
const $cv=(f,n)=>typeof f!="function"?$E("FLET2028","The called value is not a function belonging to this runtime."):f.length!==n?$E("FLET2029",`Function expects ${f.length} argument(s), but received ${n}.`):f;
const $nn=v=>v===null||v===undefined?$E("FLET3304","The receiver of a page call is null (an element that was not found?)."):v;
const $fl=(()=>{
const W=new WeakMap,T=new Set,MT=4096,F=[],K=new WeakMap;let KN=0;
const BT=/^(script|iframe|frame|frameset|object|embed|applet|portal|fencedframe|base|meta|link|noscript|style|title|set|animate|animatemotion|animatetransform|discard|handler|listener)$/i,BS="script,iframe,frame,frameset,object,embed,applet,portal,fencedframe,base,meta,link,noscript,style,title,set,animate,animatemotion,animatetransform,discard,handler,listener";
const BP=/^(script|style|iframe|frame|frameset|object|embed|applet|noscript|title)$/i;
const NAME=/^[A-Za-z_:][-A-Za-z0-9_:.]{0,255}$/,URLA=/^(href|src|srcset|imagesrcset|action|formaction|poster|data|background|cite|ping|codebase|manifest|longdesc|lowsrc|dynsrc|archive|classid|icon|profile|usemap)$/i,CP=/^(--[-A-Za-z0-9_]+|-?[A-Za-z][-A-Za-z0-9]*)$/;
const RAW=/^data:image\/(png|jpeg|gif|webp|bmp|avif|x-icon|vnd\.microsoft\.icon)[;,]/;
const refuse=m=>$E("FLET3305",m);
const report=x=>console.error(x&&x.code?x.message:String(x));
const run=(f,a)=>{try{f(...a.slice(0,f.length))}catch(x){report(x)}};
const wrap=f=>{if(typeof f!="function")$E("FLET2028","A listener must be a function.");let w=W.get(f);if(!w){w=e=>run(f,[e]);W.set(f,w)}return w};
const url=(n,v)=>{const u=v.replace(/[\0-\x20\x7f]+/g,"").toLowerCase();const each=/srcset$/i.test(n)?u.split(","):[u];for(const c of each){if(/^(javascript|vbscript):/.test(c)||/^data:/.test(c)&&!RAW.test(c))refuse(`The URL of ${n} is refused (script and non-raster data: URLs).`)}};
const css=v=>{if(/(javascript|vbscript):|expression\s*\(|-moz-binding|behavior\s*:/i.test(v))refuse("A style with a script URL or a CSS expression is refused.")};
const attr=(n,v)=>{if(typeof n!="string"||!NAME.test(n))refuse(`'${n}' is not an attribute name.`);if(/^on/i.test(n)||/^srcdoc$/i.test(n)||/^formaction$/i.test(n)&&/^\s*(javascript|vbscript):/i.test(v))refuse(`The attribute ${n} is refused (event handler attributes and srcdoc).`);if(URLA.test(n.replace(/^.*:/,"")))url(n,v);if(/^style$/i.test(n))css(v)};
const node=n=>{if(!(n instanceof Node))$E("FLET2005","Expected a value of type 'Element'.");if(BT.test(n.nodeName)||n.querySelector&&n.querySelector(BS))refuse(`A ${n.nodeName.toLowerCase()} element cannot be put in the page.`);return n};
const parent=p=>{if(p===null||p===undefined)$E("FLET3304","The element has no parent.");if(BP.test(p.nodeName))refuse(`A ${p.nodeName.toLowerCase()} element cannot take children.`);return p};
const ms=v=>Math.max(0,Math.min(2147483647,Number(v)));
const dn=n=>{if(typeof n!="string"||/-[a-z]/.test(n))refuse(`'${n}' is not a dataset name (a hyphen before a lower-case letter).`);return "data-"+n.replace(/[A-Z]/g,c=>"-"+c.toLowerCase())};
const own=e=>{if(e.ownerDocument&&e===e.ownerDocument.documentElement)refuse("The document's own elements stay where they are.");return e};
const fl={
on(t,y,f){t.addEventListener(y,wrap(f));return null},
off(t,y,f){const w=typeof f=="function"&&W.get(f);if(w)t.removeEventListener(y,w);return null},
timer(f,d,r){if(typeof f!="function")$E("FLET2028","A timer's callback must be a function.");if(T.size>=MT)$E("FLET3306",`More than ${MT} timers at once.`);let id;const go=()=>{if(!r)T.delete(id);run(f,[])};id=r?setInterval(go,ms(d)):setTimeout(go,ms(d));T.add(id);return id},
clear(id){if(T.delete(Number(id))){clearTimeout(Number(id));clearInterval(Number(id))}return null},
send(c,p){const h=globalThis.froglet;if(h&&typeof h.send=="function")h.send(String(c),String(p));return null},
onMessage(f){if(typeof f!="function")$E("FLET2028","A message listener must be a function.");F.push(f);return null},
message(c,p){for(const f of F.slice())run(f,[c,p]);return null},
create(d,t){if(typeof t!="string"||!/^[A-Za-z][A-Za-z0-9-]*$/.test(t))refuse(`'${t}' is not an element name.`);if(BT.test(t))refuse(`A ${t.toLowerCase()} element cannot be created.`);return d.createElement(t)},
text(e,v){own(e);if(BP.test(e.nodeName))refuse(`The text of a ${e.nodeName.toLowerCase()} element cannot be set.`);const c=e.childNodes;if(!(c&&c.length===1&&c[0].nodeType===3&&c[0].data===v))e.textContent=v;return v},
empty(e){own(e).replaceChildren();return null},
setAttribute(e,n,v){attr(n,v);if(!e.getAttribute||e.getAttribute(n)!==v)e.setAttribute(n,v);return null},
toggleAttribute(e,n,f){attr(n,"");return f===undefined?e.toggleAttribute(n):e.toggleAttribute(n,f)},
append(p,n){parent(p).append(typeof n=="string"?n:node(n));return null},
appendChild(p,n){parent(p).appendChild(node(n));return n},
prepend(p,n){parent(p).prepend(typeof n=="string"?n:node(n));return null},
tdata(t,v){const p=t.parentNode;if(p&&BP.test(p.nodeName))refuse(`The text of a ${p.nodeName.toLowerCase()} element cannot be set.`);t.data=v;return v},
dget(e,n){return e.getAttribute(dn(n))},
dset(e,n,v){const a=dn(n);attr(a,v);e.setAttribute(a,v);return null},
ddel(e,n){e.removeAttribute(dn(n));return null},
dhas(e,n){return e.hasAttribute(dn(n))},
key(e){if(!(e instanceof Node))$E("FLET2005","Expected a value of type 'Element'.");let k=K.get(e);if(k===undefined){k=String(++KN);K.set(e,k)}return k},
insertBefore(p,n,c){parent(p).insertBefore(node(n),c);return n},
replaceWith(e,n){parent(e.parentNode);e.replaceWith(node(n));return null},
before(e,n){parent(e.parentNode).insertBefore(node(n),e);return null},
after(e,n){parent(e.parentNode).insertBefore(node(n),e.nextSibling);return null},
content(e){return e instanceof HTMLTemplateElement?e.content:$E("FLET3304","content is a template element's.")},
value(e){const v=e.value;return typeof v=="string"?v:e.getAttribute("value")??""},
setValue(e,v){if("value" in e)e.value=v;else e.setAttribute("value",v);return v},
flag(e,n,b){e.toggleAttribute(n,b===true);return b},
focus(e){if(typeof e.focus=="function")e.focus();return null},
blur(e){if(typeof e.blur=="function")e.blur();return null},
element(t){return t instanceof Element?t:t instanceof Node&&t.parentElement?t.parentElement:null},
active(d){const a=d.activeElement;return a&&a!==d.body?a:null},
closest(e,s){return e.closest?e.closest(s):null},
matches(e,s){return e.matches?e.matches(s):false},
setStyle(s,p,v){if(typeof p!="string"||!CP.test(p)||p.length>256)refuse(`'${p}' is not a CSS property.`);css(String(v));if(!s.getPropertyValue||s.getPropertyValue(p)!==String(v)||s.getPropertyPriority(p)!=="")s.setProperty(p,v);return null},
log(v){console.log(v instanceof Node||v instanceof Event?v:$S(v));return null},
error(v){console.error(v instanceof Node||v instanceof Event?v:$S(v));return null}
};
return fl})();
const $fg=(()=>{
const look=(v,p)=>{for(const k of p.split(".")){if(!(v instanceof Map)||!v.has(k))return null;v=v.get(k)}return v};
const show=v=>v===null?"":typeof v=="string"?v:typeof v=="boolean"?String(v):v instanceof $Jn?v.t:$J.w(v);
const on=v=>v!==null&&v!==false;
const one=(e,v)=>{for(const n of e.getAttributeNames().sort()){const p=e.getAttribute(n);if(p===null)continue;
if(n==="data-text"){const s=show(look(v,p));if(e.textContent!==s)$fl.text(e,s)}
else if(n==="data-show"){const h=!on(look(v,p));if(e.hasAttribute("hidden")!==h)e.toggleAttribute("hidden",h)}
else if(n.startsWith("data-attr-")&&n.length>10){const a=n.slice(10),x=look(v,p);if(!on(x)){if(e.hasAttribute(a))e.removeAttribute(a)}else{const s=x===true?"":show(x);if(e.getAttribute(a)!==s)$fl.setAttribute(e,a,s)}}
else if(n.startsWith("data-class-")&&n.length>11){const c=n.slice(11),w=on(look(v,p));if(e.classList.contains(c)!==w)e.classList.toggle(c,w)}}};
const walk=(e,v)=>{one(e,v);for(const c of [...e.children])if(!c.hasAttribute("data-key"))walk(c,v)};
return(e,s)=>{let v;try{v=$fj.parse(s).j}catch(x){$E("FLET3305","dom.bind was given a value that is not JSON.")}walk(e,v);return null}})();
class $J{constructor(v){this.j=v}toString(){return $J.w(this.j)}static w(v){return v===null?"null":typeof v=="boolean"?String(v):typeof v=="string"?JSON.stringify(v):v instanceof $Jn?v.t:Array.isArray(v)?"["+v.map($J.w).join(",")+"]":"{"+[...v].map(([k,x])=>JSON.stringify(k)+":"+$J.w(x)).join(",")+"}"}}
class $Jn{constructor(t){this.t=t}}
const $fj=(()=>{
const MB=33554432,MD=256,MV=1000000;
const bad=(m,i)=>$E("FLET3303",`Not JSON: ${m} at ${i}.`);
const parse=s=>{
if(typeof s!="string")$E("FLET2005","parse expects a String.");
if(s.length>MB/3&&new TextEncoder().encode(s).length>MB)$E("FLET3303",`The JSON text is longer than ${MB} bytes.`);
let i=0,n=0;const ws=()=>{for(;;){const c=s.charCodeAt(i);if(c===32||c===9||c===10||c===13)i++;else return}};
const str=()=>{i++;let o="";for(;;){if(i>=s.length)bad("an unterminated string",i);const c=s.charCodeAt(i);if(c===34){i++;return o}if(c<32)bad("a control character in a string",i);if(c!==92){const j=i;while(i<s.length){const d=s.charCodeAt(i);if(d===34||d===92||d<32)break;i++}o+=s.slice(j,i);continue}const e=s[i+1];i+=2;switch(e){case'"':o+='"';break;case"\\":o+="\\";break;case"/":o+="/";break;case"b":o+="\b";break;case"f":o+="\f";break;case"n":o+="\n";break;case"r":o+="\r";break;case"t":o+="\t";break;case"u":{const h=s.slice(i,i+4);if(!/^[0-9a-fA-F]{4}$/.test(h))bad("a bad \\u escape",i);i+=4;let u=Number.parseInt(h,16);if(u>=0xd800&&u<=0xdbff){const l=s.slice(i,i+6);if(/^\\u[dD][c-fC-F][0-9a-fA-F]{2}$/.test(l)){i+=6;o+=String.fromCharCode(u,Number.parseInt(l.slice(2),16));break}u=0xfffd}else if(u>=0xdc00&&u<=0xdfff)u=0xfffd;o+=String.fromCharCode(u);break}default:bad("a bad escape",i-1)}}};
const val=d=>{if(d>MD)$E("FLET3303",`The JSON text is nested deeper than ${MD} levels.`);if(++n>MV)$E("FLET3303",`The JSON text holds more than ${MV} values.`);ws();const c=s[i];
if(c==="{"){i++;const m=new Map;ws();if(s[i]==="}"){i++;return m}for(;;){ws();if(s[i]!=='"')bad("a name expected",i);const k=str();ws();if(s[i]!==":")bad("':' expected",i);i++;m.set(k,val(d+1));ws();if(s[i]===","){i++;continue}if(s[i]==="}"){i++;return m}bad("',' or '}' expected",i)}}
if(c==="["){i++;const a=[];ws();if(s[i]==="]"){i++;return a}for(;;){a.push(val(d+1));ws();if(s[i]===","){i++;continue}if(s[i]==="]"){i++;return a}bad("',' or ']' expected",i)}}
if(c==='"')return str();
if(s.startsWith("true",i)){i+=4;return true}if(s.startsWith("false",i)){i+=5;return false}if(s.startsWith("null",i)){i+=4;return null}
const r=/-?(0|[1-9][0-9]*)(\.[0-9]+)?([eE][-+]?[0-9]+)?/y;r.lastIndex=i;const x=r.exec(s);if(!x||!x[0].length||x[0]==="-")bad("a value expected",i);i=r.lastIndex;return new $Jn(x[0])};
const v=val(1);ws();if(i!==s.length)bad("text after the value",i);return new $J(v)};
const obj=v=>v instanceof Map,J=v=>new $J(v);
const int=t=>{if(/^-?[0-9]+$/.test(t)){const b=BigInt(t);return b< -9223372036854775808n||b>9223372036854775807n?0:$B(b)}const f=Math.trunc(Number(t));return Number.isFinite(f)&&Math.abs(f)<9223372036854775808?(Number.isSafeInteger(f)?f+0:$B(BigInt(f))):0};
return{parse,tryParse:s=>{try{return parse(s)}catch(x){if(x&&x.code==="FLET3303")return null;throw x}},
get(j,k){return obj(j.j)&&j.j.has(k)?J(j.j.get(k)):null},
at(j,x){x=Number(x);return Array.isArray(j.j)&&x>=0&&x<j.j.length?J(j.j[x]):null},
has(j,k){return obj(j.j)&&j.j.has(k)},
keys(j){return obj(j.j)?[...j.j.keys()]:[]},
items(j){return Array.isArray(j.j)?j.j.map(J):[]},
length(j){const v=j.j;return Array.isArray(v)?v.length:obj(v)?v.size:typeof v=="string"?v.length:0},
text(j){const v=j.j;return typeof v=="string"?v:v===null?"null":typeof v=="boolean"?String(v):v instanceof $Jn?v.t:""},
int(j){return j.j instanceof $Jn?int(j.j.t):0},
float(j){return new $F(j.j instanceof $Jn?Number(j.j.t):0)},
bool(j){return j.j===true},
kind(j){const v=j.j;return v===null?0:typeof v=="boolean"?1:v instanceof $Jn?2:typeof v=="string"?3:Array.isArray(v)?4:5}}})();

class $Thr{constructor(v){this.v=v}}

const OPS=["LoadConstant","LoadGlobal","StoreGlobal","LoadLocal","StoreLocal","CreateLocalReference","CreateGlobalReference",
"CreateObjectFieldReference","CreateNativePropertyReference","CreateIndexReference","LoadReference","StoreReference",
"StoreReferenceDiscard","CheckType","TypeIs","CopyValue","Duplicate","Add","Subtract","Multiply","Divide","Remainder",
"Negate","Not","Equal","NotEqual","Less","LessOrEqual","Greater","GreaterOrEqual","ToBoolean","Jump","JumpIfFalse",
"CallFlet","CallObjectMethod","CallNative","CreateObject","CreateError","GetObjectField","SetObjectField",
"InitializeObjectField","CreateList","CreateMap","GetIndex","SetIndex","SliceList","GetIterationVersion",
"GetIterationCount","GetIterationItem","CheckRangeStep","EnterTry","LeaveTry","LeaveCatch","Throw","GetNativeProperty",
"CallNativeMethod","Return","Pop","Halt","AppendChildren","MakeClosure","LoadUpvalue","StoreUpvalue",
"CreateUpvalueReference","CallValue","FreshLocalCell","FreshGlobalCell","MakeEnum","IsEnumVariant","GetEnumPayload",
"MakeRecord","CopyRecord","GetRecordField","UpdateRecordField","CallExtern","CreateCollection","CreateFuture",
"CompleteFuture","CompletedFuture","FutureThen","CastType","GetIterationValue"];

const $te=x=>x instanceof $Thr?x.v:x&&typeof x.code=="string"?$er(x.code,String(x.message).startsWith(x.code+": ")?String(x.message).slice(x.code.length+2):String(x.message)):$er("FLET3000",String(x&&x.message||x));
const $msg=v=>v&&v.e===1?v.c+": "+v.m:v instanceof $O?$S(v):String(v);

const DOMT={Element:()=>typeof Element!="undefined"?Element:null,Node:()=>typeof Node!="undefined"?Node:null,
Text:()=>typeof Text!="undefined"?Text:null,DocumentFragment:()=>typeof DocumentFragment!="undefined"?DocumentFragment:null,
Event:()=>typeof Event!="undefined"?Event:null,Document:()=>typeof Document!="undefined"?Document:null};

const $is=(v,t)=>{
if(t.endsWith("?"))return v===null||$is(v,t.slice(0,-1));
if(t=="Any")return true;
if(t=="Null"||t=="Void")return v===null;
if(v===null)return t.startsWith("fun(")?false:!(t=="Int"||t=="Float"||t=="Number"||t=="String"||t=="Bool"||t.startsWith("List")||t.startsWith("Map")||t=="Element"||t=="Node"||t=="Text"||t=="Error");
switch(t){case"Int":return $I(v);case"Float":case"Number":return $I(v)||v instanceof $F;case"String":case"Style":case"__ui.Style":return typeof v=="string";
case"Bool":return typeof v=="boolean";case"Error":return v.e===1||v instanceof $O&&(v.c.n=="Error"||v.c.a.includes("Error"))}
if(t.startsWith("List<")||t=="List")return Array.isArray(v);
if(t.startsWith("Map<")||t=="Map")return v instanceof Map;
if(t.startsWith("fun(")||t=="Function")return typeof v=="function";
if(DOMT[t]){const k=DOMT[t]();return k?v instanceof k:true}
if(v instanceof $R)return v.d.n==t||!R_NAMES.has(t)&&!E_NAMES.has(t)&&!C_NAMES.has(t);
if(v instanceof $N)return v.d.n==t||!R_NAMES.has(t)&&!E_NAMES.has(t)&&!C_NAMES.has(t);
if(v instanceof $O)return v.c.n==t||v.c.a.includes(t)||!R_NAMES.has(t)&&!E_NAMES.has(t)&&!C_NAMES.has(t);
if(R_NAMES.has(t)||E_NAMES.has(t)||C_NAMES.has(t))return false;
return true};
let R_NAMES=new Set,E_NAMES=new Set,C_NAMES=new Set;
const $fa=(v,t)=>(typeof v=="number"||typeof v=="bigint")&&(t=="Float"||t=="Float?")?new $F(Number(v)):v;
const $kv=c=>c!==null&&typeof c=="object"?("F" in c?new $F(Number(c.F)):"I" in c?BigInt(c.I):null):c;

const $tog=(e,n,f)=>{const r=$fl.toggleAttribute(e,n,f);if(n=="checked"&&"checked" in e&&e.checked!==r)e.checked=r;return r};
const $sat=(e,n,v)=>{$fl.setAttribute(e,n,v);if(n=="value"&&"value" in e&&e.value!==v)e.value=v;return null};
const D="std.dom.";
const $ma=(f,x)=>new $F(f($fu(x)));
const $gv=v=>v instanceof $F?v.f:typeof v=="bigint"?Number(v):Array.isArray(v)?v.map($gv):v instanceof Map?Object.fromEntries([...v].map(([k,x])=>[k,$gv(x)])):v;
const $gr=v=>v===undefined?null:typeof v=="number"&&!Number.isInteger(v)?new $F(v):v;
const $gc=(f,...a)=>{try{f(...a.slice(0,f.length))}catch(x){console.error("froglet: "+$msg($te(x)))}};
const $gf=f=>typeof f=="function"?f:$E("FLET2028","A callback must be a function.");
const $at=v=>v===undefined?v:Number(v);
const $nl=l=>Array.isArray(l)?l.map(x=>typeof x=="number"?x:x instanceof $F?x.f:typeof x=="bigint"||typeof x=="boolean"?Number(x):$E("FLET3002","An array holds numbers.")):l;
const $ga=(t,v)=>{if(typeof v=="number"||typeof v=="bigint"?v<0||v>268435456:!(Array.isArray(v)||ArrayBuffer.isView(v)))$E("FLET3002",`${t.name} takes a length from 0 to 268435456, a List or another array.`);return new t(typeof v=="bigint"?Number(v):$nl(v))};
const $mt=new Float64Array(16);
const $m4=(...l)=>{for(const m of l)if(!(m instanceof Float32Array)||m.length!==16)$E("FLET3002","A matrix is a Float32Array of 16 numbers.")};
const NATIVE={
[D+"document"]:()=>document,[D+"window"]:()=>window,[D+"console"]:()=>console,[D+"history"]:()=>history,[D+"location"]:()=>location,
[D+"setTimeout"]:(f,d)=>$fl.timer(f,d,false),[D+"setInterval"]:(f,d)=>$fl.timer(f,d,true),
[D+"clearTimeout"]:i=>$fl.clear(i),[D+"clearInterval"]:i=>$fl.clear(i),[D+"send"]:(c,p)=>$fl.send(c,p),
[D+"onMessage"]:f=>$fl.onMessage(f),[D+"__nodeKey"]:e=>$fl.key(e),[D+"__bindJson"]:(e,j)=>$fg($nn(e),j),
[D+"$Document.getElementById"]:(d,i)=>$nn(d).getElementById(i),[D+"$Document.querySelector"]:(d,s)=>$nn(d).querySelector(s),
[D+"$Document.querySelectorAll"]:(d,s)=>Array.from($nn(d).querySelectorAll(s)),[D+"$Document.createElement"]:(d,t)=>$fl.create($nn(d),t),
[D+"$Document.createTextNode"]:(d,t)=>$nn(d).createTextNode(t),[D+"$Document.createDocumentFragment"]:d=>$nn(d).createDocumentFragment(),
[D+"$Document.body"]:d=>$nn(d).body,[D+"$Document.documentElement"]:d=>$nn(d).documentElement,[D+"$Document.title"]:d=>$nn(d).title,
[D+"$Document.title="]:(d,v)=>($nn(d).title=v),[D+"$Document.activeElement"]:d=>$fl.active($nn(d)),
[D+"$Element.textContent"]:e=>$nn(e).textContent,[D+"$Element.textContent="]:(e,v)=>$fl.text($nn(e),v),
[D+"$Element.id"]:e=>$nn(e).id,[D+"$Element.id="]:(e,v)=>($nn(e).id=v),[D+"$Element.className"]:e=>$nn(e).className,
[D+"$Element.className="]:(e,v)=>($nn(e).className=v),[D+"$Element.tagName"]:e=>$nn(e).tagName,
[D+"$Element.getAttribute"]:(e,n)=>$nn(e).getAttribute(n),[D+"$Element.setAttribute"]:(e,n,v)=>$sat($nn(e),n,v),
[D+"$Element.removeAttribute"]:(e,n)=>$nn(e).removeAttribute(n),[D+"$Element.hasAttribute"]:(e,n)=>$nn(e).hasAttribute(n),
[D+"$Element.toggleAttribute"]:(e,n,f)=>$tog($nn(e),n,f),[D+"$Element.classList"]:e=>$nn(e).classList,[D+"$Element.style"]:e=>$nn(e).style,
[D+"$Element.append"]:(e,n)=>$fl.append($nn(e),n),[D+"$Element.appendChild"]:(e,n)=>$fl.appendChild($nn(e),n),
[D+"$Element.prepend"]:(e,n)=>$fl.prepend($nn(e),n),[D+"$Element.remove"]:e=>$nn(e).remove(),[D+"$Element.replaceChildren"]:e=>$fl.empty($nn(e)),
[D+"$Element.insertBefore"]:(e,n,c)=>$fl.insertBefore($nn(e),n,c===undefined?null:c),[D+"$Element.replaceWith"]:(e,n)=>$fl.replaceWith($nn(e),n),
[D+"$Element.before"]:(e,n)=>$fl.before($nn(e),n),[D+"$Element.after"]:(e,n)=>$fl.after($nn(e),n),
[D+"$Element.querySelector"]:(e,s)=>$nn(e).querySelector(s),[D+"$Element.querySelectorAll"]:(e,s)=>Array.from($nn(e).querySelectorAll(s)),
[D+"$Element.closest"]:(e,s)=>$fl.closest($nn(e),s),[D+"$Element.matches"]:(e,s)=>$fl.matches($nn(e),s),
[D+"$Element.parentElement"]:e=>$nn(e).parentElement,[D+"$Element.children"]:e=>Array.from($nn(e).children),
[D+"$Element.firstElementChild"]:e=>$nn(e).firstElementChild,[D+"$Element.lastElementChild"]:e=>$nn(e).lastElementChild,
[D+"$Element.nextElementSibling"]:e=>$nn(e).nextElementSibling,[D+"$Element.previousElementSibling"]:e=>$nn(e).previousElementSibling,
[D+"$Element.childElementCount"]:e=>$nn(e).childElementCount,[D+"$Element.cloneNode"]:(e,d)=>$nn(e).cloneNode(d),
[D+"$Element.content"]:e=>$fl.content($nn(e)),[D+"$Element.dataset"]:e=>$nn(e),
[D+"$Element.value"]:e=>$fl.value($nn(e)),[D+"$Element.value="]:(e,v)=>$fl.setValue($nn(e),v),
[D+"$Element.checked"]:e=>$nn(e).checked===true,[D+"$Element.checked="]:(e,v)=>($nn(e).checked=v),
[D+"$Element.disabled"]:e=>$nn(e).hasAttribute("disabled"),[D+"$Element.disabled="]:(e,v)=>$fl.flag($nn(e),"disabled",v),
[D+"$Element.hidden"]:e=>$nn(e).hasAttribute("hidden"),[D+"$Element.hidden="]:(e,v)=>$fl.flag($nn(e),"hidden",v),
[D+"$Element.focus"]:e=>$fl.focus($nn(e)),[D+"$Element.blur"]:e=>$fl.blur($nn(e)),
[D+"$Element.scrollIntoView"]:e=>$nn(e).scrollIntoView({block:"nearest",inline:"nearest"}),
[D+"$Element.scrollTop"]:e=>Math.round($nn(e).scrollTop),[D+"$Element.scrollTop="]:(e,v)=>($nn(e).scrollTop=v),
[D+"$Element.scrollLeft"]:e=>Math.round($nn(e).scrollLeft),[D+"$Element.scrollLeft="]:(e,v)=>($nn(e).scrollLeft=v),
[D+"$Element.clientWidth"]:e=>$nn(e).clientWidth,[D+"$Element.clientHeight"]:e=>$nn(e).clientHeight,
[D+"$Element.offsetLeft"]:e=>Math.round($nn(e).offsetLeft??0),[D+"$Element.offsetTop"]:e=>Math.round($nn(e).offsetTop??0),
[D+"$Element.offsetWidth"]:e=>Math.round($nn(e).offsetWidth??0),[D+"$Element.offsetHeight"]:e=>Math.round($nn(e).offsetHeight??0),
[D+"$Element.getBoundingClientRect"]:e=>$nn(e).getBoundingClientRect(),
[D+"$DOMRect.left"]:r=>Math.round(r.left),[D+"$DOMRect.x"]:r=>Math.round(r.x),[D+"$DOMRect.top"]:r=>Math.round(r.top),
[D+"$DOMRect.y"]:r=>Math.round(r.y),[D+"$DOMRect.width"]:r=>Math.round(r.width),[D+"$DOMRect.height"]:r=>Math.round(r.height),
[D+"$DOMRect.right"]:r=>Math.round(r.right),[D+"$DOMRect.bottom"]:r=>Math.round(r.bottom),
[D+"$DOMTokenList.add"]:(l,t)=>l.add(t),[D+"$DOMTokenList.remove"]:(l,t)=>l.remove(t),
[D+"$DOMTokenList.toggle"]:(l,t,f)=>f===undefined?l.toggle(t):l.toggle(t,f),[D+"$DOMTokenList.contains"]:(l,t)=>l.contains(t),
[D+"$DOMTokenList.replace"]:(l,a,b)=>l.replace(a,b),
[D+"$DOMStringMap.get"]:(e,n)=>$fl.dget(e,n),[D+"$DOMStringMap.set"]:(e,n,v)=>$fl.dset(e,n,v),
[D+"$DOMStringMap.delete"]:(e,n)=>$fl.ddel(e,n),[D+"$DOMStringMap.has"]:(e,n)=>$fl.dhas(e,n),
[D+"$Text.data"]:t=>$nn(t).data,[D+"$Text.data="]:(t,v)=>$fl.tdata($nn(t),v),[D+"$Text.textContent"]:t=>$nn(t).data,
[D+"$Text.textContent="]:(t,v)=>$fl.tdata($nn(t),v),[D+"$Text.remove"]:t=>$nn(t).remove(),[D+"$Text.parentElement"]:t=>$nn(t).parentElement,
[D+"$Node.remove"]:n=>($nn(n).remove&&n.remove(),null),
[D+"$DocumentFragment.textContent"]:f=>$nn(f).textContent,[D+"$DocumentFragment.append"]:(f,n)=>$fl.append($nn(f),n),
[D+"$DocumentFragment.prepend"]:(f,n)=>$fl.prepend($nn(f),n),[D+"$DocumentFragment.replaceChildren"]:f=>$nn(f).replaceChildren(),
[D+"$DocumentFragment.querySelector"]:(f,s)=>$nn(f).querySelector(s),[D+"$DocumentFragment.querySelectorAll"]:(f,s)=>Array.from($nn(f).querySelectorAll(s)),
[D+"$DocumentFragment.children"]:f=>Array.from($nn(f).children),[D+"$DocumentFragment.firstElementChild"]:f=>$nn(f).firstElementChild,
[D+"$DocumentFragment.lastElementChild"]:f=>$nn(f).lastElementChild,[D+"$DocumentFragment.childElementCount"]:f=>$nn(f).childElementCount,
[D+"$DocumentFragment.cloneNode"]:(f,d)=>$nn(f).cloneNode(d),
[D+"$CSSStyleDeclaration.setProperty"]:(s,p,v)=>$fl.setStyle(s,p,v),[D+"$CSSStyleDeclaration.removeProperty"]:(s,p)=>s.removeProperty(p),
[D+"$CSSStyleDeclaration.getPropertyValue"]:(s,p)=>s.getPropertyValue(p),
[D+"$Event.type"]:e=>e.type,[D+"$Event.target"]:e=>$fl.element(e.target),[D+"$Event.currentTarget"]:e=>$fl.element(e.currentTarget),
[D+"$Event.key"]:e=>e.key??"",[D+"$Event.code"]:e=>e.code??"",[D+"$Event.shiftKey"]:e=>e.shiftKey===true,
[D+"$Event.ctrlKey"]:e=>e.ctrlKey===true,[D+"$Event.altKey"]:e=>e.altKey===true,[D+"$Event.metaKey"]:e=>e.metaKey===true,
[D+"$Event.clientX"]:e=>Math.round(e.clientX??0),[D+"$Event.clientY"]:e=>Math.round(e.clientY??0),[D+"$Event.button"]:e=>e.button??0,
[D+"$Event.deltaY"]:e=>Math.round(e.deltaY??0),[D+"$Event.deltaX"]:e=>Math.round(e.deltaX??0),
[D+"$Event.preventDefault"]:e=>e.preventDefault(),[D+"$Event.stopPropagation"]:e=>e.stopPropagation(),
[D+"$Event.data"]:e=>e.data??null,[D+"$Event.detail"]:e=>e.detail??0,[D+"$Event.repeat"]:e=>e.repeat===true,
[D+"$Event.state"]:e=>typeof e.state=="string"?e.state:null,[D+"$Event.oldURL"]:e=>e.oldURL??"",[D+"$Event.newURL"]:e=>e.newURL??"",
[D+"$Window.innerWidth"]:w=>w.innerWidth,[D+"$Window.innerHeight"]:w=>w.innerHeight,
[D+"$History.pushState"]:(h,s,u)=>h.pushState(s,"",u),[D+"$History.replaceState"]:(h,s,u)=>h.replaceState(s,"",u),
[D+"$History.back"]:h=>h.back(),[D+"$History.length"]:h=>h.length,[D+"$History.state"]:h=>typeof h.state=="string"?h.state:null,
[D+"$Location.pathname"]:l=>l.pathname,[D+"$Location.search"]:l=>l.search,[D+"$Location.hash"]:l=>l.hash,
[D+"$Location.hash="]:(l,v)=>(l.hash=v),[D+"$Location.href"]:l=>l.href,
[D+"$Console.log"]:(c,v)=>$fl.log(v),[D+"$Console.error"]:(c,v)=>$fl.error(v),
"nativeproject.available":()=>false,"nativeproject.ask":()=>$E("FLET3006","std.project: a web page cannot run frog."),
"std.toUtf8":s=>[...new TextEncoder().encode($sa(s,"toUtf8 expects a String."))],"std.fromUtf8":b=>new TextDecoder().decode(Uint8Array.from(b,Number)),
"std.json.parse":s=>$fj.parse(s),"std.json.tryParse":s=>$fj.tryParse(s),"std.json.quote":s=>JSON.stringify(s),
"std.json.$Json.get":(j,k)=>$fj.get($nn(j),k),"std.json.$Json.at":(j,i)=>$fj.at($nn(j),i),"std.json.$Json.has":(j,k)=>$fj.has($nn(j),k),
"std.json.$Json.keys":j=>$fj.keys($nn(j)),"std.json.$Json.items":j=>$fj.items($nn(j)),"std.json.$Json.length":j=>$fj.length($nn(j)),
"std.json.$Json.text":j=>$fj.text($nn(j)),"std.json.$Json.int":j=>$fj.int($nn(j)),"std.json.$Json.float":j=>$fj.float($nn(j)),"std.json.$Json.bool":j=>$fj.bool($nn(j)),
"std.json.$Json.isNull":j=>$fj.kind($nn(j))==0,"std.json.$Json.isString":j=>$fj.kind($nn(j))==3,"std.json.$Json.isNumber":j=>$fj.kind($nn(j))==2,
"std.json.$Json.isArray":j=>$fj.kind($nn(j))==4,"std.json.$Json.isObject":j=>$fj.kind($nn(j))==5,
"std.print":$P,"std.str":$S,"std.String":$S,"std.len":$L,"std.typeOf":$tn,
"std.Int":v=>$I(v)?v:$fI(v),"std.Float":v=>new $F($fF(v)),
"std.min":(a,b)=>b===undefined?a.reduce((x,y)=>$mn(x,y)):$mn(a,b),"std.max":(a,b)=>b===undefined?a.reduce((x,y)=>$mx(x,y)):$mx(a,b),
"std.clamp":(v,a,b)=>v instanceof $F||a instanceof $F||b instanceof $F?new $F($fc($fn(v),$fn(a),$fn(b))):$cl(v,a,b),
"std.panic":m=>$E("FLET2010",m),"std.assert":(c,m)=>$as(c,m),"std.range":$rg,"std.now":()=>new $F($nw()),
"nativemath.sqrt":x=>$ma(Math.sqrt,x),"nativemath.sin":x=>$ma(Math.sin,x),"nativemath.cos":x=>$ma(Math.cos,x),"nativemath.tan":x=>$ma(Math.tan,x),"nativemath.exp":x=>$ma(Math.exp,x),"nativemath.log":x=>$ma(Math.log,x),"nativemath.log10":x=>$ma(Math.log10,x),"nativemath.abs":x=>$ma(Math.abs,x),"nativemath.floor":x=>$ma(Math.floor,x),"nativemath.ceil":x=>$ma(Math.ceil,x),
"nativemath.round":x=>$ma($rn,x),"nativemath.atan2":(y,x)=>new $F(Math.atan2($fu(y),$fu(x))),
"nativemath.hypot":(x,y)=>new $F(Math.hypot($fu(x),$fu(y))),"nativemath.pow":(x,y)=>new $F($pw($fu(x),$fu(y))),
"nativemath.isNaN":x=>Number.isNaN($fu(x)),"nativemath.isFinite":x=>Number.isFinite($fu(x)),
"std.fromUtf8":b=>new TextDecoder("utf-8",{ignoreBOM:true}).decode(Uint8Array.from(b,Number)),"std.toUtf8":s=>[...new TextEncoder().encode(s)],
"std.webgl.Float32Array":v=>$ga(Float32Array,v),"std.webgl.Int32Array":v=>$ga(Int32Array,v),"std.webgl.Uint32Array":v=>$ga(Uint32Array,v),"std.webgl.Uint16Array":v=>$ga(Uint16Array,v),"std.webgl.Uint8Array":v=>$ga(Uint8Array,v),
"std.webgl.webgl2":(c,o)=>$nn(c).getContext?c.getContext("webgl2",$gv(o??null)??undefined):null,
"std.webgl.requestAnimationFrame":f=>{$gf(f);return requestAnimationFrame(t=>$gc(f,new $F(t)))},
"std.webgl.cancelAnimationFrame":n=>(cancelAnimationFrame(n),null),
"std.webgl.onScreen":(e,f)=>{$gf(f);new IntersectionObserver(l=>$gc(f,l[l.length-1].isIntersecting)).observe($nn(e));return null},
"std.webgl.onPixels":(e,f)=>{$gf(f);const o=new ResizeObserver(l=>{const b=l[l.length-1],d=b.devicePixelContentBoxSize?.[0],c=b.contentBoxSize[0],r=globalThis.devicePixelRatio||1;
$gc(f,d?d.inlineSize:Math.round(c.inlineSize*r),d?d.blockSize:Math.round(c.blockSize*r))});
try{o.observe($nn(e),{box:"device-pixel-content-box"})}catch{o.observe(e)}return null},
"std.webgl.onContent":(e,f)=>{$gf(f);new MutationObserver(()=>$gc(f)).observe($nn(e),{childList:true,subtree:true});return null},
"std.webgl.loadBytes":(u,m,f)=>{$gf(f);(async()=>{const r=await fetch(u);if(!r.ok||!r.body)return null;const d=r.body.getReader(),k=[];let n=0;
for(;;){const p=await d.read();if(p.done)break;n+=p.value.length;if(n>Number(m)){d.cancel();return null}k.push(p.value)}
const o=new Uint8Array(n);let i=0;for(const p of k){o.set(p,i);i+=p.length}return o})().catch(()=>null).then(b=>$gc(f,b));return null},
"std.webgl.imageOf":(b,t,f)=>{$gf(f);Promise.resolve().then(()=>createImageBitmap(new Blob([b],{type:t}))).catch(()=>null).then(i=>$gc(f,i));return null},
"std.webgl.lessMotion":()=>matchMedia("(prefers-reduced-motion: reduce)").matches,
"std.webgl.copyPicture":(a,b,w,h)=>{if(b.width!==w)b.width=w;if(b.height!==h)b.height=h;const c=b.getContext("2d");c.globalCompositeOperation="copy";c.drawImage(a,0,a.height-h,w,h,0,0,w,h);return null},
"std.webgl.matrixProduct":(o,a,b)=>{$m4(o,a,b);const t=$mt;for(let c=0;c<16;c+=4)for(let r=0;r<4;r++)t[c+r]=a[r]*b[c]+a[4+r]*b[c+1]+a[8+r]*b[c+2]+a[12+r]*b[c+3];o.set(t);return null},
"std.webgl.matrixInverse":(o,m)=>{$m4(o,m);const t=$mt,p=(a,b,c,d)=>m[a]*m[b]-m[c]*m[d],
a=p(0,5,1,4),b=p(0,6,2,4),c=p(0,7,3,4),d=p(1,6,2,5),e=p(1,7,3,5),f=p(2,7,3,6),g=p(8,13,9,12),h=p(8,14,10,12),i=p(8,15,11,12),j=p(9,14,10,13),k=p(9,15,11,13),l=p(10,15,11,14),q=a*l-b*k+c*j+d*i-e*h+f*g;
if(!q||!Number.isFinite(q))return false;
t[0]=m[5]*l-m[6]*k+m[7]*j;t[1]=m[2]*k-m[1]*l-m[3]*j;t[2]=m[13]*f-m[14]*e+m[15]*d;t[3]=m[10]*e-m[9]*f-m[11]*d;
t[4]=m[6]*i-m[4]*l-m[7]*h;t[5]=m[0]*l-m[2]*i+m[3]*h;t[6]=m[14]*c-m[12]*f-m[15]*b;t[7]=m[8]*f-m[10]*c+m[11]*b;
t[8]=m[4]*k-m[5]*i+m[7]*g;t[9]=m[1]*i-m[0]*k-m[3]*g;t[10]=m[12]*e-m[13]*c+m[15]*a;t[11]=m[9]*c-m[8]*e-m[11]*a;
t[12]=m[5]*h-m[4]*j-m[6]*g;t[13]=m[0]*j-m[1]*h+m[2]*g;t[14]=m[13]*b-m[12]*d-m[14]*a;t[15]=m[8]*d-m[9]*b+m[10]*a;
for(let n=0;n<16;n++)o[n]=t[n]/q;return true},
"std.webgl.matrixPlace":(o,...v)=>{$m4(o);const[x,y,z,a,b,c,u,v2,w]=v.map($fu),A=Math.cos(a),B=Math.sin(a),C=Math.cos(b),D=Math.sin(b),E=Math.cos(c),F=Math.sin(c);
o[0]=C*E*u;o[1]=C*F*u;o[2]=-D*u;o[3]=0;o[4]=(B*D*E-A*F)*v2;o[5]=(B*D*F+A*E)*v2;o[6]=B*C*v2;o[7]=0;
o[8]=(A*D*E+B*F)*w;o[9]=(A*D*F-B*E)*w;o[10]=A*C*w;o[11]=0;o[12]=x;o[13]=y;o[14]=z;o[15]=1;return null},
"std.webgl.matrixReach":(m,...v)=>{$m4(m);const s=v.pop();if(!(s instanceof Float32Array)||s.length<27)throw $E("FLET3002","A sight is a Float32Array of 27 numbers: six sides of four, then the eye.");
const[x,y,z,r]=v.map($fu),X=m[0]*x+m[4]*y+m[8]*z+m[12],Y=m[1]*x+m[5]*y+m[9]*z+m[13],Z=m[2]*x+m[6]*y+m[10]*z+m[14],q=c=>m[c]*m[c]+m[c+1]*m[c+1]+m[c+2]*m[c+2],k=-r*Math.sqrt(Math.max(q(0),q(4),q(8)));
for(let i=0;i<24;i+=4)if(s[i]*X+s[i+1]*Y+s[i+2]*Z+s[i+3]<k)return new $F(-1);return new $F((X-s[24])**2+(Y-s[25])**2+(Z-s[26])**2)}};
for(const t of["Document","Element","Window"]){NATIVE[D+"$"+t+".addEventListener"]=(o,y,f)=>$fl.on($nn(o),y,f);NATIVE[D+"$"+t+".removeEventListener"]=(o,y,f)=>$fl.off($nn(o),y,f)}

const $cmp=(a,b)=>typeof a=="string"&&typeof b=="string"?(a<b?-1:a>b?1:0):$C("<",a,b)?-1:$C(">",a,b)?1:0;
const $mem=(o,n,a,prop)=>{
if(typeof o=="string")switch(n){
case"length":return o.length;case"isEmpty":return o.length===0;case"value":return o;
case"contains":return o.includes($sa(a[0],"contains expects a String argument."));case"startsWith":return o.startsWith(a[0]);
case"endsWith":return o.endsWith(a[0]);case"indexOf":return o.indexOf(a[0]);case"lastIndexOf":return o.lastIndexOf(a[0]);
case"substring":return $ss(o,a[0],a[1]);case"replace":return $sr(o,a[0],a[1]);case"trim":return $st(o);
case"trimStart":return o.replace(/^\s+/,"");case"trimEnd":return o.replace(/\s+$/,"");
case"toUpper":return $su(o);case"toLower":return $sl(o);case"split":return o.split(a[0]);
case"repeat":return a[0]<0?$E("FLET3002","repeat expects a count of zero or more."):o.repeat(Number(a[0]));
case"padStart":return o.padStart(Number(a[0]),a[1]===undefined?" ":a[1]);
case"padEnd":return o.padEnd(Number(a[0]),a[1]===undefined?" ":a[1]);case"charAt":return o.charAt(a[0]);
case"chars":return Array.from(o);case"toString":return o}
else if(Array.isArray(o))switch(n){
case"length":return o.length;case"isEmpty":return o.length===0;case"last":return $ll(o);
case"first":return o.length?o[0]:$E("FLET2507","first requires a non-empty List.");
case"add":return $la(o,a[0]);case"addAll":for(const x of a[0])o.push(x);$V(o);return null;
case"insert":{const i=a[0];if(typeof i!="number"||i<0||i>o.length)$E("FLET3002","insert index must be within the List bounds.");o.splice(i,0,a[1]);$V(o);return null}
case"removeAt":return $lr(o,a[0]);case"remove":{const i=$lx(o,a[0]);if(i<0)return false;o.splice(i,1);$V(o);return true}
case"contains":return $lc(o,a[0]);case"indexOf":return $lx(o,a[0]);case"clear":return $lk(o);case"pop":return $lp(o);
case"truncate":return $lt(o,a[0]);case"sort":return a.length?$lo(o,a[0]):$lo(o);case"reverse":o.reverse();$V(o);return null;
case"join":return o.map($S).join(a.length?a[0]:"");case"copy":case"toList":return o.slice();
case"map":return o.map(x=>a[0](x));case"filter":case"where":return o.filter(x=>$t(a[0](x)));
case"any":return o.some(x=>$t(a[0](x)));case"all":return o.every(x=>$t(a[0](x)));
case"find":{for(const x of o)if($t(a[0](x)))return x;return null}case"forEach":for(const x of o.slice())a[0](x);return null;
case"count":return a.length?o.filter(x=>$t(a[0](x))).length:o.length;case"sum":return o.reduce((x,y)=>$X("+",x,y),0);
case"sorted":{const c=o.slice();a.length?$lo(c,a[0]):$lo(c);return c}case"reversed":return o.slice().reverse();
case"slice":return $ls(o,a[0]??null,a[1]??null,null)}
else if(o instanceof Map)switch(n){
case"length":return o.size;case"isEmpty":return o.size===0;case"containsKey":return $mh(o,a[0]);
case"get":return a.length>1?$mg(o,a[0],a[1]):$mg(o,a[0]);case"set":return $ms(o,a[0],a[1]);case"remove":return $mr(o,a[0]);
case"clear":return $mk(o);case"keys":return[...o.keys()];case"values":return[...o.values()]}
else if(o instanceof $F||$I(o))switch(n){
case"toFixed":return $tf($fn(o),a[0]);case"abs":return o instanceof $F?new $F(Math.abs(o.f)):o<0?$n(o):o;
case"toString":return $S(o);case"isNaN":return o instanceof $F&&Number.isNaN(o.f)}
else if(o instanceof $R){const i=o.d.f.indexOf(n);if(i>=0&&prop)return o.v[i]}
else if(o instanceof $O){const i=o.c.fn.indexOf(n);if(i>=0&&prop)return o.f[i];const m=o.c.m[n];if(m!==undefined)return m(o,...a)}
else if(o===null||o===undefined)$E("FLET3304",`The receiver of '${n}' is null.`);
else if(o.e===1&&prop&&(n=="code"||n=="message"))return n=="code"?o.c:o.m;
else if(ArrayBuffer.isView(o))switch(n){
case"length":return o.length;case"part":return o.subarray($at(a[0]),$at(a[1]));
case"get":case"set":{const i=a[0];if(!(i>=0&&i<o.length))$E("FLET2501","The index is outside the array.");
if(n=="set"){o[i]=$gv(a[1]);return null}return o instanceof Float32Array?new $F(o[i]):o[i]}
case"setAll":{const v=$nl(a[0]),s=Number(a[1]??0);if(s<0||s+v.length>o.length)$E("FLET2501",`${v.length} values from ${s} do not fit in an array of ${o.length}.`);o.set(v,s);return null}
case"asInts":return new Int32Array(o.buffer,o.byteOffset,o.length);
case"fill":o.fill($gv(a[0]),$at(a[1]),$at(a[2]));return null}
else if(typeof o=="object"||typeof o=="function"){const v=o[n];if(prop)return $gr(v);if(typeof v=="function")return $gr(v.apply(o,a.map($gv)))}
$E("FLET2404",`A '${$tn(o)}' has no member '${n}' here.`)};

const $kids=(l,v)=>{if(Array.isArray(v)){for(const x of v)$kids(l,x)}else l.push(v);$V(l)};

export function run(M){
{const r=document.documentElement;r.setAttribute("data-platform","web");r.setAttribute("data-form-factor",$pf())}
const C=Int32Array.from(M.code);
const map=M.ops.map(n=>{const i=OPS.indexOf(n);if(i<0)throw new Error("froglet: unknown operation "+n);return i});
for(let i=0;i<C.length;i+=3)C[i]=map[C[i]];
const K=M.consts.map($kv);
const G=M.held=[];for(let i=0;i<M.globals;i++)G.push({v:null});
const RD=M.records.map(r=>({n:r[0],f:r[1],fl:r[2]}));
const ED=M.enums.map(e=>({n:e[0],k:e[1]}));
R_NAMES=new Set(RD.map(r=>r.n));E_NAMES=new Set(ED.map(e=>e.n));
const FN=M.funcs.map(f=>{const cell=new Uint8Array(Math.max(f[3],1));for(const s of f[4])cell[s]=1;
return{n:f[0],e:f[1],p:f[2],l:f[3],cap:f[4],caps:f[5],fp:f[6],rf:f[7],cell}});
const CD=M.classes.map(c=>({n:c[0],a:c[1],fn:c[2].map(x=>x[0]),fd:c[2],m:{},s:c[4]}));
C_NAMES=new Set(CD.flatMap(c=>[c.n,...c.a]));
CD.forEach((c,i)=>{const ms=M.classes[i][3];for(const k in ms){const id=ms[k];c.m[k]=(r,...a)=>exec(id,[r,...a],null)}
c.f=()=>c.fd.map(d=>d[2]==1?[]:d[2]==2?new Map:$kv(d[1]))});
const NT=[];for(const id in M.natives){const n=M.natives[id];NT[id]=NATIVE[n]||((...a)=>$E("FLET3301",`${n} is not in the page written by this frog yet.`))}
const FV=[];
const mk=(fid,cs)=>{const F=FN[fid];if(!cs.length&&FV[fid])return FV[fid];const f=(...a)=>exec(fid,a,cs);
Object.defineProperty(f,"length",{value:F.p});if(!cs.length)FV[fid]=f;return f};
const exec=(fid,args,cs)=>frame(FN[fid],args,cs);
const frame=(F,args,cs)=>{
const L=new Array(F.l);for(let i=0;i<F.l;i++)L[i]=i<args.length?args[i]===undefined?null:args[i]:null;
for(const i of F.fp)L[i]=$fa(L[i],"Float");
const cell=F.cell;for(const s of F.cap)L[s]={v:L[s]};
const S=[];let ip=F.e,H=null,CE=null;
for(;;){try{for(;;){const o=C[ip*3],a=C[ip*3+1],b=C[ip*3+2];ip++;
switch(o){
case 0:S.push(K[a]);break;
case 1:S.push(G[a].v);break;
case 2:G[a].v=S.pop();break;
case 3:S.push(cell[a]?L[a].v:L[a]);break;
case 4:if(cell[a])L[a].v=S.pop();else L[a]=S.pop();break;
case 5:S.push(cell[a]?{g:()=>L[a].v,s:x=>L[a].v=x}:{g:()=>L[a],s:x=>L[a]=x});break;
case 6:S.push({g:()=>G[a].v,s:x=>G[a].v=x});break;
case 7:S.push($or(S.pop(),a));break;
case 8:{const r=S.pop(),n=K[a];S.push({g:()=>r[n],s:x=>r[n]=x});break}
case 9:{const i=S.pop(),c=S.pop();S.push($xr(c,i));break}
case 10:S.push(S.pop().g());break;
case 11:{const v=S.pop();S.pop().s(v);S.push(v);break}
case 12:{const v=S.pop();S.pop().s(v);break}
case 13:{const t=K[a],v=S[S.length-1];if(!$is(v,t))$E("FLET2005",`Expected a value of type '${t}', found '${$tn(v)}'.`);S[S.length-1]=$fa(v,t);break}
case 14:S.push($is(S.pop(),K[a]));break;
case 15:S.push($sv(S.pop()));break;
case 16:S.push(S[S.length-1]);break;
case 17:{const y=S.pop(),x=S.pop();S.push($X("+",x,y));break}
case 18:{const y=S.pop(),x=S.pop();S.push($X("-",x,y));break}
case 19:{const y=S.pop(),x=S.pop();S.push($X("*",x,y));break}
case 20:{const y=S.pop(),x=S.pop();S.push($X("/",x,y));break}
case 21:{const y=S.pop(),x=S.pop();S.push($X("%",x,y));break}
case 22:S.push($N0(S.pop()));break;
case 23:S.push(!$t(S.pop()));break;
case 24:{const y=S.pop(),x=S.pop();S.push($q(x,y));break}
case 25:{const y=S.pop(),x=S.pop();S.push(!$q(x,y));break}
case 26:{const y=S.pop(),x=S.pop();S.push($cmp(x,y)<0);break}
case 27:{const y=S.pop(),x=S.pop();S.push($cmp(x,y)<=0);break}
case 28:{const y=S.pop(),x=S.pop();S.push($cmp(x,y)>0);break}
case 29:{const y=S.pop(),x=S.pop();S.push($cmp(x,y)>=0);break}
case 30:S.push($t(S.pop()));break;
case 31:ip=a;break;
case 32:if(!$t(S.pop()))ip=a;break;
case 33:{const v=S.splice(S.length-b,b);S.push(exec(a,v,null));break}
case 34:{const v=S.splice(S.length-b,b),r=S.pop();S.push($mem(r,K[a],v,false));break}
case 35:{const v=S.splice(S.length-b,b),r=NT[a](...v);S.push(r===undefined?null:r);break}
case 36:S.push(new $O(CD[a]));break;
case 37:{const m=S.pop(),c=a==2?S.pop():"FLET4000";S.push($er(c,m));break}
case 38:S.push(S.pop().f[a]);break;
case 39:case 40:{const v=S.pop(),r=S.pop();r.f[a]=v;S.push(v);break}
case 41:S.push(S.splice(S.length-a,a));break;
case 42:{const v=S.splice(S.length-2*a,2*a),e=[];for(let i=0;i<v.length;i+=2)e.push([v[i],v[i+1]]);S.push($M(e));break}
case 43:{const i=S.pop(),c=S.pop();S.push(typeof c=="string"?(()=>{const j=$ix(c.length,i);return j<0?$E("FLET2501","String index must be an Int within bounds."):c[j]})():$gi(c,i));break}
case 44:{const v=S.pop(),i=S.pop(),c=S.pop();S.push($si(c,i,v));break}
case 45:{const s=S.pop(),e=S.pop(),f=S.pop(),l=S.pop();S.push($ls(l,f,e,s));break}
case 46:S.push($iv(S.pop()));break;
case 47:{const v=S.pop(),c=S.pop();S.push($ic(c,v));break}
case 48:{const v=S.pop(),i=S.pop(),c=S.pop();S.push($ii(c,i,v));break}
case 49:$rs(S[S.length-1]);break;
case 50:(H||(H=[])).push({ip:a,t:K[b],sp:S.length});break;
case 51:H.pop();break;
case 52:CE.pop();break;
case 53:{if(a==1)throw new $Thr(CE.pop());const v=S.pop();throw new $Thr(v&&(v.e===1||v instanceof $O)?v:$er("FLET4000",$S(v)))}
case 54:S.push($mem(S.pop(),K[a],[],true));break;
case 55:{const v=S.splice(S.length-b,b),r=S.pop();S.push($mem(r,K[a],v,false));break}
case 56:{const v=S.pop();return F.rf?$fa(v,"Float"):v}
case 57:S.pop();break;
case 58:return null;
case 59:{const v=S.pop(),l=S.pop();$kids(l,v);break}
case 60:{const T=FN[a],c=T.caps.map(([k,s])=>k==0?L[s]:k==1?cs[s]:G[s]);S.push(mk(a,c));break}
case 61:S.push(cs[a].v);break;
case 62:cs[a].v=S.pop();break;
case 63:{const c=cs[a];S.push({g:()=>c.v,s:x=>c.v=x});break}
case 64:{const v=S.splice(S.length-b,b),f=S.pop();S.push($cv(f,b)(...v));break}
case 65:L[a]={v:L[a].v};break;
case 66:G[a]={v:G[a].v};break;
case 67:{const d=ED[a],n=M.enums[a][2][b];S.push(n?new $N(d,b,S.splice(S.length-n,n)):$ne(d,b));break}
case 68:{const v=S.pop();S.push(v instanceof $N&&v.d===ED[a]&&v.k===b);break}
case 69:S.push($np(S.pop(),a));break;
case 70:{const d=RD[a],v=S.splice(S.length-b,b);for(const i of d.fl)v[i]=$fa(v[i],"Float");S.push(new $R(d,v));break}
case 71:{const r=S.pop();S.push(new $R(r.d,r.v.slice()));break}
case 72:S.push($sv(S.pop().v[a]));break;
case 73:{const v=S.pop(),r=S.pop();S.push($ru(r,a,r.d.fl.includes(a)?$fa(v,"Float"):v));break}
case 80:{const t=K[a],v=S[S.length-1];if(!$is(v,t))$E("FLET2012",`Cannot cast a '${$tn(v)}' to '${t}'.`);break}
case 81:{const v=S.pop(),i=S.pop(),c=S.pop();S.push($iw(c,i,v));break}
default:if(OPS[o]=="CallExtern"){const v=S.splice(S.length-b,b),r=globalThis.program[F.n](...v);S.push(r===undefined?null:r);break}$E("FLET3301",`The operation ${OPS[o]} is not in the page written by this frog yet.`)}}}
catch(x){if(!H||!H.length)throw x;const v=$te(x);let h=null;
while(H.length){const c=H.pop();if(c.t=="Any"||c.t=="Any?"||(c.t=="Error"?v.e===1||v instanceof $O&&$is(v,"Error"):$is(v,c.t))){h=c;break}}
if(!h)throw x;S.length=h.sp;S.push(v);(CE||(CE=[])).push(v);ip=h.ip}}};
const fail=x=>{console.error("froglet: "+$msg($te(x)));throw x};
try{frame({e:M.top,l:M.topLocals,p:0,cap:[],caps:[],fp:[],rf:0,cell:new Uint8Array(Math.max(M.topLocals,1))},[],[])}catch(x){fail(x)}
try{if(M.start>=0)exec(M.start,[],[]);else if(M.app>=0)$fl.append(document.body,exec(M.app,[],[]))}catch(x){fail(x)}
return{call:(name,...a)=>{const i=FN.findIndex(f=>f.n==name);return i<0?undefined:exec(i,a,[])}}}
