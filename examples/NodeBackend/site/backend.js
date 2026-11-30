// The application's back-end: a Node program its page starts with `lilyframe.node.start({ main: 'backend.js' })`.
// It runs on an isolate of the JS bridge's V8 in the page's own process (no `node` installed, no process of its own),
// and talks to the page as a Node child process talks to its parent: process.send / process.on('message') for
// messages, stdout and stderr for its output, stdin for what the page writes to it.
const crypto = require('crypto');
const fs = require('fs');
const os = require('os');

console.log(`back-end started: Node ${process.version} on ${os.platform()}/${os.arch()}`);

// What the page shows first: what this runtime is, and the folder it runs in (the site's, by default).
process.send({
  type: 'hello',
  node: process.version,
  platform: `${os.platform()} ${os.arch()}`,
  cpus: os.cpus().length,
  memory: `${Math.round(os.totalmem() / 2 ** 30)} GB`,
  cwd: process.cwd(),
  files: fs.readdirSync(process.cwd()).sort(),
});

process.on('message', (message) => {
  if (message.type === 'hash') {
    const started = process.hrtime.bigint();
    const digest = crypto.createHash('sha256').update(message.text).digest('hex');
    const micros = Number(process.hrtime.bigint() - started) / 1000;
    process.send({ type: 'hash', text: message.text, digest, micros });
    console.log(`hashed ${Buffer.byteLength(message.text)} bytes in ${micros.toFixed(1)} µs`);
  } else if (message.type === 'quit') {
    console.log('quitting: the page asked');
    process.stdin.pause();
    process.disconnect();
  }
});

// Lines the page writes to stdin, echoed in upper case on stdout.
process.stdin.setEncoding('utf8');
process.stdin.on('data', (text) => {
  for (const line of text.split('\n').filter(Boolean)) console.log(`stdin: ${line.toUpperCase()}`);
});
process.stdin.on('end', () => console.error('stdin ended'));
