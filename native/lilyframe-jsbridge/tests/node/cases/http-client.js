// http.request against a server written by hand on net: the responses the client parses, what it writes (Host and
// the port masked), and its Agent's sockets.
const http = require('http');
const net = require('net');

const responses = {
  '/eof': 'HTTP/1.1 200 OK\r\nConnection: close\r\n\r\nuntil the end',
  '/chunked': 'HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nTrailer: X-T\r\n\r\n3\r\nabc\r\n2;x=y\r\nde\r\n0\r\nX-T: done\r\n\r\n',
  '/info': 'HTTP/1.1 102 Processing\r\n\r\nHTTP/1.1 103 Early Hints\r\nLink: </a.css>; rel=preload\r\n\r\nHTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok',
  '/cookies': 'HTTP/1.1 200 OK\r\nSet-Cookie: a=1\r\nSet-Cookie: b=2\r\nX-D: 1\r\nX-D: 2\r\nContent-Length: 0\r\n\r\n',
  '/1.0': 'HTTP/1.0 200 OK\r\nContent-Length: 3\r\n\r\nold',
  '/hangup': '',
  '/garbage': 'HTTP/1.1 OK\r\n\r\n',
  '/short': 'HTTP/1.1 200 OK\r\nContent-Length: 10\r\n\r\nabc',
};
const seen = [];
const raw = net.createServer((s) => {
  let head = '';
  s.on('data', (d) => {
    head += d.toString('latin1');
    while (true) {
      const end = head.indexOf('\r\n\r\n');
      if (end === -1) return;
      let request = head.slice(0, end + 4);
      head = head.slice(end + 4);
      // The body, written apart from the head: with its length, or chunked (to its last chunk).
      const length = /content-length: (\d+)/i.exec(request);
      if (length) {
        if (head.length < +length[1]) { head = request + head; return; }
        request += head.slice(0, +length[1]);
        head = head.slice(+length[1]);
      } else if (/transfer-encoding: chunked/i.test(request)) {
        const last = head.indexOf('0\r\n\r\n');
        if (last === -1) { head = request + head; return; }
        request += head.slice(0, last + 5);
        head = head.slice(last + 5);
      }
      const path = request.split(' ')[1];
      seen.push(request.replace(/:\d+\r\n/, ':<port>\r\n'));
      if (path === '/slow') return;
      if (path === '/upgrade') {
        s.write('HTTP/1.1 101 Switching Protocols\r\nUpgrade: echo\r\nConnection: Upgrade\r\n\r\nfirst');
        s.on('data', (x) => s.write(x));
        return;
      }
      const r = responses[path] ?? 'HTTP/1.1 200 OK\r\nContent-Length: 4\r\nKeep-Alive: timeout=3\r\n\r\nkept';
      if (path === '/hangup' || path === '/short') { s.end(r); return; }
      s.write(r);
      if (path === '/eof' || path === '/1.0') s.end();
    }
  });
  s.on('error', () => {});
});

function fetchOne(port, path, options = {}) {
  return new Promise((resolve) => {
    const req = http.request({ host: '127.0.0.1', port, path, ...options }, (res) => {
      console.log(path, 'response', res.statusCode, JSON.stringify(res.statusMessage), res.httpVersion, JSON.stringify(res.headers));
      let body = '';
      res.setEncoding('utf8');
      res.on('data', (c) => { body += c; });
      res.on('end', () => {
        console.log(path, 'body', JSON.stringify(body), 'trailers', JSON.stringify(res.trailers), 'complete', res.complete, 'reused', req.reusedSocket);
      });
      res.on('aborted', () => console.log(path, 'aborted'));
      res.on('error', (e) => console.log(path, 'response error', e.code, e.message));
      res.on('close', () => resolve());
    });
    req.on('information', (i) => console.log(path, 'information', i.statusCode, i.statusMessage, JSON.stringify(i.headers)));
    req.on('error', (e) => {
      console.log(path, 'error', e.name, e.code, e.message);
      resolve();
    });
    if (options.timeout) req.on('timeout', () => { console.log(path, 'timeout'); req.destroy(); });
    if (options.body) req.write(options.body);
    req.end();
  });
}

raw.listen(0, '127.0.0.1', async () => {
  const port = raw.address().port;
  const agent = new http.Agent({ keepAlive: true, maxSockets: 1 });
  for (const p of ['/eof', '/chunked', '/info', '/cookies', '/1.0', '/hangup', '/garbage', '/short']) await fetchOne(port, p);
  console.log('--- a kept-alive agent: one socket, reused');
  await fetchOne(port, '/k1', { agent });
  await fetchOne(port, '/k2', { agent, method: 'POST', body: 'xyz', headers: { 'Content-Type': 'text/plain' } });
  await Promise.all([fetchOne(port, '/k3', { agent }), fetchOne(port, '/k4', { agent })]);
  console.log('free', Object.values(agent.freeSockets).map((l) => l.length), 'busy', Object.keys(agent.sockets).length, 'total', agent.totalSocketCount);
  agent.destroy();
  console.log('--- agent: false, a request timeout, an aborted signal');
  await fetchOne(port, '/nokeep', { agent: false, headers: { 'X-Mine': 'v' } });
  await fetchOne(port, '/slow', { timeout: 50 });
  const ac = new AbortController();
  const aborted = fetchOne(port, '/slow', { signal: ac.signal });
  setTimeout(() => ac.abort(), 30);
  await aborted;
  console.log('--- upgrade');
  await new Promise((resolve) => {
    const req = http.request({ host: '127.0.0.1', port, path: '/upgrade', headers: { Connection: 'Upgrade', Upgrade: 'echo' } });
    req.on('upgrade', (res, socket, head) => {
      console.log('upgrade', res.statusCode, JSON.stringify(res.headers), JSON.stringify(head.toString()));
      socket.once('data', (d) => {
        console.log('echoed', JSON.stringify(d.toString()));
        socket.destroy();
        resolve();
      });
      socket.write('ping');
    });
    req.end();
  });
  console.log('--- what the client wrote');
  for (const r of seen) console.log(JSON.stringify(r));
  raw.close(() => console.log('closed'));
});
