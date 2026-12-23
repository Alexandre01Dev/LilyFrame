// A server of the tests on both loopback addresses, 127.0.0.1 and ::1, at one port: for a page of http://127.0.0.1:PORT and
// a frame of http://localhost:PORT, which are two sites and which a system may look up as either address. Each address is
// taken for itself: a server on `::` leaves 127.0.0.1 at its port to whichever server asks for it next, and that one then
// answers this one's page (seen once in a whole run: a 401 of web-request.test.cjs's server for a frame's page).
const http = require('node:http');

const listen = (server, port, host) =>
  new Promise((resolve, reject) => {
    server.once('error', reject);
    server.listen(port, host, () => {
      server.removeListener('error', reject);
      server.unref();
      resolve(server.address().port);
    });
  });

/** Serves `answer(req, res)` on both, at a port free on both; resolves to the port. */
async function onLoopbacks(answer) {
  for (let tries = 1; ; tries++) {
    const four = http.createServer(answer);
    const port = await listen(four, 0, '127.0.0.1');
    try {
      await listen(http.createServer(answer), port, '::1');
      return port;
    } catch (e) {
      // (A machine without IPv6 looks localhost up as 127.0.0.1 alone.)
      if (e.code === 'EADDRNOTAVAIL' || e.code === 'EAFNOSUPPORT') return port;
      four.close();
      if (e.code !== 'EADDRINUSE' || tries === 20) throw e;
    }
  }
}

module.exports = { onLoopbacks };
