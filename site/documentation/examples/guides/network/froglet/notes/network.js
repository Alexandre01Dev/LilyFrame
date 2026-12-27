// The screen says which address; the answer goes back to it as a message.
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
