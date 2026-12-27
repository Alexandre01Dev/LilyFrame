// Dix lignes entre l’écran et Node : ce que dit l’un va à l’autre.
addEventListener('load', () => {
  const { node } = window.lilyframe;
  const { id } = node.start({ main: 'backend.js' });
  node.listen(id, {
    onMessage: (text) => window.postMessage(text),
    onStderr: (text) => console.error(text),
    onExit: () => window.postMessage('Node s’est arrêté'),
  });
  window.froglet = { send: (channel, text) => node.send(id, text) };
});
