const say = (words) =>
  document.dispatchEvent(
      new MessageEvent('copied', { data: words }));

window.froglet = {
  send(channel, text) {
    navigator.clipboard.writeText(text)
      .then(() => say('Copié.'), () => say('Refusé.'));
  },
};
