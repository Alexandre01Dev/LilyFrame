'use strict';
// What unbound-detect reads of a Windows executable or library (PE): the DLLs it imports, the names it exports, and its
// version resource's strings (FileVersion, ProductName…). Read from the file's headers and the sections they point
// to, never the whole file: Chromium's chrome.dll is 200 MB.

const fs = require('node:fs');

/** `length` bytes at `offset` of an open file (fewer at its end). */
function readAt(fd, offset, length) {
  const buf = Buffer.alloc(length);
  const n = fs.readSync(fd, buf, 0, length, offset);
  return buf.subarray(0, n);
}

/** The headers of a PE file: its sections and data directories, or null for a file that is not one. */
function headers(fd) {
  const dos = readAt(fd, 0, 64);
  if (dos.length < 64 || dos.readUInt16LE(0) !== 0x5a4d) return null; // MZ
  const peOffset = dos.readUInt32LE(0x3c);
  const head = readAt(fd, peOffset, 24 + 240);
  if (head.length < 24 || head.readUInt32LE(0) !== 0x00004550) return null; // PE\0\0
  const machine = head.readUInt16LE(4);
  const sections = head.readUInt16LE(6);
  const optSize = head.readUInt16LE(20);
  const characteristics = head.readUInt16LE(22);
  const opt = readAt(fd, peOffset + 24, optSize);
  if (opt.length < 2) return null;
  const magic = opt.readUInt16LE(0);
  const plus = magic === 0x20b;
  const dirStart = plus ? 112 : 96;
  const count = opt.length >= dirStart ? opt.readUInt32LE(dirStart - 4) : 0;
  const dirs = [];
  for (let i = 0; i < Math.min(count, 16); i++) {
    const at = dirStart + i * 8;
    if (at + 8 > opt.length) break;
    dirs.push({ rva: opt.readUInt32LE(at), size: opt.readUInt32LE(at + 4) });
  }
  const table = readAt(fd, peOffset + 24 + optSize, sections * 40);
  const list = [];
  for (let i = 0; i < sections && (i + 1) * 40 <= table.length; i++) {
    const s = table.subarray(i * 40, i * 40 + 40);
    list.push({
      name: s.subarray(0, 8).toString('latin1').replace(/\0+$/, ''),
      vsize: s.readUInt32LE(8),
      rva: s.readUInt32LE(12),
      rawSize: s.readUInt32LE(16),
      raw: s.readUInt32LE(20),
    });
  }
  return { machine, plus, dll: (characteristics & 0x2000) !== 0, dirs, sections: list };
}

/** The file offset of an RVA, or -1. */
function offsetOf(h, rva) {
  for (const s of h.sections) {
    const size = Math.max(s.vsize, s.rawSize);
    if (rva >= s.rva && rva < s.rva + size) return s.raw + (rva - s.rva);
  }
  return -1;
}

/** A NUL-terminated ASCII string at an RVA (at most 512 bytes). */
function cString(fd, h, rva) {
  const at = offsetOf(h, rva);
  if (at < 0) return '';
  const buf = readAt(fd, at, 512);
  const end = buf.indexOf(0);
  return buf.subarray(0, end < 0 ? buf.length : end).toString('latin1');
}

function imports(fd, h) {
  const dir = h.dirs[1];
  if (!dir || !dir.rva) return [];
  const at = offsetOf(h, dir.rva);
  if (at < 0) return [];
  const names = [];
  for (let i = 0; i < 4096; i++) {
    const d = readAt(fd, at + i * 20, 20);
    if (d.length < 20) break;
    const nameRva = d.readUInt32LE(12);
    if (!nameRva && !d.readUInt32LE(0) && !d.readUInt32LE(16)) break;
    const name = cString(fd, h, nameRva);
    if (name) names.push(name);
  }
  // Delay-loaded DLLs too (directory 13): WebView2Loader is often one.
  const delay = h.dirs[13];
  if (delay && delay.rva) {
    const dat = offsetOf(h, delay.rva);
    for (let i = 0; dat >= 0 && i < 1024; i++) {
      const d = readAt(fd, dat + i * 32, 32);
      if (d.length < 32) break;
      const nameRva = d.readUInt32LE(4);
      if (!nameRva) break;
      const name = cString(fd, h, nameRva);
      if (name) names.push(name);
    }
  }
  return names;
}

function exports_(fd, h, limit = 20000) {
  const dir = h.dirs[0];
  if (!dir || !dir.rva) return [];
  const at = offsetOf(h, dir.rva);
  if (at < 0) return [];
  const d = readAt(fd, at, 40);
  if (d.length < 40) return [];
  const count = Math.min(d.readUInt32LE(24), limit);
  const namesAt = offsetOf(h, d.readUInt32LE(32));
  if (namesAt < 0) return [];
  const table = readAt(fd, namesAt, count * 4);
  const out = [];
  for (let i = 0; i + 4 <= table.length; i += 4) out.push(cString(fd, h, table.readUInt32LE(i)));
  return out;
}

/**
 * The version resource's strings (`FileVersion`, `ProductVersion`, `ProductName`, `FileDescription`,
 * `CompanyName`…): found by their UTF-16 keys in the resource section, which is small, not by walking its tree.
 */
function versionStrings(fd, h) {
  const dir = h.dirs[2];
  if (!dir || !dir.rva || !dir.size) return {};
  const at = offsetOf(h, dir.rva);
  if (at < 0) return {};
  const res = readAt(fd, at, Math.min(dir.size, 8 * 1024 * 1024));
  const start = res.indexOf(Buffer.from('VS_VERSION_INFO', 'utf16le'));
  if (start < 0) return {};
  const block = res.subarray(start, start + 16384);
  const out = {};
  for (const key of ['FileVersion', 'ProductVersion', 'ProductName', 'FileDescription', 'CompanyName', 'InternalName', 'OriginalFilename']) {
    const k = block.indexOf(Buffer.from(`${key}\0`, 'utf16le'));
    if (k < 0) continue;
    // The value follows the key's NUL, aligned on 4 bytes (the resource's data is: `start` is counted from it).
    let v = k + (key.length + 1) * 2;
    while ((start + v) % 4 !== 0) v++;
    let end = v;
    while (end + 1 < block.length && !(block[end] === 0 && block[end + 1] === 0)) end += 2;
    const value = block.subarray(v, end).toString('utf16le').trim();
    if (value) out[key] = value;
  }
  return out;
}

/** What unbound-detect needs of a PE file: null for a file that is not one or cannot be read. */
function readPe(file, { exportLimit = 20000 } = {}) {
  let fd;
  try {
    fd = fs.openSync(file, 'r');
  } catch {
    return null;
  }
  try {
    const h = headers(fd);
    if (!h) return null;
    return {
      dll: h.dll,
      arch: { 0x14c: 'x86', 0x8664: 'x64', 0xaa64: 'arm64' }[h.machine] || `0x${h.machine.toString(16)}`,
      imports: imports(fd, h),
      exports: exports_(fd, h, exportLimit),
      version: versionStrings(fd, h),
    };
  } catch {
    return null;
  } finally {
    fs.closeSync(fd);
  }
}

module.exports = { readPe };
