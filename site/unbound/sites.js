// Les adresses. Ce navigateur visite deux sites, les vrais, servis à côté de cette page : froglet.run et lilyframe.dev. On va
// de l'adresse montrée à la page servie, et retour : un lien suivi dans une page change l'adresse comme sur le vrai site.
import { LANGUE, mots } from './mots.js';

/** Le site de Froglet est-il servi à la même adresse que celui-ci ? Sinon, ses pages sont sur le web comme les autres. */
export const FROGLET = false;
const RACINE = new URL('/', import.meta.url), LILY = new URL('../', import.meta.url).pathname;

/** `hote` : son nom. `dossier` : où il est servi. `tu` : le dossier de sa première page, que ses adresses taisent. `dit` : ceux qu'elles disent. `perdue` : sa page pour une adresse sans page. `parle` : il attend sa langue dans l'adresse. */
const SITES = [
  { hote: 'lilyframe.dev', dossier: LILY, tu: 'home', dit: /./, parle: true },
  FROGLET && { hote: 'froglet.run', dossier: '/', tu: LANGUE, dit: /^([a-z]{2}(-\w+)?|shared|try)(\/|$)/, perdue: `/${LANGUE}/404.html` },
].filter(Boolean);
/** Les onglets du départ, qui sont aussi les favoris. Le dernier est devant. */
export const DEPART = [
  ...(FROGLET ? [{ url: 'https://froglet.run/', titre: 'Froglet' }, { url: 'https://froglet.run/book', titre: mots.livre }] : [{ url: 'https://lilyframe.dev/scalpel', titre: 'Scalpel' }]),
  { url: 'https://lilyframe.dev/', titre: 'LilyFrame' },
];
/** Où mènent les mots écrits dans la barre d'adresse : sur le web, après une question (outside.js). Un nom de la documentation va dans sa recherche. */
export const RECHERCHE = 'https://html.duckduckgo.com/html/?q=%s', DOCUMENTATION = 'https://froglet.run/search?q=%s';

const vues = new Map([['https://froglet.run/search', `/${LANGUE}/search.html`]]); // une adresse → sa page, quand on la connaît
/** Ce qu'une adresse dit d'une page : `book/index.html` → `book`, `std/list.html` → `std/list`. */
const court = (chemin) => chemin.replace(/(^|\/)index\.html$/, '').replace(/\.html$/, '').replace(/\/$/, '');
const sansLangue = (demande) => demande.replace(new RegExp(`([?&])lang=${LANGUE}(&|$)`), (_, avant, apres) => (apres ? avant : ''));

/** Une page servie ici → l'adresse que le navigateur montre. Null quand elle n'est pas servie ici. */
export function montree(vrai) {
  const url = new URL(vrai);
  if (url.origin !== RACINE.origin) return null;
  const { hote, dossier, tu, parle } = SITES.find((site) => url.pathname.startsWith(site.dossier));
  let chemin = court(url.pathname.slice(dossier.length));
  if (chemin === tu) chemin = '';
  if (chemin.startsWith(`${tu}/`)) chemin = chemin.slice(tu.length + 1);
  const adresse = `https://${hote}/${chemin}`;
  vues.set(adresse, url.pathname);
  return adresse + (parle ? sansLangue(url.search) : url.search) + url.hash;
}
/** Une adresse demandée → { adresse, vrai, sinon, perdue } : telle qu'elle sera montrée, sa page, les autres places où elle peut être, puis celle du site quand elle n'est nulle part. Null pour tout autre site. */
export function servie(demandee) {
  let url;
  try { url = new URL(demandee); } catch { return null; }
  const site = /^https?:$/.test(url.protocol) && SITES.find(({ hote }) => url.hostname.replace(/^www\./, '') === hote);
  if (!site) return null;
  const { hote, dossier, tu, dit, parle, perdue = '' } = site;
  const chemin = court(url.pathname.slice(1)), adresse = `https://${hote}/${chemin}`;
  const page = dossier + (!chemin ? tu : dit.test(chemin) ? chemin : `${tu}/${chemin}`);
  // (`book` est un dossier, `std/list` un fichier : on essaie dans cet ordre, et l'autre ensuite.)
  let pages = [`${page}/index.html`, `${page}.html`];
  if (chemin.includes('/')) pages.reverse();
  if (/\.\w+$/.test(chemin)) pages = [page, dossier + chemin];
  if (vues.has(adresse)) pages = [vues.get(adresse)];
  const langue = parle && !/[?&]lang=/.test(url.search) ? `${url.search ? '&' : '?'}lang=${LANGUE}` : '';
  const [vrai, ...sinon] = pages.map((une) => new URL(une + url.search + langue + url.hash, RACINE).href);
  return { adresse: adresse + url.search + url.hash, vrai, sinon, perdue: perdue && new URL(perdue, RACINE).href };
}
