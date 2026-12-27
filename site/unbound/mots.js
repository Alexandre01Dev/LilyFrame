// La langue de cette page (?lang=en ; sinon le français) et ses phrases. Celles du navigateur même sont dans son noyau.
export const LANGUE = new URLSearchParams(location.search).get('lang') === 'en' ? 'en' : 'fr';

const MOTS = {
  fr: {
    locale: 'fr-FR', maj: 'Maj+', livre: 'Apprendre Froglet', menus: 'Menus d’Unbound Browser', relief: 'Relief 3D',
    ailleurs: 'Saisissez l’adresse d’une page web publique.',
    fenetre: 'Dans cette page, le navigateur n’a qu’une fenêtre.', privee: 'Une fenêtre privée s’ouvre dans l’application.',
    dehors: 'Il est avec les téléchargements de votre propre navigateur.', donnees: 'Ce que ces sites gardent est dans votre propre navigateur.',
    certificat: 'Ce site est servi par cette page : il n’a pas de certificat à lui.', servi: 'Ce site est servi par cette page.',
    secrets: 'Ici, le navigateur ne garde pas de mots de passe.', extensions: 'Les extensions s’ajoutent dans l’application.',
    leaving: {
      title: (host) => `Aller sur ${host} ?`, search: (words) => `Chercher « ${words} » avec DuckDuckGo ?`,
      text: 'Le Mac contactera les sites demandés pendant cette visite. LilyFrame affichera les pages publiques en WebGL, sans cookies ni scripts externes.',
      go: 'Y aller', stay: 'Rester ici',
      pageUnavailable: 'Page indisponible dans cette démo',
      failed: 'Certains sites limitent l’accès depuis un navigateur intégré ou demandent une connexion.',
      unavailable: 'Cette démo a besoin de WebGL pour afficher les pages externes.',
    },
    envoi: 'Les envois de formulaires privés sont désactivés dans cette démo.', absent: 'Ce site n’est pas dans cette page',
    apropos: moteur => `LilyFrame dessine les pages externes en WebGL sans exécuter leurs scripts. Les deux sites de démonstration utilisent le navigateur hôte et ${moteur}.`,
  },
  en: {
    locale: 'en-US', maj: 'Shift+', livre: 'Learn Froglet', menus: 'Menus of Unbound Browser', relief: '3D relief',
    ailleurs: 'Enter the address of a public web page.',
    fenetre: 'In this page, the browser has one window only.', privee: 'A private window opens in the app.',
    dehors: 'It is with the downloads of your own browser.', donnees: 'What these sites keep is in your own browser.',
    certificat: 'This site is served by this page: it has no certificate of its own.', servi: 'This site is served by this page.',
    secrets: 'Here, the browser keeps no passwords.', extensions: 'Plugins are added in the app.',
    leaving: {
      title: (host) => `Go to ${host}?`, search: (words) => `Search DuckDuckGo for “${words}”?`,
      text: 'This Mac will contact the sites you visit during this session. LilyFrame will draw public pages in WebGL without cookies or external scripts.',
      go: 'Go', stay: 'Stay here',
      pageUnavailable: 'Page unavailable in this demo',
      failed: 'Some sites restrict access from embedded browsers or require you to sign in.',
      unavailable: 'This demo needs WebGL to display external pages.',
    },
    envoi: 'Private form submissions are disabled in this demo.', absent: 'This site is not in this page',
    apropos: engine => `LilyFrame renders external pages in WebGL without running their scripts. The two demo sites use the host browser and ${engine}.`,
  },
};
export const mots = MOTS[LANGUE];
