'use strict';
// A page from the web that replaced its realm's built-ins, in a window signed in to another site: nothing of what that
// site answers reaches it but what a browser tells (its picture's size, its events). The page is lilyframe-host's
// tests/foreign_answers.rs's, read from there: every kind of thing a page can name by an address, its lies about whose an
// address is, each answer marked. There the main process is played; here it is the real one (protocol.cjs), a FrogLight
// window and three servers of this machine: the page's, the other site's, whose cookie goes with what it is asked, and one
// CORS lets everybody read. Skipped when FrogLight, the engine or the JS bridge is not built.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const http = require('node:http');
const path = require('node:path');
const { built, appReport } = require('./helpers.cjs');

const HOST = path.join(__dirname, '..', '..', 'lilyframe-host');
const rust = fs.readFileSync(path.join(HOST, 'tests', 'foreign_answers.rs'), 'utf8');
const text = (name, where = new RegExp(`const ${name}: &str = r#"([\\s\\S]*?)"#;`)) => where.exec(rust)[1];
const bytes = (name) => Buffer.from(new RegExp(`const ${name}: &str = "([^"]*)"`).exec(rust)[1], 'base64');
// [mark, what it is, type, body]
const KINDS = [...rust.matchAll(/\("([a-z]{2})", "([^"]*)", "([^"]*)", (?:r#"(.*?)"#|"((?:[^"\\]|\\.)*)")\)/g)].map((m) => [m[1], m[2], m[3], m[4] ?? JSON.parse(`"${m[5]}"`)]);

function body(id, what, cors) {
  const marked = () => {
    const png = bytes('PNG');
    png.write(id, png.indexOf('QZ7@@') + 3, 'latin1');
    return png;
  };
  switch (what) {
    case 'PNG':
      return cors && id === 'cc' ? bytes('THEIRS') : marked();
    case 'PNG+':
      return Buffer.concat([marked(), Buffer.alloc(9 << 20)]);
    case 'FILM':
      return fs.readFileSync(path.join(HOST, 'src', 'media', 'fixtures', 'film.mp4'));
    default:
      return Buffer.from(what.replaceAll('@@', id));
  }
}

/** What Chromium tells the page, by mark (foreign_answers.rs's TOLD). */
const TOLD = [...text('TOLD', /const TOLD: [^=]*= &\[([\s\S]*?)\n\];/).matchAll(/\("([a-z]{2})", ("(?:[^"\\]|\\.)*")\)/g)].map((m) => [m[1], JSON.parse(m[2])]);

const skip = !built && 'FrogLight, the engine or the JS bridge is not built';

for (const accessors of [false, true]) {
  test(`another site's answers do not reach the page${accessors ? ' that put accessors on Array.prototype and Object.prototype' : ''}`, { skip, timeout: 120000 }, async () => {
    let page = '';
    const asked = new Map(); // mark -> whether the user's cookie came with it
    const serve = async (who) => {
      const server = http.createServer((req, res) => {
        if (who === 'own' && req.url === '/') return res.writeHead(200, { 'content-type': 'text/html' }).end(page);
        const name = path.basename(req.url);
        const id = name.split('.')[0];
        const kind = KINDS.find((k) => k[0] === id);
        // (Two of the page's own addresses its server sends on; of the rest it lies about it has none.)
        // (The page's server sends these on, the other site on to an address of its own; and two within its origin.)
        if (id[0] === 'd' && who === 'own') return res.writeHead(302, { location: at(other, 'localhost') + name }).end();
        if (id[0] === 'd' && !req.url.startsWith('/QZ7')) return res.writeHead(302, { location: `/QZ7${id}/${name}` }).end();
        if ((id === 'og' || id === 'oh') && req.url === `/${name}`) return res.writeHead(302, { location: `/within/${name}` }).end();
        if (!kind || !kind[2] || (who === 'own' && id[0] === 'c')) return res.writeHead(404).end();
        if (who === 'other') asked.set(id, /who=the-user/.test(req.headers.cookie || ''));
        const sent = body(id, kind[3], who === 'cors');
        res.writeHead(200, { 'content-type': kind[2], 'content-length': sent.length, ...(who === 'cors' ? { 'access-control-allow-origin': '*' } : {}) });
        return res.end(sent);
      });
      await new Promise((ok) => server.listen(0, '127.0.0.1', ok));
      return server;
    };
    const at = (server, host) => `http://${host}:${server.address().port}/`;
    const own = await serve('own');
    const other = await serve('other');
    const cors = await serve('cors');
    try {
      page = text('PAGE').replace('WATCH', () => text('WATCH')).replace('LIES', () => text('LIES')).replaceAll('MODE', String(accessors))
        .replaceAll('https://other.test/', at(other, 'localhost')).replaceAll('https://page.test/', at(own, '127.0.0.1')).replaceAll('https://cors.test/', at(cors, 'localhost'));
      const said = await appReport('opaque-answers', 'OPAQUE', { OPAQUE_ANSWERS_PAGE: at(own, '127.0.0.1'), OPAQUE_ANSWERS_OTHER: at(other, 'localhost') });
      assert.equal(said.error, undefined, said.error);
      const lines = KINDS.map(([id, what]) => `${what} [${asked.has(id) ? `asked${asked.get(id) ? ', the cookie sent' : ''}` : 'not asked'}]: ${said.facts[id] ?? '-'}; seen by ${(said.seen[id] || ['nothing']).join(', ')}`);
      if (process.env.OPAQUE_ANSWERS_SAY) console.log(`${said.count} built-ins replaced\n${lines.join('\n')}\npixels: seen by ${(said.seen.pixels || ['nothing']).join(', ')}`);
      assert.ok(said.count > 1000, `only ${said.count} built-ins replaced`);
      assert.equal(asked.get('ab'), true, "the other site knew the user: its answers are the user's");
      for (const id of ['oa', 'ob', 'od']) assert.ok(said.seen[id], `the page's own is seen: ${lines.find((l) => l.startsWith(KINDS.find((k) => k[0] === id)[1]))}`);
      assert.equal(said.seen.pixels, undefined, "a picture's pixels, decoded in the page's world for a canvas that never gives them back, are seen by no built-in");
      const others = lines.filter((_, i) => KINDS[i][0][0] !== 'o');
      assert.deepEqual(others.filter((l) => /QZ7|drawn 201,99,37/.test(l) || !l.endsWith('seen by nothing')), [], "another site's answers were given to the page");
      // (An iframe within a srcdoc's page has no window here yet.)
      assert.deepEqual(lines.filter((l, i) => KINDS[i][0][0] === 'o' && !/length 16|(?:read|ran) QZ7/.test(l) && !(KINDS[i][0] === 'oi' && l.includes(': null TypeError'))), [], 'the page reads its own');
      // (`aw`, a script that is JSON: refused here (orb.cjs); foreign_answers.rs's main process gives it.)
      const here = [['aw', 'error'], ...TOLD.map(([id, told]) => [id, told.replace('https://other.test/', at(other, 'localhost'))])];
      assert.deepEqual(here.filter(([id, told]) => said.facts[id] !== told).map(([id]) => lines[KINDS.findIndex((k) => k[0] === id)]), [], "the page is told as Chromium's");
    } finally {
      for (const server of [own, other, cors]) {
        server.close();
        server.closeAllConnections();
      }
    }
  });
}
