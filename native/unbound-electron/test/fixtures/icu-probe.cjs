'use strict';
// What JavaScript sees of ICU (test/slim-icu.test.cjs): Intl in a few locales, sorting, segmenting, normalizing, and
// TextDecoder's encodings, printed as one JSON object to compare one ICU data library with another.
const r = {};
const t = (k, f) => { try { r[k] = f(); } catch (e) { r[k] = `throws ${e.code || e.name}: ${e.message}`.slice(0, 120); } };
const d = new Date(Date.UTC(2026, 10, 29, 15, 4, 5));
for (const l of ['en-US', 'en-GB', 'fr-FR', 'de-DE', 'ja-JP', 'zh-CN', 'ar-EG']) {
  t(`date ${l}`, () => new Intl.DateTimeFormat(l, { dateStyle: 'full', timeStyle: 'long', timeZone: 'Europe/Paris' }).format(d));
  t(`number ${l}`, () => new Intl.NumberFormat(l, { style: 'currency', currency: 'EUR' }).format(1234567.891));
  t(`resolved ${l}`, () => new Intl.DateTimeFormat(l).resolvedOptions().locale);
}
t('default locale', () => new Intl.DateTimeFormat().resolvedOptions().locale);
t('timeZone', () => new Intl.DateTimeFormat('en', { timeZone: 'America/New_York', timeZoneName: 'long' }).format(d));
t('sort sv', () => ['z', 'å', 'a', 'ä', 'o', 'ö'].sort(new Intl.Collator('sv').compare).join(''));
t('sort en', () => ['b', 'A', 'a', 'é', 'e', 'B', 'file10', 'file2'].sort(new Intl.Collator('en', { numeric: true }).compare).join(' '));
t('localeCompare', () => 'résumé'.localeCompare('resume', undefined, { sensitivity: 'base' }));
t('segment ja words', () => [...new Intl.Segmenter('ja', { granularity: 'word' }).segment('今日は良い天気です')].map((s) => s.segment).join('|'));
t('segment th words', () => [...new Intl.Segmenter('th', { granularity: 'word' }).segment('สวัสดีครับ')].map((s) => s.segment).join('|'));
t('segment en words', () => [...new Intl.Segmenter('en', { granularity: 'word' }).segment("Don't stop, Mr. Smith.")].map((s) => s.segment).join('|'));
t('graphemes', () => [...new Intl.Segmenter().segment('👨‍👩‍👧é')].length);
t('normalize', () => ['é'.normalize('NFD').length, 'ﬁ'.normalize('NFKC'), 'ẛ̣'.normalize('NFKD').length].join(','));
t('upper tr', () => 'i'.toLocaleUpperCase('tr'));
t('regexp props', () => /\p{Script=Greek}\p{Lu}/u.test('αA'));
t('plural', () => [new Intl.PluralRules('en').select(1), new Intl.PluralRules('ru').select(2), new Intl.PluralRules('ar').select(3)].join(','));
t('relative', () => new Intl.RelativeTimeFormat('en', { numeric: 'auto' }).format(-1, 'day'));
t('list', () => new Intl.ListFormat('en').format(['a', 'b', 'c']));
t('display names', () => [new Intl.DisplayNames('en', { type: 'region' }).of('FR'), new Intl.DisplayNames('fr', { type: 'language' }).of('de')].join(','));
t('unit', () => new Intl.NumberFormat('en', { style: 'unit', unit: 'kilometer-per-hour', unitDisplay: 'long' }).format(50));
t('supported', () => Intl.DateTimeFormat.supportedLocalesOf(['fr', 'en-GB', 'ja']).join(','));
t('url idna', () => new URL('http://bücher.example/').host);
t('domainToASCII', () => require('node:url').domainToASCII('español.com'));
t('toLocaleString', () => d.toLocaleString('en-US', { timeZone: 'UTC' }));
t('available calendars', () => Intl.supportedValuesOf('calendar').length);
t('available timezones', () => Intl.supportedValuesOf('timeZone').length);
const bytes = Buffer.from([0x41, 0x80, 0x9f, 0xa0, 0xa4, 0xc0, 0xe9, 0xfe, 0xff]);
for (const e of ['ibm866', 'iso-8859-2', 'iso-8859-3', 'iso-8859-4', 'iso-8859-5', 'iso-8859-6', 'iso-8859-7', 'iso-8859-8', 'iso-8859-8-i', 'iso-8859-10', 'iso-8859-13', 'iso-8859-14', 'iso-8859-15', 'iso-8859-16', 'koi8-r', 'koi8-u', 'macintosh', 'windows-874', 'windows-1250', 'windows-1251', 'windows-1252', 'windows-1253', 'windows-1254', 'windows-1255', 'windows-1256', 'windows-1257', 'windows-1258', 'x-mac-cyrillic', 'latin1', 'utf-16be', 'utf-16le']) {
  t(`decode ${e}`, () => new TextDecoder(e).decode(bytes));
}
const cjk = {
  gbk: [0xc4, 0xe3, 0xba, 0xc3, 0x80], gb18030: [0xc4, 0xe3, 0x81, 0x30, 0x81, 0x30], big5: [0xa4, 0xa4, 0xa4, 0xe5],
  'euc-jp': [0xc6, 0xfc, 0xcb, 0xdc, 0x8e, 0xb1, 0x8f, 0xb0, 0xa1], 'iso-2022-jp': [0x1b, 0x24, 0x42, 0x46, 0x7c, 0x4b, 0x5c, 0x1b, 0x28, 0x42, 0x41],
  shift_jis: [0x93, 0xfa, 0x96, 0x7b, 0xb1], 'euc-kr': [0xc7, 0xd1, 0xb1, 0xdb, 0x81, 0x41],
};
for (const [e, b] of Object.entries(cjk)) t(`decode ${e}`, () => new TextDecoder(e).decode(Buffer.from(b)));
t('transcode', () => require('node:buffer').transcode(Buffer.from('é€'), 'utf8', 'ucs2').toString('hex'));
console.log(JSON.stringify(r, null, 1));
