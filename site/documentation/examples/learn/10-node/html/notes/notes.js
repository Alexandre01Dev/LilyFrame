const $ = (id) => document.getElementById(id);

addEventListener('load', () => {
  const { node } = window.lilyframe;
  const { id } = node.start({ main: 'backend.js' });
  node.listen(id, {
    onMessage: (text) => { $('said').textContent = text; },
    onStderr: (text) => console.error(text),
    onExit: () => { $('said').textContent = 'Node has stopped'; },
  });
  $('ask').addEventListener('click', () => node.send(id, $('text').value));
});
