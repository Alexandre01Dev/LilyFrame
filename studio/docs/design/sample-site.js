// The page being edited in every picture: Alder Mill, a small bakery site.
const mill = `<svg viewBox="0 0 300 300" aria-hidden="true"><g fill="none" stroke="#1c1b18" stroke-width="7"><circle cx="150" cy="150" r="118"/><circle cx="150" cy="150" r="88"/><circle cx="150" cy="150" r="20" fill="#1c1b18"/>${[...Array(12)].map((_,i)=>`<path d="M150 62V20" transform="rotate(${i*30} 150 150)"/><path d="M150 130V62" stroke-width="4" transform="rotate(${i*30} 150 150)"/>`).join("")}</g></svg>`;
const breads = [["Wednesday loaf","Wheat, rye, 20 h rise","1 kg","€6.40"],["Seeded tin","Sunflower, flax, oats","700 g","€5.20"],["Buckwheat round","Naturally gluten free","500 g","€5.80"],["Butter brioche","Saturday only","400 g","€7.00"]];
function sitePage(phone){return `<div class="site ${phone?"phone":""}">
<header class="top"><b>Alder Mill</b><nav><a>Bread</a><a>Flour</a><a>Visit</a></nav></header>
<section class="hero"><div><h1 class="s-title">Ground on Tuesday.<br>Baked on Wednesday.</h1><p class="s-lead">We mill one tonne of wheat a week and sell what comes out of the oven.</p><a class="s-cta">Order for Wednesday</a></div><div class="wheel">${mill}</div></section>
<section class="list"><h2>This week's bread</h2>${breads.map(b=>`<div class="row"><strong>${b[0]}</strong><span>${b[1]}</span><em>${b[2]}</em><i>${b[3]}</i></div>`).join("")}</section>
<footer class="foot"><span>Mill Lane 4, open Wednesday to Saturday, 8:00 to 13:00</span></footer></div>`}
const siteCSS = `.site{width:1200px;background:#fff;color:#1c1b18;font:18px/1.45 "Inter",system-ui;letter-spacing:-.005em}
.site .top{display:flex;justify-content:space-between;align-items:center;padding:26px 56px}.site .top b{font-size:22px}.site nav{display:flex;gap:32px}
.site .hero{background:#f6cf4a;margin:0 24px;padding:56px 32px 56px;display:flex;justify-content:space-between;align-items:center}
.site h1{font-size:76px;line-height:1.02;letter-spacing:-.035em;margin:0;font-weight:700}
.site .s-lead{font-size:22px;max-width:520px;margin:24px 0 32px}.site .s-cta{display:inline-block;background:#1c1b18;color:#fff;padding:16px 26px;font-weight:600}
.site .wheel svg{width:300px;height:300px;display:block}
.site .list{padding:56px 56px 40px}.site h2{font-size:32px;letter-spacing:-.02em;margin:0 0 20px}
.site .row{display:grid;grid-template-columns:280px 1fr 120px 90px;padding:17px 0;border-top:1.5px solid #1c1b18}.site .row span,.site .row em{color:#5b5850;font-style:normal}.site .row i{font-style:normal;text-align:right;font-variant-numeric:tabular-nums}
.site .foot{background:#1c1b18;color:#fff;padding:26px 56px;font-size:16px}
.site.phone{width:390px;font-size:16px}.phone .top{padding:18px 20px}.phone .top b{font-size:19px}.phone nav{gap:16px;font-size:15px}
.phone .hero{display:block;margin:0 12px;padding:28px 18px}.phone h1{font-size:38px}.phone .s-lead{font-size:17px;margin:16px 0 20px}.phone .s-cta{padding:13px 20px}.phone .wheel{margin-top:22px}.phone .wheel svg{width:150px;height:150px}
.phone .list{padding:30px 20px 24px}.phone h2{font-size:25px;margin-bottom:12px}
.phone .row{grid-template-columns:1fr auto;gap:1px 12px;padding:14px 0}.phone .row em{display:none}.phone .row i{grid-column:2;grid-row:1;font-weight:600}.phone .row span{grid-column:1}
.phone .foot{padding:18px 20px;font-size:14px}`;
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
// the lily pad: the brand's own mark, one colour
const mark=(s=18)=>`<svg width="${s}" height="${s}" viewBox="0 0 20 20"><path d="M10 1.5a8.5 8.5 0 1 0 8.5 8.5H10z" fill="currentColor"/><circle cx="14.4" cy="5.6" r="2.6" fill="currentColor"/></svg>`;
