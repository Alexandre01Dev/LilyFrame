// La langue de cette page (?lang=en ; sinon le français) et ses phrases. Celles du navigateur même sont dans son noyau.
export const LANGUE = new URLSearchParams(location.search).get('lang') === 'en' ? 'en' : 'fr';

const MOTS = {
  fr: {
    locale: 'fr-FR', maj: 'Maj+', livre: 'Apprendre Froglet', menus: 'Menus d’Unbound Browser', relief: 'Relief 3D',
    ailleurs: 'Une page web ne peut pas en ouvrir une autre comme celle-ci. L’application Unbound Browser, elle, ouvre tout le web.',
    fenetre: 'Dans cette page, le navigateur n’a qu’une fenêtre.', privee: 'Une fenêtre privée s’ouvre dans l’application.',
    dehors: 'Il est avec les téléchargements de votre propre navigateur.', donnees: 'Ce que ces sites gardent est dans votre propre navigateur.',
    certificat: 'Ce site est servi par cette page : il n’a pas de certificat à lui.', servi: 'Ce site est servi par cette page.',
    secrets: 'Ici, le navigateur ne garde pas de mots de passe.', extensions: 'Les extensions s’ajoutent dans l’application.',
    envoi: 'Ces sites sont servis par cette page : rien n’y est envoyé.', absent: 'Ce site n’est pas dans cette page',
    apropos: (moteur) => `Dans cette page web, c’est votre navigateur qui dessine les pages, et ${moteur} qui exécute leurs scripts. La fenêtre et les décisions d’Unbound Browser sont celles du vrai : elles sont écrites en Froglet.`,
  },
  en: {
    locale: 'en-US', maj: 'Shift+', livre: 'Learn Froglet', menus: 'Menus of Unbound Browser', relief: '3D relief',
    ailleurs: 'A web page cannot open another one like this. The Unbound Browser app opens the whole web.',
    fenetre: 'In this page, the browser has one window only.', privee: 'A private window opens in the app.',
    dehors: 'It is with the downloads of your own browser.', donnees: 'What these sites keep is in your own browser.',
    certificat: 'This site is served by this page: it has no certificate of its own.', servi: 'This site is served by this page.',
    secrets: 'Here, the browser keeps no passwords.', extensions: 'Plugins are added in the app.',
    envoi: 'These sites are served by this page: nothing is sent to them.', absent: 'This site is not in this page',
    apropos: (moteur) => `In this web page, your own browser draws the pages, and ${moteur} runs their scripts. The window and the decisions of Unbound Browser are those of the real one: they are written in Froglet.`,
  },
};
export const mots = MOTS[LANGUE];
