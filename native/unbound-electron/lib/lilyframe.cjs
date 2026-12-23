'use strict';
// The LilyFrame checkout whose builds are used when no file is named and no package carries them.
//
// LILYFRAME names it. Otherwise it is the one this package is in (LilyFrame's native/unbound-electron), or the one
// beside this package's own repository (unbound-chromium/unbound-electron, then LilyFrame in the same folder).

const fs = require('node:fs');
const path = require('node:path');

/** Whether `folder` is a LilyFrame checkout: FrogLight's sources are in it. */
const isCheckout = (folder) => fs.existsSync(path.join(folder, 'native', 'froglight', 'Cargo.toml'));

/** LilyFrame's folder, for the package at `root`. One that is not there is still named: what looks in it finds nothing. */
function lilyframe(root = path.resolve(__dirname, '..'), named = process.env.LILYFRAME) {
  if (named) return path.resolve(named);
  const holding = path.resolve(root, '..', '..');
  return [holding, path.join(holding, 'LilyFrame')].find(isCheckout) || holding;
}

module.exports = { lilyframe, isCheckout };
