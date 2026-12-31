// What works today: a page that is empty until its JavaScript has run, the four lines that wait for it and read it, and what they print.
// The four programs were run as they are here on 28 December 2026, and the pictures are the engine's (shop/ is the page; pictures/ what it drew).
//   code(root, { lang, calm, words }) → { resume(), pause(), over: it is told whole }
import { choice } from '../design/choice/choice.js'
import { clock, pane } from './pane.js'
// the shop's own address, wherever this page is served from
const SHOP = new URL('shop/', import.meta.url), at = lang => SHOP.href + (lang === 'fr' ? '?lang=fr' : '')
/** Each line with the moment it belongs to: 0 what is needed, 1 open, 2 wait, 3 read, 4 print. */
export const PROGRAMS = {
  python: ['Python', a => [[0, 'import lilyframe'], [0, ''], [1, 'page = lilyframe.Page.open('], [1, `    "${a}", 720, 420)`], [2, 'page.wait()'], [3, 'prices = page.run("""'], [3, "    [...document.querySelectorAll('.price')]"], [3, '        .map(p => p.textContent)'], [3, '""")'], [4, 'print(prices)']], l => `[${l.map(p => `'${p}'`).join(', ')}]`],
  node: ['Node', a => [[0, "import { Page } from './lilyframe.mjs';"], [0, ''], [1, 'using page = await Page.open('], [1, `  '${a}',`], [1, '  { width: 720, height: 420 });'], [2, "await page.wait('idle');"], [3, 'const prices = await page.run(`'], [3, "  [...document.querySelectorAll('.price')]"], [3, '    .map(p => p.textContent)'], [3, '`);'], [4, 'console.log(prices);']], l => `[ ${l.map(p => `'${p}'`).join(', ')} ]`],
  java: ['Java', a => [[0, 'import lilyframe.Page;'], [0, 'import lilyframe.View.Until;'], [0, ''], [0, 'void main() {'], [1, '    Page page = Page.open('], [1, `        "${a}",`], [1, '        new Page.Options(720, 420));'], [2, '    page.await(Until.IDLE, Duration.ofSeconds(10));'], [3, '    String[] prices = page.run("""'], [3, "        [...document.querySelectorAll('.price')]"], [3, '            .map(p => p.textContent)'], [3, '        """, String[].class);'], [4, '    IO.println(String.join(", ", prices));'], [0, '}']], l => l.join(', ')],
  csharp: ['C#', a => [[0, 'using LilyFrame.Embed;'], [0, ''], [1, 'using Page page = Page.Open('], [1, `    "${a}",`], [1, '    new ViewOptions { Width = 720, Height = 420 });'], [2, 'page.WaitIdle(10_000);'], [3, 'string[] prices = page.Run<string[]>("""'], [3, "    [...document.querySelectorAll('.price')]"], [3, '        .map(p => p.textContent)'], [3, '    """);'], [4, 'Console.WriteLine(string.Join(", ", prices));']], l => l.join(', ')],
}
const PRICES = { fr: ['18,90 €', '24,50 €', '7,20 €', '9,80 €'], en: ['€18.90', '€24.50', '€7.20', '€9.80'] }
// where the engine drew the four prices, in the page's own pixels (720 by 412)
const SPOTS = { fr: [[168, 151, 87], [509, 151, 87], [168, 335, 68], [509, 323, 74]], en: [[168, 151, 80], [509, 151, 80], [168, 323, 62], [509, 323, 67]] }
const html = s => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/("(?:[^"\\]|\\.)*"|'(?:[^'\\]|\\.)*')/g, '<q>$1</q>') || ' '

export function code(root, { lang, calm, words: w }) {
  root.innerHTML = `<header><h2>${w.title}</h2><p>${w.text}</p></header><div class="choice" role="radiogroup" aria-label="${w.which}">${Object.entries(PROGRAMS).map(([k, [name]]) => `<button type="button" role="radio" data-v="${k}">${name}</button>`).join('')}</div>
  <div class="real"><div class="glass" role="img" aria-label="${w.picture}"></div></div><div class="lines"><pre tabindex="0" aria-label="${w.code}"><code></code></pre><p class="out" role="status"><span>${w.out}</span><samp></samp></p></div><p class="terms">${w.terms} <a href="${w.docs}">${w.more}</a></p>`
  const $ = q => root.querySelector(q), time = clock(calm), box = $('code'), out = $('samp'), glass = $('.glass')
  const src = k => `pictures/shop-${k}-${lang}.webp`, p = pane(glass, { site: SHOP.host, tint: '#2E8B62', html: `<img class="before" src="${src('empty')}" width="720" height="412" alt=""><img class="after" src="${src('full')}" width="720" height="412" alt="">${SPOTS[lang].map(([x, y, b]) => `<i class="mark" style="left:${x / 7.2}%;top:${y / 4.12}%;width:${b / 7.2}%;height:${30 / 4.12}%"></i>`).join('')}` }, time)
  const now = n => { for (const l of box.children) l.classList.toggle('now', +l.dataset.n === n || n === 9 && l.dataset.n !== '0') }
  let which = 'python', begun = false, turn = 0, over = false
  const write = () => { const [, lines] = PROGRAMS[which]; box.innerHTML = lines(at(lang)).map(([n, s]) => `<span data-n="${n}">${html(s)}</span>`).join('') }
  async function run() {
    time.drop(); begun = true; over = false; const me = ++turn; for (const m of p.page.querySelectorAll('.mark')) m.classList.remove('on'); p.root.classList.remove('full', 'busy'); out.textContent = ''; now(-1); await time.wait(500)
    now(1); await p.play([['open'], ['wait', 1100]]); now(2); await p.play([['load', 1500], ['wait', 500]]); now(3)
    for (const m of p.page.querySelectorAll('.mark')) { m.classList.add('on'); await time.wait(300) } await time.wait(300); now(4); await time.wait(300); out.textContent = PROGRAMS[which][2](PRICES[lang]); await time.wait(1200); now(9); over = me === turn
  }
  choice($('.choice'), v => { which = v; write(); run() }, which); write(); out.textContent = PROGRAMS[which][2](PRICES[lang]); now(9)
  return { resume() { time.hold(false); if (!begun) run() }, pause() { time.hold(true) }, get over() { return over } }
}
