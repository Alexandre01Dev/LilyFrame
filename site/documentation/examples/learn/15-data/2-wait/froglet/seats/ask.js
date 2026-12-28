// Fetches a file, and hands its text to the screen.
const tell = (name, data) =>
  document.dispatchEvent(new MessageEvent(name, { data }));

// Plays a server that is far away.
const wait = (ms) => new Promise((go) => setTimeout(go, ms));

globalThis.froglet = {
  async send(channel, file) {
    await wait(1500);
    const answer = await fetch(file);
    tell("came", await answer.text());
  },
};
