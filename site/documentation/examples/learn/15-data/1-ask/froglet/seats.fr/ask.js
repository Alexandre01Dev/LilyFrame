// Va chercher un fichier, et remet son texte à l’écran.
const tell = (name, data) =>
  document.dispatchEvent(new MessageEvent(name, { data }));

globalThis.froglet = {
  async send(channel, file) {
    const answer = await fetch(file);
    tell("came", await answer.text());
  },
};
