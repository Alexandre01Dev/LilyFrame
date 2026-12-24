// Ce que la barre d'adresse trouve pendant qu'on écrit : les vraies pages de la documentation de Froglet, par la recherche du
// site même (son script et son index, que sa page de recherche nomme). Rien n'en est chargé avant la première lettre.
import { LANGUE } from './mots.js';
import { montree, servie } from './sites.js';

let site = null, index = null, vient = null;
/** Elle est prête ; false quand le site n'en a pas. */
export const prepare = () => (vient ??= (async () => {
  const page = servie('https://froglet.run/search').vrai, texte = await (await fetch(page)).text();
  const noms = new DOMParser().parseFromString(texte, 'text/html').querySelector('script[data-finder]').dataset;
  const [script, donnees] = await Promise.all([import(new URL(noms.finder, page)), fetch(new URL(noms.index, page)).then((r) => r.json())]);
  index = script.prepare(donnees, [], LANGUE);
  site = script;
  return true;
})().catch(() => false));

/** Des pages à proposer pour ces mots, écrites comme le noyau écrit les siennes. */
export function pages(ecrit, combien) {
  if (!site || combien < 1) return [];
  return site.find(index, ecrit, combien).hits.slice(0, combien).map(({ id, section, title, page }) => {
    const url = montree(new URL(`/${LANGUE}/${id}.html${section ? `#${encodeURIComponent(section)}` : ''}`, import.meta.url));
    return { kind: 'page', title: title === page ? page : `${page} › ${title}`, about: url.slice('https://'.length), url, id: 0 };
  });
}
/** `std.http`, `list.filter` : écrits comme des adresses, ce sont des noms de la documentation. */
export function nomme(ecrit) {
  if (!index) return false;
  const nom = ecrit.toLowerCase(), point = nom.lastIndexOf('.'), de = nom.slice(0, point), quoi = nom.slice(point + 1);
  const connu = point > 0 && index.names.some(({ fold }) => fold.startsWith(`${de}.`));
  return point > 0 && index.names.some(({ fold, page }) => fold === nom || (fold.split('.').at(-1) === quoi && (connu || page.fold.includes(de))));
}
