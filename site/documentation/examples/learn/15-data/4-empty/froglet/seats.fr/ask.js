// Va chercher un fichier, et remet son texte à l’écran.
const tell = (name, data) =>
  document.dispatchEvent(new MessageEvent(name, { data }));

// Joue un serveur qui est loin.
const wait = (ms) => new Promise((go) => setTimeout(go, ms));

globalThis.froglet = {
  async send(channel, file) {
    await wait(1500);
    try {
      const answer = await fetch(file, {
        signal: AbortSignal.timeout(5000),
      });
      if (!answer.ok) throw new Error(answer.status);
      tell("came", await answer.text());
    } catch (error) {
      tell("failed", error.message);
    }
  },
};
