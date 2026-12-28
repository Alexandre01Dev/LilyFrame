// Va chercher un fichier, et remet son texte à l’écran.
const tell = (name, data) =>
  document.dispatchEvent(new MessageEvent(name, { data }));

// Joue un serveur qui est loin.
const wait = (ms) => new Promise((go) => setTimeout(go, ms));

globalThis.froglet = {
  async send(channel, file) {
    await wait(1500);
    const answer = await fetch(file);
    tell("came", await answer.text());
  },
};
