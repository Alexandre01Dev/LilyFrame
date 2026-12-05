// Generates the time zone table of src/dom/js/015-intl.js (the Intl the bridge gives an engine without one) from ICU's
// time zone data, as node's Intl has it: node tools/make-zones.mjs. It rewrites the lines between the file's
// `<zone-table>` markers, and prints what it measured.
//
// A zone is its offsets today and the rules that switch between them, as a POSIX TZ string has them (the month, the
// week of the month or its last, the weekday, the local time), read from its transitions this year and checked against
// the years around it; and its names in en-US, in January and in July. A zone whose transitions follow no such rule
// (they move with a calendar of their own) keeps January's offset.
//
// And the other names ICU knows a zone by (its links: Asia/Kolkata, US/Eastern, Europe/Kyiv; Java's: PST, IST), each
// with the zone ICU resolves it to. Their list is the tz database's names (/usr/share/zoneinfo/tzdata.zi, or the file
// given as the first argument) and Java's; ICU decides which it knows, and what each is.
import { readFileSync, writeFileSync } from 'node:fs';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';

const YEAR = 2026, CHECK = [2024, 2025, 2027, 2028, 2030, 2035];
const MINUTE = 60000, DAY = 86400000;
const STYLES = ['long', 'short', 'shortGeneric', 'longGeneric'];

const offsetFormat = new Map();
// A zone's offset at t, in minutes (east positive).
function offsetAt(zone, t) {
  let f = offsetFormat.get(zone);
  if (!f) offsetFormat.set(zone, f = new Intl.DateTimeFormat('en-US', { timeZone: zone, timeZoneName: 'longOffset' }));
  const name = f.formatToParts(t).find((p) => p.type === 'timeZoneName').value;
  const m = /^GMT(?:([+-])(\d\d):(\d\d)(?::(\d\d))?)?$/.exec(name);
  if (!m) throw new Error(`${zone}: offset ${name}`);
  return m[1] ? (m[1] === '-' ? -1 : 1) * (Number(m[2]) * 60 + Number(m[3]) + Number(m[4] || 0) / 60) : 0;
}
// A year's transitions: [instant, offset before, offset after].
function transitions(zone, year) {
  const out = [];
  let t = Date.UTC(year, 0, 1), before = offsetAt(zone, t);
  for (const end = Date.UTC(year + 1, 0, 1); t < end; t += DAY / 2) {
    const after = offsetAt(zone, t + DAY / 2);
    if (after === before) continue;
    let lo = t, hi = t + DAY / 2;
    while (hi - lo > MINUTE) {
      const mid = lo + Math.floor((hi - lo) / 2 / MINUTE) * MINUTE;
      if (offsetAt(zone, mid) === before) lo = mid; else hi = mid;
    }
    out.push([hi, before, after]);
    before = after;
  }
  return out;
}
const daysIn = (y, m) => new Date(Date.UTC(y, m + 1, 0)).getUTCDate();
// A rule's instant in a year (015-intl.js computes it the same way): month m (1-12), week w (5: the last), weekday d,
// at local minute `at` of the offset before it.
function ruleInstant([m, w, d, at], year, offsetBefore) {
  const first = new Date(Date.UTC(year, m - 1, 1)).getUTCDay();
  let day = 1 + (d - first + 7) % 7 + (w - 1) * 7;
  while (day > daysIn(year, m - 1)) day -= 7;
  return Date.UTC(year, m - 1, day) + (at - offsetBefore) * MINUTE;
}
// The rules a transition fits: its week, and the last week when it is in it; and the same from the day before or after
// (Thursday at 26:00 is the Friday before the last Sunday, Sunday at -2:00 the Saturday before it), as POSIX allows.
function candidates([t, before]) {
  const out = [];
  for (const shift of [0, -1, 1]) {
    const local = new Date(t + before * MINUTE + shift * DAY);
    const y = local.getUTCFullYear(), m = local.getUTCMonth(), d = local.getUTCDate();
    const at = Math.round((t + before * MINUTE + shift * DAY - Date.UTC(y, m, d)) / MINUTE) - shift * 1440;
    out.push([m + 1, Math.ceil(d / 7), local.getUTCDay(), at]);
    if (d + 7 > daysIn(y, m)) out.push([m + 1, 5, local.getUTCDay(), at]);
  }
  return out;
}

const zones = Intl.supportedValuesOf('timeZone');
const canonical = new Map(zones.map((z, i) => [z, i]));
// The names to ask ICU about: the tz database's zones and links, Java's three letters and its SystemV zones.
const JAVA = 'ACT AET AGT ART AST BET BST CAT CNT CST CTT EAT ECT EET EST HST IET IST JST MET MIT MST NET NST PLT PNT PRC PRT PST ROC ROK SST VST WET CET EST5EDT CST6CDT MST7MDT PST8PDT'.split(' ');
const tzdata = readFileSync(process.argv[2] || '/usr/share/zoneinfo/tzdata.zi', 'utf8');
const asked = new Set(JAVA);
for (const line of tzdata.split('\n')) {
  const t = line.split(' ');
  if (t[0] === 'Z') asked.add(t[1]);
  else if (t[0] === 'L') asked.add(t[1]), asked.add(t[2]);
}
const aliases = [], unknown = [], toUtc = [];
for (const name of [...asked].sort((a, b) => (a < b ? -1 : a > b ? 1 : 0))) {
  if (canonical.has(name) || /^Etc\/GMT[+-]\d+$/.test(name)) continue;
  let resolved;
  try { resolved = new Intl.DateTimeFormat('en-US', { timeZone: name }).resolvedOptions().timeZone; } catch { unknown.push(name); continue; }
  if (resolved === 'UTC') toUtc.push(name);
  else if (canonical.has(resolved)) aliases.push(`${name} ${canonical.get(resolved).toString(36)}`);
  else unknown.push(`${name}=${resolved}`);
}
const names = [''];
const nameIndex = (n) => {
  let i = names.indexOf(n);
  if (i < 0) i = names.push(n) - 1;
  return i.toString(36);
};
// The name 015-intl.js computes for an offset (GMT±h[:mm], GMT+0): left out of the table.
const gmt = (offset, long) => {
  const sign = offset < 0 ? '-' : '+', h = Math.floor(Math.abs(offset) / 60), mi = Math.abs(offset) % 60;
  return long ? `GMT${sign}${String(h).padStart(2, '0')}:${String(mi).padStart(2, '0')}` : `GMT${sign}${h}${mi ? ':' + String(mi).padStart(2, '0') : ''}`;
};
const nameAt = (zone, t, style) => new Intl.DateTimeFormat('en-US', { timeZone: zone, timeZoneName: style }).formatToParts(t).find((p) => p.type === 'timeZoneName').value;
const rows = [], irregular = [];
let ruled = 0;
for (const zone of zones) {
  const jan = Date.UTC(YEAR, 0, 15), jul = Date.UTC(YEAR, 6, 15);
  const a = offsetAt(zone, jan), b = offsetAt(zone, jul);
  if (!Number.isInteger(a) || !Number.isInteger(b)) throw new Error(`${zone}: an offset of seconds`);
  let row = `${zone} ${a}`;
  if (a !== b) {
    const found = transitions(zone, YEAR);
    const toB = found.find((x) => x[2] === b), toA = found.find((x) => x[2] === a);
    const fits = (rule, to, before) => CHECK.every((y) => transitions(zone, y).some((x) => x[2] === to && x[0] === ruleInstant(rule, y, before)));
    const ruleB = toB && candidates(toB).find((r) => fits(r, b, a));
    const ruleA = toA && candidates(toA).find((r) => fits(r, a, b));
    if (ruleB && ruleA && found.length === 2) ruled++, row += ` ${b} ${ruleB[0]}.${ruleB[1]}.${ruleB[2]}/${ruleB[3]} ${ruleA[0]}.${ruleA[1]}.${ruleA[2]}/${ruleA[3]}`;
    else irregular.push(zone);
  }
  // The names: long and short in January and July (one when they are the same), the generic ones; the computed ones
  // as 0.
  const own = (n, offset, long) => n === gmt(offset, long) ? '0' : nameIndex(n);
  const at = [];
  for (const style of STYLES) {
    const long = style.startsWith('long');
    const nj = own(nameAt(zone, jan, style), a, long), nb = own(nameAt(zone, jul, style), b, long);
    at.push(style.endsWith('Generic') || nj === nb ? nj : `${nj},${nb}`);
  }
  if (at.some((x) => x !== '0')) row += ` ${at.join(' ')}`;
  rows.push(row);
}

const literal = (s) => "'" + s.replace(/\\/g, '\\\\').replace(/'/g, "\\'") + "'";
const versions = `ICU ${process.versions.icu}, tz ${process.versions.tz}, CLDR ${process.versions.cldr}`;
const table = `    // <zone-table> Generated by tools/make-zones.mjs from ${versions}: do not edit.
    // A zone per ';': its name, January's offset (minutes east), and when it changes July's offset and the rules
    // to July's and back (month.week.weekday/minute, week 5 the last); then its names, in base 36 in ZONE_NAMES (0
    // the one computed from the offset): long, short (January's,July's when they differ), shortGeneric, longGeneric.
    const ZONES = ${literal(rows.join(';'))};
    const ZONE_NAMES = ${JSON.stringify(names)};
    // The other names of the zones, each with its zone's place in ZONES (base 36).
    const ZONE_ALIASES = ${literal(aliases.join(';'))};
    // </zone-table>`;
const file = join(dirname(fileURLToPath(import.meta.url)), '..', 'src', 'dom', 'js', '015-intl.js');
const source = readFileSync(file, 'utf8');
const start = source.indexOf('    // <zone-table>'), end = source.indexOf('// </zone-table>');
if (start < 0 || end < 0) throw new Error('015-intl.js has no <zone-table> markers');
writeFileSync(file, source.slice(0, start) + table + source.slice(end + '// </zone-table>'.length));
console.log(`${versions}: ${rows.length} zones (${ruled} with rules), ${irregular.length} irregular (${irregular.join(', ')}), ${names.length} names, ${aliases.length} aliases, ${table.length} bytes`);
console.log(`resolved to UTC (015-intl.js names them itself): ${toUtc.join(' ')}`);
console.log(`left out (ICU knows them not, or as a zone of no other name): ${unknown.join(' ')}`);
