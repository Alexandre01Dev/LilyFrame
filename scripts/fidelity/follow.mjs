// Follows the site bench of a run (report/<run>/run.log) and, page batch by page batch as the bench finishes them, takes
// Edge's GPU references (edgeref.mjs) and FrogLight's captures (flcapture.mjs). Ends when <total> pages are done.
// node follow.mjs <scratchpad> <conformance-data> <run> <total>   (FL_EXE and FL_BIN in the environment, as flcapture.mjs)
import fs from 'node:fs';
import path from 'node:path';
import { spawnSync } from 'node:child_process';
const [S, R, RUN, TOTAL] = process.argv.slice(2);
const HERE = path.dirname(new URL(import.meta.url).pathname.replace(/^\/([A-Za-z]:)/, '$1'));
const runLog = path.join(R, 'report', RUN, 'run.log');
const seen = new Set();
const sleep = ms => new Promise(r => setTimeout(r, ms));
for (;;) {
  const done = fs.existsSync(runLog) ? fs.readFileSync(runLog, 'utf8').split(/\r?\n/).map(l => (l.match(/^([\w.-]+): conformance/) || [])[1]).filter(Boolean) : [];
  const fresh = [...new Set(done)].filter(n => !seen.has(n));
  if (fresh.length) {
    for (const n of fresh) seen.add(n);
    spawnSync(process.execPath, [path.join(HERE, 'edgeref.mjs'), S, R, RUN, ...fresh], { stdio: 'inherit', timeout: 3600000 });
    spawnSync(process.execPath, [path.join(HERE, 'flcapture.mjs'), S, R, RUN, ...fresh], { stdio: 'inherit', env: process.env, timeout: 7200000 });
    console.log(`followed ${seen.size} pages`);
  }
  if (seen.size >= +TOTAL) break;
  await sleep(60000);
}
