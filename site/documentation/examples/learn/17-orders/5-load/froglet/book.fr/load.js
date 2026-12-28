// Va chercher les commandes, et remet leur texte à l’écran.
const tell = (name, data) =>
  document.dispatchEvent(new MessageEvent(name, { data }));

globalThis.froglet = {
  async send(channel, file) {
    try {
      const answer = await fetch(file);
      if (!answer.ok) throw new Error(answer.status);
      tell("came", await answer.text());
    } catch (error) {
      tell("failed", error.message);
    }
  },
};
