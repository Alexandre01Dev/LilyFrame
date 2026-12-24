// outside.js: the rest of the web. This page serves two sites; any other one is asked for only after the visitor has said yes, and is then shown in a
// frame, as it comes. Some refuse to be framed, or keep back a picture, and nothing tells us so: a line under the page offers to open it elsewhere.
import { mots } from './mots.js';

const t = mots.leaving;
/** What a page from outside may do in its frame: everything but take this page's place. */
export const SANDBOX = 'allow-scripts allow-same-origin allow-forms allow-popups allow-popups-to-escape-sandbox';
const google = (host) => /^(www\.)?google\.[a-z.]+$/.test(host);
export const named = (url) => new URL(url).hostname.replace(/^www\./, '');
/** Whether an address is one of the web's, and not a word somebody wrote. */
export const reachable = (url) => { try { const { protocol, hostname } = new URL(url); return /^https?:$/.test(protocol) && /\.[a-z]{2,}$/i.test(hostname); } catch { return false; } };
/** The address that is asked for. Google shows itself in a frame when it is told that it is in one. */
export const asked = (url) => { const to = new URL(url); if (google(to.hostname)) to.searchParams.set('igu', '1'); return to.href; };

let agreed = false;
/** Before leaving for the web: `go` when the visitor says yes (once for the visit), `stay` when they do not. Gives what takes the message away. */
export function leave(tab, url, { go, stay }) {
  if (agreed) { go(); return () => {}; }
  const host = named(url), box = document.createElement('div'), words = google(new URL(url).hostname) && new URL(url).searchParams.get('q');
  box.className = 'leaving';
  box.innerHTML = '<div role="alertdialog" aria-modal="true" aria-labelledby="leaving-title" aria-describedby="leaving-text" tabindex="-1"><h2 id="leaving-title"></h2><p id="leaving-text"></p><div><button type="button" class="go"></button><button type="button" class="stay"></button></div><a target="_blank" rel="noopener noreferrer"></a></div>';
  const $ = (s) => box.querySelector(s), card = $('div');
  $('h2').textContent = words ? t.search(words) : t.title(host); $('p').textContent = t.text; $('.go').textContent = t.go; $('.stay').textContent = t.stay;
  Object.assign($('a'), { href: url, textContent: t.tab });
  const end = () => box.remove(), no = () => { end(); stay(); };
  $('.go').onclick = () => { agreed = true; end(); go(); };
  $('.stay').onclick = no; $('a').onclick = () => setTimeout(no, 0);
  box.onclick = (e) => { if (e.target === box) no(); };
  box.onkeydown = (e) => {
    if (e.key === 'Escape') { e.stopPropagation(); no(); }
    if (e.key !== 'Tab') return;
    const all = [...box.querySelectorAll('button, a')], at = all.indexOf(document.activeElement);
    e.preventDefault(); all[(at + (e.shiftKey ? -1 : 1) + all.length) % all.length].focus();
  };
  tab.boite.append(box);
  if (tab.nav.tenu) card.focus({ preventScroll: true });
  return end;
}
/** The line under a page from outside. */
export function line(url) {
  const box = document.createElement('p'), a = Object.assign(document.createElement('a'), { href: url, target: '_blank', rel: 'noopener noreferrer', textContent: t.tab });
  box.className = 'outside'; box.append(Object.assign(document.createElement('span'), { textContent: t.line(named(url)) }), a);
  return box;
}
