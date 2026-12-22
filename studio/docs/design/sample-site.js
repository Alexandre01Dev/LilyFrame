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
.phone .foot{padding:18px 20px;font-size:14px}
.site .how{display:grid;grid-template-columns:1fr 1fr 1fr;gap:40px;padding:48px 56px 56px;background:#f3ede0}.site .how b{display:block;font-size:64px;letter-spacing:-.04em;line-height:1;margin-bottom:12px}.phone .how{display:block;padding:26px 20px}.phone .how b{font-size:40px;margin-bottom:4px}.phone .how div+div{margin-top:20px}`;
const how=`<section class="how"><div><b>1 t</b>of wheat milled each week, from two farms.</div><div><b>20 h</b>of slow rise before the oven.</div><div><b>9 km</b>from the field to the stone.</div></section>`;
const page2=p=>sitePage(p).replace('<footer class="foot">',how+'<footer class="foot">');
