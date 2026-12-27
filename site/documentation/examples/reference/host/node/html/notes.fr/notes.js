const lily = window.lilyframe;
const list = document.getElementById('list');

function say(line) {
  const item = document.createElement('li');
  item.textContent = line;
  list.append(item);
}

const program = lily.node.start({ main: 'backend.js' });
lily.node.listen(program.id, {
  onMessage: (message) => say(message),
  onStdout: (text) => say(text.trim()),
  onStderr: (text) => say(text.trim()),
  onExit: (code) => say('Fin, code ' + code),
});
lily.node.send(program.id, 'Lily');
lily.node.write(program.id, 'ribbit\n');
setTimeout(() => lily.node.end(program.id), 500);
