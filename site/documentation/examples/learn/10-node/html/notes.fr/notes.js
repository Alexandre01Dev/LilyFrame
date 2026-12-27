const $ = (id) => document.getElementById(id);

addEventListener('load', () => {
  const { node } = window.lilyframe;
  const { id } = node.start({ main: 'backend.js' });
  node.listen(id, {
    onMessage: (text) => { $('said').textContent = text; },
    onStderr: (text) => console.error(text),
    onExit: () => { $('said').textContent = 'Node s’est arrêté'; },
  });
  $('ask').addEventListener('click', () => node.send(id, $('text').value));
});
