// Fetches a file, and hands its text to the screen.
const tell = (name, data) =>
  document.dispatchEvent(new MessageEvent(name, { data }));

globalThis.froglet = {
  async send(channel, file) {
    const answer = await fetch(file);
    tell("came", await answer.text());
  },
};
