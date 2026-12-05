#!/usr/bin/env node
'use strict';
// node tools/slim-icu.cjs --in <libicudata.NN.dylib> --out <file> [--profile lean | en] [--keep <file>]
//
// A smaller ICU data library for the Node a package carries, made from the one it came with (Homebrew's
// libicudata.NN.dylib, 32 MB in ICU 78) with ICU's own tools (icupkg, derb, genrb: Homebrew's icu4c, beside that
// library), so with no download and no Node build. The library is the same but for its data: the same symbol
// (icudtNN_dat), install name and versions, so libicuuc loads it as it loaded the first.
//
//   lean   what Node and V8 can never reach: transliteration, spelled-out numbers (RBNF), character names, stringprep,
//          spoofing data, and the encodings outside the web's (TextDecoder's WHATWG set). JavaScript sees no difference.
//   en     lean, and the locales English and root only (as Node's small-icu): Intl formats, sorts and names things in
//          English for every locale, and Intl.Segmenter splits Chinese, Japanese, Thai, Lao, Khmer and Burmese text
//          into characters rather than words (their dictionaries are gone).
//
// --keep names a file that receives the list of items kept. macOS only (the library is a Mach-O dylib).

const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { execFileSync } = require('node:child_process');
const { makeExecutable } = require('../lib/file-mode.cjs');

const PROFILES = ['en', 'lean'];
/** The trees under the data's root, each with its own locales and res_index. */
const TREES = ['brkitr', 'coll', 'curr', 'lang', 'rbnf', 'region', 'translit', 'unit', 'zone'];
/**
 * TextDecoder's encodings (the WHATWG Encoding Standard's), by the converter each opens in ICU 78 (`uconv -l`). Node 26
 * decodes the single-byte ones itself, but they cost 3 KB each and an older or newer Node may ask ICU for them.
 */
const WHATWG_CONVERTERS = [
  'ibm-866_P100-1995', // ibm866
  'ibm-912_P100-1995', // iso-8859-2
  'ibm-913_P100-2000', // iso-8859-3
  'ibm-914_P100-1995', // iso-8859-4
  'ibm-915_P100-1995', // iso-8859-5
  'ibm-1089_P100-1995', // iso-8859-6
  'ibm-9005_X110-2007', // iso-8859-7
  'ibm-5012_P100-1999', // iso-8859-8, iso-8859-8-i
  'iso-8859_10-1998', // iso-8859-10
  'ibm-921_P100-1995', // iso-8859-13
  'iso-8859_14-1998', // iso-8859-14
  'ibm-923_P100-1998', // iso-8859-15 (ICU has no iso-8859-16: Node decodes it itself)
  'ibm-878_P100-1996', // koi8-r
  'ibm-1168_P100-2002', // koi8-u
  'macos-0_2-10.2', // macintosh
  'macos-7_3-10.2', // x-mac-cyrillic
  'windows-874-2000', // windows-874
  'ibm-5346_P100-1998', // windows-1250
  'ibm-5347_P100-1998', // windows-1251
  'ibm-5348_P100-1997', // windows-1252
  'ibm-5349_P100-1998', // windows-1253
  'ibm-5350_P100-1998', // windows-1254
  'ibm-9447_P100-2002', // windows-1255
  'ibm-9448_X100-2005', // windows-1256
  'ibm-9449_P100-2002', // windows-1257
  'ibm-5354_P100-1998', // windows-1258
  'windows-936-2000', // gbk
  'gb18030-2022', // gb18030
  'windows-950-2000', // big5
  'euc-jp-2007', // euc-jp
  'ibm-943_P15A-2003', // shift_jis, and iso-2022-jp's JIS X 0208
  'ibm-970_P110_P110-2006_U2', // euc-kr
];

function parse(argv) {
  const options = { profile: 'en' };
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    const value = () => {
      if (i + 1 >= argv.length) throw new Error(`${a} needs a value`);
      return argv[++i];
    };
    if (a === '--in') options.in = path.resolve(value());
    else if (a === '--out') options.out = path.resolve(value());
    else if (a === '--profile') options.profile = value();
    else if (a === '--keep') options.keep = path.resolve(value());
    else if (a === '--help' || a === '-h') options.help = true;
    else throw new Error(`unknown argument ${a}`);
  }
  if (!options.help) {
    if (!options.in || !options.out) throw new Error('--in and --out are needed');
    if (!PROFILES.includes(options.profile)) throw new Error(`--profile is one of ${PROFILES.join(', ')}`);
  }
  return options;
}

const run = (tool, args, options = {}) => execFileSync(tool, args, { encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'], ...options });

/** ICU's tools for this library: the icu4c installation it belongs to (Homebrew's lib/ beside bin/ and sbin/). */
function tools(library) {
  const prefix = path.dirname(path.dirname(fs.realpathSync(library)));
  const find = (name) => {
    for (const dir of ['sbin', 'bin']) {
      const p = path.join(prefix, dir, name);
      if (fs.existsSync(p)) return p;
    }
    throw new Error(`no ${name} in ${prefix}: slimming ICU's data needs the icu4c that ${path.basename(library)} came with`);
  };
  return { icupkg: find('icupkg'), derb: find('derb'), genrb: find('genrb') };
}

/** The data blob inside the library: its symbol (_icudtNN_dat), and where it starts and ends in the file. */
function blob(library) {
  const symbols = run('nm', ['-gU', library]).split('\n').map((l) => l.trim().split(/\s+/));
  const found = symbols.find((s) => s.length === 3 && /^_icudt\d+_dat$/.test(s[2]));
  if (!found) throw new Error(`${library} has no _icudtNN_dat: not an ICU data library`);
  const address = BigInt(`0x${found[0]}`);
  const lines = run('otool', ['-l', library]).split('\n').map((l) => l.trim());
  for (let i = 0; i < lines.length; i++) {
    if (lines[i] !== 'sectname __const' || lines[i + 1] !== 'segname __TEXT') continue;
    const field = (name) => lines.slice(i, i + 8).find((l) => l.startsWith(`${name} `)).split(/\s+/)[1];
    const start = BigInt(field('addr'));
    const size = BigInt(field('size'));
    const offset = BigInt(field('offset'));
    if (address < start || address >= start + size) continue;
    return { symbol: found[2].slice(1), offset: Number(offset + address - start), length: Number(start + size - address) };
  }
  throw new Error(`${library}: ${found[2]} is not in __TEXT,__const`);
}

/** The library's own install name, versions and oldest macOS, which the new one keeps. */
function identity(library) {
  const line = run('otool', ['-L', library]).split('\n')[1].trim();
  const m = /^(\S+) \(compatibility version ([\d.]+), current version ([\d.]+)\)/.exec(line);
  if (!m) throw new Error(`${library}: no install name`);
  const minos = /cmd LC_BUILD_VERSION\n(?:.*\n)*?\s*minos ([\d.]+)/.exec(run('otool', ['-l', library]));
  return { name: m[1], compatibility: m[2], current: m[3], minos: minos ? minos[1] : null };
}

// (de_ and de__PHONEBOOK too: collation's aliases for a locale's variants)
const LOCALE = /^[a-z]{2,3}(_[A-Za-z0-9]*)*$/;
/** Whether a locale id stays in the profile. */
const keepLocale = (profile, id) => profile !== 'en' || id === 'root' || id === 'en' || id.startsWith('en_');

/** Whether item `name` (as icupkg lists it: `af.res`, `coll/de.res`, `ibm-912_P100-1995.cnv`) stays. */
function keepItem(profile, name) {
  const slash = name.indexOf('/');
  const tree = slash < 0 ? '' : name.slice(0, slash);
  const file = slash < 0 ? name : name.slice(slash + 1);
  const ext = path.extname(file);
  const base = file.slice(0, -ext.length);
  if (tree === 'translit' || tree === 'rbnf') return false;
  if (ext === '.spp' || ext === '.cfu' || file === 'unames.icu') return false;
  if (ext === '.cnv') return WHATWG_CONVERTERS.includes(base);
  if (ext === '.dict') return profile !== 'en';
  if (ext === '.res' && base !== 'pool' && base !== 'res_index' && LOCALE.test(base)) return keepLocale(profile, base);
  return true;
}

/** A bundle of `tree` as text (derb). derb reads a bundle of the root folder only from a folder of its own. */
function dump(icu, folder, tree, file, scratch) {
  const own = path.join(scratch, 'dump', tree || 'main');
  fs.mkdirSync(own, { recursive: true });
  for (const f of [file, 'pool.res']) {
    if (fs.existsSync(path.join(folder, tree, f))) fs.copyFileSync(path.join(folder, tree, f), path.join(own, f));
  }
  return run(icu.derb, ['-c', path.join(path.basename(own), file)], { cwd: path.dirname(own) });
}

/** Writes `text`, a bundle's source, as `file` of `tree` again (genrb). */
function compile(icu, folder, tree, file, text, scratch) {
  const source = path.join(scratch, 'dump', tree || 'main', file.replace(/\.res$/, '.txt'));
  fs.writeFileSync(source, text);
  const target = path.join(folder, tree, file);
  fs.rmSync(target, { force: true });
  run(icu.genrb, ['-q', '-e', 'UTF-8', '-d', path.join(folder, tree), source]);
  if (!fs.existsSync(target)) throw new Error(`genrb wrote no ${path.join(tree, file)}`);
}

/** res_index of a tree without the locales the profile leaves out; it has no parent bundle (nofallback). */
function rewriteIndex(icu, folder, tree, profile, scratch) {
  if (!fs.existsSync(path.join(folder, tree, 'res_index.res'))) return;
  const text = dump(icu, folder, tree, 'res_index.res', scratch)
    .split('\n')
    .filter((line) => {
      const m = /^\s+(\S+) \{ "" \}$/.exec(line);
      return !m || !LOCALE.test(m[1]) || keepLocale(profile, m[1]);
    })
    .join('\n')
    .replace(/^res_index\{/m, 'res_index:table(nofallback){');
  compile(icu, folder, tree, 'res_index.res', text, scratch);
}

/**
 * brkitr without its dictionaries: root no longer names them (ICU then breaks those scripts' words by character), and
 * the rule files no kept bundle names are left out too. Returns the brkitr items to drop.
 */
function pruneBreaks(icu, folder, kept, scratch) {
  const root = dump(icu, folder, 'brkitr', 'root.res', scratch)
    .replace(/^ {4}dictionaries\{\n(?: {8}.*\n)*? {4}\}\n/m, '')
    .replace(/^ {8}"[^"]+\.dict",\n/gm, '');
  compile(icu, folder, 'brkitr', 'root.res', root, scratch);
  const named = new Set();
  for (const item of kept.filter((i) => i.startsWith('brkitr/') && i.endsWith('.res'))) {
    const text = dump(icu, folder, 'brkitr', item.slice('brkitr/'.length), scratch);
    for (const m of text.matchAll(/"([^"]+\.brk)"/g)) named.add(`brkitr/${m[1]}`);
  }
  return kept.filter((i) => i.startsWith('brkitr/') && i.endsWith('.brk') && !named.has(i));
}

/** Assembles `dat` into a dylib that exports it as `symbol`, named and versioned as `id`. */
function link(dat, symbol, id, out, scratch) {
  const asm = path.join(scratch, 'data.s');
  fs.writeFileSync(asm, `\t.section __TEXT,__const\n\t.globl _${symbol}\n\t.p2align 4\n_${symbol}:\n\t.incbin ${JSON.stringify(dat)}\n`);
  const arch = run('lipo', ['-archs', dat.replace(/\.dat$/, '.dylib')], { stdio: ['ignore', 'pipe', 'ignore'] }).trim();
  const archs = arch ? arch.split(/\s+/) : [os.arch() === 'arm64' ? 'arm64' : 'x86_64'];
  run('clang', [
    '-dynamiclib',
    ...archs.flatMap((a) => ['-arch', a]),
    ...(id.minos ? [`-mmacosx-version-min=${id.minos}`] : []),
    '-install_name', id.name,
    '-compatibility_version', id.compatibility,
    '-current_version', id.current,
    '-o', out,
    asm,
  ]);
}

function slim(options) {
  const icu = tools(options.in);
  const { symbol, offset, length } = blob(options.in);
  const id = identity(options.in);
  const scratch = fs.mkdtempSync(path.join(os.tmpdir(), 'slim-icu-'));
  try {
    // icupkg names a package's items after the file's name: icudt78l (l for little-endian).
    const name = `${symbol.replace(/_dat$/, '')}l`;
    fs.mkdirSync(path.join(scratch, 'in'));
    const whole = path.join(scratch, 'in', `${name}.dat`);
    const fd = fs.openSync(options.in, 'r');
    const bytes = Buffer.alloc(length);
    fs.readSync(fd, bytes, 0, length, offset);
    fs.closeSync(fd);
    if (bytes[2] !== 0xda || bytes[3] !== 0x27) throw new Error(`${options.in}: ${symbol} is not ICU data`);
    fs.writeFileSync(whole, bytes);
    const items = run(icu.icupkg, ['-l', whole]).split('\n').map((l) => l.trim()).filter(Boolean);
    let kept = items.filter((item) => keepItem(options.profile, item));
    for (const converter of WHATWG_CONVERTERS) {
      if (!items.includes(`${converter}.cnv`)) process.stderr.write(`slim-icu: warning: this ICU has no ${converter}.cnv\n`);
    }
    const list = path.join(scratch, 'kept.txt');
    fs.writeFileSync(list, `${kept.join('\n')}\n`);
    const folder = path.join(scratch, 'items');
    fs.mkdirSync(folder);
    run(icu.icupkg, ['-x', list, '-d', folder, whole]);
    if (options.profile === 'en') {
      for (const tree of ['', ...TREES]) rewriteIndex(icu, folder, tree, options.profile, scratch);
      const unused = pruneBreaks(icu, folder, kept, scratch);
      for (const item of unused) fs.rmSync(path.join(folder, item));
      kept = kept.filter((item) => !unused.includes(item));
      fs.writeFileSync(list, `${kept.join('\n')}\n`);
    }
    const dat = path.join(scratch, `${name}.dat`);
    // The items those need too (a converter's extension tables: windows-936-2000 is ibm-1386_P100-2001 and more), as
    // icupkg names them, until it has them all.
    for (let round = 0; ; round++) {
      try {
        run(icu.icupkg, ['-tl', '-s', folder, '-a', list, 'new', dat]);
        break;
      } catch (e) {
        const missing = [...String(e.stderr).matchAll(/depends on missing item (\S+)/g)].map((m) => m[1]);
        const more = [...new Set(missing)].filter((item) => items.includes(item) && !kept.includes(item));
        if (more.length === 0 || round > 8) throw new Error(`icupkg: ${String(e.stderr).trim()}`);
        const extra = path.join(scratch, 'more.txt');
        fs.writeFileSync(extra, `${more.join('\n')}\n`);
        run(icu.icupkg, ['-x', extra, '-d', folder, whole]);
        kept = [...kept, ...more];
        fs.writeFileSync(list, `${kept.join('\n')}\n`);
        fs.rmSync(dat, { force: true });
      }
    }
    // (lipo is asked of the library given: link() looks for it beside the .dat)
    fs.copyFileSync(options.in, dat.replace(/\.dat$/, '.dylib'));
    const out = path.join(scratch, 'out.dylib');
    link(dat, symbol, id, out, scratch);
    fs.copyFileSync(out, options.out);
    makeExecutable(options.out);
    if (options.keep) fs.writeFileSync(options.keep, `${kept.join('\n')}\n`);
    return { items: items.length, kept: kept.length, before: fs.statSync(options.in).size, after: fs.statSync(options.out).size, data: fs.statSync(dat).size };
  } finally {
    fs.rmSync(scratch, { recursive: true, force: true });
  }
}

function main() {
  const options = parse(process.argv.slice(2));
  if (options.help) {
    process.stdout.write(fs.readFileSync(__filename, 'utf8').split('\n').slice(2, 3).map((l) => l.replace(/^\/\/ ?/, '')).join('\n') + '\n');
    return;
  }
  const r = slim(options);
  const MB = (b) => (b / 1048576).toFixed(1);
  process.stdout.write(`${path.basename(options.out)} (${options.profile}): ${r.kept} of ${r.items} items, ${MB(r.before)} MB → ${MB(r.after)} MB\n`);
}

if (require.main === module) {
  try {
    main();
  } catch (e) {
    process.stderr.write(`slim-icu: ${e.message}\n`);
    process.exit(1);
  }
}

module.exports = { slim, keepItem, keepLocale, WHATWG_CONVERTERS, PROFILES };
