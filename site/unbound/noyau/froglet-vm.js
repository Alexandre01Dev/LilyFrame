/*fvm 79114-366811268 n=froglet.collection,nativemath.atan2,nativemath.cos,nativemath.pow,nativemath.sin,std.Float,std.Int,std.fromUtf8,std.json.$Json.at,std.json.$Json.bool,std.json.$Json.get,std.json.$Json.int,std.json.$Json.isArray,std.json.$Json.isNumber,std.json.$Json.isObject,std.json.$Json.isString,std.json.$Json.items,std.json.$Json.keys,std.json.$Json.length,std.json.$Json.text,std.json.parse,std.json.quote,std.json.tryParse,std.max,std.min,std.str,std.toUtf8 m=above,accept,active,add,addWindow,added,again,allow,allows,always,answer,area,ask,askAddress,askTheirs,asked,askedHigh,askedMore,attribute,barData,before,begin,begins,beside,blocks,boxes,bringWindows,buttons,byte,called,cardRound,cardTold,carded,cards,cardsGrid,cardsLaid,cardsPlace,cardsRun,carry,carryOut,change,changeGroup,changed,changedSetting,clear,close,closeOver,closeTab,colours,configure,contains,containsKey,contextItems,copied,count,discard,done,downloadAt,downloadList,downloadsText,drop,dropBox,dropFolder,enable,endsWith,enter,everyTab,expire,exported,fact,facts,fileText,find,first,firstFree,fits,flatten,float,floating,folder,folderInto,folderText,folders,forget,forgetSince,frame,front,get,give,givenText,go,goes,groupAt,groupTab,groupsText,handle,happened,has,hasAll,hasKeys,hasPage,hidden,hideCards,high,holdOver,importFrom,inField,index,indexOf,insert,inside,isDark,isFolder,isLeanStep,isShown(h.Tab),isShown(s.Setting),itemsText,join,keep,keepClosed,keepNot,keepNow,keepSaid,keeper,keepsLines,keepsSeen,keyPressed,language,last,lastBut,late,layout,leanRun,leave,leaveCards,length,line,list,load,loginText,loginsData,loginsHigh,lookData,looksData,lost,makeWindow,mark,marksData,mat,matching,may,members,menu,moreAnswered,most,move,moveTab,name,nearAnswered,newTab,noCompare,noNotice,notice,number,ofUrl,offer,offers,offersLogin,one,open,openAs,openBeside,openOwn,openPage,opened,opens,order,origins,own,pageData,pagePlace,paper,paperOf,pinTab,place,placeCards,placeLean,pluginHappened,pluginKeys,pluginLines,pluginOf,policy,pop,poseOf,poseTold,put,raw,reaches,reachesTab,read,readDownloads,readPlugin,readPlugins,refresh,remove,removeAt,replace,request,reset,rest,restore,restoreWindow,room,rule,ruleAgain,ruleFiles,ruleLate,rules,run,runContext,runDownloads,runMarks,runPlugins,runSettings,runSplit,runStore,runVault,runWindows,save,search,searched,secureDns,sends,sessionText,set,settingText,settingsData,settle,shape,shapes,sheet,sheetData,shopHere,shopSaid,shopShown,show,showCards,showLogins,showMarks,shown,shownTabs,sides,siteData,siteWords,sleep,sleepTabs,sort,splitAt,splitShown,splitText,splitWindow,splitsText,startDownload,startLean,startPlugin,startsWith,step,stopPlugin,stopped,style,substring,suggestData,suggested,switchTool,tabOf,tabPose,tabTold,tabsCalled,tabsData,take,takeFrom,tell,tellCards,tellLean,tellOnce,tellPlain,tellPlugin,tellReader,tellTab,tellTabs,text,theirs,tidyGroups,tidySplits,titleOf,toLower,together,toneOf,tooSoon,trim,turned,unanswered,unsaid,unvisit,usedIn,usedOn,value,vaultHappened,visit,wakeTab,walkToCard,wanted,windowAt,windowIds,windowNameOf,windowOf,windowText,windowTitle,windowsText,within,words,write,yes,zoomAll,zoomBy,zoomOf,zoomTab o=0,1,2,3,4,7,9,10,12,13,15,16,17,18,19,20,21,22,23,24,25,26,27,28,29,30,31,32,33,34,35,36,38,41,42,43,45,46,47,48,54,55,56,57,58,60,70,72,75,81*/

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
const $fu=v=>{const x=$fn(v);return x===undefined?$E("FLET2005",`Expected a value of type 'Float', found '${$tn(v)}'.`):x};
const $fF=v=>{const x=$fn(v);return x===undefined?$E("FLET3002",`Float expects a number, but received '${$tn(v)}'.`):x};
const $fd=(a,b)=>b==0?$E("FLET2002","Division by zero."):a/b;
const $fr=(a,b)=>b==0?$E("FLET2002","Division by zero."):a%b;
const $fq=(a,b)=>{const x=$fn(a),y=$fn(b);return x!==undefined&&y!==undefined&&(x==y||Number.isNaN(x)&&Number.isNaN(y))};
const $fs=f=>{if(Number.isNaN(f))return"NaN";if(f===Infinity)return"Infinity";if(f===-Infinity)return"-Infinity";if(f===0)return 1/f<0?"-0":"0";const g=f<0?"-":"",a=Math.abs(f);
const x=a.toExponential(),p=x.indexOf("e"),d=x.slice(0,p).replace(".",""),e=+x.slice(p+1),s=e+1;
return g+(s>17||s<-3?d[0]+(d.length>1?"."+d.slice(1):"")+"E"+(e<0?"-":"+")+String(Math.abs(e)).padStart(2,"0"):s<=0?"0."+"0".repeat(-s)+d:s>=d.length?d+"0".repeat(s-d.length):d.slice(0,s)+"."+d.slice(s))};
const $fI=v=>{if(typeof v=="bigint")return v;const x=$fn(v);if(x===undefined)$E("FLET3002",`Int expects a number, but received '${$tn(v)}'.`);if(!(x>=-9223372036854775808&&x<9223372036854775808))$E("FLET2009",Number.isNaN(x)||x===Infinity||x===-Infinity?`Cannot convert ${$fs(x)} to Int.`:`Cannot convert ${$fs(x)} to Int: it is outside the Int range -9223372036854775808..9223372036854775807.`);const t=Math.trunc(x);return Number.isSafeInteger(t)?t+0:$B(BigInt(t))};
const $pw=(x,y)=>x===1||x===-1&&(y===Infinity||y===-Infinity)?1:Math.pow(x,y);
const $X=(o,a,b)=>{if(o=="+"&&typeof a=="string"&&typeof b=="string")return a+b;if(a instanceof $F||b instanceof $F){const x=$fn(a),y=$fn(b);if(x===undefined||y===undefined)$E("FLET2001",`Operator '${o}' requires numeric operands, found ${$tn(a)} and ${$tn(b)}.`);return new $F(o=="+"?x+y:o=="-"?x-y:o=="*"?x*y:o=="/"?$fd(x,y):$fr(x,y))}if(!$I(a)||!$I(b))$E("FLET2001",`Operator '${o}' requires numeric operands, found ${$tn(a)} and ${$tn(b)}.`);return o=="+"?$a(a,b):o=="-"?$s(a,b):o=="*"?$m(a,b):o=="/"?$d(a,b):$r(a,b)};
const $C=(o,a,b)=>{if(a instanceof $F||b instanceof $F){const x=$fn(a),y=$fn(b);if(x!==undefined&&y!==undefined)return o=="<"?x<y:o=="<="?x<=y:o==">"?x>y:x>=y}if(!$I(a)||!$I(b))$E("FLET2001",`Operator '${o}' requires numeric operands, found ${$tn(a)} and ${$tn(b)}.`);return o=="<"?a<b:o=="<="?a<=b:o==">"?a>b:a>=b};
const $N0=a=>$I(a)?$n(a):a instanceof $F?new $F(-a.f):$E("FLET2001",`Unary '-' requires a number, found ${$tn(a)}.`);
const $t=v=>v!==null&&v!==false&&v!==0&&v!==""&&!(Array.isArray(v)?!v.length:v instanceof Map?!v.size:v instanceof $F&&v.f===0);
const $q=(a,b)=>{if(a===b)return true;if(a instanceof $F||b instanceof $F)return $fq(a,b);if(a===null||b===null||typeof a!="object"||typeof b!="object"||!a.d||a.d!==b.d||a.k!==b.k)return false;for(let i=0;i<a.v.length;i++)if(!$q(a.v[i],b.v[i]))return false;return true};
const $S=v=>v===null?"null":typeof v=="string"?v:typeof v!="object"?String(v):v instanceof $F?$fs(v.f):Array.isArray(v)?"["+v.map($S).join(", ")+"]":v instanceof Map?"{"+[...v].map(([k,x])=>$S(k)+": "+$S(x)).join(", ")+"}":v.e===1?"Error("+v.c+"): "+v.m:v.c!==undefined&&v.c.a!==undefined?v.c.n+"#"+v.i:v.k===undefined?v.d.n+"("+v.v.map($S).join(", ")+")":v.v.length?v.d.k[v.k]+"("+v.v.map($S).join(", ")+")":v.d.k[v.k];
const $V=c=>{c.v=(c.v|0)+1};
const $K=k=>k!==null&&typeof k=="object"?$E("FLETJS005","A Float, a record, an enum value or a collection as a Map key is not in the web build yet."):k;
const $ix=(n,i)=>{if(typeof i=="number"){if(i<0)i+=n;if(i>=0&&i<n)return i}return -1};
const $M=e=>{const m=new Map;for(const[k,x]of e)m.set($K(k),x);return m};
const $gi=(c,i)=>{if(Array.isArray(c)){const j=$ix(c.length,i);return j<0?$E("FLET2501","List index must be an Int within bounds."):c[j]}if(c instanceof Map)return c.has($K(i))?c.get(i):$E("FLET2502",`Map key '${i}' was not found.`);$E("FLET2503",`Type '${$tn(c)}' does not support indexing.`)};
const $si=(c,i,x)=>{if(Array.isArray(c)){const j=$ix(c.length,i);if(j<0)$E("FLET2501","List index must be an Int within bounds.");c[j]=x}else if(c instanceof Map)c.set($K(i),x);else $E("FLET2503",`Type '${$tn(c)}' does not support indexed assignment.`);$V(c);return x};
const $xr=(c,i)=>Array.isArray(c)||c instanceof Map?{g:()=>$gi(c,i),s:x=>$si(c,i,x)}:$E("FLET2503",`Type '${$tn(c)}' does not support indexed assignment.`);
const $la=(c,x)=>{c.push(x);$V(c);return null};
const $lr=(c,i)=>{const j=$ix(c.length,i);if(j<0)$E("FLET3002","removeAt index must be within the List bounds.");$V(c);return c.splice(j,1)[0]};
const $lx=(c,x)=>c.findIndex(y=>$q(y,x));
const $lk=c=>{c.length=0;$V(c);return null};
const $lp=c=>c.length?($V(c),c.pop()):$E("FLET2507","pop() requires a non-empty List.");
const $lo=(c,f)=>{const n=c.length,F=v=>v instanceof $F?v.f:v,fam=v=>typeof v=="string"?2:typeof v=="number"||typeof v=="bigint"?1:v instanceof $F&&v.f===v.f?1:0;let cmp;
if(f===undefined){for(const v of c)if(!fam(v)||fam(v)!==fam(c[0]))$E("FLET2508",`sort() orders numbers or Strings, one kind per List, and cannot order '${$tn(v)}' here; give sort a comparator.`);cmp=(a,b)=>{a=F(a);b=F(b);return a<b?-1:a>b?1:0}}
else{if(typeof f!="function")$E("FLET2028",`sort expects a function fun(a, b): Int as its comparator, but received '${$tn(f)}'.`);$cv(f,2);const v0=c.v;cmp=(a,b)=>{const r=f(a,b);if(c.v!==v0)$E("FLET2504","The List changed while sort was ordering it.");if(typeof r!="number"&&typeof r!="bigint")$E("FLET3002",`A sort comparator returns an Int, but this one returned '${$tn(r)}'.`);return r<0?-1:r>0?1:0}}
let s=c.slice(),t=new Array(n);for(let w=1;w<n;w*=2){for(let lo=0;lo<n;lo+=2*w){const m=Math.min(lo+w,n),hi=Math.min(lo+2*w,n);let i=lo,j=m,k=lo;while(i<m&&j<hi)t[k++]=cmp(s[i],s[j])<=0?s[i++]:s[j++];while(i<m)t[k++]=s[i++];while(j<hi)t[k++]=s[j++]}[s,t]=[t,s]}
for(let i=0;i<n;i++)c[i]=s[i];$V(c);return null};
const $ll=c=>c.length?c[c.length-1]:$E("FLET2507","last requires a non-empty List.");
const $mh=(c,k)=>c.has($K(k));
const $mg=(c,k,f=null)=>c.has($K(k))?c.get(k):f;
const $ms=(c,k,x)=>{c.set($K(k),x);$V(c);return x};
const $mr=(c,k)=>{const r=c.delete($K(k));if(r)$V(c);return r};
const $mk=c=>{c.clear();$V(c);return null};
const $sa=(v,m)=>typeof v=="string"?v:$E("FLET3002",m);
const $sr=(s,a,b)=>typeof a!="string"||typeof b!="string"||!a.length?$E("FLET3002","replace expects two Strings and a non-empty search value."):s.split(a).join(b);
const $ss=(s,a,n)=>{if(typeof a!="number"||a<0||a>s.length)$E("FLET3002","substring start must be within the String bounds.");if(n===undefined)return s.slice(a);if(typeof n!="number"||n<0||n>s.length-a)$E("FLET3002","substring length must remain within the String bounds.");return s.substr(a,n)};
const $st=s=>{const w=c=>c>8&&c<14||c==32||c==133||c==160||c==5760||c>8191&&c<8203||c==8232||c==8233||c==8239||c==8287||c==12288;let a=0,b=s.length;while(a<b&&w(s.charCodeAt(a)))a++;while(b>a&&w(s.charCodeAt(b-1)))b--;return s.slice(a,b)};
const $sl=s=>s.replace(/[A-Z]+|[^\0-\x7f]/g,c=>{const u=c.toLowerCase();return u.length==c.length?u:c});
const $iv=c=>Array.isArray(c)||c instanceof Map?c.v|0:$E("FLET2503",`Type '${$tn(c)}' is not iterable.`);
const $ic=(c,v)=>(c.v|0)!==v?$E("FLET2504","A collection cannot be modified while it is being iterated."):Array.isArray(c)?c.length:c.size;
const $ii=(c,i,v)=>{$ic(c,v);if(Array.isArray(c))return c[i];if(c.kv!==(c.v|0)||!c.ks){c.ks=[...c.keys()];c.kv=c.v|0}return c.ks[i]};
const $iw=(c,i,v)=>c instanceof Map?c.get($ii(c,i,v)):$E("FLET2503",`Type '${$tn(c)}' has no values to iterate: for (key, value in …) takes a Map.`);
class $R{constructor(d,v){this.d=d;this.v=v}}
class $O{constructor(c){this.c=c;this.f=c.f();this.i=$O.n=($O.n||0)+1}}
const $sv=x=>{if(!(x instanceof $O)||!x.c.s)return x;const o=Object.create($O.prototype);o.c=x.c;o.f=x.f.map($sv);o.i=$O.n=($O.n||0)+1;return o};
const $ls=(l,a,b,s)=>{if(!Array.isArray(l))$E("FLET2503",`Type '${$tn(l)}' does not support slicing.`);for(const x of[a,b,s])if(x!==null&&typeof x!="number"&&typeof x!="bigint")$E("FLET2501","List slice bounds must be Int values.");s=s===null?1:Number(s);if(s===0)$E("FLET2506","A List slice step cannot be zero.");const n=l.length,f=s>0,N=(v,lo,hi,d)=>{if(v===null)return d;v=Number(v);if(v<0)v+=n;return Math.min(Math.max(v,lo),hi)},a0=f?N(a,0,n,0):N(a,-1,n-1,n-1),b0=f?N(b,0,n,n):N(b,-1,n-1,-1),r=[];if(f)for(let i=a0;i<b0;i+=s)r.push(l[i]);else for(let i=a0;i>b0;i+=s)r.push(l[i]);return r};
const $or=(o,i)=>({g:()=>o.f[i],s:x=>o.f[i]=x});
class $N{constructor(d,k,v){this.d=d;this.k=k;this.v=v}}
const $mn=(a,b)=>a instanceof $F||b instanceof $F?($fn(a)===undefined||$fn(b)===undefined?$E("FLET2001",`min expects numbers, found ${$tn(a)} and ${$tn(b)}.`):new $F(Math.min($fn(a),$fn(b)))):$I(a)&&$I(b)?(b<a?b:a):$E("FLET2001",`min expects numbers, found ${$tn(a)} and ${$tn(b)}.`);
const $mx=(a,b)=>a instanceof $F||b instanceof $F?($fn(a)===undefined||$fn(b)===undefined?$E("FLET2001",`max expects numbers, found ${$tn(a)} and ${$tn(b)}.`):new $F(Math.max($fn(a),$fn(b)))):$I(a)&&$I(b)?(b>a?b:a):$E("FLET2001",`max expects numbers, found ${$tn(a)} and ${$tn(b)}.`);
const $er=(c,m)=>({c,m,e:1});
const $pf=()=>typeof matchMedia=="function"&&matchMedia("(hover: none) and (pointer: coarse)").matches?Math.min(screen.width,screen.height)>=600?"tablet":"mobile":"desktop";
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

const $te=x=>x instanceof $Thr?x.v:x instanceof RangeError&&/call stack/.test(x.message)?$er("FLET2027","The page ran out of room for calls: a function calls itself too deep."):x&&typeof x.code=="string"?$er(x.code,String(x.message).startsWith(x.code+": ")?String(x.message).slice(x.code.length+2):String(x.message)):$er("FLET3000",String(x&&x.message||x));
const $msg=v=>v&&v.e===1?v.c+": "+v.m:v instanceof $O?$S(v):String(v);

const DOMT={Element:()=>typeof Element!="undefined"?Element:null,Node:()=>typeof Node!="undefined"?Node:null,
Text:()=>typeof Text!="undefined"?Text:null,DocumentFragment:()=>typeof DocumentFragment!="undefined"?DocumentFragment:null,
Event:()=>typeof Event!="undefined"?Event:null,Document:()=>typeof Document!="undefined"?Document:null};

const INTT={Int8:[-128,127],Int16:[-32768,32767],Int32:[-2147483648,2147483647],UInt8:[0,255],Byte:[0,255],UInt16:[0,65535],
UInt32:[0,4294967295],UInt64:[0,9223372036854775807n]};
const ABSENT=/^(Set|Deque|PriorityQueue|SortedSet|SortedMap|SlotMap|PersistentList|PersistentMap|Future|Length|LengthUnit|Worker|WorkerChannel|Result)(<|$)/;
const $rt=t=>{let d=0;for(let i=7;i<t.length;i++){const c=t[i];if(c=="<"||c=="(")d++;else if(c==">"||c==")")d--;
else if(c==","&&d==0)return[t.slice(7,i),t.slice(i+1,-1).trim()]}return["Any","Any"]};

const $is=(v,t)=>{
if(t.startsWith("fun(")||t[0]=="("&&!t.endsWith("?")||t=="Function"&&!TYPES.has(t))return typeof v=="function";
if(t.endsWith("?"))return v===null||$is(v,t.slice(0,-1));
if(t.startsWith("Optional<"))return v===null||$is(v,t.slice(9,-1));
if(t=="Any")return v!==null;
if(t=="Null"||t=="Void")return v===null;
if(v instanceof $R)return t[0]=="\x1f"&&v.d.k==t.slice(0,t.indexOf("\x1e"));
if(v instanceof $O)return v.c.n==t||v.c.a.includes(t);
if(v instanceof $Q)return t.split("<")[0]==v.q;if(v instanceof $W)return /^Future(<|$)/.test(t);if(v instanceof $Y)return $tq(v)==t;
if(v instanceof $N)return v.d.n=="Result"&&t.startsWith("Result<")?$is(v.v[0],$rt(t)[v.d.k[v.k]=="Ok"?0:1]):v.d.n==t;
switch(t){case"Int":case"Int64":return $I(v);case"Float":case"Float64":case"Number":return $I(v)||v instanceof $F;
case"Float32":return $I(v)||v instanceof $F&&!(Math.abs(v.f)>3.4028234663852886e38&&Number.isFinite(v.f));
case"Duration":case"Angle":return v instanceof $F;case"String":return typeof v=="string";case"Bool":return typeof v=="boolean";
case"Json":return $tn(v)=="Json";case"Error":return v!==null&&v.e===1}
if(INTT[t])return $I(v)&&v>=INTT[t][0]&&v<=INTT[t][1];
if(/^(Read)?List(<|$)/.test(t))return Array.isArray(v);
if(/^(Read)?Map(<|$)/.test(t))return v instanceof Map;
const k=DOMT[t]?DOMT[t]():undefined;
if(k)return v instanceof k;
if(t[0]=="\x1f"||TYPES.has(t)||ABSENT.test(t))return false;
if(t=="Style"||t=="__ui.Style")return typeof v=="string";
return k===undefined||v!==null&&typeof v=="object"};
let TYPES=new Set;
const $dn=t=>t.replace(/\x1f[^\x1e]*\x1e/g,"");
const $ty=v=>{if(v!==null&&typeof v=="object")for(const n of["Element","Text","DocumentFragment","Document","Event"]){const k=DOMT[n]();if(k&&v instanceof k)return n}return $tq(v)};
const QK=["Set","Deque","PriorityQueue","PersistentList","PersistentMap","SortedSet","SortedMap","SlotMap"];
let QF=null;
class $Q{constructor(q){this.q=q;this.v=0;this.l=[];this.x=[];this.k=new Map;this.n=0}}
const $hk=k=>{if(k===null||typeof k!="object")return typeof k=="string"&&k.charCodeAt(0)==0?"\0s"+k:k;
if(k instanceof $F)return Number.isSafeInteger(k.f)?k.f:"\0f"+$fs(k.f);
const p=l=>l.map(x=>{const h=$hk(x);return typeof h+":"+(typeof h=="object"&&h?"#"+$oid(h):String(h).length+":"+h)}).join("\0");
if(k instanceof $R||k instanceof $N)return"\0r"+(k.d.k&&typeof k.d.k=="string"?k.d.k:k.d.n)+"\0"+(k instanceof $N?k.k:"")+"\0"+p(k.v);
if(k instanceof $O)return k.c.m.equals||k.c.m.hashCode?$ho(k):k.c.s?"\0o"+k.c.n+"\0"+p(k.f):k;
return k instanceof $Q&&k.q[1]=="e"?"\0"+k.q+"\0"+(k.q=="PersistentList"?p(k.l):[...k.k.values()].map(p).sort().join("\0\0")):k};
const $qv=c=>{c.v++;c.s=null};
const KEYS=new Map,GONE=new FinalizationRegistry(h=>{const r=KEYS.get(h);if(r&&!r.deref())KEYS.delete(h)});
const $kc=k=>{const h=$hk(k);if(h===k||typeof h!="string")return h;let r=KEYS.get(h)?.deref();if(!r){r=k=$sv(k);KEYS.set(h,new WeakRef(k));GONE.register(k,h)}return r};
const $ko=k=>k!==null&&typeof k=="object";
const $mz=(c,n,k,x)=>{k=$kc(k);const h=c.has(k);if(n=="get")return h?c.get(k):x;if(n=="set")c.set(k,x);else if(n=="remove"&&h)c.delete(k);else return h;$V(c);return n=="set"?x:true};
const $my=(c,k)=>$mz(c,"containsKey",k)?$mz(c,"get",k):$E("FLET2502",`Map does not contain key '${$Sh(k)}'.`);
const $hf=h=>{h^=h>>>16;h=Math.imul(h,0x85EBCA6B);h^=h>>>13;h=Math.imul(h,0xC2B2AE35);return(h^h>>>16)>>>0};
const $hm=(a,n)=>(a^n+0x9E3779B9+(a<<6)+(a>>>2))>>>0;
const $ht=s=>{let h=2166136261;for(let i=0;i<s.length;i++){const c=s.charCodeAt(i);h=Math.imul(Math.imul(h^c&255,16777619)^c>>>8,16777619)}return $hf(h)};
const UNITS=["px","em","rem","vw","vh","%","fr"],HB=new DataView(new ArrayBuffer(8));
const $hn=f=>{if(!f)return 0;HB.setFloat64(0,f);return((Number.isNaN(f)?0:HB.getInt32(4))^HB.getInt32(0)&(Number.isNaN(f)?0x7FF00000:-1))>>>0};
const $hs=(k,l)=>l.reduce((h,x)=>$hm(h,$hv(x)),$hf(0x51ED270B+k));
const $hv=k=>{if(k===null)return 0;const f=$fn(k);if(f!==undefined)return $hn(f);if(typeof k=="string")return $ht(k);if(typeof k=="boolean")return $hm($hf(0x51ED270B+1),k?1:0);
if(k instanceof $R||k instanceof $N){const e=k instanceof $N;return k.v.reduce((h,x)=>$hm(h,$hv(x)),[k.d.n,...e?[k.d.k[k.k]]:[]].reduce((h,x)=>$hm(h,$ht(x)),$hf(0x51ED270B+(e?14:15))))}
if(k instanceof $Q&&k.q=="PersistentList")return $hs(20,k.l);if(k instanceof $Q&&k.q=="PersistentMap")return $hm($hf(0x51ED270B+21),[...k.k.values()].reduce((n,e)=>n+$hm($hv(e[0]),$hv(e[1]))>>>0,0));
if(k instanceof $Y)return k.f===undefined?$hm($hf(0x51ED270B+12),UNITS.indexOf(k.u)):Math.imul($hn(k.f),0xA5555529)+UNITS.indexOf(k.u)>>>0;
if(k instanceof $O&&!k.c.m.hashCode&&k.c.s)return k.f.reduce((h,x)=>$hm(h,$hv(x)),$hf(0x51ED270B+6));if(k instanceof $O&&k.c.m.hashCode){const h=BigInt.asUintN(64,BigInt($hc(k,"hashCode")));return Number((h^h>>32n)&0xFFFFFFFFn)}return $hf(typeof k=="object"||typeof k=="function"?$oid(k):0)};
const $ho5=(l,s)=>{if(l.length<2||s>30)return l;const b=[],one=[],more=[];for(const e of l)(b[e[1]>>>s&31]||=[]).push(e);for(const g of b)if(g)g.length>1?more.push(...$ho5(g,s+5)):one.push(g[0]);return one.concat(more)};
const $pe=c=>c.o||(c.o=$ho5([...c.k.values()].map(e=>[e,$hf($hv(e[0]))]),0).map(e=>e[0]));
const $qs=c=>c.s||(c.s=c.q=="Set"?[...c.k.values()].map(e=>e[0]):c.q=="PersistentMap"?$pe(c).map(e=>e[0]):c.q=="PriorityQueue"?c.l.slice().sort((a,b)=>a[1]-b[1]||a[2]-b[2]).map(e=>e[0]):c.l);
const $qn=c=>c.q=="Set"||c.q=="PersistentMap"?c.k.size:c.l.length;
const $qe=(c,n)=>$E("FLET2507",`${n} requires a non-empty ${c.q}.`);
const $qo=k=>typeof k=="string"||$I(k)||k instanceof $F&&!Number.isNaN(k.f);
const $qa=(c,k)=>$qo(k)&&(!c.l.length||(typeof k=="string")==(typeof c.l[0]=="string"));
const $qp=(c,k)=>{let a=0,b=c.l.length;while(a<b){const m=a+b>>1;if($cmp(c.l[m],k)<0)a=m+1;else b=m}return a};
const $qf=(c,k)=>{if(!$qa(c,k))return-1;const i=$qp(c,k);return i<c.l.length&&$cmp(c.l[i],k)==0?i:-1};
const $qr=(c,a,b)=>{if(!$qo(a)||!$qo(b)||(typeof a=="string")!=(typeof b=="string")||!$qa(c,a))$E("FLET2508",`A ${c.q} range needs two bounds of its own key kind, all numbers or all Strings.`);
const r=new $Q("PersistentList");r.l=c.l.filter(k=>$cmp(k,a)>=0&&$cmp(k,b)<0);return r};
const $qc=c=>{const r=new $Q(c.q);r.l=c.l.slice();r.k=new Map(c.k);return r};
const $qk=(o,n,a)=>{const at=h=>{if(!$I(h)||h<=0)return;const s=Number(h)%4294967296,e=o.k.get(s);return e&&e[0]===Math.floor(Number(h)/4294967296)&&e[1]>=0?[s,e]:undefined},
off=s=>{const e=o.k.get(s);e[1]=-1;if(e[0]<2147483647){e[0]++;e[2]=o.n;o.n=s+1}};
if(n=="insert"){let s=o.n-1;if(s<0)o.k.set(s=o.k.size,[1,-1,0]);else o.n=o.k.get(s)[2];const e=o.k.get(s);e[1]=o.l.length;o.l.push(a[0]);o.x.push(s);$qv(o);return e[0]*4294967296+s}
if(n=="clear"){if(o.l.length){o.x.forEach(off);o.l=[];o.x=[];$qv(o)}return null}
if(n=="handleAt"){const i=a[0];if(!$I(i)||i<0||i>=o.l.length)$E("FLET2501","handleAt index must be an Int within the SlotMap's length.");const s=o.x[i];return o.k.get(s)[0]*4294967296+s}
const f=at(a[0]);if(n=="contains")return!!f;if(n=="get")return f?o.l[f[1][1]]:null;if(!f)return false;
const p=f[1][1],z=o.l.length-1;if(n=="set")o.l[p]=a[1];else{if(p!=z){o.l[p]=o.l[z];o.x[p]=o.x[z];o.k.get(o.x[p])[1]=p}o.l.pop();o.x.pop();off(f[0])}$qv(o);return true};
const $qm=(o,n,a,prop)=>{const q=o.q;
if(n=="length")return $qn(o);if(n=="isEmpty")return $qn(o)==0;
if(q=="SlotMap")return $qk(o,n,a);if(n=="clear"&&!q.startsWith("Persistent")){o.l=[];o.x=[];o.k=new Map;o.n=0;$qv(o);return null}
switch(q){
case"Set":{const h=$hk(a[0]);switch(n){case"add":if(o.k.has(h))return false;o.k.set(h,[a[0]]);$qv(o);return true;
case"remove":if(!o.k.delete(h))return false;$qv(o);return true;case"contains":return o.k.has(h)}break}
case"Deque":switch(n){case"front":return o.l.length?o.l[0]:$qe(o,"front");case"back":return o.l.length?o.l[o.l.length-1]:$qe(o,"back");
case"pushFront":o.l.unshift(a[0]);$qv(o);return null;case"pushBack":o.l.push(a[0]);$qv(o);return null;
case"popFront":{if(!o.l.length)$qe(o,"popFront()");$qv(o);return o.l.shift()}case"popBack":{if(!o.l.length)$qe(o,"popBack()");$qv(o);return o.l.pop()}}break;
case"PriorityQueue":switch(n){case"push":{const p=$fn(a[1]);if(p===undefined||Number.isNaN(p))$E("FLET3002","push priority must be an Int or a Float other than NaN.");o.l.push([a[0],p,o.n++]);$qv(o);return null}
case"pop":case"peek":{if(!o.l.length)$qe(o,n+"()");let i=0;for(let j=1;j<o.l.length;j++)if(o.l[j][1]<o.l[i][1]||o.l[j][1]==o.l[i][1]&&o.l[j][2]<o.l[i][2])i=j;
const r=o.l[i][0];if(n=="pop"){o.l.splice(i,1);$qv(o)}return r}}break;
case"SortedSet":case"SortedMap":{const m=q=="SortedMap";switch(n){case"first":return o.l.length?o.l[0]:$qe(o,"first");case"last":return o.l.length?o.l[o.l.length-1]:$qe(o,"last");
case"add":case"set":{if(!$qa(o,a[0]))$E("FLET2508",`A ${q} orders numbers or Strings, one kind per collection, and cannot hold '${$ty(a[0])}' ${$Sh(a[0])} here.`);const i=$qp(o,a[0]),h=i<o.l.length&&$cmp(o.l[i],a[0])==0;
if(!h){o.l.splice(i,0,a[0]);if(m)o.x.splice(i,0,a[1]);$qv(o)}else if(m){o.x[i]=a[1];$qv(o)}return m?a[1]:!h}
case"remove":{const i=$qf(o,a[0]);if(i<0)return false;o.l.splice(i,1);if(m)o.x.splice(i,1);$qv(o);return true}
case"contains":case"containsKey":return $qf(o,a[0])>=0;case"get":{const i=$qf(o,a[0]);return i<0?a.length>1?a[1]:null:o.x[i]}
case"floor":{if(!$qa(o,a[0]))return null;const i=$qp(o,a[0]);return i<o.l.length&&$cmp(o.l[i],a[0])==0?o.l[i]:i>0?o.l[i-1]:null}
case"ceiling":{if(!$qa(o,a[0]))return null;const i=$qp(o,a[0]);return i<o.l.length?o.l[i]:null}case"range":return $qr(o,a[0],a[1])}break}
case"PersistentList":{const l=o.l;switch(n){case"get":{const i=$ix(l.length,a[0]);return i<0?a.length>1?a[1]:null:l[i]}
case"add":case"set":case"removeAt":{const r=$qc(o);if(n=="add")r.l.push(a[0]);else{const i=$ix(l.length,a[0]);if(i<0)$E("FLET2501","PersistentList index must be an Int within bounds.");if(n=="set")r.l[i]=a[1];else r.l.splice(i,1)}return r}
case"removeLast":{const r=$qc(o);if(!r.l.length)$qe(o,"removeLast()");r.l.pop();return r}
case"toList":return l.slice();case"contains":return $li(l,a[0])>=0;case"last":return l.length?l[l.length-1]:$qe(o,"last");case"first":return l.length?l[0]:$qe(o,"first")}break}
case"PersistentMap":{const h=$hk(a[0]);switch(n){case"get":return o.k.has(h)?o.k.get(h)[1]:a.length>1?a[1]:null;case"containsKey":return o.k.has(h);
case"set":{const r=$qc(o);r.k.set(h,[a[0],a[1]]);return r}case"remove":{const r=$qc(o);r.k.delete(h);return r}
case"toMap":return $M($pe(o))}break}}
$E("FLET3004",`Type '${q}' has no ${prop?"property":"method"} '${n}'.`)};
const $ql=i=>$E("FLET2509",`SlotMap has no live value for handle '${$Sh(i)}': it was removed, or never issued.`);
const $qg=(c,i)=>{if(c.q=="PersistentMap"||c.q=="SortedMap"){const f=c.q=="SortedMap"?$qf(c,i):-1,h=c.k.get($hk(i));return f>=0?c.x[f]:h?h[1]:$E("FLET2502",`${c.q} does not contain key '${$Sh(i)}'.`)}
if(c.q=="Deque"||c.q=="PersistentList"){const j=$ix(c.l.length,i);return j<0?$E("FLET2501",`${c.q} index must be an Int within bounds.`):c.l[j]}if(c.q=="SlotMap")return $qk(c,"contains",[i])?$qk(c,"get",[i]):$ql(i);$E("FLET2503",`Type '${c.q}' does not support indexing.`)};
const $qw=(c,i,v)=>{if(c.q=="Deque"){const j=$ix(c.l.length,i);if(j<0)$E("FLET2501","Deque index must be an Int within bounds.");c.l[j]=v;$qv(c)}else if(c.q=="SortedMap")$qm(c,"set",[i,v]);else if(c.q=="SlotMap"){if(!$qk(c,"set",[i,v]))$ql(i)}else $E("FLET2503",`Type '${c.q}' does not support indexed assignment.`);return v};
const $qz=k=>{QF=QF||{m:$qm,g:$qg,w:$qw,s:$qs,n:$qn,d:$qd};return new $Q(QK[k])};
let SHOWN=null;
const $Sh=v=>{if(SHOWN)return $ds(v,0);if(typeof v=="string"&&v.length<16371)return v;SHOWN={n:16370,e:4096,a:new Set,l:false};try{return $ds(v,0)}finally{SHOWN=null}};
const $da=t=>{const c=SHOWN;if(c.l||!t)return"";if(t.length<=c.n){c.n-=t.length;return t}let p=t.slice(0,c.n);if(/[\ud800-\udbff]$/.test(p))p=p.slice(0,-1);c.l=true;c.n=0;return p+"<output-limit>"};
const $dl=(v,o,l,z,d,f)=>{const c=SHOWN;let t=$da(o);for(let i=0;i<l.length&&!c.l;i++){if(i)t+=$da(", ");if(!c.l)t+=f?f(l[i]):$ds(l[i],d+1)}return c.l?t:t+$da(z)};
const $ds=(v,d)=>{const c=SHOWN;if(c.l)return"";if(d>=256||!c.e){c.l=true;c.n=0;return"<output-limit>"}c.e--;
if(v===null)return $da("null");if(typeof v=="function")return $da("<function>");if(typeof v!="object")return $da(String(v));if(v instanceof $F)return $da($fs(v.f));
if(v instanceof $W)return $da("<future>");if(v instanceof $Y)return $da((v.f===undefined?"":$fs(v.f))+v.u);if(v.e===1)return $da("Error(")+$da(v.c)+$da("): ")+$da(v.m);
const list=Array.isArray(v),named=v instanceof $R||v instanceof $N;if(!list&&!named&&!(v instanceof Map||v instanceof $O||v instanceof $Q))return $da($S(v));
if(named&&v instanceof $N&&!v.v.length)return $da(v.d.k[v.k]);
if(c.a.has(v))return $da(list?"[...]":v instanceof Map?"{...}":v instanceof $Q?QF.d(v,d,true):"<cycle>");c.a.add(v);
const pair=e=>$ds(e[0],d+1)+$da(": ")+$ds(e[1],d+1);let t;
if(list)t=$dl(v,"[",v,"]",d);else if(v instanceof Map)t=$dl(v,"{",[...v],"}",d,pair);else if(named)t=$dl(v,(v instanceof $R?v.d.n:v.d.k[v.k])+"(",v.v,")",d);
else if(v instanceof $Q)t=QF.d(v,d);else if(v.c.m.toString)t=$ds($hc(v,"toString"),d+1);else t=v.c.s?$dl(v,v.c.n+"(",v.f,")",d+1):$da("<"+v.c.n+" #"+v.i+">");
c.a.delete(v);return t};
const $tq=v=>v instanceof $Q?v.q:v instanceof $Y?v.f===undefined?"LengthUnit":"Length":v instanceof $W?"Future":$tn(v);
const $tb=v=>v instanceof $Q?QF.n(v)>0:v instanceof $W||$t(v);
const $qd=(c,d,cycle)=>{const q=c.q,b=/Set$|Map$/.test(q)&&q!="SlotMap",o=q+(b?"{":"["),z=b?"}":"]",pair=e=>$ds(e[0],d+1)+$da(": ")+(q=="PriorityQueue"?$da($fs(e[1])):$ds(e[1],d+1));
return cycle?o+"..."+z:q=="SortedMap"?$dl(c,o,c.l.map((k,i)=>[k,c.x[i]]),z,d,pair):q=="PersistentMap"?$dl(c,o,$pe(c),z,d,pair):q=="PriorityQueue"?$dl(c,o,c.l.slice().sort((a,b)=>a[1]-b[1]||a[2]-b[2]),z,d,pair):$dl(c,o,$qs(c),z,d)};
class $W{constructor(){this.r=null;this.w=[];this.t=0}}
let SLEEPS=0;const LOST=[];const $wu=f=>{LOST.push(f);setTimeout($wl)};
const $wl=()=>{if(!SLEEPS)for(const f of LOST.splice(0))if(!f.o){const m="A Future failed and nothing awaited it: "+$msg(f.r.v[0]);console.error("froglet: FLET2032: "+m);const e=new Error(m);e.code="FLET2032";throw e}};
let RESULT={n:"Result",k:["Ok","Err"]};
const $fa=(v,t)=>(typeof v=="number"||typeof v=="bigint")&&t.startsWith("Float")?new $F(Number(v)):v;
class $Y{constructor(f,u){this.f=f;this.u=u}}
const $yf=(f,u)=>Number.isFinite(f)?new $Y(f,u):$E("FLET2003","Length arithmetic overflow.");
const $yx=(o,a,b)=>{const x=$fn(a),y=$fn(b);
if(a instanceof $Y&&b instanceof $Y&&(o=="+"||o=="-"))return a.u!==b.u?$E("FLET2001",`Length arithmetic requires matching units, found '${a.u}' and '${b.u}'.`):$yf(o=="+"?a.f+b.f:a.f-b.f,a.u);
if(a instanceof $Y&&y!==undefined&&(o=="*"||o=="/"))return o=="/"&&y===0?$E("FLET2002","Division by zero."):$yf(o=="*"?a.f*y:a.f/y,a.u);
if(b instanceof $Y&&x!==undefined&&o=="*")return $yf(x*b.f,b.u);
$E("FLET2001",`Operator '${o}' is not defined for '${$tq(a)}' and '${$tq(b)}'.`)};
const $xa=(o,a,b)=>a instanceof $Y||b instanceof $Y?$yx(o,a,b):$X(o,a,b);
const $xe=(a,b)=>{if(a===b)return!(a instanceof $F)||$q(a,b);if(typeof a!="object"||typeof b!="object"||a===null||b===null||a instanceof $F||b instanceof $F)return $q(a,b);
if(a instanceof $R||a instanceof $N)return a.d===b.d&&a.k===b.k&&a.v.every((x,i)=>$xe(x,b.v[i]));if(a instanceof $Y)return b instanceof $Y&&a.u===b.u&&a.f===b.f;
if(a instanceof $O)return b instanceof $O&&a.c===b.c&&(a.c.m.equals?$hc(a,"equals",b)===true:!!a.c.s&&a.f.every((x,i)=>$xe(x,b.f[i])));
return a instanceof $Q&&b instanceof $Q&&a.q==b.q&&a.q[1]=="e"&&$hk(a)===$hk(b)};
const $li=(l,x)=>x===null||typeof x!="object"?$lx(l,x):l.findIndex(y=>$xe(y,x));
const $kv=c=>c!==null&&typeof c=="object"?("F" in c?new $F(Number(c.F)):"L" in c?new $Y(Number(c.L),c.U):"I" in c?BigInt(c.I):null):c;

const $ma=(f,x)=>new $F(f($fu(x)));
const $gv=v=>v instanceof $F?v.f:typeof v=="bigint"?Number(v):Array.isArray(v)?v.map($gv):v instanceof Map?Object.fromEntries([...v].map(([k,x])=>[k,$gv(x)])):v;
const $gr=v=>v===undefined?null:typeof v=="number"&&!Number.isInteger(v)?new $F(v):v;
const $at=v=>v===undefined?v:Number(v);
const $al=(c,n)=>{const l=c instanceof $Q?QF.s(c):Array.isArray(c)?c:$E("FLET3002",`${n} expects a collection of numbers, but received '${$ty(c)}'.`);for(const x of l)if($fn(x)===undefined)$E("FLET3002",`${n} expects a collection of numbers, but it holds a '${$ty(x)}'.`);return l.length?l:$E("FLET2507",`${n}() requires a non-empty collection.`)};
const $nb=(a,b,n)=>{for(const x of[a,b])if($fn(x)===undefined)$E("FLET3002",`${n} expects numbers, but received '${$ty(x)}'.`)};
const $by=b=>Uint8Array.from(b,(x,i)=>$I(x)&&x>=0&&x<=255?Number(x):$E("FLET2005",`fromUtf8 expects bytes from 0 to 255; element ${i} is not one.`));
const NATIVE={"froglet.collection":$qz,"std.toUtf8":s=>[...new TextEncoder().encode($sa(s,"toUtf8 expects a String."))],"std.fromUtf8":b=>new TextDecoder("utf-8",{ignoreBOM:true}).decode($by(b)),"std.json.parse":s=>$fj.parse(s),"std.json.tryParse":s=>$fj.tryParse(s),"std.json.quote":s=>JSON.stringify(s),"std.json.$Json.get":(j,k)=>$fj.get($nn(j),k),"std.json.$Json.at":(j,i)=>$fj.at($nn(j),i),"std.json.$Json.keys":j=>$fj.keys($nn(j)),"std.json.$Json.items":j=>$fj.items($nn(j)),"std.json.$Json.length":j=>$fj.length($nn(j)),"std.json.$Json.text":j=>$fj.text($nn(j)),"std.json.$Json.int":j=>$fj.int($nn(j)),"std.json.$Json.bool":j=>$fj.bool($nn(j)),"std.json.$Json.isString":j=>$fj.kind($nn(j))==3,"std.json.$Json.isNumber":j=>$fj.kind($nn(j))==2,"std.json.$Json.isArray":j=>$fj.kind($nn(j))==4,"std.json.$Json.isObject":j=>$fj.kind($nn(j))==5,"std.str":$Sh,"std.Int":v=>$I(v)?v:$fI(v),"std.Float":v=>new $F($fF(v)),"std.min":(a,b)=>b===undefined?$al(a,"min").reduce((x,y)=>$mn(x,y)):($nb(a,b,"min"),$mn(a,b)),"std.max":(a,b)=>b===undefined?$al(a,"max").reduce((x,y)=>$mx(x,y)):($nb(a,b,"max"),$mx(a,b)),"nativemath.sin":x=>$ma(Math.sin,x),"nativemath.cos":x=>$ma(Math.cos,x),"nativemath.atan2":(y,x)=>new $F(Math.atan2($fu(y),$fu(x))),"nativemath.pow":(x,y)=>new $F($pw($fu(x),$fu(y)))};
const $cmp=(a,b)=>a instanceof $Y&&b instanceof $Y?a.u!==b.u?$E("FLET2001","Length comparison requires matching units."):a.f<b.f?-1:a.f>b.f?1:0:typeof a=="string"&&typeof b=="string"?(a<b?-1:a>b?1:0):$C("<",a,b)?-1:$C(">",a,b)?1:$C("==",a,b)?0:NaN;
const $mem=(o,n,a,prop)=>{
if(typeof o=="string")switch(n){
case"length":return o.length;case"value":return o;
case"contains":return o.includes($sa(a[0],"contains expects a String argument."));case"startsWith":return o.startsWith(a[0]);
case"endsWith":return o.endsWith(a[0]);case"indexOf":return o.indexOf(a[0]);case"substring":return $ss(o,a[0],a[1]);case"replace":return $sr(o,a[0],a[1]);case"trim":return $st(o);
case"toLower":return $sl(o);case"toString":return o}
else if(Array.isArray(o))switch(n){
case"length":return o.length;case"last":return $ll(o);
case"first":return o.length?o[0]:$E("FLET2507","first requires a non-empty List.");
case"add":return $la(o,a[0]);case"insert":{const i=a[0];if(typeof i!="number"||i<0||i>o.length)$E("FLET3002","insert index must be within the List bounds.");o.splice(i,0,a[1]);$V(o);return null}
case"removeAt":return $lr(o,a[0]);case"remove":{const i=$li(o,a[0]);if(i<0)return false;o.splice(i,1);$V(o);return true}
case"contains":return $li(o,a[0])>=0;case"indexOf":return $li(o,a[0]);case"clear":return $lk(o);case"pop":return $lp(o);
case"sort":return a.length?$lo(o,a[0]):$lo(o);case"join":return o.map(x=>$sa(x,"join expects a List of Strings.")).join(a.length?$sa(a[0],"join expects a String separator."):"");case"find":{for(const x of o)if($t(a[0](x)))return x;return null}case"count":return a.length?o.filter(x=>$t(a[0](x))).length:o.length;case"slice":return $ls(o,a[0]??null,a[1]??null,null)}
else if(o instanceof Map)switch($ko(a[0])?"":n){
case"length":return o.size;case"containsKey":return $mh(o,a[0]);
case"get":return a.length>1?$mg(o,a[0],a[1]):$mg(o,a[0]);case"set":return $ms(o,a[0],a[1]);case"remove":return $mr(o,a[0]);
case"clear":return $mk(o);case"values":return[...o.values()]}
else if(o instanceof $F||$I(o))switch(n){
case"isNaN":return o instanceof $F&&Number.isNaN(o.f)}
else if(o instanceof $R){const i=o.d.f.indexOf(n);if(i>=0&&prop)return o.v[i]}
else if(o instanceof $O){const i=o.c.fn.indexOf(n);if(i>=0&&prop)return o.f[i];const m=o.c.m[n];if(m!==undefined)return m(o,...a)}
else if(o instanceof $Q)return QF.m(o,n,a,prop);
else if(o instanceof $Y&&prop&&(n=="value"||n=="unit"))return n=="value"?new $F(o.f):new $Y(undefined,o.u);
else if(o instanceof $W)switch(n){case"cancel":{if(!o.t||o.r)return false;clearTimeout(o.t);SLEEPS--;o.t=0;return true}default:return null}
else if(o===null||o===undefined)$E("FLET3004",`Type 'Null' has no ${prop?"property":"method"} '${n}'.`);
else if(o.e===1&&prop&&(n=="code"||n=="message"))return n=="code"?o.c:o.m;
else if(ArrayBuffer.isView(o))switch(n){
case"length":return o.length;case"get":case"set":{const i=a[0];if(!(i>=0&&i<o.length))$E("FLET2501","The index is outside the array.");
if(n=="set"){o[i]=$gv(a[1]);return null}return o instanceof Float32Array?new $F(o[i]):o[i]}
case"fill":o.fill($gv(a[0]),$at(a[1]),$at(a[2]));return null}
else if(typeof o=="object"||typeof o=="function"){const v=o[n];if(prop)return $gr(v);if(typeof v=="function")return $gr(v.apply(o,a.map($gv)))}
$E("FLET3004",`Type '${$ty(o)}' has no ${prop?"property":"method"} '${n}'.`)};

export function run(M){
if(typeof document!="undefined"){const r=document.documentElement;r.setAttribute("data-platform","web");r.setAttribute("data-form-factor",$pf())}
const C=Int32Array.from(M.code);
const map=M.ops.map(n=>{const i=OPS.indexOf(n);if(i<0)throw new Error("froglet: unknown operation "+n);return i});
for(let i=0;i<C.length;i+=3)C[i]=map[C[i]];
const K=M.consts.map($kv);
const G=[];for(let i=0;i<M.globals;i++)G.push({v:null});
const RD=M.records.map(r=>({n:r[0],f:r[1],fl:r[2],k:r[3]}));
const ED=M.enums.map(e=>({n:e[0],k:e[1]}));
RESULT=ED.find(e=>e.n=="Result")||RESULT;
const FN=M.funcs.map(f=>{const cell=new Uint8Array(Math.max(f[3],1));for(const s of f[4])cell[s]=1;
return{n:f[0],e:f[1],p:f[2],l:f[3],cap:f[4],caps:f[5],pt:f[6],rt:f[7],cell}});
const TY=M.types.map(t=>({t,ok:t=="Int"||t=="Int64"?$I:t=="String"?v=>typeof v=="string":t=="Bool"?v=>typeof v=="boolean":v=>$is(v,t),f:t.startsWith("Float")}));
const CD=M.classes.map(c=>({n:c[0],a:c[1],fn:c[2].map(x=>x[0]),fd:c[2],m:Object.create(null),s:c[4]}));
TYPES=new Set([...CD.flatMap(c=>[c.n,...c.a]),...ED.map(e=>e.n)]);
CD.forEach((c,i)=>{const ms=M.classes[i][3];for(const k in ms){const id=ms[k];c.m[k]=(r,...a)=>exec(id,[r,...a],null)}
c.f=()=>c.fd.map(d=>d[2]==1?[]:d[2]==2?new Map:d[2]>2?NATIVE["froglet.collection"](d[2]-3):$kv(d[1]))});
const NT=[];for(const id in M.natives){const n=M.natives[id];NT[id]=NATIVE[n]||((...a)=>$E("FLET3301",`${n} is not in the page written by this frog yet.`))}
const FV=[];
const mk=(fid,cs)=>{const F=FN[fid];if(!cs.length&&FV[fid])return FV[fid];const f=(...a)=>exec(fid,a,cs);
Object.defineProperty(f,"length",{value:F.p});if(!cs.length)FV[fid]=f;return f};
const exec=(fid,args,cs)=>frame(FN[fid],args,cs);
const frame=(F,args,cs)=>{
const L=new Array(F.l);for(let i=0;i<F.l;i++)L[i]=i<args.length?args[i]===undefined?null:args[i]:null;
for(let i=0;i<F.pt.length;i++)if(F.pt[i]>=0){const t=TY[F.pt[i]];if(!t.ok(L[i]))$E("FLET2005",`Argument ${i+1} of '${F.n}' expects '${$dn(t.t)}', but received '${$ty(L[i])}'.`);if(t.f)L[i]=$fa(L[i],"Float")}
const cell=F.cell;for(const s of F.cap)L[s]={v:L[s]};
const S=[];let ip=F.e,H=null,CE=null;
for(;;){try{for(;;){const o=C[ip*3],a=C[ip*3+1],b=C[ip*3+2];ip++;
switch(o){
case 0:S.push(K[a]);break;
case 1:S.push(G[a].v);break;
case 2:G[a].v=S.pop();break;
case 3:S.push(cell[a]?L[a].v:L[a]);break;
case 4:if(cell[a])L[a].v=S.pop();else L[a]=S.pop();break;
case 7:S.push($or(S.pop(),a));break;
case 9:{const i=S.pop(),c=S.pop();S.push(c instanceof $Q?{g:()=>QF.g(c,i),s:x=>QF.w(c,i,x)}:c instanceof Map&&$ko(i)?{g:()=>$my(c,i),s:x=>$mz(c,"set",i,x)}:$xr(c,i));break}
case 10:S.push(S.pop().g());break;
case 12:{const v=S.pop();S.pop().s(v);break}
case 13:{const t=K[a],v=S[S.length-1];if(!$is(v,t)&&!(v===null&&t=="Any"))$E("FLET2005",`Expected a value of type '${$dn(t)}', found '${$ty(v)}'${v instanceof $R?" (record type identity does not match)":""}.`);S[S.length-1]=$fa(v,t);break}
case 15:S.push($sv(S.pop()));break;
case 16:S.push(S[S.length-1]);break;
case 17:{const y=S.pop(),x=S.pop();S.push($xa("+",x,y));break}
case 18:{const y=S.pop(),x=S.pop();S.push($xa("-",x,y));break}
case 19:{const y=S.pop(),x=S.pop();S.push($xa("*",x,y));break}
case 20:{const y=S.pop(),x=S.pop();S.push($xa("/",x,y));break}
case 21:{const y=S.pop(),x=S.pop();S.push($xa("%",x,y));break}
case 22:{const v=S.pop();S.push(v instanceof $Y?new $Y(-v.f,v.u):$N0(v));break}
case 23:S.push(!$tb(S.pop()));break;
case 24:{const y=S.pop(),x=S.pop();S.push($xe(x,y));break}
case 25:{const y=S.pop(),x=S.pop();S.push(!$xe(x,y));break}
case 26:{const y=S.pop(),x=S.pop();S.push($cmp(x,y)<0);break}
case 27:{const y=S.pop(),x=S.pop();S.push($cmp(x,y)<=0);break}
case 28:{const y=S.pop(),x=S.pop();S.push($cmp(x,y)>0);break}
case 29:{const y=S.pop(),x=S.pop();S.push($cmp(x,y)>=0);break}
case 30:S.push($tb(S.pop()));break;
case 31:ip=a;break;
case 32:if(!$tb(S.pop()))ip=a;break;
case 33:{const v=S.splice(S.length-b,b);S.push(exec(a,v,null));break}
case 34:{const v=S.splice(S.length-b,b),r=S.pop();S.push($mem(r,K[a],v,false));break}
case 35:{const v=S.splice(S.length-b,b),r=NT[a](...v);S.push(r===undefined?null:r);break}
case 36:S.push(new $O(CD[a]));break;
case 38:S.push(S.pop().f[a]);break;
case 41:S.push(S.splice(S.length-a,a));break;
case 42:{const v=S.splice(S.length-2*a,2*a),m=new Map;for(let i=0;i<v.length;i+=2)m.set($kc(v[i]),v[i+1]);S.push(m);break}
case 43:{const i=S.pop(),c=S.pop();S.push(c instanceof $Q?QF.g(c,i):c instanceof Map?$my(c,i):typeof c=="string"?(()=>{const j=$ix(c.length,i);return j<0?$E("FLET2501","String index must be an Int within bounds."):c[j]})():$gi(c,i));break}
case 45:{const s=S.pop(),e=S.pop(),f=S.pop(),l=S.pop();S.push($ls(l,f,e,s));break}
case 46:{const c=S.pop();S.push(c instanceof $Q?c.v:$iv(c));break}
case 47:{const v=S.pop(),c=S.pop();S.push(c instanceof $Q?c.v!==v?$ic(c,v):QF.n(c):$ic(c,v));break}
case 48:{const v=S.pop(),i=S.pop(),c=S.pop();S.push(c instanceof $Q?c.v!==v?$ic(c,v):QF.s(c)[i]:$ii(c,i,v));break}
case 54:S.push($mem(S.pop(),K[a],[],true));break;
case 55:{const v=S.splice(S.length-b,b),r=S.pop();S.push($mem(r,K[a],v,false));break}
case 56:{const v=S.pop();if(F.rt<0)return v;const t=TY[F.rt];if(!t.ok(v))$E("FLET2006",`Function '${F.n}' expects return type '${$dn(t.t)}', but returned '${$ty(v)}'.`);return t.f?$fa(v,"Float"):v}
case 57:S.pop();break;
case 58:return null;
case 60:{const T=FN[a],c=T.caps.map(([k,s])=>k==0?L[s]:k==1?cs[s]:G[s]);S.push(mk(a,c));break}
case 70:{const d=RD[a],v=S.splice(S.length-b,b);for(const i of d.fl)v[i]=$fa(v[i],"Float");S.push(new $R(d,v));break}
case 72:S.push($sv(S.pop().v[a]));break;
case 75:{const c=$qz(a-17);if(b==1){const s=S.pop();if(s instanceof $Q&&s.q==c.q){S.push(s);break}if(a==20)c.l=Array.isArray(s)?s.slice():s instanceof $Q&&(s.q=="Set"||s.q=="Deque")?$qs(s).slice():$E("FLET2503",`A PersistentList cannot be built from a value of type '${$tq(s)}'.`);else if(s instanceof Map)for(const[k,x]of s)c.k.set($hk(k),[k,x]);else $E("FLET2503",`A PersistentMap cannot be built from a value of type '${$tq(s)}'.`)}S.push(c);break}
case 81:{const v=S.pop(),i=S.pop(),c=S.pop();S.push(c instanceof $Q&&(c.q=="SortedMap"||c.q=="PersistentMap")?c.v!==v?$ic(c,v):c.q=="SortedMap"?c.x[i]:$pe(c)[i][1]:c instanceof Map?$iw(c,i,v):$E("FLET2503",`Type '${$ty(c)}' has no values to iterate: for (key, value in …) takes a Map, SortedMap or PersistentMap.`));break}
default:$E("FLET3301",`The operation ${OPS[o]} is not in the page written by this frog yet.`)}}}
catch(x){if(!H||!H.length)throw x;const v=$te(x);let h=null;
while(H.length){const c=H.pop();if(c.t=="Any"||c.t=="Any?"||(c.t=="Error"?v.e===1||v instanceof $O&&$is(v,"Error"):$is(v,c.t))){h=c;break}}
if(!h)throw x;S.length=h.sp;S.push(v);(CE||(CE=[])).push(v);ip=h.ip}}};
const fail=x=>{const e=$te(x);try{for(const h of M.errors||[])exec(h,[e],[])}catch{}console.error("froglet: "+(e instanceof $O&&$is(e,"Error")?$S($mem(e,"code",[],true))+": "+$S($mem(e,"message",[],true)):$msg(e)));throw x};
try{frame({e:M.top,l:M.topLocals,p:0,cap:[],caps:[],pt:[],rt:-1,cell:new Uint8Array(Math.max(M.topLocals,1))},[],[])}catch(x){fail(x)}
try{if(M.start>=0)exec(M.start,[],[]);else if(M.app>=0)$fl.append(document.body,exec(M.app,[],[]))}catch(x){fail(x)}
return{call:(name,...a)=>{const i=FN.findIndex(f=>f.n==name);return i<0?undefined:exec(i,a,[])}}}
