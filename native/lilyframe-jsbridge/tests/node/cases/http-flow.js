// http on both ends: an upgrade (a WebSocket handshake, as ws makes it), a CONNECT tunnel, large bodies both ways
// (pipe and backpressure), and a server that closes with idle kept-alive connections.
const http = require('http');
const net = require('net');
const crypto = require('crypto');
const fs = require('fs');
const path = require('path');
const os = require('os');

const big = Buffer.alloc(1 << 20);
for (let i = 0; i < big.length; i++) big[i] = (i * 7) & 255;
const sum = (b) => crypto.createHash('sha256').update(b).digest('hex').slice(0, 16);
const file = path.join(os.tmpdir(), `lf-http-flow-${process.pid}.bin`);
fs.writeFileSync(file, big);

const server = http.createServer((req, res) => {
  if (req.url === '/upload') {
    const parts = [];
    req.on('data', (c) => parts.push(c));
    req.on('end', () => res.end(`got ${Buffer.concat(parts).length} ${sum(Buffer.concat(parts))}`));
  } else if (req.url === '/download') {
    res.writeHead(200, { 'Content-Type': 'application/octet-stream', 'Content-Length': big.length });
    fs.createReadStream(file).pipe(res);
  } else if (req.url === '/stream') {
    // Written without a length, as long as write() accepts it: 'drain' when it does not.
    let left = 64;
    let drains = 0;
    const chunk = Buffer.alloc(32768, 'z');
    const more = () => {
      while (left > 0) {
        left--;
        if (!res.write(chunk)) { drains++; res.once('drain', more); return; }
      }
      res.end(() => console.log('stream written, drained at least once:', drains > 0));
    };
    more();
  } else {
    res.end('plain');
  }
});
server.on('upgrade', (req, socket, head) => {
  const key = req.headers['sec-websocket-key'];
  const accept = crypto.createHash('sha1').update(key + '258EAFA5-E914-47DA-95CA-C5AB0DC85B11').digest('base64'); // NOSONAR: RFC 6455's Sec-WebSocket-Accept is SHA-1 by definition
  console.log('server upgrade', req.url, req.headers.upgrade, 'head', JSON.stringify(head.toString()));
  socket.setNoDelay(true);
  socket.write(`HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: ${accept}\r\n\r\n`);
  if (head.length) socket.unshift(head);
  socket.on('data', (d) => socket.write(Buffer.concat([Buffer.from('echo:'), d])));
  socket.on('end', () => socket.end());
});
server.on('connect', (req, socket, head) => {
  console.log('server connect', req.method, req.url.replace(/:\d+$/, ':<port>'));
  const [host, port] = req.url.split(':');
  const upstream = net.connect(+port, host, () => {
    socket.write('HTTP/1.1 200 Connection Established\r\n\r\n');
    if (head.length) upstream.write(head);
    upstream.pipe(socket);
    socket.pipe(upstream);
  });
});

function request(port, options, body) {
  return new Promise((resolve, reject) => {
    const req = http.request({ host: '127.0.0.1', port, ...options }, (res) => {
      const parts = [];
      res.on('data', (c) => parts.push(c));
      res.on('end', () => resolve({ res, body: Buffer.concat(parts) }));
    });
    req.on('error', reject);
    if (body) req.end(body);
    else req.end();
  });
}

server.listen(0, '127.0.0.1', async () => {
  const port = server.address().port;
  console.log('--- upgrade');
  await new Promise((resolve) => {
    const key = crypto.randomBytes(16).toString('base64');
    const req = http.request({
      host: '127.0.0.1', port, path: '/socket',
      headers: { Connection: 'Upgrade', Upgrade: 'websocket', 'Sec-WebSocket-Key': key, 'Sec-WebSocket-Version': '13' },
    });
    req.on('upgrade', (res, socket, head) => {
      const want = crypto.createHash('sha1').update(key + '258EAFA5-E914-47DA-95CA-C5AB0DC85B11').digest('base64'); // NOSONAR: RFC 6455's Sec-WebSocket-Accept is SHA-1 by definition
      console.log('client upgrade', res.statusCode, res.headers.upgrade, 'accept ok', res.headers['sec-websocket-accept'] === want, 'head', head.length);
      socket.on('data', (d) => {
        console.log('client got', JSON.stringify(d.toString()));
        socket.end();
      });
      socket.on('close', resolve);
      socket.write('hello');
    });
    req.end();
  });
  console.log('--- CONNECT tunnel to a plain server');
  const target = http.createServer((req, res) => res.end(`target ${req.url}`));
  await new Promise((r) => target.listen(0, '127.0.0.1', r));
  await new Promise((resolve) => {
    const tport = target.address().port;
    const req = http.request({ host: '127.0.0.1', port, method: 'CONNECT', path: `127.0.0.1:${tport}` });
    req.on('connect', (res, socket) => {
      console.log('client connect', res.statusCode, JSON.stringify(res.statusMessage));
      // A request through the tunnel: the socket is the agent's connection.
      const inner = http.request({ host: '127.0.0.1', port: tport, path: '/through', createConnection: () => socket }, (r) => {
        let b = '';
        r.on('data', (c) => { b += c; });
        r.on('end', () => {
          console.log('through the tunnel', r.statusCode, JSON.stringify(b));
          socket.destroy();
          resolve();
        });
      });
      inner.end();
    });
    req.end();
  });
  target.close();
  console.log('--- large bodies');
  let r = await request(port, { path: '/upload', method: 'POST' }, big);
  console.log('upload', r.body.toString(), 'expected', big.length, sum(big));
  const up = await new Promise((resolve) => {
    const req = http.request({ host: '127.0.0.1', port, path: '/upload', method: 'PUT' }, (res) => {
      let b = '';
      res.on('data', (c) => { b += c; });
      res.on('end', () => resolve(b));
    });
    fs.createReadStream(file).pipe(req);
  });
  console.log('piped upload', up);
  r = await request(port, { path: '/download' });
  console.log('download', r.res.headers['content-length'], r.body.length, sum(r.body) === sum(big));
  r = await request(port, { path: '/stream' });
  console.log('stream', r.res.headers['transfer-encoding'], r.body.length);
  console.log('--- close with idle kept-alive connections');
  await request(port, { path: '/idle' });
  const started = Date.now();
  server.close(() => {
    console.log('closed promptly', Date.now() - started < 2000);
    fs.unlinkSync(file);
    http.globalAgent.destroy();
  });
});
