'use strict';
// Builds the report reader for Scalpel's main process: `frog build --target web scalpel_report.flet`, its module kept
// in built/scalpel_report.mjs (committed, so that Scalpel and its tests run where there is no frog).
//
//   FROG_CLI=<frog> node tools/scalpel-report/build.cjs [--check]
//
// --check builds to a scratch folder and fails when built/ is not what the sources give.
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { execFileSync } = require('node:child_process');

function build(frog = process.env.FROG_CLI || 'frog') {
  const out = fs.mkdtempSync(path.join(os.tmpdir(), 'scalpel-report-build-'));
  try {
    execFileSync(frog, ['build', '--target', 'web', path.join(__dirname, 'scalpel_report.flet'), '-o', out, '--plain'], { stdio: ['ignore', 'ignore', 'inherit'] });
    return fs.readFileSync(path.join(out, 'scalpel_report.js'), 'utf8');
  } finally {
    fs.rmSync(out, { recursive: true, force: true });
  }
}

const BUILT = path.join(__dirname, 'built', 'scalpel_report.mjs');

if (require.main === module) {
  const text = build();
  if (process.argv.includes('--check')) {
    if (!fs.existsSync(BUILT) || fs.readFileSync(BUILT, 'utf8') !== text) {
      process.stderr.write('built/scalpel_report.mjs is not what the sources give: run node tools/scalpel-report/build.cjs\n');
      process.exit(1);
    }
  } else {
    fs.mkdirSync(path.dirname(BUILT), { recursive: true });
    fs.writeFileSync(BUILT, text);
  }
}

module.exports = { build, BUILT };
