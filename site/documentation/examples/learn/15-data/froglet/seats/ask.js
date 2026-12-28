// Fetches a file, and hands its text to the screen.
const tell = (name, data) =>
  document.dispatchEvent(new MessageEvent(name, { data }));

// Plays a server that is far away.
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
