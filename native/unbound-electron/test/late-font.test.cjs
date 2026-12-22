'use strict';
// A page's first picture kept for its next visit has its texts (test/fixtures/late-font). A page is shown before its web
// fonts, its texts not seen meanwhile: that picture is not one to show again. Checked: the visit whose font came late
// keeps what was compiled and no picture; the next, whose font is there, keeps both. It is skipped when FrogLight, the
// engine or the JS bridge is not built, and on the systems where no picture is kept (kept_picture.rs is macOS's).
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { appReport, built } = require('./helpers.cjs');

const FONT = path.join(__dirname, '../../lilyframe-compiler/tests/data/inter-opsz-latin.woff2');
const skip = (!built && 'FrogLight, the engine or the JS bridge is not built')
  || (process.platform !== 'darwin' && 'pictures are kept on macOS only')
  || (!fs.existsSync(FONT) && 'the font is LilyFrame\'s');

test("a page's picture is kept once it has its texts", { skip, timeout: 60000 }, async () => {
  const profile = fs.mkdtempSync(path.join(os.tmpdir(), 'unbound-late-font-'));
  try {
    const { kept } = await appReport('late-font', 'late-font', { LATE_FONT_PROFILE: profile, LATE_FONT_FILE: FONT });
    assert.deepEqual(kept, [1, 2]);
  } finally {
    fs.rmSync(profile, { recursive: true, force: true });
  }
});
