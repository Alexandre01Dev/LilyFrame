// Node 22's side of the comparison (src/crypto/tests.rs runs it): compare.js with Node's webcrypto, then checks of what
// the bridge made. `node node.mjs <compare.js> <seed> <rounds> <the bridge's results.json>` prints { theirs, verified }.
import { readFileSync } from 'node:fs';

const [, , script, seed, rounds, oursPath] = process.argv;
(0, eval)(readFileSync(script, 'utf8'));
const theirs = await globalThis.webcryptoCompare(Number(seed), Number(rounds));
const ours = JSON.parse(readFileSync(oursPath, 'utf8'));
const verified = await globalThis.webcryptoVerifyOther(ours);
process.stdout.write(JSON.stringify({ theirs, verified }));
