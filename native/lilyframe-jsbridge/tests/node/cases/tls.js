// tls on both ends, with the certificates run.sh makes (tls/make-certs.sh): trust (a ca, none, self-signed, the wrong
// name, expired, rejectUnauthorized: false), RSA (PKCS#1 and PKCS#8) and EC keys, the peer's certificate, client
// certificates, TLS over a socket of the program's, ends and errors. Nothing the two engines settle differently is
// printed: the protocol (node to node speaks TLS 1.3) only where 1.2 is asked for, the cipher's name never.
const tls = require('tls');
const net = require('net');
const fs = require('fs');
const path = require('path');
const crypto = require('crypto');

const dir = path.join(__dirname, '..', 'tls', 'build');
const read = (n) => fs.readFileSync(path.join(dir, n));
const ca = read('ca.pem');
const pair = (n, key = `${n}-key.pem`) => ({ key: read(key), cert: read(`${n}.pem`) });

function serve(options, onSecure) {
  return new Promise((resolve) => {
    const server = tls.createServer(options, (s) => {
      if (onSecure) onSecure(s);
      s.on('data', (d) => s.write(`echo:${d}`));
      s.on('end', () => s.end());
      s.on('error', () => {});
    });
    server.on('tlsClientError', (e) => { server.lastError = e; if (server.onTlsClientError) server.onTlsClientError(e); });
    server.listen(0, '127.0.0.1', () => resolve(server));
  });
}

// One connection: what the client saw, up to its close.
function talk(port, options, say = 'hello') {
  return new Promise((resolve) => {
    const seen = [];
    const c = tls.connect({ port, host: '127.0.0.1', ...options }, () => {
      seen.push(`secureConnect authorized=${c.authorized} error=${c.authorizationError}`);
      c.cipherSeen = typeof c.getCipher().name;
      c.write(say);
    });
    c.on('data', (d) => { seen.push(`data ${d}`); c.end(); });
    c.on('end', () => seen.push('end'));
    // Node 26 adds a hint to some ("; if the root CA is installed locally, try running Node.js with --use-system-ca"):
    // this runtime uses the system's roots already, and has none.
    c.on('error', (e) => seen.push(`error ${e.code} ${e.message.split('; ')[0]}`));
    c.on('close', () => resolve({ seen, socket: c }));
  });
}

(async () => {
  console.log('--- a CA the client trusts: RSA (PKCS#1), PKCS#8, EC (SEC1)');
  for (const [label, opts] of [['rsa', pair('localhost')], ['pkcs8', pair('localhost', 'localhost-key8.pem')], ['ec', pair('localhost-ec')]]) {
    let serverSide = null;
    let own = null;
    const server = await serve(opts, (s) => { serverSide = s; own = s.getCertificate().subject.CN; });
    const { seen, socket } = await talk(server.address().port, { ca, servername: 'localhost' });
    console.log(label, seen.join(' | '));
    console.log(label, 'server side: servername', serverSide.servername, 'authorized', serverSide.authorized, 'encrypted', serverSide.encrypted,
      'alpn', serverSide.alpnProtocol, 'cert of its own', own, 'after close', serverSide.getCertificate());
    console.log(label, 'client side: encrypted', socket.encrypted, 'alpn', socket.alpnProtocol, 'cipher', socket.cipherSeen, 'after close', socket.getCipher(), socket.getProtocol(), socket.getPeerCertificate());
    server.close();
  }

  console.log('--- the peer certificate');
  {
    const server = await serve(pair('localhost'));
    await new Promise((resolve) => {
      const c = tls.connect({ port: server.address().port, host: '127.0.0.1', ca, servername: 'localhost' }, () => {
        const cert = c.getPeerCertificate(true);
        const der = Buffer.from(read('localhost.pem').toString().replace(/-----[^-]+-----|\s/g, ''), 'base64');
        const fp = (alg) => crypto.createHash(alg).update(der).digest('hex').toUpperCase().match(/.{2}/g).join(':');
        console.log('subject', JSON.stringify(cert.subject), 'issuer', JSON.stringify(cert.issuer));
        console.log('subjectaltname', cert.subjectaltname, 'ca', cert.ca, 'bits', cert.bits, 'exponent', cert.exponent);
        console.log('modulus', cert.modulus.length, /^[0-9A-F]+$/.test(cert.modulus), 'serial', /^[0-9A-F]+$/.test(cert.serialNumber));
        console.log('raw is the certificate', cert.raw.equals(der), 'fingerprints', cert.fingerprint === fp('sha1'), cert.fingerprint256 === fp('sha256'), cert.fingerprint512 === fp('sha512'));
        console.log('valid_from', /^[A-Z][a-z]{2} [ \d]\d \d\d:\d\d:\d\d \d{4} GMT$/.test(cert.valid_from), 'valid_to after valid_from', new Date(cert.valid_to) > new Date(cert.valid_from));
        console.log('ext_key_usage', JSON.stringify(cert.ext_key_usage), 'pubkey', cert.pubkey.length > 256);
        console.log('issuerCertificate', cert.issuerCertificate.subject.CN, 'ca', cert.issuerCertificate.ca,
          'its own issuer', cert.issuerCertificate.issuerCertificate === cert.issuerCertificate);
        const shallow = c.getPeerCertificate();
        console.log('not detailed: issuerCertificate', shallow.issuerCertificate, 'same subject', shallow.subject.CN);
        c.end();
      });
      c.on('close', resolve);
    });
    server.close();
  }

  console.log('--- trust failures');
  const cases = [
    ['no ca', pair('localhost'), { servername: 'localhost' }],
    ['self-signed', pair('self'), { servername: 'localhost' }],
    ['self-signed trusted', pair('self'), { servername: 'localhost', ca: read('self.pem') }],
    ['another name', pair('other'), { servername: 'localhost', ca }],
    ['another name, by IP', pair('other'), { ca }],
    ['expired', pair('expired'), { servername: 'localhost', ca }],
    ['no ca, not rejected', pair('localhost'), { servername: 'localhost', rejectUnauthorized: false }],
    ['another name, not rejected', pair('other'), { servername: 'localhost', ca, rejectUnauthorized: false }],
    ['an own checkServerIdentity', pair('other'), { servername: 'localhost', ca, checkServerIdentity: (host, cert) => (cert.subject.CN === 'other.example' ? undefined : new Error('no')) }],
  ];
  for (const [label, server, client] of cases) {
    const s = await serve(server);
    const { seen } = await talk(s.address().port, client);
    console.log(label, '->', seen.join(' | '));
    s.close();
  }

  console.log('--- TLS 1.2 asked for');
  {
    const s = await serve({ ...pair('localhost'), maxVersion: 'TLSv1.2' });
    await new Promise((resolve) => {
      const c = tls.connect({ port: s.address().port, host: '127.0.0.1', ca, servername: 'localhost' }, () => {
        console.log('protocol', c.getProtocol(), 'cipher version', c.getCipher().version);
        c.end();
      });
      c.on('close', resolve);
    });
    s.close();
  }

  console.log('--- client certificates');
  {
    let last = null;
    const s = await serve({ ...pair('localhost'), ca, requestCert: true, rejectUnauthorized: false }, (sock) => {
      const peer = sock.getPeerCertificate();
      last = `authorized ${sock.authorized} error ${sock.authorizationError} peer ${peer.subject ? peer.subject.CN : '(none)'}`;
    });
    let r = await talk(s.address().port, { ca, servername: 'localhost', ...pair('client') });
    console.log('with one:', r.seen.join(' | '), '; server:', last);
    r = await talk(s.address().port, { ca, servername: 'localhost' });
    console.log('without:', r.seen.join(' | '), '; server:', last);
    s.close();
  }

  console.log('--- over a socket of the program\'s, and the ends');
  {
    const ended = [];
    const s = await serve(pair('localhost'), (sock) => {
      sock.on('end', () => ended.push('server end'));
      sock.on('close', () => ended.push('server close'));
    });
    await new Promise((resolve) => {
      const raw = net.connect(s.address().port, '127.0.0.1');
      const c = tls.connect({ socket: raw, ca, servername: 'localhost' }, () => {
        console.log('over the socket: authorized', c.authorized, 'remotePort is the raw one', c.remotePort === raw.remotePort);
        c.write('first');
      });
      c.once('data', (d) => {
        console.log('got', String(d));
        c.end('last');
      });
      c.on('end', () => ended.push('client end'));
      c.on('close', () => {
        ended.push('client close');
        setTimeout(() => {
          console.log('events', JSON.stringify(ended.sort((a, b) => (a < b ? -1 : a > b ? 1 : 0))), 'raw destroyed', raw.destroyed);
          resolve();
        }, 50);
      });
    });
    s.close();
  }

  console.log('--- not TLS: a plain client, a server that hangs up');
  {
    const s = await serve(pair('localhost'));
    for (const w of ['GET / HTTP/1.1\r\nHost: x\r\n\r\n', 'CONNECT a:443 HTTP/1.1\r\n\r\n', 'plain text\n', Buffer.from([0x16, 9, 1, 0, 1, 0])]) {
      await new Promise((resolve) => {
        let got = 0;
        s.onTlsClientError = (e) => console.log('tlsClientError', e.code, e.library, e.reason, e.message.includes(e.reason));
        const p = net.connect(s.address().port, '127.0.0.1', () => p.write(w));
        p.on('data', (x) => { got += x.length; });
        p.on('error', () => {});
        p.on('close', () => { console.log('  the plain client got', got, 'bytes'); resolve(); });
      });
    }
    s.close();
    const plain = require('http').createServer((q, r) => r.end('x'));
    await new Promise((r) => plain.listen(0, '127.0.0.1', r));
    await new Promise((resolve) => {
      const c = tls.connect({ port: plain.address().port, host: '127.0.0.1', servername: 'localhost' });
      c.on('error', (e) => { console.log('TLS to a plain HTTP server', e.code, e.library, e.reason); resolve(); });
    });
    plain.close();
    // It reads the hello first: an end, not a reset (which one a destroy gives depends on whether the hello came).
    const hangup = net.createServer((sock) => sock.once('data', () => sock.end()));
    await new Promise((r) => hangup.listen(0, '127.0.0.1', r));
    const { seen } = await talk(hangup.address().port, { ca, servername: 'localhost' });
    console.log('hung up ->', seen.join(' | '));
    hangup.close();
  }

  console.log('--- contexts, names and lists');
  try { tls.createSecureContext({ key: read('other-key.pem'), cert: read('localhost.pem') }); console.log('mismatch accepted'); }
  catch (e) { console.log('mismatch', e.code); }
  const ctx = tls.createSecureContext({ ca });
  console.log('context', typeof ctx.context.addCACert, tls.createSecureContext() instanceof tls.SecureContext);
  const fake = (san, cn) => ({ subject: { CN: cn }, subjectaltname: san });
  for (const [host, cert] of [
    ['a.example.com', fake('DNS:*.example.com')],
    ['a.b.example.com', fake('DNS:*.example.com')],
    ['example.com', fake('DNS:*.example.com')],
    ['localhost', fake(undefined, 'localhost')],
    ['localhost', fake('DNS:other', 'localhost')],
    ['127.0.0.1', fake('IP Address:127.0.0.1')],
    ['::1', fake('IP Address:0:0:0:0:0:0:0:1')],
    ['10.0.0.1', fake('DNS:10.0.0.1')], // NOSONAR: a name checked against a made-up certificate, never connected to
    ['Example.COM.', fake('DNS:example.com')],
  ]) {
    const e = tls.checkServerIdentity(host, cert);
    console.log('checkServerIdentity', host, e ? `${e.code}: ${e.reason}` : 'ok');
  }
  console.log('getCiphers', tls.getCiphers().includes('ecdhe-rsa-aes128-gcm-sha256'), 'rootCertificates', tls.rootCertificates.length > 50,
    tls.rootCertificates.every((c) => c.startsWith('-----BEGIN CERTIFICATE-----')), Object.isFrozen(tls.rootCertificates));
  console.log('defaults', tls.DEFAULT_MIN_VERSION, tls.DEFAULT_MAX_VERSION, tls.DEFAULT_ECDH_CURVE);
  const out = {};
  tls.convertALPNProtocols(['h2', 'http/1.1'], out);
  console.log('convertALPNProtocols', JSON.stringify([...out.ALPNProtocols]));
})().catch((e) => { console.error(e); process.exitCode = 1; });
