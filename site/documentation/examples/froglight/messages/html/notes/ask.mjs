// node notes/ask.mjs "ws://127.0.0.1:…"
const socket = new WebSocket(process.argv[2]);
let id = 0;
const waiting = new Map();

socket.onmessage = ({ data }) => {
  for (const said of [].concat(JSON.parse(data))) {
    waiting.get(said.id)?.(said);
  }
};

function ask(op, more = {}) {
  return new Promise((answer) => {
    waiting.set(++id, answer);
    socket.send(JSON.stringify({ id, op, ...more }));
  });
}

socket.onopen = async () => {
  const found = await ask('node.query', { text: '.note' });
  const node = found.result.nodes[0].node;
  console.log('found', found.result.nodes[0].label);

  const about = await ask('node.describe', { node });
  console.log('box', about.result.box.rect.join(' '));

  await ask('class.toggle',
    { node, name: 'pinned', on: true });
  console.log((await ask('changes')).result);
  socket.close();
};
