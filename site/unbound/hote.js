// L'hôte d'Unbound Browser dans une page web : ce que le cœur du navigateur lui dit de faire, une petite fonction pour chaque
// commande, comme live/commands.cjs dans le navigateur. Ce qui n'a pas de sens dans une page web est dans ici.js, qui le dit.
import { Navigateur, MAC } from './navigateur.js';
import { ici } from './ici.js';
import { DEPART, servie } from './sites.js';
import { mots } from './mots.js';

/** L'onglet d'une commande, quand il est encore là. */
const sur = (nav, id, puis) => { const o = nav.onglets.find((un) => un.id === id); if (o) puis(o); };
const accelerateur = ({ key = '', run }) => {
  const parts = key.split('+');
  return { shift: parts.includes('Shift'), alt: parts.includes('Alt'), touche: parts.at(-1), run };
};
/** Un fichier donné au visiteur, un fichier choisi par lui. */
const donne = (nom, fichier) => { const a = Object.assign(document.createElement('a'), { download: nom, href: URL.createObjectURL(fichier) }); a.click(); setTimeout(() => URL.revokeObjectURL(a.href), 1000); };
/** Tenu par une autre page (embed.js), il prend toute la place qu'elle lui donne. */
const SEUL = document.documentElement.hasAttribute('data-seul');
const choisit = (accept, puis) => { const champ = Object.assign(document.createElement('input'), { type: 'file', accept }); champ.onchange = async () => champ.files[0] && puis(await champ.files[0].text()); champ.click(); };

export const FAIRE = {
  // ---- La fenêtre. ----
  ui(nav, { channel, data }) {
    nav.ui[channel] = channel === 'lean' ? nav.relief.entier(data) : channel === 'suggest' ? nav.propose(data) : ici.montre(channel, data);
    if (channel === 'float') nav.flottant = !['', 'notice', 'find'].includes(data.what);
    if (channel === 'look') nav.boite.style.setProperty('--cadre', data.colours.back1);
    for (const nom of ['fenetre', 'dessus', 'devant']) nav.donne(nom, channel);
  },
  float: (nav, place) => (nav.flottante = place),
  room: (nav, { top, left, right, bottom }) => (nav.place = { top, left, right, bottom }),
  panes: (nav, { list }) => (nav.panneaux = list),
  card: (nav, { round, mat }) => (nav.carte = { round, mat }),
  cards(nav, { shown, deep, list, ms }) {
    if (shown) nav.apercu.suite({ deep, list, ms });
    nav.cartes = shown;
  },
  relief(nav, donne) {
    nav.devant ??= nav.calque('devant', 'devant');
    nav.relief.suite(donne);
  },
  'relief-by': (nav, { dx, dy }) => nav.relief.avance(dx, dy),
  title: (nav, { text }) => (nav.fenetre.title = text ? `${text} — Unbound Browser` : 'Unbound Browser'),
  focus: (nav, { what }) => (nav.voeu = { champ: what }),
  keys: (nav, { to }) => (nav.voeu = { cles: to === 'page' ? 'page' : 'fenetre' }),
  wake: (nav, { in: ms }) => setTimeout(() => nav.dis('wake'), ms),
  /** Un double-clic sur la barre : il prend toute la page, puis revient à sa place. */
  maximize: (nav) => SEUL || nav.boite.classList.toggle('plein'),
  menu: (nav, { menu }) => (nav.raccourcis = menu.flatMap(({ items }) => items).filter(({ key }) => /[A-Z,]$/.test(key || '')).map(accelerateur)),
  configure(nav, { to }) {
    nav.theme(to.theme === 'dark' || (to.theme === 'system' && matchMedia('(prefers-color-scheme: dark)').matches));
  },

  // ---- Les onglets. ----
  order(nav, { ids, active }) {
    const rang = (o) => ids.indexOf(o.id) + 1 || ids.length + 1;
    nav.onglets.sort((x, y) => rang(x) - rang(y));
    const o = nav.onglets.find((un) => un.id === active) || null;
    if (o !== nav.actif) nav.devantLui(o);
  },
  open: (nav, { url, front, after, from = '', into = 0, asks = '' }) => nav.ouvre({ url, background: !front, after: nav.onglets.find((o) => o.id === after), into, asks, de: from }),
  load(nav, { id, url, replace = false, wake = false }) {
    sur(nav, id, (o) => {
      if (o === nav.actif) nav.voeu ??= { cles: 'page' };
      o.charge(url, { replace: replace || wake });
    });
  },
  close(nav, { id }) {
    sur(nav, id, (o) => {
      nav.onglets.splice(nav.onglets.indexOf(o), 1);
      if (nav.actif === o) nav.actif = null;
      o.fini();
    });
  },
  message: (nav, { id, message }) => sur(nav, id, (o) => o.montreMessage(message)),
  sleep: (nav, { id }) => sur(nav, id, (o) => o.dort()),
  go: (nav, { id, by, text }) => (text !== undefined ? nav.commande({ type: 'address', text }) : sur(nav, id, (o) => o.va(by))),
  stop: (nav, { id }) => sur(nav, id, (o) => o.arrete()),
  reload: (nav, { id }) => sur(nav, id, (o) => o.encore()),
  zoom: (nav, { id, percent }) => sur(nav, id, (o) => (o.zoom = percent / 100)),
  find: (nav, { id, ...donne }) => sur(nav, id, (o) => o.partie('find', donne)),
  reader: (nav, { id, ...donne }) => sur(nav, id, (o) => o.partie('reader', donne)),
  edit: (nav, { id, do: quoi }) => sur(nav, id, (o) => ici.edite(o, quoi)),

  // ---- Ce qui est dehors. ----
  /** Ouvert dans le navigateur du visiteur : un site d'ici, à l'endroit où il est servi. */
  external: (nav, { url }) => /^(https?|mailto):/i.test(url) && open((servie(url) || { vrai: url }).vrai, '_blank', 'noopener'),
  copy: (nav, { text }) => navigator.clipboard?.writeText(text),
  'write-as': (nav, { name, text }) => donne(name, new Blob([text])),
  /** Un fichier d'un site d'ici : demandé, puis donné au visiteur, parmi les téléchargements de son propre navigateur. */
  async download(nav, { id, url, name }) {
    const but = servie(url), dit = (state, plus) => nav.dis('download', { id, state, ...plus });
    try {
      const reponse = but && (await fetch(but.vrai));
      if (!reponse || !reponse.ok) return dit('failed', { why: but ? `HTTP ${reponse.status}` : mots.absent });
      const morceaux = await reponse.blob(), type = reponse.headers.get('content-type') || '';
      const nom = nav.demande('file-name', { disposition: '', name, url, type });
      dit('going', { received: 0, total: morceaux.size, path: `/${nom}` });
      donne(nom, morceaux);
      dit('done', { received: morceaux.size, total: morceaux.size, path: `/${nom}` });
    } catch { dit('failed', { why: 'ERR_FAILED' }); }
  },
  'open-file': (nav) => nav.annonce(ici.refuse({ type: 'open-file' })),
  reveal: (nav) => nav.annonce(ici.refuse({ type: 'reveal' })),
  pick(nav, { what }) {
    if (what === 'settings') choisit('.json', (text) => nav.dis('picked', { what, text }));
    if (what === 'bookmarks') choisit('.html,.htm', (text) => nav.dis('picked', { what, text }));
  },
};

// ---- Il commence. ----
const boite = document.querySelector('#poste');
const nav = new Navigateur(boite, FAIRE, ici);
nav.commence = true;
nav.dis('window', { full: true, filled: 0, said: false }); // (Sans les trois boutons du système : ce n'est pas une de ses fenêtres.)
nav.mesure();
nav.dis('start', { system: ici.systeme(MAC), files: ici.fichiers(), address: DEPART.at(-1).url });
nav.dis('window', { full: true, filled: 0, said: false });
for (const { url, titre } of DEPART.slice(0, -1)) nav.ouvre({ url, titre, background: true });
nav.commande({ type: 'move-tab', id: nav.actif.id, to: DEPART.length }); // (Celui de devant est chargé d'abord ; sa place est la dernière.)
matchMedia('(prefers-color-scheme: dark)').addEventListener('change', (e) => nav.dis('dark', { on: e.matches }));
setInterval(() => nav.enPause || nav.dis('minute', { zone: -new Date().getTimezoneOffset() }), 60000);

// ---- La page qui le tient, quand il est dans la sienne (embed.js) : elle l'arrête, elle le relance, elle apprend qu'il est là. ----
let voulue = false, prete = false;
const repos = () => nav.pause((voulue && prete) || document.hidden);
const dit = () => parent !== window && parent.postMessage({ unbound: 'ready' }, '*');
document.addEventListener('visibilitychange', repos);
addEventListener('message', ({ source, data }) => {
  if (source !== parent || !data || !data.unbound) return;
  if (data.unbound === 'ready?' && prete) dit();
  if (data.unbound === 'pause' || data.unbound === 'resume') { voulue = data.unbound === 'pause'; repos(); }
});
const image = () => Promise.race([new Promise(requestAnimationFrame), new Promise((r) => setTimeout(r, 400))]);
await nav.premiere;
await image();
await image();
prete = true;
repos();
dit();

// (Le reste se prépare quand la première page est là : les autres du départ, l'une après l'autre, puis la barre du relief.)
const reste = setInterval(() => {
  if (nav.enPause || nav.onglets.some((o) => o.charge_)) return;
  const o = nav.onglets.find((un) => un.promis);
  if (o) return o.vient();
  nav.devant ??= nav.calque('devant', 'devant');
  clearInterval(reste);
}, 300);
export { nav };
