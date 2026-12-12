'use strict';
// An asar archive an app requires (`require('./core.asar')`, as Discord's desktop core does): Electron's fs reads it as
// a folder, Node's reads it as a file and runs its bytes as JavaScript. Here it is unpacked once into a folder of its
// own (keyed by its path, size and time), and the require resolves to that folder: its package.json's main, then
// index.js, as Electron resolves an archive.
//
// The format: a pickle of 4 bytes (4) and the header's size, then the header (a pickle: its size, the JSON's length,
// the JSON), then the files' bytes from 8 + that size on. A file marked `unpacked` lives in `<archive>.unpacked/`.

const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const crypto = require('node:crypto');

/** The archive's header: `{ files: { name: { files } | { size, offset, unpacked?, executable? } | { link } } }`. */
function readHeader(file) {
  const fd = fs.openSync(file, 'r');
  try {
    const head = Buffer.alloc(16);
    fs.readSync(fd, head, 0, 16, 0);
    const headerSize = head.readUInt32LE(4);
    const jsonSize = head.readUInt32LE(12);
    const json = Buffer.alloc(jsonSize);
    fs.readSync(fd, json, 0, jsonSize, 16);
    return { header: JSON.parse(json.toString('utf8')), base: 8 + headerSize };
  } finally {
    fs.closeSync(fd);
  }
}

/** Whether `file` is an asar archive: a file whose first pickle says 4 and whose header parses. */
function isArchive(file) {
  try {
    if (!fs.statSync(file).isFile()) return false;
    const fd = fs.openSync(file, 'r');
    const head = Buffer.alloc(4);
    try {
      fs.readSync(fd, head, 0, 4, 0);
    } finally {
      fs.closeSync(fd);
    }
    if (head.readUInt32LE(0) !== 4) return false;
    readHeader(file);
    return true;
  } catch {
    return false;
  }
}

/** `file` (an archive) written out under `dest`. */
function extract(file, dest) {
  const { header, base } = readHeader(file);
  const fd = fs.openSync(file, 'r');
  try {
    const walk = (node, at, inArchive) => {
      fs.mkdirSync(at, { recursive: true });
      for (const [name, entry] of Object.entries(node.files || {})) {
        if (name.includes('/') || name.includes('\\') || name === '..' || name === '.') continue;
        const to = path.join(at, name);
        const where = path.join(inArchive, name);
        if (entry.files) walk(entry, to, where);
        else if (entry.link !== undefined) continue;
        else if (entry.unpacked) {
          const from = path.join(`${file}.unpacked`, where);
          if (fs.existsSync(from)) fs.copyFileSync(from, to);
        } else {
          const size = Number(entry.size) || 0;
          const bytes = Buffer.alloc(size);
          if (size) fs.readSync(fd, bytes, 0, size, base + Number(entry.offset));
          fs.writeFileSync(to, bytes);
        }
      }
    };
    walk(header, dest, '');
  } finally {
    fs.closeSync(fd);
  }
}

/** The folder `file` (an archive) is unpacked into, made the first time. */
function unpacked(file, root = path.join(os.tmpdir(), 'unbound-electron-asar')) {
  const stat = fs.statSync(file);
  const key = crypto.createHash('sha256').update(`${path.resolve(file)}|${stat.size}|${stat.mtimeMs}`).digest('hex').slice(0, 16);
  const dest = path.join(root, `${path.basename(file, '.asar')}-${key}`);
  if (fs.existsSync(path.join(dest, '.complete'))) return dest;
  const partial = `${dest}.${process.pid}.partial`;
  extract(file, partial);
  fs.writeFileSync(path.join(partial, '.complete'), '');
  try {
    fs.renameSync(partial, dest);
  } catch (error) {
    // (Another process unpacked it first: its copy serves.)
    if (!fs.existsSync(path.join(dest, '.complete'))) throw error;
  }
  return dest;
}

module.exports = { isArchive, readHeader, extract, unpacked };
