// On the web: the same small counter as a page, beside the same one with Vue, Svelte and React.
import { WEB } from './data.js'
const WORDS = {
  en: { title: 'And lighter on the web.', lead: 'The same small counter, with each of them: this is what your visitor loads. And the same project gives you the desktop app too.', bytes: 'bytes', names: { lily: ['LilyFrame', 'in .fletx'], vue: ['Vue', '3.5.48'], svelte: ['Svelte', '5.63.0'], react: ['React and React DOM', '19.3.1'] }, go: 'See LilyFrame{work}', how: 'On this counter, every file served, compressed with gzip level 9. LilyFrame on 28\u00a0December\u00a02026, the others on the 26th and 27th.' },
  fr: { title: 'Et plus léger sur le web.', lead: 'Le même petit compteur, avec chacun d’eux\u00a0: voici ce que charge votre visiteur. Et le même projet donne aussi l’app de bureau.', bytes: 'octets', names: { lily: ['LilyFrame', 'en .fletx'], vue: ['Vue', '3.5.48'], svelte: ['Svelte', '5.63.0'], react: ['React et React DOM', '19.3.1'] }, go: 'Voir LilyFrame{work}', how: 'Sur ce compteur, tous les fichiers livrés, compressés en gzip niveau 9. LilyFrame le 28\u00a0décembre\u00a02026, les autres le 26 et le 27.' },
}
export function onweb(root, { lang }) {
  const t = WORDS[lang], count = v => v.toLocaleString(lang) + '\u00a0' + t.bytes
  root.innerHTML = `<h2 id="onweb-name">${t.title}</h2><p class="lead">${t.lead}</p>
<ul class="compare" role="list" aria-labelledby="onweb-name" style="--max:70000">${Object.entries(WEB).map(([k, v]) => `<li${k === 'lily' ? ' class="ours"' : ''} style="--v:${v}"><span class="name">${t.names[k][0]}<small>${t.names[k][1]}</small></span><i class="bar"></i><b>${count(v)}</b></li>`).join('')}</ul>
<p class="onweb-end"><a class="button" href="../web/?lang=${lang}">${t.go}</a><span class="measured">${t.how}</span></p>`
  return () => {}
}
