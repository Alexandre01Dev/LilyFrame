// Ten lines between the screen and Node: what one says goes to the other.
addEventListener('load', () => {
  const { node } = window.lilyframe;
  const { id } = node.start({ main: 'backend.js' });
  node.listen(id, {
    onMessage: (text) => window.postMessage(text),
    onStderr: (text) => console.error(text),
    onExit: () => window.postMessage('Node has stopped'),
  });
  window.froglet = { send: (channel, text) => node.send(id, text) };
});
