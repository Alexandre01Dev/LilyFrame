// https on both ends, over the certificates run.sh makes (tls/make-certs.sh): requests and responses, a kept-alive
// Agent's TLS sockets reused, an upgrade (a secure WebSocket handshake), and the trust errors a request gets.
const https = require('https');
const http = require('http');
const fs = require('fs');
const path = require('path');
const crypto = require('crypto');

const dir = path.join(__dirname, '..', 'tls', 'build');
const read = (n) => fs.readFileSync(path.join(dir, n));
const ca = read('ca.pem');

const server = https.createServer({ key: read('localhost-key.pem'), cert: read('localhost.pem') }, (req, res) => {
  const s = req.socket;
  if (req.url === '/info') {
    res.setHeader('Content-Type', 'application/json');
    res.end(JSON.stringify({ encrypted: s.encrypted, servername: s.servername, method: req.method, host: req.headers.host }));
  } else if (req.url === '/chunked') {
    res.write('a,');
    res.write('b,');
    res.end('c');
  } else if (req.url === '/echo') {
    const parts = [];
    req.on('data', (c) => parts.push(c));
    req.on('end', () => res.end(`${Buffer.concat(parts).length} ${crypto.createHash('sha256').update(Buffer.concat(parts)).digest('hex').slice(0, 12)}`));
  } else {
    res.end(`hello ${req.url}`);
  }
});
server.on('upgrade', (req, socket, head) => {
  const accept = crypto.createHash('sha1').update(req.headers['sec-websocket-key'] + '258EAFA5-E914-47DA-95CA-C5AB0DC85B11').digest('base64'); // NOSONAR: RFC 6455's Sec-WebSocket-Accept is SHA-1 by definition
  socket.write(`HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: ${accept}\r\n\r\n`);
  socket.on('data', (d) => socket.write(Buffer.concat([Buffer.from('echo:'), d])));
  socket.on('end', () => socket.end());
});

function request(options, body) {
  return new Promise((resolve) => {
    let socket = null;
    const req = https.request({ host: 'localhost', ca, ...options }, (res) => {
      const parts = [];
      res.on('data', (c) => parts.push(c));
      res.on('end', () => resolve({ status: res.statusCode, headers: res.headers, body: Buffer.concat(parts).toString(), reused: req.reusedSocket, socket }));
    });
    req.on('socket', (s) => { socket = s; });
    req.on('error', (e) => resolve({ error: `${e.code} ${e.message.split('; ')[0]}` }));
    req.end(body);
  });
}

server.listen(0, '127.0.0.1', async () => {
  const port = server.address().port;
  console.log('--- requests');
  let r = await request({ port, path: '/info' });
  console.log('info', r.status, r.headers['content-type'], JSON.parse(r.body).encrypted, JSON.parse(r.body).servername, JSON.parse(r.body).host === `localhost:${port}`);
  r = await request({ port, path: '/chunked' });
  console.log('chunked', r.status, r.headers['transfer-encoding'], JSON.stringify(r.body));
  const big = Buffer.alloc(300000, 'q');
  r = await request({ port, path: '/echo', method: 'POST' }, big);
  console.log('a large body', r.body, 'expected', big.length, crypto.createHash('sha256').update(big).digest('hex').slice(0, 12));
  r = await new Promise((resolve) => https.get(`https://localhost:${port}/get?x=1`, { ca }, (res) => {
    let b = '';
    res.on('data', (c) => { b += c; });
    res.on('end', () => resolve(b));
  }));
  console.log('https.get with a URL', r);

  console.log('--- a kept-alive agent');
  const agent = new https.Agent({ keepAlive: true, maxSockets: 1, ca });
  const a = await request({ port, path: '/k1', agent });
  const b = await request({ port, path: '/k2', agent });
  console.log('reused', a.reused, b.reused, 'same socket', a.socket === b.socket, 'encrypted', b.socket.encrypted);
  console.log('name', agent.getName({ host: 'localhost', port, servername: 'localhost' }).replace(String(port), '<port>'));
  console.log('free', Object.keys(agent.freeSockets).length, 'protocol', agent.protocol, 'defaultPort', agent.defaultPort);
  agent.destroy();

  console.log('--- an upgrade (wss)');
  await new Promise((resolve) => {
    const key = crypto.randomBytes(16).toString('base64');
    const req = https.request({ host: 'localhost', port, ca, path: '/ws', headers: { Connection: 'Upgrade', Upgrade: 'websocket', 'Sec-WebSocket-Key': key, 'Sec-WebSocket-Version': '13' } });
    req.on('upgrade', (res, socket) => {
      const want = crypto.createHash('sha1').update(key + '258EAFA5-E914-47DA-95CA-C5AB0DC85B11').digest('base64'); // NOSONAR: RFC 6455's Sec-WebSocket-Accept is SHA-1 by definition
      console.log('upgrade', res.statusCode, 'accept ok', res.headers['sec-websocket-accept'] === want, 'encrypted', socket.encrypted);
      socket.once('data', (d) => {
        console.log('echoed', JSON.stringify(String(d)));
        socket.end();
      });
      socket.on('close', resolve);
      socket.write('over TLS');
    });
    req.end();
  });

  console.log('--- trust');
  console.log('no ca:', (await request({ port, path: '/', ca: undefined })).error);
  console.log('wrong name:', (await request({ port, path: '/', servername: 'elsewhere.test' })).error);
  console.log('by IP, in the certificate:', (await request({ port, host: '127.0.0.1', path: '/ip' })).body);
  console.log('not rejected:', (await request({ port, path: '/anyway', ca: undefined, rejectUnauthorized: false })).body);
  console.log('https to a plain server:', await new Promise((resolve) => {
    const plain = http.createServer((q, s) => s.end('plain'));
    plain.listen(0, '127.0.0.1', async () => {
      const x = await request({ port: plain.address().port, path: '/' });
      plain.close();
      resolve(x.error.split(' ')[0]);
    });
  }));

  server.close(() => console.log('closed'));
  https.globalAgent.destroy();
});
