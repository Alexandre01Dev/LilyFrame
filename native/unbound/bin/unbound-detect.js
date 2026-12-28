#!/usr/bin/env node
'use strict';
// unbound-detect <app folder | executable | .app>… [--json]: which web engine each app embeds, and whether LilyFrame
// can run it unbound, with which backend, or why not (lib/detect.cjs). Exit code 0 when every app can be unbound now,
// 2 when preparation or backend support is required, 1 when one cannot.

const { detect, describe } = require('../lib/detect.cjs');

const args = process.argv.slice(2);
const json = args.includes('--json');
const targets = args.filter((a) => a !== '--json');
if (targets.length === 0 || targets.includes('--help') || targets.includes('-h')) {
  process.stdout.write('usage: unbound-detect <app folder | executable | .app>… [--json]\n');
  process.exit(targets.length === 0 ? 1 : 0);
}
const verdicts = targets.map((t) => detect(t));
if (json) process.stdout.write(JSON.stringify(verdicts.length === 1 ? verdicts[0] : verdicts, null, 2) + '\n');
else process.stdout.write(verdicts.map(describe).join('\n\n') + '\n');
process.exitCode = verdicts.some((v) => !v.can) ? 1 : verdicts.some((v) => !v.ready) ? 2 : 0;
