#!/usr/bin/env node
'use strict';
// The skill's way in to scalpel's commands (tools/scalpel-cli.cjs), from wherever this folder is linked: Node follows
// the links of the script it runs, so the path below is the real folder's.
require('../../tools/scalpel-cli.cjs')
  .main(process.argv.slice(2))
  .then((code) => {
    process.exitCode = code;
  })
  .catch((error) => {
    process.stderr.write(`scalpel: ${error.message}\n`);
    process.exit(1);
  });
