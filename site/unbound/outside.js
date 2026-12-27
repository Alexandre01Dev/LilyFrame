// First contact with an outside site requires the visitor’s agreement.
import { mots } from './mots.js';

const t = mots.leaving;
export const named = (url) => new URL(url).hostname.replace(/^www\./, '');
/** Whether an address is one of the web's, and not a word somebody wrote. */
export const reachable = (url) => { try { const { protocol, hostname, username, password, port } = new URL(url); return !username && !password && !port && /^https?:$/.test(protocol) && /\.[a-z]{2,}$/i.test(hostname); } catch { return false; } };
let agreed = false, searches = false;
/** Before leaving for the web: `go` when the visitor says yes (once for the visit), `stay` when they do not. Gives what takes the message away. */
export function leave(tab, url, { go, stay }) {
  const destination = new URL(url);
  const words = destination.hostname === 'html.duckduckgo.com' && destination.searchParams.get('q');
  if (words ? searches : agreed) { go(); return null; }
  const host = named(url), box = document.createElement('div');
  box.className = 'leaving';
  box.innerHTML = '<div role="alertdialog" aria-modal="true" aria-labelledby="leaving-title" aria-describedby="leaving-text" tabindex="-1"><h2 id="leaving-title"></h2><p id="leaving-text"></p><div><button type="button" class="go"></button><button type="button" class="stay"></button></div></div>';
  const $ = (s) => box.querySelector(s), card = $('div');
  $('h2').textContent = words ? t.search(words) : t.title(host); $('p').textContent = t.text; $('.go').textContent = t.go; $('.stay').textContent = t.stay;
  const end = () => box.remove(), no = () => { end(); stay(); };
  $('.go').onclick = () => { agreed = true; if (words) searches = true; end(); go(); };
  $('.stay').onclick = no;
  box.onclick = (e) => { if (e.target === box) no(); };
  box.onkeydown = (e) => {
    if (e.key === 'Escape') { e.stopPropagation(); no(); }
    if (e.key !== 'Tab') return;
    const all = [...box.querySelectorAll('button')], at = all.indexOf(document.activeElement);
    e.preventDefault(); all[(at + (e.shiftKey ? -1 : 1) + all.length) % all.length].focus();
  };
  tab.boite.append(box);
  if (tab.nav.tenu) card.focus({ preventScroll: true });
  return end;
}
