'use strict';
// tools/slim-icu.cjs: the smaller ICU data library a package's Node gets. Which items each profile keeps, and, when this
// Node loads ICU's data from a library of its own (Homebrew's shared build), what JavaScript sees with each: `lean`
// exactly what it sees with the full data, `en` the same in English and for every encoding, English elsewhere.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { execFileSync, spawnSync } = require('node:child_process');
const { keepItem, slim, WHATWG_CONVERTERS } = require('../tools/slim-icu.cjs');

const PROBE = path.join(__dirname, 'fixtures', 'icu-probe.cjs');

test('the items each profile keeps', () => {
  for (const profile of ['en', 'lean']) {
    // What Node and V8 never reach: gone from both.
    for (const item of ['translit/root.res', 'translit/en.res', 'rbnf/en.res', 'rbnf/root.res', 'rfc3491.spp', 'unames.icu', 'confusables.cfu', 'ibm-37_P100-1995.cnv', 'icu-internal-compound-t.cnv', 'ebcdic-xml-us.cnv']) {
      assert.equal(keepItem(profile, item), false, `${profile}: ${item}`);
    }
    // What every Intl call or TextDecoder needs: kept by both.
    for (const item of ['root.res', 'en.res', 'en_GB.res', 'pool.res', 'res_index.res', 'supplementalData.res', 'zoneinfo64.res', 'metaZones.res', 'timezoneTypes.res', 'plurals.res', 'numberingSystems.res', 'likelySubtags.res', 'uts46.nrm', 'nfkc.nrm', 'cnvalias.icu', 'coll/root.res', 'coll/ucadata.icu', 'coll/res_index.res', 'brkitr/word.brk', 'brkitr/root.res', 'zone/en.res', 'zone/pool.res', 'unit/root.res', 'curr/en_001.res', 'gb18030-2022.cnv', 'ibm-5348_P100-1997.cnv']) {
      assert.equal(keepItem(profile, item), true, `${profile}: ${item}`);
    }
  }
  // Other locales, and the word dictionaries: lean keeps them, en does not.
  for (const item of ['fr.res', 'de_CH.res', 'zh_Hant_TW.res', 'coll/zh.res', 'coll/de__PHONEBOOK.res', 'coll/de_.res', 'zone/ja.res', 'lang/fr.res', 'brkitr/ja.res', 'brkitr/cjdict.dict', 'brkitr/thaidict.dict']) {
    assert.equal(keepItem('lean', item), true, `lean: ${item}`);
    assert.equal(keepItem('en', item), false, `en: ${item}`);
  }
  assert.ok(WHATWG_CONVERTERS.length >= 30);
});

/** ICU's data library this Node loads, when it loads one of its own (Homebrew's shared Node): node → libnode → libicuuc. */
function icuDataLibrary() {
  if (process.platform !== 'darwin') return null;
  const seen = new Set();
  const queue = [fs.realpathSync(process.execPath)];
  while (queue.length) {
    const file = queue.shift();
    if (seen.has(file)) continue;
    seen.add(file);
    let text = '';
    try {
      text = execFileSync('otool', ['-L', file], { encoding: 'utf8' });
    } catch {
      continue;
    }
    for (const line of text.split('\n').slice(1)) {
      const dep = line.trim().split(' ')[0].replace(/^@(loader|executable)_path/, path.dirname(file));
      if (!dep || dep.startsWith('/usr/lib/') || dep.startsWith('/System/') || !fs.existsSync(dep)) continue;
      if (/libicudata\.\d+\.dylib$/.test(dep)) return fs.realpathSync(dep);
      if (/lib(node|icuuc)/.test(dep)) queue.push(fs.realpathSync(dep));
    }
  }
  return null;
}

const library = icuDataLibrary();
const skip = library ? false : 'this Node loads no ICU data library of its own (not a shared build such as Homebrew\'s)';

/** The probe's report with ICU's data from `folder` (a libicudata.NN.dylib of the same name), or this Node's own. */
function probe(folder) {
  const env = { ...process.env, TZ: 'UTC', LANG: 'en_US.UTF-8' };
  if (folder) env.DYLD_LIBRARY_PATH = folder;
  const r = spawnSync(process.execPath, [PROBE], { encoding: 'utf8', env });
  assert.equal(r.status, 0, r.stderr);
  return JSON.parse(r.stdout);
}

test('lean: JavaScript sees what it sees with the full data; en: the same in English and for every encoding', { skip, timeout: 120000 }, () => {
  const dir = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), 'unbound-icu-')));
  try {
    const full = probe(null);
    const sizes = {};
    for (const profile of ['lean', 'en']) {
      const folder = path.join(dir, profile);
      fs.mkdirSync(folder);
      // (named as libicuuc names it: libicudata.78.dylib, where the file itself is libicudata.78.3.dylib)
      const out = path.join(folder, `libicudata.${/libicudata\.(\d+)/.exec(path.basename(library))[1]}.dylib`);
      const r = slim({ in: library, out, profile });
      sizes[profile] = r.after;
      // The same library to the loader: its symbol, its install name, its versions.
      assert.match(execFileSync('nm', ['-gU', out], { encoding: 'utf8' }), /_icudt\d+_dat/);
      assert.equal(execFileSync('otool', ['-L', out], { encoding: 'utf8' }).split('\n')[1], execFileSync('otool', ['-L', library], { encoding: 'utf8' }).split('\n')[1]);
      // Loaded instead of the full one.
      const loaded = spawnSync(process.execPath, ['-e', '0'], { encoding: 'utf8', env: { ...process.env, DYLD_LIBRARY_PATH: folder, DYLD_PRINT_LIBRARIES: '1' } });
      assert.match(loaded.stderr, new RegExp(`${out.replace(/[.\\/]/g, '\\$&')}`), `${profile}: not loaded`);
    }
    assert.ok(sizes.en < 6 * 1048576, `en: ${sizes.en} bytes`);
    assert.ok(sizes.lean < fs.statSync(library).size * 0.9, `lean: ${sizes.lean} bytes`);

    assert.deepEqual(probe(path.join(dir, 'lean')), full);

    const en = probe(path.join(dir, 'en'));
    for (const key of Object.keys(full)) {
      // English, the encodings, normalizing, Unicode properties, graphemes, time zones: as with the full data.
      if (/ en-(US|GB)$|^decode |^(normalize|graphemes|regexp props|timeZone|transcode|url idna|domainToASCII|sort en|localeCompare|plural|relative|list|unit|toLocaleString|available )/.test(key)) {
        assert.equal(en[key], full[key], key);
      }
    }
    // Elsewhere, English: the locale resolved, its formats, its names; root's collation; words split by character.
    assert.equal(en['resolved fr-FR'], 'en-US');
    assert.equal(en['date fr-FR'], full['date en-US']);
    assert.equal(en['sort sv'], 'aåäoöz');
    assert.equal(en['segment ja words'], '今日は良い天気です');
    assert.equal(en.supported, 'en-GB');
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});
