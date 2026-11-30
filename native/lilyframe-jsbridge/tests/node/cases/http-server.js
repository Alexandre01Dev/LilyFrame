// http.Server, seen from a plain socket: the bytes it answers (Date masked), for requests written by hand.
const http = require('http');
const net = require('net');

const show = (b) => JSON.stringify(b.toString('latin1').replace(/Date: [^\r]*\r\n/g, 'Date: <date>\r\n'));

const server = http.createServer((req, res) => {
  let body = '';
  req.setEncoding('utf8');
  req.on('data', (c) => { body += c; });
  req.on('end', () => {
    console.log('request', req.method, req.url, req.httpVersion, JSON.stringify(req.rawHeaders), JSON.stringify(body),
      JSON.stringify(req.trailers), 'complete', req.complete);
    if (req.url === '/dup') console.log('headers', JSON.stringify(req.headers), JSON.stringify(req.headersDistinct));
    switch (req.url) {
      case '/length':
        res.writeHead(200, { 'Content-Type': 'text/plain', 'Content-Length': 5 });
        res.end('hello');
        break;
      case '/chunked':
        res.setHeader('X-Many', ['a', 'b']);
        res.write('one,');
        res.write(Buffer.from('two,'));
        res.end('three');
        break;
      case '/trailers':
        res.writeHead(200, { 'Trailer': 'X-Sum' });
        res.write('data');
        res.addTrailers({ 'X-Sum': '42' });
        res.end();
        break;
      case '/empty':
        res.statusCode = 204;
        res.end();
        break;
      case '/not-modified':
        res.writeHead(304, { ETag: '"x"' });
        res.end();
        break;
      case '/array':
        res.writeHead(201, 'Made', ['Set-Cookie', 'a=1', 'Set-Cookie', 'b=2', 'X-Raw', 'yes']);
        res.end('made');
        break;
      case '/close':
        res.setHeader('Connection', 'close');
        res.end('bye');
        break;
      default:
        res.end(`${req.method} ${req.url}`);
    }
  });
});
server.on('checkContinue', (req, res) => {
  console.log('checkContinue', req.headers.expect);
  res.writeContinue();
  server.emit('request', req, res);
});
server.on('clientError', (err, socket) => {
  console.log('clientError', err.code, err.message);
  socket.end('HTTP/1.1 400 Bad Request\r\nConnection: close\r\n\r\n');
});

// One connection: what is written, the bytes that come back until the server closes it (or `until` is seen).
function exchange(port, writes, until) {
  return new Promise((resolve) => {
    const s = net.connect(port, '127.0.0.1');
    const parts = [];
    let done = false;
    const finish = () => {
      if (done) return;
      done = true;
      resolve(Buffer.concat(parts));
    };
    s.on('data', (d) => {
      parts.push(d);
      if (until && Buffer.concat(parts).toString('latin1').split(until.text).length > until.count) {
        s.destroy();
        finish();
      }
    });
    s.on('end', () => { s.end(); });
    s.on('close', finish);
    let i = 0;
    const next = () => {
      if (i >= writes.length) return;
      const w = writes[i++];
      if (typeof w === 'number') setTimeout(next, w);
      else { s.write(w); next(); }
    };
    s.on('connect', next);
  });
}

server.listen(0, '127.0.0.1', async () => {
  const port = server.address().port;
  const host = `Host: x\r\n`;
  console.log('--- keep-alive, three requests in one write');
  console.log(show(await exchange(port, [
    `GET /length HTTP/1.1\r\n${host}\r\nGET /chunked HTTP/1.1\r\n${host}\r\nGET /array HTTP/1.1\r\n${host}Connection: close\r\n\r\n`,
  ])));
  console.log('--- request bodies: length, chunked with a trailer, split across writes');
  console.log(show(await exchange(port, [
    `POST /a HTTP/1.1\r\n${host}Content-Length: 3\r\n\r\nab`, 20, 'c',
    `PUT /b HTTP/1.1\r\n${host}Transfer-Encoding: chunked\r\n\r\n4\r\nwi`, 20, `ki\r\n5;ext=1\r\npedia\r\n0\r\nX-T: 1\r\n\r\n`,
    `GET /close HTTP/1.1\r\n${host}\r\n`,
  ])));
  console.log('--- no body: 204, 304, HEAD, trailers');
  console.log(show(await exchange(port, [
    `GET /empty HTTP/1.1\r\n${host}\r\nGET /not-modified HTTP/1.1\r\n${host}\r\nHEAD /length HTTP/1.1\r\n${host}\r\nGET /trailers HTTP/1.1\r\n${host}\r\nGET /close HTTP/1.1\r\n${host}\r\n`,
  ])));
  console.log('--- HTTP/1.0');
  console.log(show(await exchange(port, [`GET /old HTTP/1.0\r\n\r\n`])));
  console.log(show(await exchange(port, [`GET /old HTTP/1.0\r\nConnection: keep-alive\r\n\r\n`], { text: 'GET /old', count: 1 })));
  console.log('--- Expect: 100-continue');
  console.log(show(await exchange(port, [
    `POST /continue HTTP/1.1\r\n${host}Expect: 100-continue\r\nContent-Length: 4\r\nConnection: close\r\n\r\n`, 30, 'body',
  ])));
  console.log('--- duplicate headers');
  console.log(show(await exchange(port, [
    `GET /dup HTTP/1.1\r\n${host}Cookie: a=1\r\nCookie: b=2\r\nX-Y: 1\r\nX-Y: 2\r\nContent-Type: a\r\nContent-Type: b\r\nConnection: close\r\n\r\n`,
  ])));
  console.log('--- a request without Host');
  console.log(show(await exchange(port, [`GET /nohost HTTP/1.1\r\n\r\n`])));
  console.log('--- malformed: clientError');
  console.log(show(await exchange(port, [`GET / HTTP/1.1\r\nBad Header\r\n\r\n`])));
  console.log(show(await exchange(port, [`POST / HTTP/1.1\r\n${host}Content-Length: x\r\n\r\n`])));
  server.removeAllListeners('clientError');
  console.log('--- malformed, nobody listening: the server answers');
  console.log(show(await exchange(port, [`BREW / HTTP/1.1\r\n${host}\r\n`])));
  console.log(show(await exchange(port, [`GET / HTTP/1.1\r\n${host}X-Big: ${'x'.repeat(20000)}\r\n\r\n`])));
  server.close(() => console.log('closed'));
});
