'use strict';
// What another origin answers to a script or an img asked without CORS (test/orb.test.cjs): [what it is, its status, its
// type (null: none), its other headers, its first bytes, whether Chromium 152 keeps it from the page (each served to it on
// this machine, an img and a script naming it: `net::ERR_BLOCKED_BY_ORB`)]. In JSON, for lilyframe-embed holds its pages'
// processes to the same (src/web/answer/orb.rs).
module.exports = require('./orb-cases.json').map(([what, status, type, headers, body, kept]) =>
  [what, status, type, headers, body.base64 ? Buffer.from(body.base64, 'base64') : body, kept]);
