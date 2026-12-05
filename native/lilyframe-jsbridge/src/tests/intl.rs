//! The Intl the bridge gives QuickJS, which has none (src/dom/js/015-intl.js): what a page that sorts names, formats a
//! number or a date, or asks the time zone finds there, against what ICU gives (node 26: ICU 78.3, CLDR 48.0, tz 2026a,
//! as V8 has it), each expression's result. The machine's time zone is in none of them but one: its wall clock.

use super::*;

const CASES: &[(&str, &str)] = &[
        ("['b', 'a', 'B', 'é', 'e', 'z', 'Z', 'ä', 'Ab', 'ab', '10', '9', '-x', 'x'].sort(new Intl.Collator().compare).join()",
         "-x,10,9,a,ä,ab,Ab,b,B,e,é,x,z,Z"),
        ("['item10', 'item2', 'Item1', 'item02'].sort(new Intl.Collator('en', { numeric: true }).compare).join()",
         "Item1,item2,item02,item10"),
        ("['ε', 'Δ', 'α', 'я', 'Б', 'а'].sort((a, b) => a.localeCompare(b)).join()",
         "α,Δ,ε,а,Б,я"),
        ("String(['a'.localeCompare('B'), 'B'.localeCompare('a'), 'résumé'.localeCompare('resume', 'en', { sensitivity: 'base' }), new Intl.Collator('en', { sensitivity: 'accent' }).compare('a', 'A'), new Intl.Collator('en', { caseFirst: 'upper' }).compare('a', 'A')])",
         "-1,1,0,0,1"),
        ("['co-op', 'coop', 'co op', 'Coop'].sort(new Intl.Collator('en', { ignorePunctuation: true }).compare).join('|')",
         "co-op|coop|co op|Coop"),
        ("JSON.stringify(new Intl.Collator().resolvedOptions())",
         "{\"locale\":\"en-US\",\"usage\":\"sort\",\"sensitivity\":\"variant\",\"ignorePunctuation\":false,\"collation\":\"default\",\"numeric\":false,\"caseFirst\":\"false\"}"),
        ("(1234567.891).toLocaleString()",
         "1,234,567.891"),
        ("(1.005).toLocaleString('en', { maximumFractionDigits: 2 })",
         "1.01"),
        ("new Intl.NumberFormat('en-US', { style: 'currency', currency: 'EUR' }).format(-1234.5)",
         "-€1,234.50"),
        ("new Intl.NumberFormat('en-US', { style: 'currency', currency: 'JPY', currencyDisplay: 'name' }).format(1234)",
         "1,234 Japanese yen"),
        ("new Intl.NumberFormat('en', { notation: 'compact' }).format(1234567) + ' ' + new Intl.NumberFormat('en', { notation: 'compact', compactDisplay: 'long' }).format(98765)",
         "1.2M 99 thousand"),
        ("new Intl.NumberFormat('en', { notation: 'scientific' }).format(123456) + ' ' + new Intl.NumberFormat('en', { notation: 'engineering' }).format(0.000123)",
         "1.235E5 123E-6"),
        ("new Intl.NumberFormat('en', { style: 'percent', maximumFractionDigits: 1, signDisplay: 'exceptZero' }).format(0.12345)",
         "+12.3%"),
        ("new Intl.NumberFormat('en', { style: 'unit', unit: 'kilobyte', unitDisplay: 'long' }).format(2) + ' ' + new Intl.NumberFormat('en', { style: 'unit', unit: 'kilometer-per-hour' }).format(50)",
         "2 kilobytes 50 km/h"),
        ("new Intl.NumberFormat('en', { maximumSignificantDigits: 3 }).format(123456) + ' ' + new Intl.NumberFormat('en', { minimumIntegerDigits: 3, useGrouping: false }).format(7)",
         "123,000 007"),
        ("new Intl.NumberFormat('en', { style: 'currency', currency: 'USD', currencySign: 'accounting' }).format(-3.5)",
         "($3.50)"),
        ("new Intl.NumberFormat('en').formatToParts(-12345.6).map((p) => p.type + ':' + p.value).join(' ')",
         "minusSign:- integer:12 group:, integer:345 decimal:. fraction:6"),
        ("new Intl.NumberFormat('en').formatRange(3, 5) + ' ' + new Intl.NumberFormat('en', { style: 'currency', currency: 'USD', maximumFractionDigits: 0 }).formatRange(2.9, 3.1)",
         "3–5 ~$3"),
        ("(12345678901234567890n).toLocaleString() + ' ' + String(NaN.toLocaleString()) + ' ' + (-Infinity).toLocaleString() + ' ' + (-0).toLocaleString()",
         "12,345,678,901,234,567,890 NaN -∞ -0"),
        ("JSON.stringify(new Intl.NumberFormat('en', { style: 'currency', currency: 'EUR' }).resolvedOptions())",
         "{\"locale\":\"en\",\"numberingSystem\":\"latn\",\"style\":\"currency\",\"currency\":\"EUR\",\"currencyDisplay\":\"symbol\",\"currencySign\":\"standard\",\"minimumIntegerDigits\":1,\"minimumFractionDigits\":2,\"maximumFractionDigits\":2,\"useGrouping\":\"auto\",\"notation\":\"standard\",\"signDisplay\":\"auto\",\"roundingIncrement\":1,\"roundingMode\":\"halfExpand\",\"roundingPriority\":\"auto\",\"trailingZeroDisplay\":\"auto\"}"),
        ("new Date(Date.UTC(2026, 10, 29, 15, 4, 5)).toLocaleString('en-US', { timeZone: 'UTC' })",
         "11/29/2026, 3:04:05 PM"),
        ("new Date(Date.UTC(2026, 10, 29, 15, 4, 5)).toLocaleDateString('en-US', { timeZone: 'UTC' }) + ' ' + new Date(Date.UTC(2026, 10, 29, 15, 4, 5)).toLocaleTimeString('en-US', { timeZone: 'UTC' })",
         "11/29/2026 3:04:05 PM"),
        ("new Intl.DateTimeFormat('en-US', { dateStyle: 'full', timeStyle: 'long', timeZone: 'America/New_York' }).format(Date.UTC(2026, 6, 4, 16, 0))",
         "Saturday, July 4, 2026 at 12:00:00 PM EDT"),
        ("new Intl.DateTimeFormat('en-US', { dateStyle: 'medium', timeStyle: 'short', timeZone: 'America/New_York' }).format(Date.UTC(2026, 0, 4, 16, 0))",
         "Jan 4, 2026, 11:00 AM"),
        ("new Intl.DateTimeFormat('en-US', { timeZone: 'Europe/Brussels', timeZoneName: 'long' }).format(Date.UTC(2026, 0, 15)) + ' / ' + new Intl.DateTimeFormat('en-US', { timeZone: 'Europe/Brussels', timeZoneName: 'short' }).format(Date.UTC(2026, 6, 15))",
         "1/15/2026, Central European Standard Time / 7/15/2026, GMT+2"),
        ("new Intl.DateTimeFormat('en-US', { timeZone: 'Europe/Brussels', hour: 'numeric', minute: '2-digit' }).format(Date.UTC(2026, 2, 29, 0, 59)) + ' ' + new Intl.DateTimeFormat('en-US', { timeZone: 'Europe/Brussels', hour: 'numeric', minute: '2-digit' }).format(Date.UTC(2026, 2, 29, 1, 0))",
         "1:59 AM 3:00 AM"),
        ("new Intl.DateTimeFormat('en-US', { timeZone: 'Asia/Kolkata', hour: 'numeric', minute: '2-digit', timeZoneName: 'shortOffset' }).format(Date.UTC(2026, 5, 1, 12, 0))",
         "5:30 PM GMT+5:30"),
        ("new Intl.DateTimeFormat('en-US', { timeZone: 'Australia/Sydney', hourCycle: 'h23', hour: '2-digit', minute: '2-digit', weekday: 'short' }).format(Date.UTC(2026, 0, 1, 12, 0))",
         "Thu 23:00"),
        ("new Intl.DateTimeFormat('en-US', { year: 'numeric', month: 'long', day: 'numeric', era: 'short', timeZone: 'UTC' }).format(Date.UTC(-50, 2, 15))",
         "March 15, 51 BC"),
        ("new Intl.DateTimeFormat('en-US', { hour: 'numeric', dayPeriod: 'long', timeZone: 'UTC' }).format(Date.UTC(2026, 0, 1, 15)) + ' ' + new Intl.DateTimeFormat('en-US', { minute: '2-digit', second: '2-digit', fractionalSecondDigits: 3, timeZone: 'UTC' }).format(Date.UTC(2026, 0, 1, 15, 7, 9, 45))",
         "3 in the afternoon 07:09.045"),
        ("new Intl.DateTimeFormat('en-US', { timeZone: 'UTC' }).formatToParts(Date.UTC(2026, 10, 29)).map((p) => p.type + ':' + p.value).join(' ')",
         "month:11 literal:/ day:29 literal:/ year:2026"),
        ("new Intl.DateTimeFormat('en', { month: 'short', day: 'numeric', timeZone: 'UTC' }).formatRange(Date.UTC(2026, 0, 3), Date.UTC(2026, 0, 9)) + ' | ' + new Intl.DateTimeFormat('en', { dateStyle: 'medium', timeZone: 'UTC' }).formatRange(Date.UTC(2026, 0, 3), Date.UTC(2027, 1, 9))",
         "Jan 3 – 9 | Jan 3, 2026 – Feb 9, 2027"),
        ("new Intl.DateTimeFormat('en', { hour: 'numeric', minute: 'numeric', timeZone: 'UTC' }).formatRange(Date.UTC(2026, 0, 3, 9), Date.UTC(2026, 0, 3, 17, 30)) + ' | ' + new Intl.DateTimeFormat('en', { hour: 'numeric', minute: 'numeric', timeZone: 'UTC' }).formatRangeToParts(Date.UTC(2026, 0, 3, 9), Date.UTC(2026, 0, 3, 10)).map((p) => p.source[0] + p.type[0]).join('')",
         "9:00 AM – 5:30 PM | shslsmslehelemslsd"),
        ("JSON.stringify(new Intl.DateTimeFormat('en-US', { timeZone: 'asia/calcutta', dateStyle: 'short' }).resolvedOptions())",
         "{\"locale\":\"en-US\",\"calendar\":\"gregory\",\"numberingSystem\":\"latn\",\"timeZone\":\"Asia/Calcutta\",\"dateStyle\":\"short\"}"),
        ("new Intl.DateTimeFormat('en-US', { timeZone: '+05:30', timeZoneName: 'long' }).format(Date.UTC(2026, 0, 1)) + ' ' + new Intl.DateTimeFormat('en-US', { timeZone: 'Etc/GMT+3', timeZoneName: 'short' }).format(Date.UTC(2026, 0, 1))",
         "1/1/2026, GMT+05:30 12/31/2025, GMT-3"),
        ("(() => { try { new Intl.DateTimeFormat('en', { timeZone: 'Mars/Olympus' }); return 'none'; } catch (e) { return e.name; } })()",
         "RangeError"),
        ("new Date(2026, 6, 1, 12, 30).toLocaleString() + ' ' + new Date(2026, 0, 1, 0, 5).toLocaleTimeString('en-US', { hour: '2-digit', minute: '2-digit' })",
         "7/1/2026, 12:30:00 PM 12:05 AM"),
        ("new Intl.RelativeTimeFormat('en', { numeric: 'auto' }).format(-1, 'day') + ' ' + new Intl.RelativeTimeFormat('en').format(3, 'hours') + ' ' + new Intl.RelativeTimeFormat('en', { style: 'short' }).format(-2, 'month')",
         "yesterday in 3 hours 2 mo. ago"),
        ("new Intl.ListFormat('en').format(['a', 'b', 'c']) + ' ' + new Intl.ListFormat('en', { type: 'disjunction' }).format(['a', 'b']) + ' ' + new Intl.ListFormat('en', { style: 'narrow', type: 'unit' }).format(['1', '2'])",
         "a, b, and c a or b 1 2"),
        ("[0, 1, 2, 3, 11, 22, 103].map((n) => new Intl.PluralRules('en', { type: 'ordinal' }).select(n)).join() + ' ' + [0, 1, 1.5].map((n) => new Intl.PluralRules('en').select(n)).join()",
         "other,one,two,few,other,two,few other,one,other"),
        ("[...new Intl.Segmenter('en', { granularity: 'word' }).segment('Hello, world! It\\u2019s 3.5 km.')].filter((s) => s.isWordLike).map((s) => s.segment).join('|')",
         "Hello|world|It’s|3.5|km"),
        ("[...new Intl.Segmenter().segment('e\\u0301\\u{1F44D}\\u{1F3FD}\\u{1F1E7}\\u{1F1EA}a')].map((s) => s.index).join()",
         "0,2,6,10"),
        ("[...new Intl.Segmenter('en', { granularity: 'sentence' }).segment('One. Two? Three!')].map((s) => s.segment).join('|')",
         "One. |Two? |Three!"),
        ("[...new Intl.Segmenter('en', { granularity: 'sentence' }).segment('Wait... What? Yes!! \"Done.\" Next')].map((s) => s.segment).join('|')",
         "Wait... |What? |Yes!! |\"Done.\" |Next"),
        ("new Intl.Locale('en-latn-us', { region: 'GB' }).toString() + ' ' + new Intl.Locale('en-US').maximize().baseName + ' ' + Intl.getCanonicalLocales(['EN-us', 'en-GB']).join()",
         "en-Latn-GB en-Latn-US en-US,en-GB"),
        ("new Intl.DisplayNames('en', { type: 'currency' }).of('EUR') + '|' + new Intl.DisplayNames('en', { type: 'currency' }).of('JPY')",
         "Euro|Japanese Yen"),
        ("new Intl.DurationFormat('en', { style: 'long' }).format({ hours: 1, minutes: 2, seconds: 3 }) + ' | ' + new Intl.DurationFormat('en', { style: 'digital' }).format({ hours: 1, minutes: 2, seconds: 3, milliseconds: 45 }) + ' | ' + new Intl.DurationFormat('en', { style: 'narrow' }).format({ years: -1, months: -2 }) + ' | ' + new Intl.DurationFormat('en').formatToParts({ days: 2, minutes: 5 }).map((p) => p.type + (p.unit ? '/' + p.unit : '')).join(' ')",
         "1 hour, 2 minutes, 3 seconds | 1:02:03.045 | -1y 2m | integer/day literal/day unit/day literal integer/minute literal/minute unit/minute"),
        ("new Intl.NumberFormat('en', { maximumFractionDigits: 20 }).format('1.000000000000000001') + ' ' + new Intl.NumberFormat('en').format('1e400') + ' ' + new Intl.NumberFormat('en').format('-1e-400') + ' ' + new Intl.NumberFormat('en').format(12345678901234567890n) + ' ' + new Intl.NumberFormat('en').format(' 0x1F ')",
         "1.000000000000000001 ∞ -0 12,345,678,901,234,567,890 31"),
        ("[new Intl.NumberFormat().resolvedOptions().locale, new Intl.DateTimeFormat('en-u-hc-h23-ca-gregory').resolvedOptions().locale, new Intl.DateTimeFormat('en-u-hc-h23', { hour12: true }).resolvedOptions().locale, new Intl.Collator('en-u-kn-true', { numeric: true }).resolvedOptions().locale, new Intl.Collator('en-u-kn-false', { numeric: true }).resolvedOptions().locale, new Intl.PluralRules('en-US').resolvedOptions().locale, new Intl.PluralRules().resolvedOptions().locale, new Intl.ListFormat('en-US').resolvedOptions().locale, new Intl.RelativeTimeFormat('en-u-nu-latn').resolvedOptions().locale].join()",
         "en-US,en-u-ca-gregory-hc-h23,en,en-u-kn,en,en,en-US,en-US,en-u-nu-latn"),
        ("Object.prototype.toString.call(Intl) + ' ' + typeof Intl.DateTimeFormat.prototype.formatRange + ' ' + Intl.supportedValuesOf('timeZone').includes('Europe/Brussels') + ' ' + Intl.supportedValuesOf('currency').includes('EUR')",
         "[object Intl] function true true"),
];

#[test]
fn intl_gives_what_icu_gives() {
    let w = World::new();
    let mut wrong = Vec::new();
    for (expression, expected) in CASES {
        let got = w.eval(&format!("(() => {{ try {{ return String({expression}); }} catch (e) {{ return 'THROWS ' + e; }} }})()"));
        if got != *expected {
            wrong.push(format!("{expression}\n    got  {got:?}\n    want {expected:?}"));
        }
    }
    assert!(wrong.is_empty(), "{} of {} differ:\n{}", wrong.len(), CASES.len(), wrong.join("\n"));
}

/// The zone the C library reads the local time in, by its IANA name: TZ's, else /etc/localtime's link into zoneinfo.
#[cfg(unix)]
fn machine_time_zone() -> Option<String> {
    let after_zoneinfo = |path: &str| path.split_once("zoneinfo/").map(|(_, z)| z.trim_start_matches("posix/").to_string());
    match std::env::var("TZ") {
        Ok(tz) if !tz.is_empty() => {
            let tz = tz.trim_start_matches(':');
            if tz.starts_with('/') { after_zoneinfo(tz) } else { Some(tz.to_string()) }
        }
        _ => std::fs::read_link("/etc/localtime").ok().and_then(|p| after_zoneinfo(&p.to_string_lossy())),
    }
}

#[cfg(unix)]
#[test]
fn the_system_time_zone_is_the_machines_by_its_iana_name_and_the_engine_global_is_gone() {
    let w = World::new();
    assert_eq!(w.eval("typeof __lily_time_zone + typeof globalThis.__lily_time_zone"), "undefinedundefined");
    let zone = w.eval("new Intl.DateTimeFormat().resolvedOptions().timeZone");
    let Some(machine) = machine_time_zone() else { return };
    // (By its canonical name, as ICU resolves it: Asia/Kolkata is Asia/Calcutta.)
    let canonical = w.eval(&format!("new Intl.DateTimeFormat('en', {{ timeZone: {machine:?} }}).resolvedOptions().timeZone"));
    assert_eq!(zone, canonical, "TZ or /etc/localtime say {machine}");
    // Its offsets are the engine's local time, its names the table's.
    assert_eq!(w.eval("new Date(2026, 0, 15, 12).toLocaleString('en-US', { timeZone: Intl.DateTimeFormat().resolvedOptions().timeZone })"), "1/15/2026, 12:00:00 PM");
}

#[test]
fn every_realm_has_its_own_intl_and_dates_and_strings_use_it() {
    let w = World::new();
    assert_eq!(
        w.eval("[typeof Intl, Object.getOwnPropertyDescriptor(globalThis, 'Intl').enumerable, String.prototype.localeCompare.name, Date.prototype.toLocaleDateString.length, Intl.DateTimeFormat.length, Intl.DisplayNames.length].join()"),
        "object,false,localeCompare,0,0,2"
    );
    // An iframe's realm (frameScripts: its page's scripts run here) runs the same script: an Intl of its own.
    w.call("__lily_load", "{\"href\":\"http://site.test/\",\"frameScripts\":true,\"html\":\"<!DOCTYPE html><iframe id=f srcdoc='x'></iframe>\"}");
    w.call("__lily_run", "");
    assert_eq!(
        w.eval("const inner = document.getElementById('f').contentWindow; [typeof inner.Intl, inner.Intl === Intl, (1234.5).toLocaleString(), inner.eval('(1234.5).toLocaleString()')].join()"),
        "object,false,1,234.5,1,234.5"
    );
}
