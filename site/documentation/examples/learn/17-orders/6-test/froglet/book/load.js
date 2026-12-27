// Fetches the orders, and hands their text to the screen.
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
