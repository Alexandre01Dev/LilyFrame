// Ce qui change parce que le navigateur est dans une page web, et cela seul. Ce qui ne peut pas exister ici n'est pas montré,
// ou le navigateur le dit, avec sa propre ligne : rien n'est imité.
import { DEPART, RECHERCHE } from './sites.js';
import { LANGUE, mots } from './mots.js';

const LANGUES = ['fr-FR', 'fr-BE', 'en-GB', 'en-US'];
const nommee = (tag) => { try { return new Intl.DisplayNames([tag], { type: 'language', languageDisplay: 'standard' }).of(tag); } catch { return tag; } };
/** Le moteur qui fait vraiment tourner les pages ici : celui du navigateur du visiteur. */
const moteur = () => (/Firefox\//.test(navigator.userAgent) ? 'SpiderMonkey' : /Chrom(e|ium)\//.test(navigator.userAgent) ? 'V8' : 'JavaScriptCore');

/** Une commande de la fenêtre que rien ici ne peut faire → ce que le navigateur en dit. */
const REFUS = {
  'new-window': mots.fenetre, 'tab-window': mots.fenetre, 'tab-out': mots.fenetre, 'windows-together': mots.fenetre, 'private-window': mots.privee,
  'open-file': mots.dehors, reveal: mots.dehors, 'certificate-show': mots.certificat, 'site-clear': mots.donnees, passwords: mots.secrets, plugins: mots.extensions,
};
/** Les réglages auxquels quelque chose obéit ici. */
const PARTIES = new Set(['general', 'appearance', 'relief', 'reader', 'tabs', 'start', 'search', 'languages']);
const SANS = new Set(['startup', 'startupPage', 'froglet', 'glass', 'glassKind', 'glassWindow', 'glassCards', 'closeLast', 'sleepTabs', 'searchEngine', 'searchCustom', 'language']);

/** Les raccourcis que tout navigateur garde pour lui : une page web ne les reçoit pas. */
const GARDES = /^(⌘[TNW]|⇧⌘[TN])$/;
const raccourci = (dit, mac) => {
  if (GARDES.test(dit)) return '';
  return mac ? dit : dit.replace(/^([⇧⌥⌃]*)⌘/, (_, avant) => `Ctrl+${avant.includes('⇧') ? mots.maj : ''}${avant.includes('⌥') ? 'Alt+' : ''}`);
};

export const ici = {
  /** Ce qu'une commande de la fenêtre ne peut pas faire ici, en une phrase ; rien quand elle le peut. */
  refuse({ type, name }) {
    if (type === 'page') return REFUS[name] && ['passwords', 'plugins'].includes(name) ? REFUS[name] : '';
    return type === 'passwords' || type === 'plugins' ? '' : REFUS[type] || '';
  },
  /** Ce que le noyau donne à montrer, sans ce qui n'existe pas ici. */
  montre(canal, data) {
    if (canal === 'sheet') {
      if (data.name === 'tab' || data.name === 'group') return { ...data, leaves: false, windows: [] };
      if (data.name === 'site') return { ...data, safety: mots.servi, kinds: [] };
    }
    if (canal === 'page' && data.route === 'settings' && data.data) {
      const { sections, list } = data.data;
      return { ...data, data: { ...data.data, sections: sections.filter(({ id }) => PARTIES.has(id)), list: list.filter(({ id }) => !SANS.has(id)) } };
    }
    return data;
  },
  /** Ce qu'une de ses fenêtres écrit et qui serait faux ici : les raccourcis qui n'arrivent pas jusqu'à une page web, ou écrits pour un autre clavier ; qui dessine les pages. */
  relit(win, mac) {
    const doc = win.document;
    const relis = () => {
      for (const { firstChild: dit } of doc.querySelectorAll('.moss-keys')) if (dit && dit.data && dit.data.includes('⌘')) dit.data = raccourci(dit.data, mac);
      for (const { firstChild: dit } of doc.querySelectorAll('p.moss-about')) if (dit && dit.data && dit.data.includes('FrogLight')) {
        dit.data = mots.apropos(moteur());
      }
      for (const e of doc.querySelectorAll('[title*="⌘"]')) e.title = e.title.replace(/ \(([^)]*⌘[^)]*)\)/, (_, dit) => (raccourci(dit, mac) ? ` (${raccourci(dit, mac)})` : ''));
    };
    new win.MutationObserver(relis).observe(doc.body, { childList: true, subtree: true });
    relis();
  },
  /** Couper, copier, coller, tout choisir, dans la page de l'onglet. */
  edite(o, quoi) {
    if (!o.win) return; // (une page du dehors : elle a ses propres touches)
    o.win.focus();
    o.win.document.execCommand({ cut: 'cut', copy: 'copy', paste: 'paste', select: 'selectAll' }[quoi]);
  },
  /** L'ordinateur, tel que le noyau le demande au départ. */
  systeme: (mac) => ({
    locale: mots.locale, platform: mac ? 'darwin' : 'linux', hidden: false, home: '', downloads: '', engine: moteur(), able: false, rounds: true, turns: true, dark: matchMedia('(prefers-color-scheme: dark)').matches,
    vault: false, zone: -new Date().getTimezoneOffset(), languages: LANGUES.map((tag) => ({ tag, name: nommee(tag) })),
  }),
  /** Ses fichiers, comme un premier jour : ses réglages (sombre, dans la langue de cette page), et les pages du départ dans ses favoris. */
  fichiers: () => ({
    settings: JSON.stringify({ theme: 'dark', interface: LANGUE, closeLast: 'newtab', sleepTabs: 0, bookmarksBar: 'never', searchEngine: 'custom', searchCustom: RECHERCHE, reliefOwn: true }),
    bookmarks: JSON.stringify(DEPART.map(({ url, titre }, n) => ({ id: 10 + n, in: 1, title: titre, url, at: Date.now() }))), // (`in` 1 : la barre de favoris)
    plugins: JSON.stringify(['performance', 'inspector', 'compare'].map((id) => ({ id, kind: 'own', enabled: false }))), // (Ses outils qui mesurent un vrai moteur : le noyau ne les propose plus.)
    sites: '', history: '', downloads: '', session: '', filters: '', lists: [],
  }),
};
