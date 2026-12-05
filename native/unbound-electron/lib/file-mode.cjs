'use strict';
// A file made executable as `chmod +x` makes it under the user's umask: each class of users that may read it may now
// run it (rw-r--r-- becomes rwxr-xr-x, rw------- becomes rwx------), and none gets a permission it had no reading of.

const fs = require('node:fs');

/** The mode `mode` with the execute bit of each class that has the read bit. */
function executableMode(mode) {
  const bits = mode & 0o7777;
  return bits | ((bits & 0o444) >> 2);
}

/** `file` made executable by whoever may read it. */
function makeExecutable(file) {
  fs.chmodSync(file, executableMode(fs.statSync(file).mode));
}

module.exports = { executableMode, makeExecutable };
