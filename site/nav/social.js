// GitHub and Discord in every bar of the site: the one of nav.js, the ones that are written in Froglet (home, AI, Scalpel), Unbound's and the documentation's.
// Wide windows: a star beside GitHub's mark, then Discord, at the right end. Where the bar becomes a menu: neither in the bar, both at the top of the open menu, with their names.
// The number of stars is asked of GitHub once a day at most, when the page is quiet, without credentials nor referrer. Under ten, or when it does not answer, the word stays.
export const GITHUB = 'https://github.com/Alexandre01Dev/LilyFrame', DISCORD = 'https://discord.gg/3Apmm6ZGmP'
const ASK = 'https://api.github.com/repos/Alexandre01Dev/LilyFrame', KEPT = 'github-stars', DAY = 864e5
const WORDS = { en: { star: 'Star', github: 'LilyFrame on GitHub', stars: 'stars', discord: 'Join LilyFrame on Discord' }, fr: { star: 'Étoile', github: 'LilyFrame sur GitHub', stars: 'étoiles', discord: 'Rejoindre LilyFrame sur Discord' } }
const MARK = '<svg class="mark" viewBox="0 0 16 16" aria-hidden="true"><path d="M8 0C3.58 0 0 3.58 0 8c0 3.54 2.29 6.53 5.47 7.59.4.07.55-.17.55-.38 0-.19-.01-.82-.01-1.49-2.01.37-2.53-.49-2.69-.94-.09-.23-.48-.94-.82-1.13-.28-.15-.68-.52-.01-.53.63-.01 1.08.58 1.23.82.72 1.21 1.87.87 2.33.66.07-.52.28-.87.51-1.07-1.78-.2-3.64-.89-3.64-3.95 0-.87.31-1.59.82-2.15-.08-.2-.36-1.02.08-2.12 0 0 .67-.21 2.2.82.64-.18 1.32-.27 2-.27s1.36.09 2 .27c1.53-1.04 2.2-.82 2.2-.82.44 1.1.16 1.92.08 2.12.51.56.82 1.27.82 2.15 0 3.07-1.87 3.75-3.65 3.95.29.25.54.73.54 1.48 0 1.07-.01 1.93-.01 2.2 0 .21.15.46.55.38A8.01 8.01 0 0 0 16 8c0-4.42-3.58-8-8-8Z"/></svg>'
const STAR = '<svg class="star" viewBox="0 0 24 24" aria-hidden="true"><path d="M12 2.6c.45 0 .86.25 1.06.66l2.5 5.07 5.6.81c.97.14 1.36 1.33.66 2.01l-4.05 3.95.96 5.57c.16.97-.85 1.7-1.71 1.24L12 19.28l-5.02 2.63c-.86.46-1.87-.27-1.71-1.24l.96-5.57-4.05-3.95c-.7-.68-.31-1.87.66-2.01l5.6-.81 2.5-5.07c.2-.41.61-.66 1.06-.66Z"/></svg>'
const CHAT = '<svg class="chat" viewBox="0 0 24 24" aria-hidden="true"><path d="M20.317 4.3698a19.7913 19.7913 0 00-4.8851-1.5152.0741.0741 0 00-.0785.0371c-.211.3753-.4447.8648-.6083 1.2495-1.8447-.2762-3.68-.2762-5.4868 0-.1636-.3933-.4058-.8742-.6177-1.2495a.077.077 0 00-.0785-.037 19.7363 19.7363 0 00-4.8852 1.515.0699.0699 0 00-.0321.0277C.5334 9.0458-.319 13.5799.0992 18.0578a.0824.0824 0 00.0312.0561c2.0528 1.5076 4.0413 2.4228 5.9929 3.0294a.0777.0777 0 00.0842-.0276c.4616-.6304.8731-1.2952 1.226-1.9942a.076.076 0 00-.0416-.1057c-.6528-.2476-1.2743-.5495-1.8722-.8923a.077.077 0 01-.0076-.1277c.1258-.0943.2517-.1923.3718-.2914a.0743.0743 0 01.0776-.0105c3.9278 1.7933 8.18 1.7933 12.0614 0a.0739.0739 0 01.0785.0095c.1202.099.246.1981.3728.2924a.077.077 0 01-.0066.1276 12.2986 12.2986 0 01-1.873.8914.0766.0766 0 00-.0407.1067c.3604.698.7719 1.3628 1.225 1.9932a.076.076 0 00.0842.0286c1.961-.6067 3.9495-1.5219 6.0023-3.0294a.077.077 0 00.0313-.0552c.5004-5.177-.8382-9.6739-3.5485-13.6604a.061.061 0 00-.0312-.0286zM8.02 15.3312c-1.1825 0-2.1569-1.0857-2.1569-2.419 0-1.3332.9555-2.4189 2.157-2.4189 1.2108 0 2.1757 1.0952 2.1568 2.419 0 1.3332-.9555 2.4189-2.1569 2.4189zm7.9748 0c-1.1825 0-2.1569-1.0857-2.1569-2.419 0-1.3332.9554-2.4189 2.1569-2.4189 1.2108 0 2.1757 1.0952 2.1568 2.419 0 1.3332-.946 2.4189-2.1568 2.4189Z"/></svg>'
const out = 'target="_blank" rel="noopener noreferrer"', count = t => `<span class="count"><span>${t.star}</span><b></b></span>`
const say = lang => WORDS[lang] ?? WORDS.en
/** The two at the right end of a wide bar, and the two at the top of the menu of a narrow one. */
export const pair = lang => { const t = say(lang); return `<div class="social"><a class="social-star" href="${GITHUB}" ${out} aria-label="${t.github}" title="${t.github}">${MARK}${STAR}${count(t)}</a><a class="social-chat" href="${DISCORD}" ${out} aria-label="${t.discord}" title="${t.discord}">${CHAT}</a></div>` }
export const rows = lang => { const t = say(lang); return `<div class="social-rows"><a class="social-star" href="${GITHUB}" ${out} aria-label="${t.github}">${MARK}<span>GitHub</span>${STAR}${count(t)}</a><a href="${DISCORD}" ${out}>${CHAT}<span>Discord</span></a></div>` }
// (Unbound's bar and the documentation's become a menu a little earlier than the others; the documentation has a light side: its own colours come first)
export const FACE = `.social{display:flex;align-items:center;gap:4px;margin-left:-6px}.social a{display:flex;align-items:center;justify-content:center;height:40px;border-radius:12px;color:#CFE3E0;text-decoration:none;transition:background-color .16s,color .16s}.social .social-star{gap:7px;padding:0 10px;font:500 15.5px/1 Fira,sans-serif}.social .social-chat{width:40px}.social a:hover{background:#CFE9E424;color:#fff}.social a:focus-visible,.social-rows a:focus-visible{outline:3px solid #FFCF5C;outline-offset:2px}
.social svg,.social-rows svg{display:block;flex:none;fill:currentColor}.social .mark,.social .chat{width:21px;height:21px}.social .star{width:16px;height:16px;color:#FFD27A}
.count{display:grid;align-items:center;justify-items:start;white-space:nowrap}.count>*{grid-area:1/1}.count b{font-weight:500;visibility:hidden}[data-stars] .count b{visibility:visible}[data-stars] .count span{visibility:hidden}
.social-rows{display:none}
@media(max-width:1160px){.social-rows{display:grid;grid-template-columns:1fr 1fr;gap:10px;margin:14px 0 8px}.social-rows a{display:flex!important;align-items:center;justify-content:center;gap:10px;min-height:52px;padding:0 12px!important;border-radius:12px;background:#17414A;color:#EFF7F2;font:500 18px/1.2 Fira,sans-serif;text-decoration:none}.social-rows a:hover{background:#1F525D}.social-rows .mark,.social-rows .chat{width:22px;height:22px;aspect-ratio:auto;border-radius:0}.social-rows .star{width:16px;height:16px;aspect-ratio:auto;border-radius:0;margin-left:2px;color:#FFD27A}.social-rows .count{font-weight:400;font-size:16px;color:#CFE3E0}}
@media(max-width:360px){.social-rows .count{display:none}}
@media(max-width:1120px){.social{display:none}}@media(max-width:1160px){.site-bar .social{display:none}.site-bar .social-rows{grid-column:1/-1}}
.site-bar .social a{color:var(--lf-lead,#CFE3E0)}.site-bar .social a:hover{color:var(--lf-ink,#fff);background:var(--lf-veil,#CFE9E424)}:root[data-theme]:not([data-theme=dark]) .site-bar .star{color:#C08A1E}.site-bar .social-rows a{color:var(--lf-ink,#EFF7F2);background:var(--lf-veilMore,#17414A)}
@media(max-width:1500px){.site-bar .search :is(span,kbd){display:none}.site-bar .search{flex:none;justify-content:center;width:42px;padding:0}}@media(min-width:1161px) and (max-width:1340px){.site-bar .places .version-badge{display:none}}`

const short = (n, lang) => n < 1000 ? String(n) : new Intl.NumberFormat(lang, { maximumFractionDigits: 1 }).format(Math.floor(n / 100) / 10) + (lang === 'fr' ? '\u00a0k' : 'k')
let known = 0
function write(root, lang) {
  if (known < 10) return
  const t = say(lang); for (const a of root.querySelectorAll('.social-star')) { a.dataset.stars = known; a.querySelector('b').textContent = short(known, lang); a.setAttribute('aria-label', `${t.github}, ${new Intl.NumberFormat(lang).format(known)} ${t.stars}`) }
}
async function ask() {
  try {
    const kept = JSON.parse(localStorage.getItem(KEPT) ?? 'null'); if (kept && Date.now() - kept.at < DAY) return kept.count
    let count = 0
    try { const r = await fetch(ASK, { credentials: 'omit', referrerPolicy: 'no-referrer', signal: AbortSignal.timeout(8000) }); if (r.ok) count = +(await r.json()).stargazers_count || 0 } catch {}
    localStorage.setItem(KEPT, JSON.stringify({ count, at: Date.now() })); return count
  } catch { return 0 }
}
/** Shows the number in what is there, once the page is quiet. */
export function stars(root = document, lang = document.documentElement.lang) {
  const go = () => (window.requestIdleCallback ?? (f => setTimeout(f, 1500)))(async () => { known = await ask(); write(root, lang) })
  document.readyState === 'complete' ? go() : addEventListener('load', go, { once: true })
}
/** Puts them in a bar that does not write them itself. `sheet`: what holds the menu of a narrow window; in Froglet's bar it is made again each time the window becomes narrow. */
export function dress(bar, { lang = document.documentElement.lang, sheet = '#nav-sheet' } = {}) {
  if (!bar || bar.querySelector('.social')) return
  if (!document.querySelector('style[data-social]')) document.head.append(Object.assign(document.createElement('style'), { textContent: FACE }))
  document.head.lastElementChild.dataset.social = ''
  bar.insertAdjacentHTML('beforeend', pair(lang))
  const menu = () => { const s = bar.querySelector(sheet); if (s && !s.querySelector('.social-rows')) { s.insertAdjacentHTML('afterbegin', rows(lang)); write(s, lang) } }
  menu(); new MutationObserver(menu).observe(bar, { childList: true }); stars(bar, lang)
}
