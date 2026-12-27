// L’écran dit l’adresse ; la réponse lui revient comme un message.
window.froglet = {
  send: async (channel, address) => {
    try {
      const answer = await fetch(address);
      const page = await answer.json();
      postMessage(page.extract);
    } catch (error) {
      postMessage(String(error));
    }
  },
};
