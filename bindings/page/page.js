// The page every binding shows. It tells its application what happens with `lilyframe.postMessage`, and shows what the
// application tells it with `lilyframe.onmessage`; in a browser, where there is no `lilyframe`, it works alone.
const at = (id) => document.getElementById(id);
const tell = (message) => { if (globalThis.lilyframe) lilyframe.postMessage(message); };

let count = 0;
at('add').addEventListener('click', () => {
  at('count').textContent = ++count;
  tell({ kind: 'count', count });
});
at('name').addEventListener('input', () => {
  const name = at('name').value;
  at('hello').textContent = name ? `Hello, ${name}.` : 'Hello, whoever you are.';
  tell({ kind: 'name', name });
});
for (let i = 1; i <= 20; i++) {
  const line = document.createElement('div');
  line.textContent = `Line ${i} of a list that scrolls`;
  at('list').append(line);
}
if (globalThis.lilyframe) {
  lilyframe.onmessage = (message) => {
    if (typeof message.host === 'string') at('host').textContent = `In ${message.host}.`;
    if (typeof message.count === 'number') at('count').textContent = count = message.count;
  };
}
tell({ kind: 'ready' });
