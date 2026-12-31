  // ---- Intl (ECMA-402) for an engine without one. QuickJS has no Intl, V8 has ICU's (lib.rs gives this file to the
  // QuickJS builds only): a page that sorts names, formats a number or a date, or asks the time zone found nothing, or
  // a string's own order (localeCompare by UTF-16 code units: 'B' before 'a', 'é' after 'z'). Here, as a browser that
  // has English only: en and en-US (the default), every other locale resolving to en-US.
  //   - Collator and localeCompare: ICU's root collation (the table below, made from ICU by tools/make-collation.mjs)
  //     for Latin, Greek and Cyrillic, their punctuation and symbols; past them Unicode's general order by kind (spaces,
  //     punctuation, symbols, currency, digits, letters by code point). Three levels, numeric, ignorePunctuation,
  //     caseFirst, the four sensitivities.
  //   - NumberFormat (and Number and BigInt toLocaleString): every style, notation, rounding and sign option, ICU's
  //     decimal rounding of the shortest representation (1.005 to two places is 1.01), decimal strings exactly, parts
  //     and ranges.
  //   - DateTimeFormat (and Date's toLocale*String): en-US's patterns for each combination of fields and both styles;
  //     UTC, offsets, the system's time zone (its IANA name from the engine: __lily_time_zone, its offsets the engine's
  //     local time) and the IANA zones (the table below, made from ICU by tools/make-zones.mjs: today's offsets and
  //     summer time rules, for every year, and en-US's names).
  //   - PluralRules, RelativeTimeFormat, ListFormat, DurationFormat, Locale, Segmenter (graphemes, words, sentences),
  //     DisplayNames (currencies by name, other codes as their own), getCanonicalLocales, supportedValuesOf.
  if (typeof G.Intl === 'undefined') (function () {
    const defineMethods = (target, methods) => {
      for (const name of Reflect.ownKeys(methods)) {
        Object.defineProperty(target, name, { value: methods[name], writable: true, configurable: true, enumerable: false });
      }
    };
    const defineTag = (proto, tag) => Object.defineProperty(proto, Symbol.toStringTag, { value: tag, configurable: true });
    // An accessor, its getter named as a browser names it ('get compare').
    const defineGetter = (target, name, get) => {
      Object.defineProperty(get, 'name', { value: `get ${name}` });
      Object.defineProperty(target, name, { configurable: true, get });
    };
    const setLength = (fn, length) => Object.defineProperty(fn, 'length', { value: length });

    // ---- Locales (BCP 47): canonical case, en and en-US available, the rest resolving to the default.
    const DEFAULT_LOCALE = 'en-US';
    const LANGUAGE_TAG = /^(?:[a-z]{2,3}|[a-z]{5,8})(?:-[a-z]{4})?(?:-(?:[a-z]{2}|\d{3}))?(?:-(?:[a-z\d]{5,8}|\d[a-z\d]{3}))*(?:-[\da-wy-z](?:-[a-z\d]{2,8})+)*(?:-x(?:-[a-z\d]{1,8})+)?$/i;
    function canonicalTag(tag) {
      if (!LANGUAGE_TAG.test(tag)) throw new RangeError(`Incorrect locale information provided: ${tag}`);
      const parts = tag.toLowerCase().split('-');
      let extension = false;
      for (let i = 1; i < parts.length; i++) {
        const p = parts[i];
        if (p.length === 1) extension = true;
        else if (!extension && p.length === 4 && i === 1) parts[i] = p[0].toUpperCase() + p.slice(1);
        else if (!extension && p.length === 2 && /^[a-z]+$/.test(p)) parts[i] = p.toUpperCase();
      }
      return parts.join('-');
    }
    function canonicalizeLocaleList(locales) {
      if (locales === undefined) return [];
      const list = typeof locales === 'string' || locales instanceof Locale ? [locales] : Object(locales);
      const seen = [];
      const length = Math.min(Number(list.length) || 0, 2 ** 32 - 1);
      for (let k = 0; k < length; k++) {
        if (!(k in list)) continue;
        const v = list[k];
        if (typeof v !== 'string' && (typeof v !== 'object' || v === null)) throw new TypeError('Language ID should be string or object.');
        const tag = v instanceof Locale ? v.toString() : canonicalTag(String(v));
        if (!seen.includes(tag)) seen.push(tag);
      }
      return seen;
    }
    // The locale a service resolves to, the Unicode extension keywords asked for (-u-kn-true...), and whether no locale
    // asked for was available (the default then).
    function resolveLocale(locales) {
      for (const tag of canonicalizeLocaleList(locales)) {
        const u = tag.indexOf('-u-');
        const base = (u < 0 ? tag : tag.slice(0, u)).replace(/-x-.*$/, '');
        const language = base.split('-')[0];
        if (language !== 'en') continue;
        const keywords = {};
        if (u >= 0) {
          const ext = tag.slice(u + 3).split('-');
          for (let i = 0; i < ext.length; i++) {
            if (ext[i].length === 1) break;
            if (ext[i].length === 2) {
              const values = [];
              while (i + 1 < ext.length && ext[i + 1].length > 2) values.push(ext[++i]);
              keywords[ext[i - values.length]] = values.join('-') || 'true';
            }
          }
        }
        return { locale: base === 'en-US' || base.startsWith('en-US-') ? 'en-US' : 'en', keywords, fallback: false };
      }
      return { locale: DEFAULT_LOCALE, keywords: {}, fallback: true };
    }
    // A keyword a service takes from the tag (ResolveLocale's relevant extension keys): a value it supports, unless an
    // option asks for another (`dropped`: an option that drops it whatever it asks).
    const taken = (keywords, key, supported, option, dropped) =>
      supported.includes(keywords[key]) && !dropped && (option === undefined || String(option) === keywords[key]) ? keywords[key] : undefined;
    // The locale a service reports: its own, with the keywords it took, in key order, as ICU writes them (a keyword of
    // value true as its key alone).
    function localeWith(locale, keys) {
      const ext = Object.keys(keys).filter((k) => keys[k] !== undefined).sort((a, b) => (a < b ? -1 : a > b ? 1 : 0)).map((k) => keys[k] === 'true' ? k : `${k}-${keys[k]}`);
      return ext.length ? `${locale}-u-${ext.join('-')}` : locale;
    }
    function supportedLocales(locales, options) {
      if (options !== undefined) getOption(Object(options), 'localeMatcher', ['lookup', 'best fit'], 'best fit');
      return canonicalizeLocaleList(locales).filter((tag) => tag.split('-')[0] === 'en');
    }
    // Each constructor's own supportedLocalesOf (length 1, as a browser's).
    const localesOf = () => ({ supportedLocalesOf(locales) { return supportedLocales(locales, arguments[1]); } });
    function getOption(options, name, values, fallback, type) {
      let v = options[name];
      if (v === undefined) return fallback;
      if (type === 'boolean') v = Boolean(v);
      else v = String(v);
      if (values && !values.includes(v)) throw new RangeError(`Value ${v} out of range for Intl options property ${name}`);
      return v;
    }
    function getNumberOption(options, name, min, max, fallback) {
      let v = options[name];
      if (v === undefined) return fallback;
      v = Number(v);
      if (Number.isNaN(v) || v < min || v > max) throw new RangeError(`${name} value is out of range.`);
      return Math.floor(v);
    }
    const toOptions = (options) => options === undefined ? Object.create(null) : options === null ? (() => { throw new TypeError('Cannot convert null to object'); })() : Object(options);
    const keywordBoolean = (v) => v === undefined ? undefined : v === 'true' || v === '';

    // ---- The collation. A collation element (four numbers): primary, secondary, tertiary, uppercase (0 or 1).
    // The table: `marks`, the secondary-only marks by weight (4, 6, 8...: a group per weight, separated by U+E200);
    // `classes`, the primaries in ICU's order (1, 2, 3...), a class's members together, each followed by its modifiers
    // (U+E000 + n: its tertiary is n, 2 for lowercase and 8 for uppercase otherwise; U+E100 + n: a pseudo-mark of
    // secondary n after it); `expansions`, a character then the characters it sorts as and the same modifiers (the
    // pseudo-mark after the first element, the tertiary on each). A character of the `ranges` the table does not list
    // is ignorable. Classes before `variable` are the spaces and punctuation (variable: ignorePunctuation ignores
    // them), `digits` is '0' (the nine others follow it), `currency` the first currency sign.
    // <collation-table> Generated by tools/make-collation.mjs from ICU 78.3, CLDR 48.0, Unicode 17.0: do not edit.
    const COLLATION = {
      marks: '̲\ue200̓҆\ue200̔҅\ue200́\ue200̀\ue200̆\ue200̂\ue200̌\ue200̊\ue200͂\ue200̈\ue200̋\ue200̃\ue200̇\ue200̸\ue200̧\ue200̨\ue200̄\ue200̍̎̒̽̾̿͆͊͋͌͐͑͒͗͛҄҇̕̚͝͞\ue200̖̗̘̙̜̝̞̟̠̩̪̫̬̯̳̺̻̼͇͈͉͍͎͓͔͕͖͙͚͜͟͢\ue200̶̷\ue200̵\ue200̅\ue200̉\ue200̏\ue200̐\ue200̑\ue200̛\ue200̡\ue200̢\ue200̣\ue200̤\ue200̥\ue200̦\ue200̭\ue200̮\ue200̰\ue200̱\ue200̴\ue200̹\ue200ͅ\ue200͘\ue200͠\ue200͡\ue200҃',
      classes: '\u0009\ue200\u000a\ue200\u000b\ue200\u000c\ue200\u000d\ue200\u0085\ue200\u2028\ue200\u2029\ue200 \u2002\ue003\u2003\ue004\u2004\ue005\u2005\ue006\u2006\ue007\u2008\ue008\u2009\ue009\u200a\ue00a\u205f\ue00b\u00a0\ue00c\u2007\ue00d\u202f\ue00e\ue200‾\ue200_＿\ue003\ue200‗\ue200-－\ue003\ue200‐‑\ue003\ue200‒\ue200–\ue200—\ue200―\ue200⁓\ue200,，\ue003\ue200;；\ue003\ue200⁏\ue200:：\ue003\ue200!！\ue003\ue200¡\ue200?？\ue003\ue200¿\ue200‽\ue200.．\ue003․\ue004\ue200·\ue200⁕\ue200⁖\ue200⁘\ue200⁙\ue200⁚\ue200⁛\ue200⁜\ue200⁝\ue200⁞\ue200\u0027＇\ue003‘\ue15f’\ue15f\ue003‚\ue15f\ue004‛\ue15f\ue005\ue200‹\ue200›\ue200"＂\ue003“\ue15f”\ue15f\ue003„\ue15f\ue004‟\ue15f\ue005\ue200«\ue200»\ue200(（\ue003⁽\ue004₍\ue005\ue200)）\ue003⁾\ue004₎\ue005\ue200[［\ue003\ue200]］\ue003\ue200{｛\ue003\ue200}｝\ue003\ue200⁅\ue200⁆\ue200‖\ue200§\ue200¶\ue200⁋\ue200@＠\ue003\ue200*＊\ue003\ue200⁎\ue200⁑\ue200/／\ue003\ue200\u005c＼\ue003\ue200&＆\ue003\ue200⁊\ue200#＃\ue003\ue200%％\ue003\ue200‰\ue200‱\ue200†\ue200‡\ue200•\ue200‣\ue200‧\ue200⁃\ue200⁌\ue200⁍\ue200′\ue200‵\ue200‸\ue200※\ue200‿\ue200⁔\ue200⁀\ue200⁐\ue200⁁\ue200⁂\ue200`｀\ue003\ue200´΄\ue003\ue200˜\ue200^＾\ue003\ue200¯￣\ue003\ue200˘\ue200˙\ue200¨\ue200˚\ue200˝\ue200¸\ue200˛\ue200ʹ\ue200͵\ue200ʺ\ue200˂\ue200˃\ue200˄\ue200˅\ue200ˆ\ue200ˇ\ue200ˈ\ue200ˉ\ue200ˊ\ue200ˋ\ue200ˌ\ue200ˍ\ue200ˎ\ue200ˏ\ue200˒\ue200˓\ue200˔\ue200˕\ue200˖\ue200˗\ue200˞\ue200˟\ue200˥\ue200˦\ue200˧\ue200˨\ue200˩\ue200˪\ue200˫\ue200ˬ\ue200˭\ue200˯\ue200˰\ue200˱\ue200˲\ue200˳\ue200˴\ue200˵\ue200˶\ue200˷\ue200˸\ue200˹\ue200˺\ue200˻\ue200˼\ue200˽\ue200˾\ue200˿\ue200°\ue200҂\ue200©\ue200®\ue200℄\ue200℈\ue200℔\ue200℗\ue200℘\ue200℞\ue200℟\ue200℣\ue200℥\ue200℧\ue200℩\ue200℮\ue200℺\ue200⅁\ue200⅂\ue200⅃\ue200⅄\ue200⅊\ue200⅌\ue200⅏\ue200↊\ue200↋\ue200϶\ue200⅀\ue200+＋\ue003⁺\ue004₊\ue005\ue200±\ue200÷\ue200×\ue200<＜\ue003\ue200=＝\ue003⁼\ue004₌\ue005\ue200>＞\ue003\ue200¬￢\ue003\ue200|｜\ue003\ue200¦￤\ue003\ue200~～\ue003\ue200⁻₋\ue003\ue200⁒\ue200⁄\ue200⅋\ue200ː\ue200ˑ\ue200¤\ue200¢￠\ue003\ue200$＄\ue003\ue200£￡\ue003\ue200¥￥\ue003\ue200₠\ue200₡\ue200₢\ue200₣\ue200₤\ue200₥\ue200₦\ue200₩￦\ue003\ue200₪\ue200₫\ue200€\ue200₭\ue200₮\ue200₯\ue200₰\ue200₱\ue200₲\ue200₳\ue200₴\ue200₵\ue200₶\ue200₷\ue200₸\ue200₹\ue200₺\ue200₻\ue200₼\ue200₽\ue200₾\ue200₿\ue200⃀\ue2000０\ue003⁰\ue004₀\ue005\ue2001１\ue003¹\ue004₁\ue005\ue2002２\ue003²\ue004₂\ue005\ue2003３\ue003³\ue004₃\ue005\ue2004４\ue003⁴\ue004₄\ue005\ue2005５\ue003⁵\ue004₅\ue005\ue2006ↅ\ue003６\ue004⁶\ue005₆\ue006\ue2007７\ue003⁷\ue004₇\ue005\ue2008８\ue003⁸\ue004₈\ue005\ue2009９\ue003⁹\ue004₉\ue005\ue200ↀ\ue200ↁ\ue200ↂ\ue200ↆ\ue200ↇ\ue200ↈ\ue200aａ\ue003ͣ\ue004AＡ\ue009ª\ue00aₐ\ue00b\ue200⅍\ue200Ⱥ\ue200ɐ\ue200ɑ\ue200ɒ\ue200bｂ\ue003BＢ\ue009ℬ\ue00a\ue200ʙ\ue200ƀɃ\ue200ɓƁ\ue200ƃƂ\ue200cｃ\ue003ͨ\ue004ⅽ\ue005CＣ\ue009Ⅽ\ue00aℂ\ue00bℭ\ue00c\ue200ȼȻ\ue200ƈƇ\ue200ɕ\ue200ↄↃ\ue200dｄ\ue003ͩ\ue004ⅾ\ue005ⅆ\ue006DＤ\ue009Ⅾ\ue00aⅅ\ue00bđ\ue12eĐ\ue12eð\ue15fÐ\ue15f\ue200ʥ\ue200ʤ\ue200ɖƉ\ue200ɗƊ\ue200ƌƋ\ue200ȡ\ue200ẟ\ue200eｅ\ue003ͤ\ue004ℯ\ue005ⅇ\ue006EＥ\ue009ℰ\ue00aₑ\ue00b\ue200ɇɆ\ue200ǝƎ\ue200əƏₔ\ue009\ue200ɛƐℇ\ue009\ue200ɘ\ue200ɚ\ue200ɜ\ue200ɝ\ue200ɞ\ue200ʚ\ue200ɤ\ue200fｆ\ue003FＦ\ue009ℱ\ue00a\ue200ʩ\ue200ƒƑ\ue200ⅎℲ\ue200gｇ\ue003ℊ\ue004GＧ\ue009\ue200ɡ\ue200ɢ\ue200ǥǤ\ue200ɠƓ\ue200ʛ\ue200ɣƔˠ\ue009\ue200ƣƢ\ue200hｈ\ue003ͪ\ue004ℎ\ue005HＨ\ue009ℋ\ue00aℌ\ue00bℍ\ue00cʰ\ue00dₕ\ue00eħ\ue12eℏ\ue12e\ue003Ħ\ue12e\ue200ʜ\ue200ƕǶ\ue200ɦʱ\ue003\ue200ɧ\ue200ʻ\ue200ʽ\ue200iｉ\ue003ͥ\ue004ⅰ\ue005ℹ\ue006ⅈ\ue007IＩ\ue009Ⅰ\ue00aℐ\ue00bℑ\ue00cⁱ\ue00d\ue200ı\ue200ɪ\ue200ɨƗ\ue200ɩƖ\ue200jｊ\ue003ⅉ\ue004JＪ\ue009ʲ\ue00a\ue200ȷ\ue200ɉɈ\ue200ʝ\ue200ɟ\ue200ʄ\ue200kｋ\ue003KＫ\ue009ₖ\ue00a\ue200ƙƘ\ue200ʞ\ue200lｌ\ue003ⅼ\ue004ℓ\ue005LＬ\ue009Ⅼ\ue00aℒ\ue00bˡ\ue00cₗ\ue00dł\ue12eŁ\ue12e\ue200ʟ\ue200ƚȽ\ue200ɫ\ue200ɬ\ue200ɭ\ue200ȴ\ue200ɮ\ue200ƛ\ue200ʎ\ue200mｍ\ue003ͫ\ue004ⅿ\ue005MＭ\ue009Ⅿ\ue00aℳ\ue00bₘ\ue00c\ue200ɱ\ue200nｎ\ue003NＮ\ue009ℕ\ue00aⁿ\ue00bₙ\ue00c\ue200ɴ\ue200ɲƝ\ue200ƞȠ\ue200ɳ\ue200ȵ\ue200ŋŊ\ue200oｏ\ue003ͦ\ue004ℴ\ue005OＯ\ue009º\ue00aₒ\ue00bø\ue120Ø\ue120\ue200ɶ\ue200ɔƆ\ue200ɵƟ\ue200ɷ\ue200ȣȢ\ue200pｐ\ue003PＰ\ue009ℙ\ue00aₚ\ue00b\ue200₧\ue200ƥƤ\ue200ɸ\ue200qｑ\ue003QＱ\ue009ℚ\ue00a\ue200ʠ\ue200ɋɊ\ue200ĸ\ue200rｒ\ue003ͬ\ue004RＲ\ue009ℛ\ue00aℜ\ue00bℝ\ue00cʳ\ue00d\ue200ʀƦ\ue200ɍɌ\ue200ɹʴ\ue003\ue200ɺ\ue200ɻʵ\ue003\ue200ɼ\ue200ɽ\ue200ɾ\ue200ɿ\ue200ʁʶ\ue003\ue200sｓ\ue003SＳ\ue009ˢ\ue00aₛ\ue00bſ\ue15f\ue200ʂ\ue200ȿ\ue200ẜ\ue200ẝ\ue200ʃƩ\ue200ƪ\ue200ʅ\ue200ʆ\ue200tｔ\ue003ͭ\ue004TＴ\ue009ₜ\ue00a\ue200ʨ\ue200ʧ\ue200ŧŦ\ue200Ⱦ\ue200ƫ\ue200ƭƬ\ue200ʈƮ\ue200ȶ\ue200ʇ\ue200uｕ\ue003ͧ\ue004UＵ\ue009\ue200ʉɄ\ue200ɥ\ue200ʮ\ue200ʯ\ue200ɯƜ\ue200ɰ\ue200ʊƱ\ue200vｖ\ue003ͮ\ue004ⅴ\ue005VＶ\ue009Ⅴ\ue00a\ue200ʋƲ\ue200ỽỼ\ue200ʌɅ\ue200wｗ\ue003WＷ\ue009ʷ\ue00a\ue200ʍ\ue200xｘ\ue003ͯ\ue004ⅹ\ue005XＸ\ue009Ⅹ\ue00aˣ\ue00bₓ\ue00c\ue200yｙ\ue003YＹ\ue009ʸ\ue00a\ue200ʏ\ue200ɏɎ\ue200ƴƳ\ue200ỿỾ\ue200ȝȜ\ue200zｚ\ue003ZＺ\ue009ℤ\ue00aℨ\ue00b\ue200ƶƵ\ue200ȥȤ\ue200ʐ\ue200ʑ\ue200ɀ\ue200ʒƷ\ue200ƹƸ\ue200ƺ\ue200ʓ\ue200þÞ\ue200ƿǷ\ue200ƻ\ue200ƨƧ\ue200ƽƼ\ue200ƅƄ\ue200ʔ\ue200ɂɁ\ue200ˀ\ue200ʼ\ue200ˮ\ue200ʾ\ue200ʕˤ\ue003\ue200ʿ\ue200ˁ\ue200ʡ\ue200ʢ\ue200ʖ\ue200ǀ\ue200ǁ\ue200ǂ\ue200ǃ\ue200ʗ\ue200ʘ\ue200ʬ\ue200ʭ\ue200αΑ\ue200βϐ\ue003Β\ue200γℽ\ue003Γℾ\ue009\ue200δΔ\ue200εϵ\ue003Ε\ue200ϝϜ\ue200ͷͶ\ue200ϛϚ\ue200ζΖ\ue200ͱͰ\ue200ηΗ\ue200θϑ\ue003Θϴ\ue009\ue200ιͺ\ue003Ι\ue200ϳͿ\ue200κϰ\ue003Κ\ue200ϗϏ\ue200λΛ\ue200μµ\ue003Μ\ue200νΝ\ue200ξΞ\ue200οΟ\ue200πϖ\ue003ℼ\ue004Πℿ\ue009\ue200ϻϺ\ue200ϟϞ\ue200ϙϘ\ue200ρϱ\ue003Ρ\ue200ϼ\ue200σϲ\ue003ΣϹ\ue009ς\ue00a\ue200ͼϾ\ue200ͻϽ\ue200ͽϿ\ue200τΤ\ue200υΥϒ\ue009\ue200φϕ\ue003Φ\ue200χΧ\ue200ψΨ\ue200ωΩ\ue200ϡϠ\ue200ͳͲ\ue200ϸϷ\ue200ϣϢ\ue200ϥϤ\ue200ϧϦ\ue200ϩϨ\ue200ϫϪ\ue200ϭϬ\ue200ϯϮ\ue200аА\ue200әӘ\ue200ӕӔ\ue200бБ\ue200вВ\ue200гГґ\ue15fҐ\ue15f\ue200ғҒ\ue200ӻӺ\ue200ҕҔ\ue200ӷӶ\ue200дД\ue200ԁԀ\ue200ђЂ\ue200ԃԂ\ue200ҙҘ\ue200еЕ\ue200єЄ\ue200жЖ\ue200ԫԪ\ue200җҖ\ue200зЗ\ue200ԅԄ\ue200ԑԐ\ue200ѕЅ\ue200ӡӠ\ue200ԇԆ\ue200иИ\ue200ҋҊ\ue200іІ\ue200јЈ\ue200кК\ue200қҚ\ue200ӄӃ\ue200ҡҠ\ue200ҟҞ\ue200ҝҜ\ue200ԟԞ\ue200ԛԚ\ue200лЛ\ue200ӆӅ\ue200ԯԮ\ue200ԓԒ\ue200ԡԠ\ue200љЉ\ue200ԉԈ\ue200ԕԔ\ue200мМ\ue200ӎӍ\ue200нН\ue200ԩԨ\ue200ӊӉ\ue200ңҢ\ue200ӈӇ\ue200ԣԢ\ue200ҥҤ\ue200њЊ\ue200ԋԊ\ue200оО\ue200өӨ\ue200пП\ue200ԥԤ\ue200ҧҦ\ue200ҁҀ\ue200рР\ue200ҏҎ\ue200ԗԖ\ue200сС\ue200ԍԌ\ue200ҫҪ\ue200тТ\ue200ԏԎ\ue200ҭҬ\ue200ћЋ\ue200уУ\ue200үҮ\ue200ұҰ\ue200ѹѸ\ue200фФ\ue200хХ\ue200ӽӼ\ue200ӿӾ\ue200ҳҲ\ue200һҺ\ue200ԧԦ\ue200ѡѠ\ue200ѿѾ\ue200ѽѼ\ue200ѻѺ\ue200цЦ\ue200ҵҴ\ue200чЧ\ue200ԭԬ\ue200ҷҶ\ue200ӌӋ\ue200ҹҸ\ue200ҽҼ\ue200ҿҾ\ue200џЏ\ue200шШ\ue200щЩ\ue200ъЪ\ue200ыЫ\ue200ьЬ\ue200ҍҌ\ue200ѣѢ\ue200эЭ\ue200юЮ\ue200яЯ\ue200ԙԘ\ue200ѥѤ\ue200ѧѦ\ue200ѫѪ\ue200ѩѨ\ue200ѭѬ\ue200ѯѮ\ue200ѱѰ\ue200ѳѲ\ue200ѵѴ\ue200ҩҨ\ue200ԝԜ\ue200ӏӀ\ue200ℵ\ue200ℶ\ue200ℷ\ue200ℸ',
      expansions: '¼1⁄4\ue00a\ue200½1⁄2\ue00a\ue200¾3⁄4\ue00a\ue200ÆAE\ue15f\ue200ßss\ue15f\ue200æae\ue15f\ue200ĲIJ\ue00a\ue200ĳij\ue004\ue200ĿL·\ue200ŀl·\ue200ŉʼn\ue00a\ue200ŒOE\ue15f\ue200œoe\ue15f\ue200ƍzw\ue004\ue200ƾts\ue004\ue200ǄDŽ\ue00a\ue200ǅDž\ue00a\ue200ǆdž\ue004\ue200ǇLJ\ue00a\ue200ǈLj\ue00a\ue200ǉlj\ue004\ue200ǊNJ\ue00a\ue200ǋNj\ue00a\ue200ǌnj\ue004\ue200ǱDZ\ue00a\ue200ǲDz\ue00a\ue200ǳdz\ue004\ue200ȸdb\ue004\ue200ȹqp\ue004\ue200ʣdz\ue004\ue200ʦts\ue004\ue200ʪls\ue004\ue200ʫlz\ue004\ue200ẚaʾ\ue004\ue200ẞSS\ue15f\ue200ỺLL\ue00a\ue200ỻll\ue004\ue200‥..\ue00a\ue200…...\ue00a\ue200″′′\ue00a\ue200‴′′′\ue00a\ue200‶‵‵\ue00a\ue200‷‵‵‵\ue00a\ue200‼!!\ue00a\ue200⁇??\ue00a\ue200⁈?!\ue00a\ue200⁉!?\ue00a\ue200⁗′′′′\ue00a\ue200₨Rs\ue00a\ue200℀a/c\ue004\ue200℁a/s\ue004\ue200℃°C\ue00a\ue200℅c/o\ue004\ue200℆c/u\ue004\ue200℉°F\ue00a\ue200№No\ue00a\ue200℠SM\ue00a\ue200℡TEL\ue00a\ue200™TM\ue00a\ue200℻FAX\ue00a\ue200⅐1⁄7\ue00a\ue200⅑1⁄9\ue00a\ue200⅒1⁄10\ue00a\ue200⅓1⁄3\ue00a\ue200⅔2⁄3\ue00a\ue200⅕1⁄5\ue00a\ue200⅖2⁄5\ue00a\ue200⅗3⁄5\ue00a\ue200⅘4⁄5\ue00a\ue200⅙1⁄6\ue00a\ue200⅚5⁄6\ue00a\ue200⅛1⁄8\ue00a\ue200⅜3⁄8\ue00a\ue200⅝5⁄8\ue00a\ue200⅞7⁄8\ue00a\ue200⅟1⁄\ue00a\ue200ⅡII\ue00a\ue200ⅢIII\ue00a\ue200ⅣIV\ue00a\ue200ⅥVI\ue00a\ue200ⅦVII\ue00a\ue200ⅧVIII\ue00a\ue200ⅨIX\ue00a\ue200ⅪXI\ue00a\ue200ⅫXII\ue00a\ue200ⅱii\ue004\ue200ⅲiii\ue004\ue200ⅳiv\ue004\ue200ⅵvi\ue004\ue200ⅶvii\ue004\ue200ⅷviii\ue004\ue200ⅸix\ue004\ue200ⅺxi\ue004\ue200ⅻxii\ue004\ue200↉0⁄3\ue00a',
      ranges: [[0,879],[880,1023],[1024,1327],[7680,7935],[8192,8384],[8448,8591],[65281,65374],[65504,65510]],
      variable: 87, digits: 231, currency: 195,
    };
    // </collation-table>
    const MOD_TERTIARY = 0xe000, MOD_SECONDARY = 0xe100, SEPARATOR = 0xe200;
    const NO_ELEMENTS = [];
    let elementTable = null, expansionTable = null, primaryCount = 0, unknownMark = 0, asciiPrimary = null;
    const VARIABLE_TOP = COLLATION.variable + 1, DIGIT_ZERO = COLLATION.digits + 1;
    function buildCollation() {
      elementTable = new Map();
      expansionTable = new Map();
      let weight = 4;
      for (const ch of COLLATION.marks) {
        const cp = ch.codePointAt(0);
        if (cp === SEPARATOR) weight += 2;
        else elementTable.set(cp, [0, weight, 2, 0]);
      }
      unknownMark = weight + 3;
      let primary = 1, last = null;
      for (const ch of COLLATION.classes) {
        const cp = ch.codePointAt(0);
        if (cp === SEPARATOR) primary++;
        else if (cp >= MOD_TERTIARY && cp < MOD_TERTIARY + 256) last[2] = cp - MOD_TERTIARY;
        else if (cp >= MOD_SECONDARY && cp < MOD_SECONDARY + 256) last.push(0, cp - MOD_SECONDARY, 2, 0);
        else {
          const upper = ch !== ch.toLowerCase() ? 1 : 0;
          last = [primary, 2, upper ? 8 : 2, upper];
          elementTable.set(cp, last);
        }
      }
      primaryCount = primary;
      let entry = null;
      for (const ch of COLLATION.expansions + String.fromCharCode(SEPARATOR)) {
        const cp = ch.codePointAt(0);
        if (cp === SEPARATOR) {
          expansionTable.set(entry[0], entry.slice(1));
          entry = null;
        } else (entry ??= []).push(cp);
      }
      asciiPrimary = new Float64Array(128);
      for (let c = 0; c < 128; c++) {
        const e = elements(c);
        asciiPrimary[c] = e.length ? e[0] : 0;
      }
    }
    const SMALL_KANA = { 0x3041: 0x3042, 0x3043: 0x3044, 0x3045: 0x3046, 0x3047: 0x3048, 0x3049: 0x304a, 0x3063: 0x3064, 0x3083: 0x3084,
      0x3085: 0x3086, 0x3087: 0x3088, 0x308e: 0x308f, 0x3095: 0x304b, 0x3096: 0x3051 };
    const inTableRanges = (cp) => COLLATION.ranges.some(([lo, hi]) => cp >= lo && cp <= hi);
    function isDecimalDigit(cp) {
      return cp >= 0x30 && cp <= 0x39 || cp > 0x7f && /\p{Nd}/u.test(String.fromCodePoint(cp));
    }
    // A decimal digit's value: its rank in its run of ten (Unicode's digits come in runs of ten, from zero).
    function digitValue(cp) {
      if (cp >= 0x30 && cp <= 0x39) return cp - 0x30;
      let k = 0;
      while (k < 60 && /\p{Nd}/u.test(String.fromCodePoint(cp - k - 1))) k++;
      return k % 10;
    }
    function elements(cp) {
      let e = elementTable.get(cp);
      if (e === undefined) {
        e = elementsPastTable(cp);
        elementTable.set(cp, e);
      }
      return e;
    }
    function elementsPastTable(cp) {
      const expansion = expansionTable.get(cp);
      if (expansion) {
        const out = [];
        let secondary = 0, tertiary = 0;
        for (const x of expansion) {
          if (x >= MOD_TERTIARY && x < MOD_TERTIARY + 256) tertiary = x - MOD_TERTIARY;
          else if (x >= MOD_SECONDARY && x < MOD_SECONDARY + 256) secondary = x - MOD_SECONDARY;
          else out.push(...elements(x));
        }
        if (tertiary) for (let i = 0; i < out.length; i += 4) if (out[i]) out[i + 2] = tertiary;
        if (secondary) out.splice(4, 0, 0, secondary, 2, 0);
        return out;
      }
      if (inTableRanges(cp)) return NO_ELEMENTS;
      const c = String.fromCodePoint(cp);
      const compatibility = c.normalize('NFKD');
      if (compatibility !== c) {
        // A compatibility character (fullwidth, circled, a ligature...): its decomposition's, at a tertiary variant.
        const out = [];
        for (const x of compatibility) {
          const e = elements(x.codePointAt(0));
          for (let i = 0; i < e.length; i += 4) out.push(e[i], e[i + 1], e[i] ? e[i + 2] + 2 : e[i + 2], e[i + 3]);
        }
        return out;
      }
      if (/\p{Nd}/u.test(c)) return elements(0x30 + digitValue(cp));
      if (/\p{M}/u.test(c)) return [0, unknownMark, 2, 0];
      if (/[\p{Cc}\p{Cf}]/u.test(c)) return NO_ELEMENTS;
      const fraction = 0.1 + 0.8 * cp / 0x110000;
      if (/\p{Z}/u.test(c)) return [elements(0x20)[0], 2, 4, 0];
      if (/\p{P}/u.test(c)) return [COLLATION.variable + fraction, 2, 2, 0];
      if (/\p{Sc}/u.test(c)) return [COLLATION.digits + fraction, 2, 2, 0];
      if (/\p{S}/u.test(c)) return [COLLATION.currency + fraction, 2, 2, 0];
      const lower = c.toLowerCase();
      if (lower !== c && [...lower].length === 1) {
        const e = elements(lower.codePointAt(0)).slice();
        for (let i = 0; i < e.length; i += 4) if (e[i]) { e[i + 2] = 8; e[i + 3] = 1; }
        return e;
      }
      // Kana by sound: a katakana as its hiragana, a small kana as its big one, told apart at the tertiary level
      // (ICU's order: ぁ あ ァ ア).
      const katakana = cp >= 0x30a1 && cp <= 0x30f6;
      if (katakana || cp >= 0x3041 && cp <= 0x3096) {
        const hiragana = katakana ? cp - 0x60 : cp;
        const big = SMALL_KANA[hiragana];
        return [primaryCount + 1 + (big ?? hiragana), 2, (big ? 2 : 3) + (katakana ? 2 : 0), 0];
      }
      // Other scripts by code point, as Unicode's order mostly has them: Georgian before Armenian as ICU's, Han's
      // extension A after its main block (which Unicode laid out by radical and stroke, ICU's order for Han).
      const georgian = cp >= 0x10a0 && cp <= 0x10ff || cp >= 0x1c90 && cp <= 0x1cbf || cp >= 0x2d00 && cp <= 0x2d2f;
      const extensionA = cp >= 0x3400 && cp <= 0x4dbf;
      return [primaryCount + 1 + (georgian ? 0x52f + (cp & 0xfff) / 0x1000 : extensionA ? cp + 0x6c00 : cp), 2, 2, 0];
    }
    // A string's collation elements: decomposed (NFD), a run of decimal digits as its value when numeric (its length
    // then its digits, past leading zeros), the variable elements left out when they are ignored.
    function collationKey(s, numeric, shifted) {
      const key = [];
      const str = /^[\x00-\x7f]*$/.test(s) ? s : s.normalize('NFD');
      let skippingMarks = false;
      for (let i = 0; i < str.length;) {
        const cp = str.codePointAt(i);
        if (numeric && isDecimalDigit(cp)) {
          // Digits of any script and width are their value only (ICU: '２' and '٢' equal '2' at every level).
          const values = [];
          let j = i;
          while (j < str.length) {
            const d = str.codePointAt(j);
            if (!isDecimalDigit(d)) break;
            values.push(digitValue(d));
            j += d > 0xffff ? 2 : 1;
          }
          let z = 0;
          while (z < values.length - 1 && values[z] === 0) z++;
          key.push(DIGIT_ZERO + (values.length - z) * 1e-7, 2, 2, 0);
          for (let k = z; k < values.length; k++) key.push(DIGIT_ZERO + values[k], 2, 2, 0);
          i = j;
          skippingMarks = false;
          continue;
        }
        const e = elements(cp);
        // An ignorable character ends the marks a variable element takes with it (ICU: '.' ZWSP U+0300 has the mark).
        if (e.length === 0) skippingMarks = false;
        for (let k = 0; k < e.length; k += 4) {
          if (shifted) {
            if (e[k] && e[k] < VARIABLE_TOP) { skippingMarks = true; continue; }
            if (e[k]) skippingMarks = false;
            else if (skippingMarks) continue;
          }
          key.push(e[k], e[k + 1], e[k + 2], e[k + 3]);
        }
        i += cp > 0xffff ? 2 : 1;
      }
      return key;
    }
    function compareKeys(a, b, level, caseLevel, caseFirst) {
      // Primaries (an element without one, a mark, has none to compare).
      for (let i = 0, j = 0; ;) {
        while (i < a.length && a[i] === 0) i += 4;
        while (j < b.length && b[j] === 0) j += 4;
        if (i >= a.length || j >= b.length) {
          if (i < a.length) return 1;
          if (j < b.length) return -1;
          break;
        }
        if (a[i] !== b[j]) return a[i] < b[j] ? -1 : 1;
        i += 4;
        j += 4;
      }
      if (caseLevel) {
        for (let i = 0, j = 0; ;) {
          while (i < a.length && a[i] === 0) i += 4;
          while (j < b.length && b[j] === 0) j += 4;
          if (i >= a.length || j >= b.length) break;
          if (a[i + 3] !== b[j + 3]) return (a[i + 3] < b[j + 3]) === (caseFirst !== 'upper') ? -1 : 1;
          i += 4;
          j += 4;
        }
      }
      if (level < 2) return 0;
      const n = Math.min(a.length, b.length);
      for (let i = 1; i < n; i += 4) if (a[i] !== b[i]) return a[i] < b[i] ? -1 : 1;
      if (a.length !== b.length) return a.length < b.length ? -1 : 1;
      if (level < 3) return 0;
      const weight = (t, upper) => caseFirst === 'upper' ? (upper ? 0 : 64) + t : caseFirst === 'lower' ? (upper ? 64 : 0) + t : t;
      for (let i = 2; i < n; i += 4) {
        const x = weight(a[i], a[i + 1]), y = weight(b[i], b[i + 1]);
        if (x !== y) return x < y ? -1 : 1;
      }
      return 0;
    }
    // ASCII's primaries without a key: what decides most comparisons (0 when they are equal, for the full one).
    function compareAsciiPrimaries(x, y, numeric, shifted) {
      const p = asciiPrimary;
      let i = 0, j = 0;
      for (;;) {
        let cx = 0, cy = 0, px = 0, py = 0;
        while (i < x.length) {
          cx = x.charCodeAt(i);
          px = p[cx];
          if (px && !(shifted && px < VARIABLE_TOP)) break;
          px = 0;
          i++;
        }
        while (j < y.length) {
          cy = y.charCodeAt(j);
          py = p[cy];
          if (py && !(shifted && py < VARIABLE_TOP)) break;
          py = 0;
          j++;
        }
        if (!px || !py) return px ? 1 : py ? -1 : 0;
        if (numeric && cx >= 0x30 && cx <= 0x39) {
          if (!(cy >= 0x30 && cy <= 0x39)) return DIGIT_ZERO < py ? -1 : 1;
          let ei = i, ej = j;
          while (ei < x.length && x.charCodeAt(ei) >= 0x30 && x.charCodeAt(ei) <= 0x39) ei++;
          while (ej < y.length && y.charCodeAt(ej) >= 0x30 && y.charCodeAt(ej) <= 0x39) ej++;
          while (i < ei - 1 && x.charCodeAt(i) === 0x30) i++;
          while (j < ej - 1 && y.charCodeAt(j) === 0x30) j++;
          if (ei - i !== ej - j) return ei - i < ej - j ? -1 : 1;
          for (; i < ei; i++, j++) {
            const d = x.charCodeAt(i) - y.charCodeAt(j);
            if (d) return d < 0 ? -1 : 1;
          }
          continue;
        }
        if (numeric && cy >= 0x30 && cy <= 0x39) return px < DIGIT_ZERO ? -1 : 1;
        if (px !== py) return px < py ? -1 : 1;
        i++;
        j++;
      }
    }
    function collate(collator, x, y) {
      if (elementTable === null) buildCollation();
      const level = collator.sensitivity === 'base' || collator.sensitivity === 'case' ? 1 : collator.sensitivity === 'accent' ? 2 : 3;
      const shifted = collator.ignorePunctuation;
      if (/^[\x00-\x7f]*$/.test(x) && /^[\x00-\x7f]*$/.test(y)) {
        const r = compareAsciiPrimaries(x, y, collator.numeric, shifted);
        if (r || level === 1 && collator.sensitivity !== 'case') return r;
      }
      return compareKeys(collationKey(x, collator.numeric, shifted), collationKey(y, collator.numeric, shifted), level,
        collator.sensitivity === 'case', collator.caseFirst);
    }

    const collatorState = new WeakMap();
    function Collator(locales, options) {
      if (!new.target) return new Collator(locales, options);
      const { locale, keywords } = resolveLocale(locales);
      options = toOptions(options);
      const usage = getOption(options, 'usage', ['sort', 'search'], 'sort');
      getOption(options, 'localeMatcher', ['lookup', 'best fit'], 'best fit');
      const collation = getOption(options, 'collation', undefined, undefined);
      if (collation !== undefined && !/^[a-z\d]{3,8}(-[a-z\d]{3,8})*$/i.test(collation)) throw new RangeError(`Invalid collation : ${collation}`);
      const numericOption = getOption(options, 'numeric', undefined, undefined, 'boolean');
      const caseFirstOption = getOption(options, 'caseFirst', ['upper', 'lower', 'false'], undefined);
      const kn = taken(keywords, 'kn', ['true', 'false'], numericOption), kf = taken(keywords, 'kf', ['upper', 'lower', 'false'], caseFirstOption);
      const numeric = numericOption ?? kn === 'true';
      const caseFirst = caseFirstOption ?? kf ?? 'false';
      const sensitivity = getOption(options, 'sensitivity', ['base', 'accent', 'case', 'variant'], 'variant');
      const ignorePunctuation = getOption(options, 'ignorePunctuation', undefined, false, 'boolean');
      collatorState.set(this, { locale: localeWith(locale, { kf, kn }), usage, sensitivity, ignorePunctuation, collation: 'default', numeric, caseFirst, bound: null });
    }
    const collator = (that, method) => {
      const s = collatorState.get(that);
      if (!s) throw new TypeError(`Method Intl.Collator.prototype.${method} called on incompatible receiver`);
      return s;
    };
    defineGetter(Collator.prototype, 'compare', function () {
      const s = collator(this, 'compare');
      if (!s.bound) {
        const bound = (x, y) => collate(s, String(x), String(y));
        Object.defineProperty(bound, 'name', { value: '' });
        s.bound = bound;
      }
      return s.bound;
    });
    defineMethods(Collator.prototype, {
      resolvedOptions() {
        const s = collator(this, 'resolvedOptions');
        return { locale: s.locale, usage: s.usage, sensitivity: s.sensitivity, ignorePunctuation: s.ignorePunctuation, collation: s.collation, numeric: s.numeric, caseFirst: s.caseFirst };
      },
    });
    defineMethods(Collator, localesOf());
    defineTag(Collator.prototype, 'Intl.Collator');

    // ---- Numbers. A value is a Number, a BigInt or an exact decimal: a decimal string's own digits (ES2023's
    // '1.000000000000000001', which a Number would round), its sign apart.
    class ExactDecimal {
      constructor(negative, text) {
        this.negative = negative;
        this.text = text;
      }
    }
    // A decimal: its digits (no leading or trailing zero) and its point (value 0.digits × 10^point).
    function decimalOf(x) {
      let s = x instanceof ExactDecimal ? x.text : typeof x === 'bigint' ? (x < 0n ? -x : x).toString() : String(Math.abs(x));
      let exp = 0;
      const e = s.indexOf('e');
      if (e >= 0) {
        exp = Number(s.slice(e + 1));
        s = s.slice(0, e);
      }
      const dot = s.indexOf('.');
      const int = dot < 0 ? s : s.slice(0, dot);
      let digits = int + (dot < 0 ? '' : s.slice(dot + 1)), point = int.length + exp;
      let lead = 0;
      while (lead < digits.length && digits[lead] === '0') lead++;
      digits = stripEnd(digits.slice(lead), /0/);
      point -= lead;
      return digits ? { digits, point } : { digits: '', point: 1 };
    }
    // Whether a rounding goes away from zero: `half` 1 past the half, 0 on it, -1 short of it; `odd` the kept last digit's.
    function roundsUp(mode, half, odd, negative) {
      switch (mode) {
        case 'ceil': return !negative;
        case 'floor': return negative;
        case 'expand': return true;
        case 'trunc': return false;
        case 'halfCeil': return half > 0 || half === 0 && !negative;
        case 'halfFloor': return half > 0 || half === 0 && negative;
        case 'halfTrunc': return half > 0;
        case 'halfEven': return half > 0 || half === 0 && odd;
        default: return half >= 0;
      }
    }
    // Keeps `n` digits (counted from the decimal's first), rounding as `mode` says.
    function roundDecimal(d, n, mode, negative) {
      if (n >= d.digits.length) return d;
      const kept = n > 0 ? d.digits.slice(0, n) : '';
      const dropped = n >= 0 ? d.digits.slice(n) : '0'.repeat(-n) + d.digits;
      const first = dropped.charCodeAt(0) - 48;
      const half = first === 5 && dropped.length === 1 ? 0 : first >= 5 ? 1 : -1;
      const odd = kept.length ? (kept.charCodeAt(kept.length - 1) - 48) % 2 === 1 : false;
      let point = d.point;
      let digits = kept;
      if (roundsUp(mode, half, odd, negative)) {
        const a = digits.split('');
        let i = a.length - 1;
        while (i >= 0 && a[i] === '9') a[i--] = '0';
        if (i >= 0) a[i] = String.fromCharCode(a[i].charCodeAt(0) + 1);
        else {
          a.unshift('1');
          point += n >= 0 ? 1 : 1 - n;
          if (n < 0) a.length = 1;
        }
        digits = a.join('');
      }
      digits = stripEnd(digits, /0/);
      return digits ? { digits, point } : { digits: '', point: 1 };
    }
    // Rounds to a multiple of `increment` units of the `places`th fraction digit (roundingIncrement: 5 at two places
    // rounds to 0.05), exactly, with BigInt.
    function roundToIncrement(d, places, increment, mode, negative) {
      if (d.digits === '') return d;
      const e = d.point - d.digits.length + places;
      const n = BigInt(d.digits);
      const numerator = e >= 0 ? n * 10n ** BigInt(e) : n;
      const denominator = BigInt(increment) * (e < 0 ? 10n ** BigInt(-e) : 1n);
      let q = numerator / denominator;
      const twice = numerator % denominator * 2n;
      if (twice !== 0n && roundsUp(mode, twice < denominator ? -1 : twice === denominator ? 0 : 1, q % 2n === 1n, negative)) q += 1n;
      const r = decimalOf((q * BigInt(increment)).toString());
      return r.digits ? { digits: r.digits, point: r.point - places } : r;
    }
    const isZero = (d) => d.digits === '';
    // The fraction and significant digits rounding a format's options give (spec: SetNumberFormatDigitOptions).
    function roundFor(d, f, negative) {
      const byFraction = () => f.roundingIncrement > 1 ? roundToIncrement(d, f.maximumFractionDigits, f.roundingIncrement, f.roundingMode, negative)
        : roundDecimal(d, d.point + f.maximumFractionDigits, f.roundingMode, negative);
      const bySignificant = () => roundDecimal(d, f.maximumSignificantDigits, f.roundingMode, negative);
      let r, significant;
      if (f.roundingType === 'significant') { r = bySignificant(); significant = true; }
      else if (f.roundingType === 'fraction') { r = byFraction(); significant = false; }
      else {
        const a = bySignificant(), b = byFraction();
        // The one with more fraction digits (morePrecision) or fewer (lessPrecision); significant digits on a tie.
        const fa = a.digits.length - a.point, fb = b.digits.length - b.point;
        const pickSignificant = f.roundingType === 'morePrecision' ? fa >= fb : fa <= fb;
        r = pickSignificant ? a : b;
        significant = pickSignificant;
      }
      return { value: r, significant };
    }
    // Integer and fraction strings of a rounded decimal, padded to the minimums.
    function digitStrings(d, f, significant) {
      let int, frac;
      if (isZero(d)) { int = '0'; frac = ''; }
      else if (d.point > 0) { int = d.digits.slice(0, d.point).padEnd(d.point, '0'); frac = d.digits.slice(d.point); }
      else { int = '0'; frac = '0'.repeat(-d.point) + d.digits; }
      if (significant) {
        const have = isZero(d) ? 1 : d.digits.length + Math.max(0, d.point - d.digits.length);
        if (have < f.minimumSignificantDigits) {
          const missing = f.minimumSignificantDigits - (isZero(d) ? 1 : Math.max(have, d.point > 0 ? d.point : 0) + (d.point > 0 ? frac.length - Math.max(0, frac.length) : 0));
          frac = frac.padEnd(frac.length + Math.max(0, f.minimumSignificantDigits - (isZero(d) ? 1 : significantCount(int, frac))), '0');
          void missing;
        }
      } else if (frac.length < f.minimumFractionDigits) frac = frac.padEnd(f.minimumFractionDigits, '0');
      if (f.trailingZeroDisplay === 'stripIfInteger' && /^0*$/.test(frac)) frac = '';
      if (int.length < f.minimumIntegerDigits) int = int.padStart(f.minimumIntegerDigits, '0');
      return { int, frac };
    }
    const significantCount = (int, frac) => {
      const all = (int + frac).replace(/^0+/, '');
      return all.length;
    };
    const CURRENCY_DIGITS = { BHD: 3, BIF: 0, CLF: 4, CLP: 0, DJF: 0, GNF: 0, IQD: 3, ISK: 0, JOD: 3, JPY: 0, KMF: 0, KRW: 0, KWD: 3, LYD: 3, OMR: 3, PYG: 0, RWF: 0, TND: 3, UGX: 0, UYI: 0, UYW: 4, VND: 0, VUV: 0, XAF: 0, XOF: 0, XPF: 0 };
    // en's currency symbols (symbol, narrow symbol) and names (one, other); a code past them is its own symbol.
    const CURRENCIES = {
      USD: ['$', '$', 'US dollar', 'US dollars'], EUR: ['€', '€', 'euro', 'euros'], GBP: ['£', '£', 'British pound', 'British pounds'],
      JPY: ['¥', '¥', 'Japanese yen', 'Japanese yen'], CNY: ['CN¥', '¥', 'Chinese yuan', 'Chinese yuan'], INR: ['₹', '₹', 'Indian rupee', 'Indian rupees'],
      KRW: ['₩', '₩', 'South Korean won', 'South Korean won'], CAD: ['CA$', '$', 'Canadian dollar', 'Canadian dollars'],
      AUD: ['A$', '$', 'Australian dollar', 'Australian dollars'], CHF: ['CHF', 'CHF', 'Swiss franc', 'Swiss francs'],
      BRL: ['R$', 'R$', 'Brazilian real', 'Brazilian reals'], MXN: ['MX$', '$', 'Mexican peso', 'Mexican pesos'],
      RUB: ['RUB', '₽', 'Russian ruble', 'Russian rubles'], HKD: ['HK$', '$', 'Hong Kong dollar', 'Hong Kong dollars'],
      SEK: ['SEK', 'kr', 'Swedish krona', 'Swedish kronor'], NZD: ['NZ$', '$', 'New Zealand dollar', 'New Zealand dollars'],
      ILS: ['₪', '₪', 'Israeli new shekel', 'Israeli new shekels'], TRY: ['TRY', '₺', 'Turkish lira', 'Turkish Lira'],
      PLN: ['PLN', 'zł', 'Polish zloty', 'Polish zlotys'], VND: ['₫', '₫', 'Vietnamese dong', 'Vietnamese dong'],
      TWD: ['NT$', '$', 'New Taiwan dollar', 'New Taiwan dollars'], THB: ['THB', '฿', 'Thai baht', 'Thai baht'],
      ZAR: ['ZAR', 'R', 'South African rand', 'South African rand'], NOK: ['NOK', 'kr', 'Norwegian krone', 'Norwegian kroner'],
      DKK: ['DKK', 'kr', 'Danish krone', 'Danish kroner'], CZK: ['CZK', 'Kč', 'Czech koruna', 'Czech korunas'],
      UAH: ['UAH', '₴', 'Ukrainian hryvnia', 'Ukrainian hryvnias'], PHP: ['₱', '₱', 'Philippine peso', 'Philippine pesos'],
      NGN: ['NGN', '₦', 'Nigerian naira', 'Nigerian nairas'], EGP: ['EGP', 'E£', 'Egyptian pound', 'Egyptian pounds'],
      IDR: ['IDR', 'Rp', 'Indonesian rupiah', 'Indonesian rupiahs'], SGD: ['SGD', '$', 'Singapore dollar', 'Singapore dollars'],
      ARS: ['ARS', '$', 'Argentine peso', 'Argentine pesos'], COP: ['COP', '$', 'Colombian peso', 'Colombian pesos'],
      CLP: ['CLP', '$', 'Chilean peso', 'Chilean pesos'], HUF: ['HUF', 'Ft', 'Hungarian forint', 'Hungarian forints'],
      ISK: ['ISK', 'kr', 'Icelandic króna', 'Icelandic krónur'], XAF: ['FCFA', 'FCFA', 'Central African CFA franc', 'Central African CFA francs'],
    };
    // en's units: short (one, other), long (one, other), narrow (one, other), '#' the number.
    const UNITS = {
      acre: ['# ac', '# ac', '# acre', '# acres', '#ac', '#ac'], bit: ['# bit', '# bit', '# bit', '# bits', '#bit', '#bit'],
      byte: ['# byte', '# byte', '# byte', '# bytes', '#B', '#B'], celsius: ['#°C', '#°C', '# degree Celsius', '# degrees Celsius', '#°C', '#°C'],
      centimeter: ['# cm', '# cm', '# centimeter', '# centimeters', '#cm', '#cm'], day: ['# day', '# days', '# day', '# days', '#d', '#d'],
      degree: ['# deg', '# deg', '# degree', '# degrees', '#°', '#°'], fahrenheit: ['#°F', '#°F', '# degree Fahrenheit', '# degrees Fahrenheit', '#°', '#°'],
      'fluid-ounce': ['# fl oz', '# fl oz', '# fluid ounce', '# fluid ounces', '#fl oz', '#fl oz'], foot: ['# ft', '# ft', '# foot', '# feet', '#′', '#′'],
      gallon: ['# gal', '# gal', '# gallon', '# gallons', '#gal', '#gal'], gigabit: ['# Gb', '# Gb', '# gigabit', '# gigabits', '#Gb', '#Gb'],
      gigabyte: ['# GB', '# GB', '# gigabyte', '# gigabytes', '#GB', '#GB'], gram: ['# g', '# g', '# gram', '# grams', '#g', '#g'],
      hectare: ['# ha', '# ha', '# hectare', '# hectares', '#ha', '#ha'], hour: ['# hr', '# hr', '# hour', '# hours', '#h', '#h'],
      inch: ['# in', '# in', '# inch', '# inches', '#″', '#″'], kilobit: ['# kb', '# kb', '# kilobit', '# kilobits', '#kb', '#kb'],
      kilobyte: ['# kB', '# kB', '# kilobyte', '# kilobytes', '#kB', '#kB'], kilogram: ['# kg', '# kg', '# kilogram', '# kilograms', '#kg', '#kg'],
      kilometer: ['# km', '# km', '# kilometer', '# kilometers', '#km', '#km'], liter: ['# L', '# L', '# liter', '# liters', '#L', '#L'],
      megabit: ['# Mb', '# Mb', '# megabit', '# megabits', '#Mb', '#Mb'], megabyte: ['# MB', '# MB', '# megabyte', '# megabytes', '#MB', '#MB'],
      meter: ['# m', '# m', '# meter', '# meters', '#m', '#m'], microsecond: ['# μs', '# μs', '# microsecond', '# microseconds', '#μs', '#μs'],
      mile: ['# mi', '# mi', '# mile', '# miles', '#mi', '#mi'], 'mile-scandinavian': ['# smi', '# smi', '# mile-scandinavian', '# miles-scandinavian', '#smi', '#smi'],
      milliliter: ['# mL', '# mL', '# milliliter', '# milliliters', '#mL', '#mL'], millimeter: ['# mm', '# mm', '# millimeter', '# millimeters', '#mm', '#mm'],
      millisecond: ['# ms', '# ms', '# millisecond', '# milliseconds', '#ms', '#ms'], minute: ['# min', '# min', '# minute', '# minutes', '#m', '#m'],
      month: ['# mth', '# mths', '# month', '# months', '#m', '#m'], nanosecond: ['# ns', '# ns', '# nanosecond', '# nanoseconds', '#ns', '#ns'],
      ounce: ['# oz', '# oz', '# ounce', '# ounces', '#oz', '#oz'], percent: ['#%', '#%', '# percent', '# percent', '#%', '#%'],
      petabyte: ['# PB', '# PB', '# petabyte', '# petabytes', '#PB', '#PB'], pound: ['# lb', '# lb', '# pound', '# pounds', '##', '##'],
      second: ['# sec', '# sec', '# second', '# seconds', '#s', '#s'], stone: ['# st', '# st', '# stone', '# stones', '#st', '#st'],
      terabit: ['# Tb', '# Tb', '# terabit', '# terabits', '#Tb', '#Tb'], terabyte: ['# TB', '# TB', '# terabyte', '# terabytes', '#TB', '#TB'],
      week: ['# wk', '# wks', '# week', '# weeks', '#w', '#w'], yard: ['# yd', '# yd', '# yard', '# yards', '#yd', '#yd'],
      year: ['# yr', '# yrs', '# year', '# years', '#y', '#y'],
    };
    // A per-unit's denominator: short and narrow ("/h"), long (" per hour").
    const PER_UNIT = { second: ['/s', 'second'], minute: ['/min', 'minute'], hour: ['/h', 'hour'], day: ['/d', 'day'], week: ['/w', 'week'],
      month: ['/m', 'month'], year: ['/y', 'year'], meter: ['/m', 'meter'], kilometer: ['/km', 'kilometer'], liter: ['/L', 'liter'],
      gallon: ['/gal', 'gallon'], kilogram: ['/kg', 'kilogram'], gram: ['/g', 'gram'], mile: ['/mi', 'mile'], foot: ['/ft', 'foot'],
      inch: ['/in', 'inch'], pound: ['/lb', 'pound'], ounce: ['/oz', 'ounce'], centimeter: ['/cm', 'centimeter'], millisecond: ['/ms', 'millisecond'] };
    const isUnit = (u) => {
      const per = /^([a-z-]+)-per-([a-z-]+)$/.exec(u);
      return u in UNITS || per !== null && per[1] in UNITS && per[2] in UNITS;
    };
    const COMPACT = [['K', 'thousand'], ['M', 'million'], ['B', 'billion'], ['T', 'trillion']];
    const ROUNDING_MODES = ['ceil', 'floor', 'expand', 'trunc', 'halfCeil', 'halfFloor', 'halfExpand', 'halfTrunc', 'halfEven'];

    const numberState = new WeakMap();
    function NumberFormat(locales, options) {
      if (!new.target) return new NumberFormat(locales, options);
      const { locale, keywords } = resolveLocale(locales);
      options = toOptions(options);
      getOption(options, 'localeMatcher', ['lookup', 'best fit'], 'best fit');
      const numberingSystem = getOption(options, 'numberingSystem', undefined, undefined);
      if (numberingSystem !== undefined && !/^[a-z\d]{3,8}(-[a-z\d]{3,8})*$/i.test(numberingSystem)) throw new RangeError(`Invalid numberingSystem : ${numberingSystem}`);
      const style = getOption(options, 'style', ['decimal', 'percent', 'currency', 'unit'], 'decimal');
      let currency = getOption(options, 'currency', undefined, undefined);
      if (currency !== undefined) {
        if (!/^[a-z]{3}$/i.test(currency)) throw new RangeError(`Invalid currency code : ${currency}`);
        currency = currency.toUpperCase();
      }
      const currencyDisplay = getOption(options, 'currencyDisplay', ['code', 'symbol', 'narrowSymbol', 'name'], 'symbol');
      const currencySign = getOption(options, 'currencySign', ['standard', 'accounting'], 'standard');
      const unit = getOption(options, 'unit', undefined, undefined);
      if (unit !== undefined && !isUnit(unit)) throw new RangeError(`Invalid unit argument for Intl.NumberFormat() '${unit}'`);
      const unitDisplay = getOption(options, 'unitDisplay', ['short', 'narrow', 'long'], 'short');
      if (style === 'currency' && currency === undefined) throw new TypeError('Currency code is required with currency style.');
      if (style === 'unit' && unit === undefined) throw new TypeError('Unit is required with unit style.');
      const notation = getOption(options, 'notation', ['standard', 'scientific', 'engineering', 'compact'], 'standard');
      const s = { locale: localeWith(locale, { nu: taken(keywords, 'nu', ['latn'], numberingSystem) }), numberingSystem: 'latn', style };
      if (style === 'currency') Object.assign(s, { currency, currencyDisplay, currencySign });
      if (style === 'unit') Object.assign(s, { unit, unitDisplay });
      // Digits (SetNumberFormatDigitOptions).
      const cDigits = style === 'currency' && notation !== 'compact' ? CURRENCY_DIGITS[currency] ?? 2 : 0;
      const mnfdDefault = style === 'currency' && notation !== 'compact' ? cDigits : 0;
      const mxfdDefault = style === 'currency' && notation !== 'compact' ? cDigits : style === 'percent' ? 0 : notation === 'compact' ? 0 : 3;
      s.minimumIntegerDigits = getNumberOption(options, 'minimumIntegerDigits', 1, 21, 1);
      const mnfd = options.minimumFractionDigits, mxfd = options.maximumFractionDigits;
      const mnsd = options.minimumSignificantDigits, mxsd = options.maximumSignificantDigits;
      const roundingIncrement = getNumberOption(options, 'roundingIncrement', 1, 5000, 1);
      if (![1, 2, 5, 10, 20, 25, 50, 100, 200, 250, 500, 1000, 2000, 2500, 5000].includes(roundingIncrement)) throw new RangeError('roundingIncrement value is out of range.');
      const roundingMode = getOption(options, 'roundingMode', ROUNDING_MODES, 'halfExpand');
      const roundingPriority = getOption(options, 'roundingPriority', ['auto', 'morePrecision', 'lessPrecision'], 'auto');
      const trailingZeroDisplay = getOption(options, 'trailingZeroDisplay', ['auto', 'stripIfInteger'], 'auto');
      const hasSd = mnsd !== undefined || mxsd !== undefined, hasFd = mnfd !== undefined || mxfd !== undefined;
      let needSd = true, needFd = true;
      if (roundingPriority === 'auto') {
        needSd = hasSd;
        if (needSd || !hasFd && notation === 'compact') needFd = false;
      }
      if (needSd) {
        if (hasSd) {
          s.minimumSignificantDigits = getNumberOption(options, 'minimumSignificantDigits', 1, 21, 1);
          s.maximumSignificantDigits = getNumberOption(options, 'maximumSignificantDigits', s.minimumSignificantDigits, 21, 21);
        } else {
          s.minimumSignificantDigits = 1;
          s.maximumSignificantDigits = 21;
        }
      }
      if (needFd) {
        if (hasFd) {
          let lo = getNumberOption(options, 'minimumFractionDigits', 0, 100, undefined);
          let hi = getNumberOption(options, 'maximumFractionDigits', 0, 100, undefined);
          if (lo === undefined) lo = Math.min(mnfdDefault, hi);
          else if (hi === undefined) hi = Math.max(mxfdDefault, lo);
          else if (lo > hi) throw new RangeError('maximumFractionDigits value is out of range.');
          s.minimumFractionDigits = lo;
          s.maximumFractionDigits = hi;
        } else {
          s.minimumFractionDigits = mnfdDefault;
          s.maximumFractionDigits = mxfdDefault;
        }
      }
      if (!needSd && !needFd) {
        // Compact without digits: two significant digits, or an integer if it has more (morePrecision).
        s.minimumFractionDigits = 0;
        s.maximumFractionDigits = 0;
        s.minimumSignificantDigits = 1;
        s.maximumSignificantDigits = 2;
        s.roundingType = 'morePrecision';
      } else if (roundingPriority === 'auto') s.roundingType = needSd ? 'significant' : 'fraction';
      else s.roundingType = roundingPriority;
      if (roundingIncrement !== 1) {
        if (s.roundingType !== 'fraction') throw new TypeError('roundingIncrement requires the fraction digits rounding');
        if (s.minimumFractionDigits !== s.maximumFractionDigits) throw new RangeError('maximumFractionDigits value is out of range.');
      }
      const ordered = {};
      for (const k of ['minimumFractionDigits', 'maximumFractionDigits', 'minimumSignificantDigits', 'maximumSignificantDigits']) {
        if (k in s) { ordered[k] = s[k]; delete s[k]; }
      }
      Object.assign(s, ordered);
      const compactDisplay = getOption(options, 'compactDisplay', ['short', 'long'], 'short');
      let useGrouping = options.useGrouping;
      const groupingDefault = notation === 'compact' ? 'min2' : 'auto';
      if (useGrouping === undefined) useGrouping = groupingDefault;
      else if (useGrouping === true) useGrouping = 'always';
      else if (!useGrouping) useGrouping = false;
      else {
        useGrouping = String(useGrouping);
        if (useGrouping === 'true' || useGrouping === 'false') useGrouping = groupingDefault;
        else if (!['min2', 'auto', 'always'].includes(useGrouping)) throw new RangeError(`Value ${useGrouping} out of range for Intl.NumberFormat options property useGrouping`);
      }
      const signDisplay = getOption(options, 'signDisplay', ['auto', 'never', 'always', 'exceptZero', 'negative'], 'auto');
      s.useGrouping = useGrouping;
      s.notation = notation;
      if (notation === 'compact') s.compactDisplay = compactDisplay;
      s.signDisplay = signDisplay;
      s.roundingIncrement = roundingIncrement;
      s.roundingMode = roundingMode;
      s.roundingPriority = !needSd && !needFd ? 'morePrecision' : roundingPriority;
      s.trailingZeroDisplay = trailingZeroDisplay;
      void keywords;
      numberState.set(this, s);
    }
    // A number's parts in ICU's three layers, which a range compares: `outer` the unit or the currency's name around
    // it, `middle` the sign, the currency symbol, the percent sign, the compact suffix and the accounting parentheses,
    // `body` the digits and the exponent (spec: PartitionNumberPattern). `plural` the unit's or the name's plural form
    // when a range gives it.
    function numberLayers(s, x, plural) {
      const L = { outerPrefix: [], middlePrefix: [], body: [], middleSuffix: [], outerSuffix: [], exponent: false };
      const body = L.body;
      const negative = x instanceof ExactDecimal ? x.negative : typeof x === 'bigint' ? x < 0n : x < 0 || Object.is(x, -0);
      const nan = typeof x === 'number' && Number.isNaN(x);
      let zero = false;
      if (nan) body.push({ type: 'nan', value: 'NaN' });
      else if (typeof x === 'number' && !Number.isFinite(x)) body.push({ type: 'infinity', value: '∞' });
      else {
        let d = decimalOf(x);
        if (s.style === 'percent') d = isZero(d) ? d : { digits: d.digits, point: d.point + 2 };
        let exponent = 0, compact = -1;
        const scale = (e) => isZero(d) ? d : { digits: d.digits, point: d.point - e };
        let r;
        if (s.notation === 'scientific' || s.notation === 'engineering') {
          const step = s.notation === 'engineering' ? 3 : 1;
          exponent = isZero(d) ? 0 : Math.floor((d.point - 1) / step) * step;
          r = roundFor(scale(exponent), s, negative);
          if (!isZero(r.value) && r.value.point - 1 >= step) {
            exponent += step;
            r = roundFor(scale(exponent), s, negative);
          }
        } else if (s.notation === 'compact') {
          const magnitude = (point) => Math.min(4, Math.max(0, Math.floor((point - 1) / 3)));
          compact = isZero(d) ? 0 : magnitude(d.point);
          r = roundFor(scale(compact * 3), s, negative);
          if (compact < 4 && !isZero(r.value) && r.value.point > 3) {
            compact++;
            r = roundFor(scale(compact * 3), s, negative);
          }
        } else r = roundFor(d, s, negative);
        zero = isZero(r.value);
        const { int, frac } = digitStrings(r.value, s, r.significant);
        const grouping = s.useGrouping === false ? false : s.useGrouping === 'min2' ? int.length >= 5 : int.length >= 4;
        if (grouping) {
          const first = int.length % 3 || 3;
          body.push({ type: 'integer', value: int.slice(0, first) });
          for (let i = first; i < int.length; i += 3) body.push({ type: 'group', value: ',' }, { type: 'integer', value: int.slice(i, i + 3) });
        } else body.push({ type: 'integer', value: int });
        if (frac) body.push({ type: 'decimal', value: '.' }, { type: 'fraction', value: frac });
        if (s.notation === 'scientific' || s.notation === 'engineering') {
          body.push({ type: 'exponentSeparator', value: 'E' });
          if (exponent < 0) body.push({ type: 'exponentMinusSign', value: '-' });
          body.push({ type: 'exponentInteger', value: String(Math.abs(exponent)) });
          L.exponent = true;
        } else if (compact > 0) {
          const word = COMPACT[compact - 1];
          if (s.compactDisplay === 'long') L.middleSuffix.push({ type: 'literal', value: ' ' }, { type: 'compact', value: word[1] });
          else L.middleSuffix.push({ type: 'compact', value: word[0] });
        }
      }
      let sign = '';
      const shown = s.signDisplay;
      if (shown === 'auto') sign = negative ? '-' : '';
      else if (shown === 'always') sign = negative ? '-' : '+';
      else if (shown === 'exceptZero') sign = zero || nan ? '' : negative ? '-' : '+';
      else if (shown === 'negative') sign = negative && !zero ? '-' : '';
      const accounting = s.style === 'currency' && s.currencySign === 'accounting' && sign === '-';
      if (accounting) L.middlePrefix.push({ type: 'literal', value: '(' });
      else if (sign) L.middlePrefix.push({ type: sign === '-' ? 'minusSign' : 'plusSign', value: sign });
      plural ??= pluralOf([...body, ...L.middleSuffix], 'cardinal');
      if (s.style === 'percent') L.middleSuffix.push({ type: 'percentSign', value: '%' });
      else if (s.style === 'currency') {
        const data = CURRENCIES[s.currency];
        if (s.currencyDisplay === 'name') {
          L.outerSuffix.push({ type: 'literal', value: ' ' }, { type: 'currency', value: data ? data[plural === 'one' ? 2 : 3] : s.currency });
        } else {
          const symbol = s.currencyDisplay === 'code' ? s.currency : data ? data[s.currencyDisplay === 'narrowSymbol' ? 1 : 0] : s.currency;
          L.middlePrefix.push({ type: 'currency', value: symbol });
          // A space between a symbol ending in a letter and a digit (CLDR's currency spacing): CHF 1.00, CHF∞.
          if (/\p{L}$/u.test(symbol) && /^\d/.test(body[0].value)) L.middlePrefix.push({ type: 'literal', value: ' ' });
          if (accounting) L.middleSuffix.push({ type: 'literal', value: ')' });
        }
      } else if (s.style === 'unit') {
        const which = (s.unitDisplay === 'long' ? 2 : s.unitDisplay === 'narrow' ? 4 : 0) + (plural === 'one' ? 0 : 1);
        const per = /^([a-z-]+)-per-([a-z-]+)$/.exec(s.unit);
        const unit = per ? per[1] : s.unit;
        let pattern = UNITS[unit][which];
        if (per) {
          const denominator = PER_UNIT[per[2]];
          if (s.unitDisplay === 'long') pattern += ' per ' + (denominator ? denominator[1] : per[2]);
          else pattern += denominator ? denominator[0] : '/' + UNITS[per[2]][4].replace('#', '');
        }
        const at = pattern.indexOf('#');
        const unitParts = (text) => {
          // (Its spaces around, literals: trimStart and trimEnd strip what \s matches.)
          const rest = text.trimStart();
          const lead = text.slice(0, text.length - rest.length);
          const unitName = rest.trimEnd();
          const trail = rest.slice(unitName.length);
          const out = [];
          if (lead) out.push({ type: 'literal', value: lead });
          if (unitName) out.push({ type: 'unit', value: unitName });
          if (trail) out.push({ type: 'literal', value: trail });
          return out;
        };
        // ICU's percent unit is the percent pattern's (a middle layer), the other units are names around it.
        const short = unit === 'percent' && s.unitDisplay !== 'long' && !per;
        (short ? L.middlePrefix : L.outerPrefix).unshift(...unitParts(pattern.slice(0, at)));
        (short ? L.middleSuffix : L.outerSuffix).push(...unitParts(pattern.slice(at + 1)));
      }
      return L;
    }
    const flatten = (L) => [...L.outerPrefix, ...L.middlePrefix, ...L.body, ...L.middleSuffix, ...L.outerSuffix];
    const numberParts = (s, x) => flatten(numberLayers(s, x));
    // A range's parts (ICU's collapse "auto"): the unit or name said once at the end (in the range's plural, en's
    // "other"), the middle said once when it is the same on both sides and longer than one character ($1.2–5.7K,
    // CHF 1.00–5.00, but $1.00 – $5.00), spaces around the dash when a side keeps a middle or an exponent.
    function rangeParts(s, x, y) {
      const a = numberLayers(s, x), b = numberLayers(s, y);
      const tag = (parts, source) => parts.map((p) => ({ type: p.type, value: p.value, source }));
      if (joinParts(flatten(a)) === joinParts(flatten(b))) return [{ type: 'approximatelySign', value: '~', source: 'shared' }, ...tag(flatten(a), 'shared')];
      const middle = (L) => joinParts([...L.middlePrefix, ...L.middleSuffix]);
      const length = (text) => [...text].length;
      const collapseMiddle = middle(a) === middle(b) && length(middle(a)) > 1;
      const spaced = !collapseMiddle && length(middle(a)) > 0 || a.exponent;
      const outer = numberLayers(s, y, 'other');
      const dash = { type: 'literal', value: spaced ? ' – ' : '–', source: 'shared' };
      const inside = collapseMiddle
        ? [...tag(a.middlePrefix, 'shared'), ...tag(a.body, 'startRange'), dash, ...tag(b.body, 'endRange'), ...tag(a.middleSuffix, 'shared')]
        : [...tag([...a.middlePrefix, ...a.body, ...a.middleSuffix], 'startRange'), dash, ...tag([...b.middlePrefix, ...b.body, ...b.middleSuffix], 'endRange')];
      return [...tag(outer.outerPrefix, 'shared'), ...inside, ...tag(outer.outerSuffix, 'shared')];
    }
    // en's plural of formatted digits: one for exactly 1 without fraction digits.
    function pluralOf(body, type) {
      let int = '', frac = '';
      for (const p of body) {
        if (p.type === 'integer') int += p.value;
        else if (p.type === 'fraction') frac += p.value;
        else if (p.type === 'compact' || p.type === 'exponentInteger') return 'other';
      }
      if (type === 'ordinal') {
        if (frac) return 'other';
        const n = Number(int.slice(-2));
        const n10 = n % 10;
        if (n10 === 1 && n !== 11) return 'one';
        if (n10 === 2 && n !== 12) return 'two';
        if (n10 === 3 && n !== 13) return 'few';
        return 'other';
      }
      return /^0*1$/.test(int) && !frac ? 'one' : 'other';
    }
    // A value to format (ToIntlMathematicalValue): a BigInt as it is, a decimal string exactly (past a Number's
    // range, as V8 has it: '1e400' is ∞, '-1e-400' is -0), anything else as a Number.
    const DECIMAL_LITERAL = /^[+-]?(?:\d+(?:\.\d*)?|\.\d+)(?:e[+-]?\d+)?$/i;
    function toIntlNumber(x) {
      if (x !== null && (typeof x === 'object' || typeof x === 'function')) x = toNumericPrimitive(x);
      if (typeof x === 'bigint') return x;
      if (typeof x !== 'string') return Number(x);
      const t = x.trim();
      const n = Number(t);
      if (!DECIMAL_LITERAL.test(t) || !Number.isFinite(n) || n === 0) return n;
      return new ExactDecimal(t[0] === '-', t.replace(/^[+-]/, '').toLowerCase());
    }
    function toNumericPrimitive(x) {
      const exotic = x[Symbol.toPrimitive];
      if (exotic !== undefined && exotic !== null) {
        const r = exotic.call(x, 'number');
        if (Object(r) !== r) return r;
      } else {
        for (const name of ['valueOf', 'toString']) {
          const f = x[name];
          if (typeof f !== 'function') continue;
          const r = f.call(x);
          if (Object(r) !== r) return r;
        }
      }
      throw new TypeError('Cannot convert object to primitive value');
    }
    const numberFormat = (that, method) => {
      const s = numberState.get(that);
      if (!s) throw new TypeError(`Method Intl.NumberFormat.prototype.${method} called on incompatible receiver`);
      return s;
    };
    const joinParts = (parts) => parts.map((p) => p.value).join('');
    defineGetter(NumberFormat.prototype, 'format', function () {
      const s = numberFormat(this, 'format');
      if (!s.bound) {
        const bound = (x) => joinParts(numberParts(s, toIntlNumber(x)));
        Object.defineProperty(bound, 'name', { value: '' });
        Object.defineProperty(s, 'bound', { value: bound, enumerable: false });
      }
      return s.bound;
    });
    defineMethods(NumberFormat.prototype, {
      formatToParts(x) { return numberParts(numberFormat(this, 'formatToParts'), toIntlNumber(x)); },
      formatRange(x, y) { return joinParts(this.formatRangeToParts(x, y)); },
      formatRangeToParts(x, y) {
        const s = numberFormat(this, 'formatRangeToParts');
        if (x === undefined || y === undefined) throw new TypeError('start or end is undefined');
        const a = toIntlNumber(x), b = toIntlNumber(y);
        if (typeof a === 'number' && Number.isNaN(a)) throw new RangeError('Invalid start : NaN');
        if (typeof b === 'number' && Number.isNaN(b)) throw new RangeError('Invalid end : NaN');
        return rangeParts(s, a, b);
      },
      resolvedOptions() {
        const s = numberFormat(this, 'resolvedOptions');
        const out = {};
        for (const k of Object.keys(s)) if (k !== 'roundingType') out[k] = s[k];
        return out;
      },
    });
    defineMethods(NumberFormat, localesOf());
    defineTag(NumberFormat.prototype, 'Intl.NumberFormat');

    // ---- Plural rules (en).
    const pluralState = new WeakMap();
    function PluralRules(locales, options) {
      if (!new.target) throw new TypeError("Constructor Intl.PluralRules requires 'new'");
      const { locale, fallback } = resolveLocale(locales);
      options = toOptions(options);
      const type = getOption(options, 'type', ['cardinal', 'ordinal'], 'cardinal');
      const notation = getOption(options, 'notation', ['standard', 'scientific', 'engineering', 'compact'], 'standard');
      const nf = new NumberFormat(locale, Object.assign({}, options, { style: 'decimal', notation, useGrouping: false }));
      // The rules are en's: a locale asked for reports it (the default its own name, as ICU's).
      pluralState.set(this, { locale: fallback ? locale : 'en', type, notation, nf: numberFormat(nf) });
    }
    const pluralRules = (that, method) => {
      const s = pluralState.get(that);
      if (!s) throw new TypeError(`Method Intl.PluralRules.prototype.${method} called on incompatible receiver`);
      return s;
    };
    defineMethods(PluralRules.prototype, {
      select(n) {
        const s = pluralRules(this, 'select');
        const x = Number(n);
        if (!Number.isFinite(x)) return 'other';
        return pluralOf(numberParts(s.nf, Math.abs(x)), s.type);
      },
      selectRange(a, b) {
        if (a === undefined || b === undefined) throw new TypeError('start or end is undefined');
        return this.select(b);
      },
      resolvedOptions() {
        const s = pluralRules(this, 'resolvedOptions');
        const out = { locale: s.locale, type: s.type, notation: s.notation, minimumIntegerDigits: s.nf.minimumIntegerDigits };
        for (const k of ['minimumFractionDigits', 'maximumFractionDigits', 'minimumSignificantDigits', 'maximumSignificantDigits']) if (k in s.nf) out[k] = s.nf[k];
        out.pluralCategories = s.type === 'ordinal' ? ['one', 'two', 'few', 'other'] : ['one', 'other'];
        out.roundingIncrement = 1;
        out.roundingMode = s.nf.roundingMode;
        out.roundingPriority = s.nf.roundingPriority;
        out.trailingZeroDisplay = s.nf.trailingZeroDisplay;
        return out;
      },
    });
    defineMethods(PluralRules, localesOf());
    defineTag(PluralRules.prototype, 'Intl.PluralRules');

    // ---- Dates and times (en-US's patterns: CLDR's gregorian calendar for en).
    const MONTHS = ['January', 'February', 'March', 'April', 'May', 'June', 'July', 'August', 'September', 'October', 'November', 'December'];
    const WEEKDAYS = ['Sunday', 'Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday'];
    const ERAS = { narrow: ['B', 'A'], short: ['BC', 'AD'], long: ['Before Christ', 'Anno Domini'] };
    const nameOf = (names, i, width) => width === 'long' ? names[i] : width === 'narrow' ? names[i][0] : names[i].slice(0, 3);
    // <zone-table> Generated by tools/make-zones.mjs from ICU 78.3, tz 2026a, CLDR 48.0: do not edit.
    // A zone per ';': its name, January's offset (minutes east), and when it changes July's offset and the rules
    // to July's and back (month.week.weekday/minute, week 5 the last); then its names, in base 36 in ZONE_NAMES (0
    // the one computed from the offset): long, short (January's,July's when they differ), shortGeneric, longGeneric.
    const ZONES = 'Africa/Abidjan 0 1 2 2 1;Africa/Accra 0 1 2 2 1;Africa/Addis_Ababa 180 3 0 4 3;Africa/Algiers 60 5 0 6 5;Africa/Asmera 180 3 0 7 3;Africa/Bamako 0 1 2 2 1;Africa/Bangui 60 8 0 9 8;Africa/Banjul 0 1 2 2 1;Africa/Bissau 0 1 2 2 1;Africa/Blantyre 120 a 0 b a;Africa/Brazzaville 60 8 0 c 8;Africa/Bujumbura 120 a 0 d a;Africa/Cairo 120 180 4.5.5/0 10.5.4/1440 e,f 0 g h;Africa/Casablanca 60 0 0 i i;Africa/Ceuta 60 120 3.5.0/120 10.5.0/180 5,j 0 k l;Africa/Conakry 0 1 2 2 1;Africa/Dakar 0 1 2 2 1;Africa/Dar_es_Salaam 180 3 0 m 3;Africa/Djibouti 180 3 0 n 3;Africa/Douala 60 8 0 o 8;Africa/El_Aaiun 60 0 0 p p;Africa/Freetown 0 1 2 2 1;Africa/Gaborone 120 a 0 q a;Africa/Harare 120 a 0 r a;Africa/Johannesburg 120 s 0 t s;Africa/Juba 120 a 0 u a;Africa/Kampala 180 3 0 v 3;Africa/Khartoum 120 a 0 w a;Africa/Kigali 120 a 0 x a;Africa/Kinshasa 60 8 0 y 8;Africa/Lagos 60 8 0 z 8;Africa/Libreville 60 8 0 10 8;Africa/Lome 0 1 2 2 1;Africa/Luanda 60 8 0 11 8;Africa/Lubumbashi 120 a 0 12 a;Africa/Lusaka 120 a 0 13 a;Africa/Malabo 60 8 0 14 8;Africa/Maputo 120 a 0 15 a;Africa/Maseru 120 s 0 16 s;Africa/Mbabane 120 s 0 17 s;Africa/Mogadishu 180 3 0 18 3;Africa/Monrovia 0 1 2 2 1;Africa/Nairobi 180 3 0 19 3;Africa/Ndjamena 60 8 0 1a 8;Africa/Niamey 60 8 0 1b 8;Africa/Nouakchott 0 1 2 2 1;Africa/Ouagadougou 0 1 2 2 1;Africa/Porto-Novo 60 8 0 1c 8;Africa/Sao_Tome 0 1 2 2 1;Africa/Tripoli 120 e 0 1d e;Africa/Tunis 60 5 0 1e 5;Africa/Windhoek 120 a 0 1f a;America/Adak -600 -540 3.2.0/120 11.1.0/120 1g,1h 1i,1j 1k 1l;America/Anchorage -540 -480 3.2.0/120 11.1.0/120 1m,1n 1o,1p 1q 1r;America/Anguilla -240 1s 1t 1t 1s;America/Antigua -240 1s 1t 1t 1s;America/Araguaina -180 1u 0 1v 1u;America/Argentina/La_Rioja -180 1w 0 1x 1w;America/Argentina/Rio_Gallegos -180 1w 0 1y 1w;America/Argentina/Salta -180 1w 0 1z 1w;America/Argentina/San_Juan -180 1w 0 20 1w;America/Argentina/San_Luis -180 1w 0 21 1w;America/Argentina/Tucuman -180 1w 0 22 1w;America/Argentina/Ushuaia -180 1w 0 23 1w;America/Aruba -240 1s 1t 1t 1s;America/Asuncion -180 24 0 25 24;America/Bahia -180 1u 0 26 1u;America/Bahia_Banderas -360 27 28 28 27;America/Barbados -240 1s 1t 1t 1s;America/Belem -180 1u 0 29 1u;America/Belize -360 27 28 28 27;America/Blanc-Sablon -240 1s 1t 1t 1s;America/Boa_Vista -240 2a 0 2b 2a;America/Bogota -300 2c 0 2d 2c;America/Boise -420 -360 3.2.0/120 11.1.0/120 2e,2f 2g,2h 2i 2j;America/Buenos_Aires -180 1w 0 2k 1w;America/Cambridge_Bay -420 -360 3.2.0/120 11.1.0/120 2e,2f 2g,2h 2i 2j;America/Campo_Grande -240 2a 0 2l 2a;America/Cancun -300 2m 2n 2n 2m;America/Caracas -240 2o 0 2o 2o;America/Catamarca -180 1w 0 2p 1w;America/Cayenne -180 2q 0 2q 2q;America/Cayman -300 2m 2n 2n 2m;America/Chicago -360 -300 3.2.0/120 11.1.0/120 27,2r 28,2s 2t 2u;America/Chihuahua -360 27 28 28 27;America/Ciudad_Juarez -420 -360 3.2.0/120 11.1.0/120 2e,2f 2g,2h 2i 2j;America/Coral_Harbour -300 2m 2n 2n 2m;America/Cordoba -180 1w 0 2v 1w;America/Costa_Rica -360 27 28 28 27;America/Coyhaique -180 0 0 2w 2w;America/Creston -420 2e 2g 2g 2e;America/Cuiaba -240 2a 0 2x 2a;America/Curacao -240 1s 1t 1t 1s;America/Danmarkshavn 0 1 2 2 1;America/Dawson -420 2y 0 2z 2y;America/Dawson_Creek -420 2e 2g 2g 2e;America/Denver -420 -360 3.2.0/120 11.1.0/120 2e,2f 2g,2h 2i 2j;America/Detroit -300 -240 3.2.0/120 11.1.0/120 2m,30 2n,31 32 33;America/Dominica -240 1s 1t 1t 1s;America/Edmonton -420 -360 3.2.0/120 11.1.0/120 2e,2f 2g,2h 2i 2j;America/Eirunepe -300 34 0 35 34;America/El_Salvador -360 27 28 28 27;America/Fort_Nelson -420 2e 2g 2g 2e;America/Fortaleza -180 1u 0 36 1u;America/Glace_Bay -240 -180 3.2.0/120 11.1.0/120 1s,37 1t,38 39 3a;America/Godthab -120 -60 3.5.0/-60 10.5.0/0 3b,3c 0 3d 3e;America/Goose_Bay -240 -180 3.2.0/120 11.1.0/120 1s,37 1t,38 39 3a;America/Grand_Turk -300 -240 3.2.0/120 11.1.0/120 2m,30 2n,31 32 33;America/Grenada -240 1s 1t 1t 1s;America/Guadeloupe -240 1s 1t 1t 1s;America/Guatemala -360 27 28 28 27;America/Guayaquil -300 3f 0 3f 3f;America/Guyana -240 3g 0 3g 3g;America/Halifax -240 -180 3.2.0/120 11.1.0/120 1s,37 1t,38 39 3a;America/Havana -300 -240 3.2.0/0 11.1.0/60 3h,3i 0 3j 3j;America/Hermosillo -420 3k 0 3l 3k;America/Indiana/Knox -360 -300 3.2.0/120 11.1.0/120 27,2r 28,2s 2t 2u;America/Indiana/Marengo -300 -240 3.2.0/120 11.1.0/120 2m,30 2n,31 32 33;America/Indiana/Petersburg -300 -240 3.2.0/120 11.1.0/120 2m,30 2n,31 32 33;America/Indiana/Tell_City -360 -300 3.2.0/120 11.1.0/120 27,2r 28,2s 2t 2u;America/Indiana/Vevay -300 -240 3.2.0/120 11.1.0/120 2m,30 2n,31 32 33;America/Indiana/Vincennes -300 -240 3.2.0/120 11.1.0/120 2m,30 2n,31 32 33;America/Indiana/Winamac -300 -240 3.2.0/120 11.1.0/120 2m,30 2n,31 32 33;America/Indianapolis -300 -240 3.2.0/120 11.1.0/120 2m,30 2n,31 32 33;America/Inuvik -420 -360 3.2.0/120 11.1.0/120 2e,2f 2g,2h 2i 2j;America/Iqaluit -300 -240 3.2.0/120 11.1.0/120 2m,30 2n,31 32 33;America/Jamaica -300 2m 2n 2n 2m;America/Jujuy -180 1w 0 3m 1w;America/Juneau -540 -480 3.2.0/120 11.1.0/120 1m,1n 1o,1p 1q 1r;America/Kentucky/Monticello -300 -240 3.2.0/120 11.1.0/120 2m,30 2n,31 32 33;America/Kralendijk -240 1s 1t 1t 1s;America/La_Paz -240 3n 0 3n 3n;America/Lima -300 3o 0 3p 3o;America/Los_Angeles -480 -420 3.2.0/120 11.1.0/120 3q,3r 3s,3t 3u 3v;America/Louisville -300 -240 3.2.0/120 11.1.0/120 2m,30 2n,31 32 33;America/Lower_Princes -240 1s 1t 1t 1s;America/Maceio -180 1u 0 3w 1u;America/Managua -360 27 28 28 27;America/Manaus -240 2a 0 3x 2a;America/Marigot -240 1s 1t 1t 1s;America/Martinique -240 1s 1t 1t 1s;America/Matamoros -360 -300 3.2.0/120 11.1.0/120 27,2r 28,2s 2t 2u;America/Mazatlan -420 3k 0 3y 3k;America/Mendoza -180 1w 0 3z 1w;America/Menominee -360 -300 3.2.0/120 11.1.0/120 27,2r 28,2s 2t 2u;America/Merida -360 27 28 28 27;America/Metlakatla -540 -480 3.2.0/120 11.1.0/120 1m,1n 1o,1p 1q 1r;America/Mexico_City -360 27 28 28 27;America/Miquelon -180 -120 3.2.0/120 11.1.0/120 40,41 0 42 42;America/Moncton -240 -180 3.2.0/120 11.1.0/120 1s,37 1t,38 39 3a;America/Monterrey -360 27 28 28 27;America/Montevideo -180 43 0 44 43;America/Montserrat -240 1s 1t 1t 1s;America/Nassau -300 -240 3.2.0/120 11.1.0/120 2m,30 2n,31 32 33;America/New_York -300 -240 3.2.0/120 11.1.0/120 2m,30 2n,31 32 33;America/Nome -540 -480 3.2.0/120 11.1.0/120 1m,1n 1o,1p 1q 1r;America/Noronha -120 45 0 46 45;America/North_Dakota/Beulah -360 -300 3.2.0/120 11.1.0/120 27,2r 28,2s 2t 2u;America/North_Dakota/Center -360 -300 3.2.0/120 11.1.0/120 27,2r 28,2s 2t 2u;America/North_Dakota/New_Salem -360 -300 3.2.0/120 11.1.0/120 27,2r 28,2s 2t 2u;America/Ojinaga -360 -300 3.2.0/120 11.1.0/120 27,2r 28,2s 2t 2u;America/Panama -300 2m 2n 2n 2m;America/Paramaribo -180 47 0 47 47;America/Phoenix -420 2e 2g 2g 2e;America/Port-au-Prince -300 -240 3.2.0/120 11.1.0/120 2m,30 2n,31 32 33;America/Port_of_Spain -240 1s 1t 1t 1s;America/Porto_Velho -240 2a 0 48 2a;America/Puerto_Rico -240 1s 1t 1t 1s;America/Punta_Arenas -180 0 0 49 49;America/Rankin_Inlet -360 -300 3.2.0/120 11.1.0/120 27,2r 28,2s 2t 2u;America/Recife -180 1u 0 4a 1u;America/Regina -360 27 28 28 27;America/Resolute -360 -300 3.2.0/120 11.1.0/120 27,2r 28,2s 2t 2u;America/Rio_Branco -300 34 0 4b 34;America/Santarem -180 1u 0 4c 1u;America/Santiago -180 -240 4.1.6/1440 9.1.6/1440 4d,4e 0 4f 4f;America/Santo_Domingo -240 1s 1t 1t 1s;America/Sao_Paulo -180 1u 0 4g 1u;America/Scoresbysund -120 3b,3c 0 4h 3e;America/Sitka -540 -480 3.2.0/120 11.1.0/120 1m,1n 1o,1p 1q 1r;America/St_Barthelemy -240 1s 1t 1t 1s;America/St_Johns -210 -150 3.2.0/120 11.1.0/120 4i,4j 0 4k 4l;America/St_Kitts -240 1s 1t 1t 1s;America/St_Lucia -240 1s 1t 1t 1s;America/St_Thomas -240 1s 1t 1t 1s;America/St_Vincent -240 1s 1t 1t 1s;America/Swift_Current -360 27 28 28 27;America/Tegucigalpa -360 27 28 28 27;America/Thule -240 -180 3.2.0/120 11.1.0/120 1s,37 1t,38 39 3a;America/Tijuana -480 -420 3.2.0/120 11.1.0/120 3q,3r 3s,3t 3u 3v;America/Toronto -300 -240 3.2.0/120 11.1.0/120 2m,30 2n,31 32 33;America/Tortola -240 1s 1t 1t 1s;America/Vancouver -480 -420 3.2.0/120 11.1.0/120 3q,3r 3s,3t 3u 3v;America/Whitehorse -420 2y 0 4m 2y;America/Winnipeg -360 -300 3.2.0/120 11.1.0/120 27,2r 28,2s 2t 2u;America/Yakutat -540 -480 3.2.0/120 11.1.0/120 1m,1n 1o,1p 1q 1r;Antarctica/Casey 480 4n 0 4o 4n;Antarctica/Davis 420 4p 0 4p 4p;Antarctica/DumontDUrville 600 4q 0 4r 4q;Antarctica/Macquarie 660 600 4.1.0/180 10.1.0/120 4s,4t 0 4u 4v;Antarctica/Mawson 300 4w 0 4x 4w;Antarctica/McMurdo 780 720 4.1.0/180 9.5.0/120 4y,4z 0 50 51;Antarctica/Palmer -180 0 0 52 52;Antarctica/Rothera -180 53 0 54 53;Antarctica/Syowa 180 55 0 56 55;Antarctica/Troll 0 120 3.5.0/60 10.5.0/180 1,0 2,0 57 57;Antarctica/Vostok 300 58 0 59 58;Arctic/Longyearbyen 60 120 3.5.0/120 10.5.0/180 5,j 0 5a l;Asia/Aden 180 5b 0 5c 5b;Asia/Almaty 300 5d 0 5e 5d;Asia/Amman 180 0 0 5f 5f;Asia/Anadyr 720 5g 0 5h 5g;Asia/Aqtau 300 5d 0 5i 5d;Asia/Aqtobe 300 5d 0 5j 5d;Asia/Ashgabat 300 5k 0 5l 5k;Asia/Atyrau 300 5d 0 5m 5d;Asia/Baghdad 180 5b 0 5n 5b;Asia/Bahrain 180 5b 0 5o 5b;Asia/Baku 240 5p 0 5q 5p;Asia/Bangkok 420 5r 0 5s 5r;Asia/Barnaul 420 5t 0 5u 5t;Asia/Beirut 120 180 3.5.0/0 10.5.0/0 e,f 0 5v h;Asia/Bishkek 360 5w 0 5w 5w;Asia/Brunei 480 5x 0 5x 5x;Asia/Calcutta 330 5y 0 5z 5y;Asia/Chita 540 60 0 61 60;Asia/Colombo 330 5y 0 62 5y;Asia/Damascus 180 0 0 63 63;Asia/Dhaka 360 64 0 65 64;Asia/Dili 540 66 0 66 66;Asia/Dubai 240 67 0 68 67;Asia/Dushanbe 300 69 0 69 69;Asia/Famagusta 120 180 3.5.0/180 10.5.0/240 e,f 0 6a h;Asia/Gaza 120 e,f 0 6b h;Asia/Hebron 120 e,f 0 6c h;Asia/Hong_Kong 480 6d 0 6e 6d;Asia/Hovd 420 6f 0 6g 6f;Asia/Irkutsk 480 6h 0 6i 6h;Asia/Jakarta 420 6j 0 6k 6j;Asia/Jayapura 540 6l 0 6m 6l;Asia/Jerusalem 120 180 3.4.4/1560 10.5.0/120 6n,6o 0 6p 6p;Asia/Kabul 270 6q 0 6q 6q;Asia/Kamchatka 720 5g 0 6r 5g;Asia/Karachi 300 6s 0 6t 6s;Asia/Katmandu 345 6u 0 6u 6u;Asia/Khandyga 540 60 0 6v 60;Asia/Krasnoyarsk 420 5t 0 6w 5t;Asia/Kuala_Lumpur 480 6x 0 6x 6x;Asia/Kuching 480 6x 0 6y 6x;Asia/Kuwait 180 5b 0 6z 5b;Asia/Macau 480 70 0 71 70;Asia/Magadan 660 72 0 73 72;Asia/Makassar 480 74 0 75 74;Asia/Manila 480 76 0 77 76;Asia/Muscat 240 67 0 78 67;Asia/Nicosia 120 180 3.5.0/180 10.5.0/240 e,f 0 79 h;Asia/Novokuznetsk 420 5t 0 7a 5t;Asia/Novosibirsk 420 5t 0 7b 5t;Asia/Omsk 360 7c 0 7d 7c;Asia/Oral 300 5d 0 7e 5d;Asia/Phnom_Penh 420 5r 0 7f 5r;Asia/Pontianak 420 6j 0 7g 6j;Asia/Pyongyang 540 7h 0 7i 7h;Asia/Qatar 180 5b 0 7j 5b;Asia/Qostanay 300 5d 0 7k 5d;Asia/Qyzylorda 300 5d 0 7l 5d;Asia/Rangoon 390 7m 0 7n 7m;Asia/Riyadh 180 5b 0 7o 5b;Asia/Saigon 420 5r 0 7p 5r;Asia/Sakhalin 660 72 0 7q 72;Asia/Samarkand 300 7r 0 7s 7r;Asia/Seoul 540 7h 0 7t 7h;Asia/Shanghai 480 70 0 7u 70;Asia/Singapore 480 7v 0 7w 7v;Asia/Srednekolymsk 660 72 0 7x 72;Asia/Taipei 480 7y 0 7z 7y;Asia/Tashkent 300 7r 0 80 7r;Asia/Tbilisi 240 81 0 82 81;Asia/Tehran 210 83 0 84 83;Asia/Thimphu 360 85 0 85 85;Asia/Tokyo 540 86 0 87 86;Asia/Tomsk 420 5t 0 88 5t;Asia/Ulaanbaatar 480 89 0 8a 89;Asia/Urumqi 360 0 0 8b 8b;Asia/Ust-Nera 600 8c 0 8d 8c;Asia/Vientiane 420 5r 0 8e 5r;Asia/Vladivostok 600 8c 0 8f 8c;Asia/Yakutsk 540 60 0 8g 60;Asia/Yekaterinburg 300 8h 0 8i 8h;Asia/Yerevan 240 8j 0 8k 8j;Atlantic/Azores -60 0 3.5.0/0 10.5.0/60 8l,8m 0 8n 8n;Atlantic/Bermuda -240 -180 3.2.0/120 11.1.0/120 1s,37 1t,38 39 3a;Atlantic/Canary 0 60 3.5.0/60 10.5.0/120 8o,8p 0 8q 8r;Atlantic/Cape_Verde -60 8s 0 8t 8s;Atlantic/Faeroe 0 60 3.5.0/60 10.5.0/120 8o,8p 0 8u 8r;Atlantic/Madeira 0 60 3.5.0/60 10.5.0/120 8o,8p 0 8v 8r;Atlantic/Reykjavik 0 1 2 2 1;Atlantic/South_Georgia -120 8w 0 8x 8w;Atlantic/St_Helena 0 1 2 2 1;Atlantic/Stanley -180 8y 0 8z 8y;Australia/Adelaide 630 570 4.1.0/180 10.1.0/120 90,91 0 92 93;Australia/Brisbane 600 4t 0 94 4t;Australia/Broken_Hill 630 570 4.1.0/180 10.1.0/120 90,91 0 95 93;Australia/Darwin 570 91 0 96 91;Australia/Eucla 525 97 0 98 97;Australia/Hobart 660 600 4.1.0/180 10.1.0/120 4s,4t 0 99 4v;Australia/Lindeman 600 4t 0 9a 4t;Australia/Lord_Howe 660 630 4.1.0/120 10.1.0/120 9b,9c 0 9d 9e;Australia/Melbourne 660 600 4.1.0/180 10.1.0/120 4s,4t 0 9f 4v;Australia/Perth 480 4n 0 9g 4n;Australia/Sydney 660 600 4.1.0/180 10.1.0/120 4s,4t 0 9h 4v;Europe/Amsterdam 60 120 3.5.0/120 10.5.0/180 5,j 0 9i l;Europe/Andorra 60 120 3.5.0/120 10.5.0/180 5,j 0 9j l;Europe/Astrakhan 240 9k 0 9l 9k;Europe/Athens 120 180 3.5.0/180 10.5.0/240 e,f 0 9m h;Europe/Belgrade 60 120 3.5.0/120 10.5.0/180 5,j 0 9n l;Europe/Berlin 60 120 3.5.0/120 10.5.0/180 5,j 0 9o l;Europe/Bratislava 60 120 3.5.0/120 10.5.0/180 5,j 0 9p l;Europe/Brussels 60 120 3.5.0/120 10.5.0/180 5,j 0 9q l;Europe/Bucharest 120 180 3.5.0/180 10.5.0/240 e,f 0 9r h;Europe/Budapest 60 120 3.5.0/120 10.5.0/180 5,j 0 9s l;Europe/Busingen 60 120 3.5.0/120 10.5.0/180 5,j 0 9t l;Europe/Chisinau 120 180 3.5.0/180 10.5.0/240 e,f 0 9u h;Europe/Copenhagen 60 120 3.5.0/120 10.5.0/180 5,j 0 9v l;Europe/Dublin 0 60 3.5.0/60 10.5.0/120 1,9w 2,0 9x 9x;Europe/Gibraltar 60 120 3.5.0/120 10.5.0/180 5,j 0 9y l;Europe/Guernsey 0 60 3.5.0/60 10.5.0/120 1,0 2,0 9z 9z;Europe/Helsinki 120 180 3.5.0/180 10.5.0/240 e,f 0 a0 h;Europe/Isle_of_Man 0 60 3.5.0/60 10.5.0/120 1,0 2,0 a1 a1;Europe/Istanbul 180 a2 0 a3 a2;Europe/Jersey 0 60 3.5.0/60 10.5.0/120 1,0 2,0 a4 a4;Europe/Kaliningrad 120 e 0 a5 e;Europe/Kiev 120 180 3.5.0/180 10.5.0/240 e,f 0 a6 h;Europe/Kirov 180 a7 0 a8 a7;Europe/Lisbon 0 60 3.5.0/60 10.5.0/120 8o,8p 0 a9 8r;Europe/Ljubljana 60 120 3.5.0/120 10.5.0/180 5,j 0 aa l;Europe/London 0 60 3.5.0/60 10.5.0/120 1,ab 2,0 ac ac;Europe/Luxembourg 60 120 3.5.0/120 10.5.0/180 5,j 0 ad l;Europe/Madrid 60 120 3.5.0/120 10.5.0/180 5,j 0 ae l;Europe/Malta 60 120 3.5.0/120 10.5.0/180 5,j 0 af l;Europe/Mariehamn 120 180 3.5.0/180 10.5.0/240 e,f 0 ag h;Europe/Minsk 180 a7 0 ah a7;Europe/Monaco 60 120 3.5.0/120 10.5.0/180 5,j 0 ai l;Europe/Moscow 180 a7 0 aj a7;Europe/Oslo 60 120 3.5.0/120 10.5.0/180 5,j 0 ak l;Europe/Paris 60 120 3.5.0/120 10.5.0/180 5,j 0 al l;Europe/Podgorica 60 120 3.5.0/120 10.5.0/180 5,j 0 am l;Europe/Prague 60 120 3.5.0/120 10.5.0/180 5,j 0 an l;Europe/Riga 120 180 3.5.0/180 10.5.0/240 e,f 0 ao h;Europe/Rome 60 120 3.5.0/120 10.5.0/180 5,j 0 ap l;Europe/Samara 240 9k 0 aq 9k;Europe/San_Marino 60 120 3.5.0/120 10.5.0/180 5,j 0 ar l;Europe/Sarajevo 60 120 3.5.0/120 10.5.0/180 5,j 0 as l;Europe/Saratov 240 9k 0 at 9k;Europe/Simferopol 180 a7 0 au a7;Europe/Skopje 60 120 3.5.0/120 10.5.0/180 5,j 0 av l;Europe/Sofia 120 180 3.5.0/180 10.5.0/240 e,f 0 aw h;Europe/Stockholm 60 120 3.5.0/120 10.5.0/180 5,j 0 ax l;Europe/Tallinn 120 180 3.5.0/180 10.5.0/240 e,f 0 ay h;Europe/Tirane 60 120 3.5.0/120 10.5.0/180 5,j 0 az l;Europe/Ulyanovsk 240 9k 0 b0 9k;Europe/Vaduz 60 120 3.5.0/120 10.5.0/180 5,j 0 b1 l;Europe/Vatican 60 120 3.5.0/120 10.5.0/180 5,j 0 b2 l;Europe/Vienna 60 120 3.5.0/120 10.5.0/180 5,j 0 b3 l;Europe/Vilnius 120 180 3.5.0/180 10.5.0/240 e,f 0 b4 h;Europe/Volgograd 180 a7 0 b5 a7;Europe/Warsaw 60 120 3.5.0/120 10.5.0/180 5,j 0 b6 l;Europe/Zagreb 60 120 3.5.0/120 10.5.0/180 5,j 0 b7 l;Europe/Zurich 60 120 3.5.0/120 10.5.0/180 5,j 0 b8 l;Indian/Antananarivo 180 3 0 b9 3;Indian/Chagos 360 ba 0 bb ba;Indian/Christmas 420 bc 0 bc bc;Indian/Cocos 390 bd 0 be bd;Indian/Comoro 180 3 0 bf 3;Indian/Kerguelen 300 bg 0 bh bg;Indian/Mahe 240 bi 0 bi bi;Indian/Maldives 300 bj 0 bj bj;Indian/Mauritius 240 bk 0 bl bk;Indian/Mayotte 180 3 0 bm 3;Indian/Reunion 240 bn 0 bn bn;Pacific/Apia 780 bo 0 bp bo;Pacific/Auckland 780 720 4.1.0/180 9.5.0/120 4y,4z 0 51 51;Pacific/Bougainville 660 0 0 bq bq;Pacific/Chatham 825 765 4.1.0/225 9.5.0/165 br,bs 0 bt bu;Pacific/Easter -300 -360 4.1.6/1320 9.1.6/1320 bv,bw 0 bx bx;Pacific/Efate 660 by 0 bz by;Pacific/Enderbury 780 c0 0 c1 c0;Pacific/Fakaofo 780 c2 0 c2 c2;Pacific/Fiji 720 c3 0 c4 c3;Pacific/Funafuti 720 c5 0 c5 c5;Pacific/Galapagos -360 c6 0 c7 c6;Pacific/Gambier -540 c8 0 c8 c8;Pacific/Guadalcanal 660 c9 0 c9 c9;Pacific/Guam 600 ca 0 cb ca;Pacific/Honolulu -600 1g cc cc 1g;Pacific/Kiritimati 840 cd 0 ce cd;Pacific/Kosrae 660 cf 0 cf cf;Pacific/Kwajalein 720 cg 0 ch cg;Pacific/Majuro 720 cg 0 cg cg;Pacific/Marquesas -570 ci 0 cj ci;Pacific/Midway -660 ck 0 cl ck;Pacific/Nauru 720 cm 0 cm cm;Pacific/Niue -660 cn 0 cn cn;Pacific/Norfolk 720 660 4.1.0/180 10.1.0/120 co,cp 0 cq cq;Pacific/Noumea 660 cr 0 cs cr;Pacific/Pago_Pago -660 ck 0 ct ck;Pacific/Palau 540 cu 0 cu cu;Pacific/Pitcairn -480 cv 0 cw cv;Pacific/Ponape 660 cx 0 cx cx;Pacific/Port_Moresby 600 cy 0 cz cy;Pacific/Rarotonga -600 d0 0 d1 d0;Pacific/Saipan 600 ca 0 d2 ca;Pacific/Tahiti -600 d3 0 d3 d3;Pacific/Tarawa 720 d4 0 d5 d4;Pacific/Tongatapu 780 d6 0 d7 d6;Pacific/Truk 600 d8 0 d8 d8;Pacific/Wake 720 d9 0 d9 d9;Pacific/Wallis 720 da 0 da da';
    const ZONE_NAMES = ["","Greenwich Mean Time","GMT","East Africa Time","Ethiopia Time","Central European Standard Time","Algeria Time","Eritrea Time","West Africa Time","Central African Republic Time","Central Africa Time","Malawi Time","Congo - Brazzaville Time","Burundi Time","Eastern European Standard Time","Eastern European Summer Time","Egypt Time","Eastern European Time","Morocco Time","Central European Summer Time","Ceuta Time","Central European Time","Tanzania Time","Djibouti Time","Cameroon Time","Western Sahara Time","Botswana Time","Zimbabwe Time","South Africa Standard Time","South Africa Time","South Sudan Time","Uganda Time","Sudan Time","Rwanda Time","Kinshasa Time","Nigeria Time","Gabon Time","Angola Time","Lubumbashi Time","Zambia Time","Equatorial Guinea Time","Mozambique Time","Lesotho Time","Eswatini Time","Somalia Time","Kenya Time","Chad Time","Niger Time","Benin Time","Libya Time","Tunisia Time","Namibia Time","Hawaii-Aleutian Standard Time","Hawaii-Aleutian Daylight Time","HAST","HADT","HAT","Hawaii-Aleutian Time","Alaska Standard Time","Alaska Daylight Time","AKST","AKDT","AKT","Alaska Time","Atlantic Standard Time","AST","Brasilia Standard Time","Araguaína Time","Argentina Standard Time","La Rioja Time","Río Gallegos Time","Salta Time","San Juan Time","San Luis Time","Tucumán Time","Ushuaia Time","Paraguay Standard Time","Paraguay Time","Bahia Time","Central Standard Time","CST","Belém Time","Amazon Standard Time","Boa Vista Time","Colombia Standard Time","Colombia Time","Mountain Standard Time","Mountain Daylight Time","MST","MDT","MT","Mountain Time","Buenos Aires Time","Campo Grande Time","Eastern Standard Time","EST","Venezuela Time","Catamarca Time","French Guiana Time","Central Daylight Time","CDT","CT","Central Time","Córdoba Time","Coyhaique Time","Cuiabá Time","Yukon Time","Dawson Time","Eastern Daylight Time","EDT","ET","Eastern Time","Acre Standard Time","Eirunepé Time","Fortaleza Time","Atlantic Daylight Time","ADT","AT","Atlantic Time","Greenland Standard Time","Greenland Summer Time","Nuuk Time","Greenland Time","Ecuador Time","Guyana Time","Cuba Standard Time","Cuba Daylight Time","Cuba Time","Mexican Pacific Standard Time","Hermosillo Time","Jujuy Time","Bolivia Time","Peru Standard Time","Peru Time","Pacific Standard Time","Pacific Daylight Time","PST","PDT","PT","Pacific Time","Maceió Time","Manaus Time","Mazatlán Time","Mendoza Time","St. Pierre & Miquelon Standard Time","St. Pierre & Miquelon Daylight Time","St. Pierre & Miquelon Time","Uruguay Standard Time","Uruguay Time","Fernando de Noronha Standard Time","Fernando de Noronha Time","Suriname Time","Porto Velho Time","Punta Arenas Time","Recife Time","Rio Branco Time","Santarém Time","Chile Summer Time","Chile Standard Time","Chile Time","São Paulo Time","Ittoqqortoormiit Time","Newfoundland Standard Time","Newfoundland Daylight Time","St. John’s Time","Newfoundland Time","Whitehorse Time","Australian Western Standard Time","Casey Station Time","Davis Time","Dumont d’Urville Time","Dumont d’Urville Station Time","Australian Eastern Daylight Time","Australian Eastern Standard Time","Macquarie Island Time","Australian Eastern Time","Mawson Time","Mawson Station Time","New Zealand Daylight Time","New Zealand Standard Time","McMurdo Station Time","New Zealand Time","Palmer Land Time","Rothera Time","Rothera Station Time","Syowa Time","Showa Station Time","Troll Station Time","Vostok Time","Vostok Station Time","Svalbard & Jan Mayen Time","Arabian Standard Time","Yemen Time","Kazakhstan Time","Almaty Time","Jordan Time","Kamchatka Standard Time","Anadyr Time","Aktau Time","Aqtobe Time","Turkmenistan Standard Time","Turkmenistan Time","Atyrau Time","Iraq Time","Bahrain Time","Azerbaijan Standard Time","Azerbaijan Time","Indochina Time","Thailand Time","Krasnoyarsk Standard Time","Barnaul Time","Lebanon Time","Kyrgyzstan Time","Brunei Time","India Standard Time","India Time","Yakutsk Standard Time","Chita Time","Sri Lanka Time","Syria Time","Bangladesh Standard Time","Bangladesh Time","Timor-Leste Time","Gulf Standard Time","United Arab Emirates Time","Tajikistan Time","Famagusta Time","Gaza Time","Hebron Time","Hong Kong Standard Time","Hong Kong SAR China Time","Khovd Standard Time","Khovd Time","Irkutsk Standard Time","Irkutsk Time","Western Indonesia Time","Jakarta Time","Eastern Indonesia Time","Jayapura Time","Israel Standard Time","Israel Daylight Time","Israel Time","Afghanistan Time","Kamchatka Time","Pakistan Standard Time","Pakistan Time","Nepal Time","Khandyga Time","Krasnoyarsk Time","Malaysia Time","Kuching Time","Kuwait Time","China Standard Time","Macao SAR China Time","Magadan Standard Time","Magadan Time","Central Indonesia Time","Makassar Time","Philippine Standard Time","Philippines Time","Oman Time","Nicosia Time","Novokuznetsk Time","Novosibirsk Time","Omsk Standard Time","Omsk Time","Oral Time","Cambodia Time","Pontianak Time","Korean Standard Time","North Korea Time","Qatar Time","Kostanay Time","Kyzylorda Time","Myanmar Time","Myanmar (Burma) Time","Saudi Arabia Time","Vietnam Time","Sakhalin Time","Uzbekistan Standard Time","Samarkand Time","South Korea Time","China Time","Singapore Standard Time","Singapore Time","Srednekolymsk Time","Taiwan Standard Time","Taiwan Time","Uzbekistan Time","Georgia Standard Time","Georgia Time","Iran Standard Time","Iran Time","Bhutan Time","Japan Standard Time","Japan Time","Tomsk Time","Ulaanbaatar Standard Time","Ulaanbaatar Time","Ürümqi Time","Vladivostok Standard Time","Ust-Nera Time","Laos Time","Vladivostok Time","Yakutsk Time","Yekaterinburg Standard Time","Yekaterinburg Time","Armenia Standard Time","Armenia Time","Azores Standard Time","Azores Summer Time","Azores Time","Western European Standard Time","Western European Summer Time","Canaries Time","Western European Time","Cape Verde Standard Time","Cape Verde Time","Faroe Islands Time","Madeira Time","South Georgia Time","South Georgia & South Sandwich Islands Time","Falkland Islands Standard Time","Falkland Islands Time","Australian Central Daylight Time","Australian Central Standard Time","Adelaide Time","Australian Central Time","Brisbane Time","Broken Hill Time","Darwin Time","Australian Central Western Standard Time","Eucla Time","Hobart Time","Lindeman Time","Lord Howe Daylight Time","Lord Howe Standard Time","Lord Howe Island Time","Lord Howe Time","Melbourne Time","Perth Time","Sydney Time","Netherlands Time","Andorra Time","Samara Standard Time","Astrakhan Time","Greece Time","Serbia Time","Germany Time","Slovakia Time","Belgium Time","Romania Time","Hungary Time","Büsingen Time","Moldova Time","Denmark Time","Irish Standard Time","Ireland Time","Gibraltar Time","Guernsey Time","Finland Time","Isle of Man Time","Türkiye Standard Time","Türkiye Time","Jersey Time","Kaliningrad Time","Ukraine Time","Moscow Standard Time","Kirov Time","Portugal Time","Slovenia Time","British Summer Time","United Kingdom Time","Luxembourg Time","Spain Time","Malta Time","Åland Islands Time","Belarus Time","Monaco Time","Moscow Time","Norway Time","France Time","Montenegro Time","Czechia Time","Latvia Time","Italy Time","Samara Time","San Marino Time","Bosnia & Herzegovina Time","Saratov Time","Simferopol Time","North Macedonia Time","Bulgaria Time","Sweden Time","Estonia Time","Albania Time","Ulyanovsk Time","Liechtenstein Time","Vatican City Time","Austria Time","Lithuania Time","Volgograd Time","Poland Time","Croatia Time","Switzerland Time","Madagascar Time","Indian Ocean Time","British Indian Ocean Territory Time","Christmas Island Time","Cocos Islands Time","Cocos (Keeling) Islands Time","Comoros Time","French Southern & Antarctic Time","French Southern Territories Time","Seychelles Time","Maldives Time","Mauritius Standard Time","Mauritius Time","Mayotte Time","Réunion Time","Samoa Standard Time","Samoa Time","Bougainville Time","Chatham Daylight Time","Chatham Standard Time","Chatham Islands Time","Chatham Time","Easter Island Summer Time","Easter Island Standard Time","Easter Island Time","Vanuatu Standard Time","Vanuatu Time","Phoenix Islands Time","Canton Island Time","Tokelau Time","Fiji Standard Time","Fiji Time","Tuvalu Time","Galapagos Time","Galápagos Islands Time","Gambier Time","Solomon Islands Time","Chamorro Standard Time","Guam Time","HST","Line Islands Time","Kiritimati Time","Kosrae Time","Marshall Islands Time","Kwajalein Atoll Time","Marquesas Time","Marquesas Islands Time","American Samoa Standard Time","Midway Atoll Time","Nauru Time","Niue Time","Norfolk Island Daylight Time","Norfolk Island Standard Time","Norfolk Island Time","New Caledonia Standard Time","New Caledonia Time","American Samoa Time","Palau Time","Pitcairn Time","Pitcairn Islands Time","Pohnpei Time","Papua New Guinea Time","Port Moresby Time","Cook Islands Standard Time","Cook Islands Time","Northern Mariana Islands Time","Tahiti Time","Gilbert Islands Time","Tarawa Time","Tonga Standard Time","Tonga Time","Chuuk Time","Wake Island Time","Wallis & Futuna Time"];
    // The other names of the zones, each with its zone's place in ZONES (base 36).
    const ZONE_ALIASES = 'ACT 8f;AET 8m;AGT 23;ART c;AST 1h;Africa/Asmara 4;Africa/Timbuktu 5;America/Argentina/Buenos_Aires 23;America/Argentina/Catamarca 28;America/Argentina/ComodRivadavia 28;America/Argentina/Cordoba 2f;America/Argentina/Jujuy 3j;America/Argentina/Mendoza 3z;America/Atikokan 2e;America/Atka 1g;America/Ensenada 59;America/Fort_Wayne 3f;America/Indiana/Indianapolis 3f;America/Kentucky/Louisville 3q;America/Knox_IN 38;America/Montreal 5a;America/Nipigon 5a;America/Nuuk 2x;America/Pangnirtung 3h;America/Porto_Acre 4t;America/Rainy_River 5e;America/Rosario 2f;America/Santa_Isabel 59;America/Shiprock 2o;America/Thunder_Bay 5a;America/Virgin 54;America/Yellowknife 2r;Antarctica/South_Pole 5l;Asia/Ashkhabad 5y;Asia/Choibalsan 7u;Asia/Chongqing 7k;Asia/Chungking 7k;Asia/Dacca 6c;Asia/Harbin 7k;Asia/Ho_Chi_Minh 7g;Asia/Istanbul 95;Asia/Kashgar 7v;Asia/Kathmandu 6s;Asia/Kolkata 68;Asia/Macao 6y;Asia/Tel_Aviv 6o;Asia/Thimbu 7r;Asia/Ujung_Pandang 70;Asia/Ulan_Bator 7u;Asia/Yangon 7e;Atlantic/Faroe 86;Atlantic/Jan_Mayen 5r;Australia/ACT 8m;Australia/Canberra 8m;Australia/Currie 8h;Australia/LHI 8j;Australia/NSW 8m;Australia/North 8f;Australia/Queensland 8d;Australia/South 8c;Australia/Tasmania 8h;Australia/Victoria 8k;Australia/West 8l;Australia/Yancowinna 8e;BET 4x;BST 6c;Brazil/Acre 4t;Brazil/DeNoronha 4c;Brazil/East 4x;Brazil/West 3u;CAT 11;CET 8u;CNT 51;CST 2b;CST6CDT 2b;CTT 7k;Canada/Atlantic 35;Canada/Central 5e;Canada/Eastern 5a;Canada/Mountain 2r;Canada/Newfoundland 51;Canada/Pacific 5c;Canada/Saskatchewan 4r;Canada/Yukon 5d;Chile/Continental 4v;Chile/EasterIsland ao;Cuba 36;EAT 16;ECT 9l;EET 8q;EST 4h;EST5EDT 4a;Egypt c;Eire 90;Europe/Belfast 9c;Europe/Kyiv 98;Europe/Nicosia 73;Europe/Tiraspol 8y;Europe/Uzhgorod 98;Europe/Zaporozhye 98;GB 9c;GB-Eire 9c;HST ay;Hongkong 6j;IET 3f;IST 68;Iceland 88;Iran 7q;Israel 6o;JST 7s;Jamaica 3i;Japan 7s;Kwajalein b1;Libya 1d;MET 8u;MIT ak;MST 4j;MST7MDT 2o;Mexico/BajaNorte 59;Mexico/BajaSur 3y;Mexico/General 43;NET 81;NST al;NZ al;NZ-CHAT an;Navajo 2o;PLT 6r;PNT 4j;PRC 7k;PRT 4n;PST 3p;PST8PDT 3p;Pacific/Chuuk bj;Pacific/Johnston ay;Pacific/Kanton aq;Pacific/Pohnpei bc;Pacific/Samoa b9;Pacific/Yap bj;Poland a6;Portugal 9a;ROC 7n;ROK 7j;SST aw;Singapore 7l;Turkey 95;US/Alaska 1h;US/Aleutian 1g;US/Arizona 4j;US/Central 2b;US/East-Indiana 3f;US/Eastern 4a;US/Hawaii ay;US/Indiana-Starke 38;US/Michigan 2p;US/Mountain 2o;US/Pacific 3p;US/Samoa b9;VST 7g;W-SU 9j;WET 9a';
    // </zone-table>
    // The table's zones by their lowercase names, read when one is first asked for.
    let zoneRows = null;
    function zoneRow(name) {
      if (!zoneRows) {
        zoneRows = new Map();
        const rows = ZONES.split(';');
        for (const row of rows) zoneRows.set(row.slice(0, row.indexOf(' ')).toLowerCase(), row);
        for (const alias of ZONE_ALIASES.split(';')) {
          const at = alias.indexOf(' ');
          zoneRows.set(alias.slice(0, at).toLowerCase(), rows[Number.parseInt(alias.slice(at + 1), 36)]);
        }
      }
      const row = zoneRows.get(String(name).toLowerCase());
      if (!row) return undefined;
      const t = row.split(' ');
      const ruled = t.length > 3 && t[3].includes('/');
      const rule = (r) => r.split(/[./]/).map(Number);
      const names = t.slice(ruled ? 5 : 2).map((n) => n.split(',').map((i) => ZONE_NAMES[Number.parseInt(i, 36)]));
      return { id: t[0], a: Number(t[1]), b: ruled ? Number(t[2]) : Number(t[1]), toB: ruled ? rule(t[3]) : null, toA: ruled ? rule(t[4]) : null, names };
    }
    const MINUTE_MS = 60000, DAY_MS = 86400000;
    // The start of a day of the proleptic calendar (Date.UTC reads the years 0 to 99 as 1900 and up).
    const dayStart = (y, m, d) => { const x = new Date(0); x.setUTCFullYear(y, m, d); return x.getTime(); };
    // A rule's instant in a year: month m, week w of it (5 the last), weekday d, at local minute `at` of the offset
    // before it (tools/make-zones.mjs reads them so).
    function ruleInstant([m, w, d, at], year, before) {
      const first = new Date(dayStart(year, m - 1, 1)).getUTCDay();
      const length = new Date(dayStart(year, m, 0)).getUTCDate();
      let day = 1 + (d - first + 7) % 7 + (w - 1) * 7;
      while (day > length) day -= 7;
      return dayStart(year, m - 1, day) + (at - before) * MINUTE_MS;
    }
    // A table zone's offset at t, in milliseconds: July's between the rule to it and the rule back (in either hemisphere,
    // the first is before July and the second after), January's otherwise. Today's rules, for every year.
    function ruleOffset(row, t) {
      if (!row.toB) return row.a * MINUTE_MS;
      const year = new Date(t + row.a * MINUTE_MS).getUTCFullYear();
      return t >= ruleInstant(row.toB, year, row.a) && t < ruleInstant(row.toA, year, row.b) ? row.b * MINUTE_MS : row.a * MINUTE_MS;
    }
    // The system zone's offset at t, in milliseconds, from the engine's local time (seconds and all: a zone's local
    // mean time before its standard one, Brussels +0:17:30).
    function localOffset(t) {
      const d = new Date(t), u = new Date(0);
      u.setUTCFullYear(d.getFullYear(), d.getMonth(), d.getDate());
      u.setUTCHours(d.getHours(), d.getMinutes(), d.getSeconds(), d.getMilliseconds());
      return u.getTime() - t;
    }
    // The system's time zone: its IANA name from the engine, or one its offset names.
    const systemTimeZone = (() => {
      let name = '';
      try { name = typeof nativeTimeZone === 'function' ? String(nativeTimeZone() || '') : ''; } catch (e) { name = ''; }
      if (/^[A-Za-z][A-Za-z0-9_+-]*(\/[A-Za-z0-9_+-]+)*$/.test(name)) {
        if (['etc/utc', 'gmt', 'etc/gmt', 'uct', 'etc/uct', 'universal', 'etc/universal', 'zulu', 'etc/zulu', 'utc'].includes(name.toLowerCase())) return 'UTC';
        return zoneRow(name)?.id ?? name;
      }
      const offset = localOffset(dayStart(2026, 0, 1)) / MINUTE_MS;
      if (offset === 0) return 'UTC';
      return offset % 60 === 0 ? `Etc/GMT${offset > 0 ? '-' : '+'}${Math.abs(offset / 60)}` : 'UTC';
    })();
    // UTC's names, and Greenwich's (Etc/GMT0, Greenwich, an offset of +00:00): ICU names them apart.
    const UTC_ZONE = { name: 'UTC', offset: () => 0, row: { a: 0, b: 0, names: [['Coordinated Universal Time'], ['UTC'], [''], ['']] } };
    const GREENWICH_ROW = { a: 0, b: 0, names: [['Greenwich Mean Time'], ['GMT'], ['GMT'], ['Greenwich Mean Time']] };
    const fixedZone = (name, minutes) => ({ name, offset: () => minutes * MINUTE_MS, row: minutes === 0 ? GREENWICH_ROW : undefined });
    // A time zone option: UTC, an offset (±hh:mm), Etc/GMT±n, the system's (its offsets the engine's), or a zone of the
    // table by any of its names (its offsets today's rules); another name is none, as ICU says.
    function canonicalTimeZone(tz) {
      const name = String(tz);
      const upper = name.toUpperCase();
      if (['UTC', 'ETC/UTC', 'GMT', 'ETC/GMT', 'UCT', 'ETC/UCT', 'ETC/UNIVERSAL', 'UNIVERSAL', 'ETC/ZULU', 'ZULU', 'GMT0', 'GMT+0', 'GMT-0'].includes(upper)) {
        return UTC_ZONE;
      }
      if (['ETC/GREENWICH', 'GREENWICH', 'ETC/GMT0', 'ETC/GMT+0', 'ETC/GMT-0'].includes(upper)) return { name: 'UTC', offset: () => 0, row: GREENWICH_ROW };
      let m = /^([+-])(\d{2}):?(\d{2})$/.exec(name);
      if (m && Number(m[2]) <= 23 && Number(m[3]) <= 59) {
        const minutes = (m[1] === '-' ? -1 : 1) * (Number(m[2]) * 60 + Number(m[3]));
        return fixedZone(`${minutes ? m[1] : '+'}${m[2]}:${m[3]}`, minutes);
      }
      m = /^ETC\/GMT([+-])(\d{1,2})$/.exec(upper);
      if (m && Number(m[2]) <= 14) return fixedZone(`Etc/GMT${m[1]}${Number(m[2])}`, (m[1] === '+' ? -60 : 60) * Number(m[2]));
      if (!/^[A-Za-z][A-Za-z0-9_+-]*(\/[A-Za-z0-9_+-]+)*$/.test(name)) throw new RangeError(`Invalid time zone specified: ${name}`);
      if (name.toLowerCase() === systemTimeZone.toLowerCase()) return systemZone();
      const row = zoneRow(name);
      if (row) return { name: row.id, row, offset: (t) => ruleOffset(row, t) };
      throw new RangeError(`Invalid time zone specified: ${name}`);
    }
    const systemZone = () => systemTimeZone === 'UTC' ? UTC_ZONE : { name: systemTimeZone, row: zoneRow(systemTimeZone), offset: localOffset };
    const pad2 = (n) => String(n).padStart(2, '0');
    // The GMT form of an offset in milliseconds: GMT+1, GMT+5:30, GMT+0:17:30, GMT+0; long GMT+01:00, GMT+00:17:30.
    function gmtName(offset, long) {
      const sign = offset < 0 ? '-' : '+', total = Math.round(Math.abs(offset) / 1000);
      const h = Math.floor(total / 3600), mi = Math.floor(total / 60) % 60, sec = total % 60;
      if (long) return `GMT${sign}${pad2(h)}:${pad2(mi)}${sec ? ':' + pad2(sec) : ''}`;
      return `GMT${sign}${h}${mi || sec ? ':' + pad2(mi) : ''}${sec ? ':' + pad2(sec) : ''}`;
    }
    function zoneName(zone, t, style) {
      const offset = zone.offset(t);
      const long = style === 'longOffset' || style === 'long' || style === 'longGeneric';
      const computed = gmtName(offset, long);
      const row = zone.row;
      if (!row || !row.names.length || style === 'shortOffset' || style === 'longOffset') return computed;
      // The specific names: January's or July's, by the offset (another, a zone's older one, has none).
      const specific = (i) => {
        const n = row.names[i];
        const name = offset === row.a * MINUTE_MS ? n[0] : offset === row.b * MINUTE_MS ? n[n.length - 1] : undefined;
        return name || computed;
      };
      if (style === 'long') return specific(0);
      if (style === 'short') return specific(1);
      // A generic name, unless the zone keeps one offset for half a year around t: then its specific name, as ICU
      // names a time of a zone that had no summer time then (Brussels in 1970: Central European Standard Time).
      // (At an offset that is neither of today's, a zone's older one, ICU names its place: Belgium Time.)
      const place = row.names[2][0];
      const generic = offset !== row.a * MINUTE_MS && offset !== row.b * MINUTE_MS ? place && / Time$/.test(place) ? place : computed : row.names[style === 'shortGeneric' ? 2 : 3][0] || computed;
      if (zone.offset(t - 184 * DAY_MS) === offset && zone.offset(t + 184 * DAY_MS) === offset && row.a !== row.b) {
        const own = specific(style === 'shortGeneric' ? 1 : 0);
        if (own !== computed) return own;
      }
      return generic;
    }
    // The en patterns for the date fields asked for (CLDR's availableFormats): G era, y year, M or MMM month (numeric or
    // text), E weekday, d day; {x} a field.
    const DATE_PATTERNS = {
      y: '{y}', yM: '{M}/{y}', yMMM: '{M} {y}', yMd: '{M}/{d}/{y}', yMMMd: '{M} {d}, {y}', yMEd: '{E}, {M}/{d}/{y}', yMMMEd: '{E}, {M} {d}, {y}',
      M: '{M}', MMM: '{M}', Md: '{M}/{d}', MMMd: '{M} {d}', MEd: '{E}, {M}/{d}', MMMEd: '{E}, {M} {d}', d: '{d}', Ed: '{d} {E}', E: '{E}',
      Gy: '{y} {G}', GyM: '{M}/{y} {G}', GyMMM: '{M} {y} {G}', GyMd: '{M}/{d}/{y} {G}', GyMMMd: '{M} {d}, {y} {G}', GyMEd: '{E}, {M}/{d}/{y} {G}',
      GyMMMEd: '{E}, {M} {d}, {y} {G}', yd: '{y} (day: {d})',
    };
    function datePattern(f) {
      const textMonth = f.month && f.month !== 'numeric' && f.month !== '2-digit';
      const key = (f.era ? 'G' : '') + (f.year ? 'y' : '') + (f.month ? textMonth ? 'MMM' : 'M' : '') + (f.weekday ? 'E' : '') + (f.day ? 'd' : '');
      if (DATE_PATTERNS[key]) return DATE_PATTERNS[key];
      // No pattern of its own: the one without the weekday, then the one without the era, the missing field after it.
      if (f.weekday) {
        const rest = datePattern(Object.assign({}, f, { weekday: undefined }));
        return rest ? rest + ' {E}' : '{E}';
      }
      if (f.era) {
        const rest = datePattern(Object.assign({}, f, { era: undefined }));
        return rest ? rest + ' {G}' : '{G}';
      }
      return '';
    }
    function timePattern(f) {
      const h = f.hour ? f.hour12 ? 'h' : 'H' : '';
      const key = h + (f.minute ? 'm' : '') + (f.second ? 's' : '');
      const period = f.dayPeriod && f.hour12 ? '{B}' : '{a}';
      let p = {
        h: `{h} ${period}`, hm: `{h}:{m} ${period}`, hms: `{h}:{m}:{s} ${period}`, H: '{h}', Hm: '{h}:{m}', Hms: '{h}:{m}:{s}',
        m: '{m}', s: '{s}', ms: '{m}:{s}', hs: `{h} ${period} (second: {s})`, Hs: '{h} (second: {s})',
      }[key] ?? '';
      if (f.fractionalSecondDigits) p = p ? p.replace('{s}', '{s}.{S}') : '{S}';
      if (!p && f.dayPeriod) p = '{B}';
      if (f.timeZoneName) p = p ? p + ' {z}' : '{z}';
      return p;
    }
    // The pattern of resolved fields, their widths made the pattern's (as ICU's pattern generator makes them); the date
    // and the time joined as the style says, or as the month's width does.
    function patternFor(f, hourCycle, dateStyle) {
      if (f.hour) {
        f.hour12 = hourCycle === 'h11' || hourCycle === 'h12';
        // The patterns' widths: minutes and seconds two digits past the hour, a 24-hour clock's hour too.
        if (!f.hour12) f.hour = '2-digit';
        if (f.minute) f.minute = '2-digit';
        if (f.second && f.minute) f.second = '2-digit';
      } else if (f.minute && f.second) {
        f.minute = '2-digit';
        f.second = '2-digit';
      }
      // A minute without the hour or the second, a second without the minute: one field of its own, numeric.
      if (f.second && !f.minute) f.second = 'numeric';
      if (f.minute && !f.hour && !f.second) f.minute = 'numeric';
      const date = datePattern(f), time = timePattern(f);
      if (!date || !time) return date || time;
      const longDate = dateStyle ? dateStyle === 'full' || dateStyle === 'long' : f.month === 'long';
      const weekdayOnly = !dateStyle && f.weekday && !f.year && !f.month && !f.day && !f.era;
      return weekdayOnly ? `${date} ${time}` : `${date}${longDate ? ' at ' : ', '}${time}`;
    }
    // A pattern's tokens, as ICU writes them: a field is its letter and its count (MMMM a month's name, h an hour of
    // 1 to 12, K of 0 to 11, H of 0 to 23, k of 1 to 24; a month or a weekday alone stands alone, L and c, which a
    // range's skeleton keeps), a literal its text.
    const HOUR_LETTERS = { h11: 'K', h12: 'h', h23: 'H', h24: 'k' };
    const NAME_COUNT = { short: 1, long: 4, narrow: 5 };
    function tokensOf(pattern, f, hourCycle) {
      const field = {
        G: () => ['G', NAME_COUNT[f.era] ?? 1],
        y: () => ['y', f.year === '2-digit' ? 2 : 1],
        M: () => ['M', { numeric: 1, '2-digit': 2, short: 3, long: 4, narrow: 5 }[f.month]],
        E: () => ['E', { short: 3, long: 4, narrow: 5 }[f.weekday]],
        d: () => ['d', f.day === '2-digit' ? 2 : 1],
        h: () => [HOUR_LETTERS[hourCycle] ?? 'h', f.hour === '2-digit' ? 2 : 1],
        m: () => ['m', f.minute === '2-digit' ? 2 : 1],
        s: () => ['s', f.second === '2-digit' ? 2 : 1],
        S: () => ['S', f.fractionalSecondDigits],
        a: () => ['a', 1],
        B: () => ['B', NAME_COUNT[f.dayPeriod] ?? 1],
        z: () => ({ short: ['z', 1], long: ['z', 4], shortOffset: ['O', 1], longOffset: ['O', 4], shortGeneric: ['v', 1], longGeneric: ['v', 4] })[f.timeZoneName],
      };
      const tokens = [];
      const re = /\{([GyMdEhmsSaBz])\}/g;
      let at = 0, m;
      while ((m = re.exec(pattern))) {
        if (m.index > at) tokens.push({ lit: pattern.slice(at, m.index) });
        const [ch, n] = field[m[1]]();
        tokens.push({ ch, n });
        at = re.lastIndex;
      }
      if (at < pattern.length) tokens.push({ lit: pattern.slice(at) });
      if (tokens.length === 1 && tokens[0].ch === 'M') tokens[0].ch = 'L';
      if (tokens.length === 1 && tokens[0].ch === 'E') tokens[0].ch = 'c';
      return tokens;
    }
    const DATE_FIELDS = ['weekday', 'era', 'year', 'month', 'day'];
    const TIME_FIELDS = ['dayPeriod', 'hour', 'minute', 'second', 'fractionalSecondDigits'];
    const dateTimeState = new WeakMap();
    // ToDateTimeOptions and the resolution (spec: CreateDateTimeFormat), for format() ('any'/'date') and the time
    // methods ('time'/'time'), then the pattern the fields make.
    function DateTimeFormat(locales, options, required = 'any', defaults = 'date') {
      if (!new.target) return new DateTimeFormat(locales, options);
      const { locale, keywords } = resolveLocale(locales);
      options = toOptions(options);
      getOption(options, 'localeMatcher', ['lookup', 'best fit'], 'best fit');
      const calendar = getOption(options, 'calendar', undefined, undefined);
      if (calendar !== undefined && !/^[a-z\d]{3,8}(-[a-z\d]{3,8})*$/i.test(calendar)) throw new RangeError(`Invalid calendar : ${calendar}`);
      const numberingSystem = getOption(options, 'numberingSystem', undefined, undefined);
      if (numberingSystem !== undefined && !/^[a-z\d]{3,8}(-[a-z\d]{3,8})*$/i.test(numberingSystem)) throw new RangeError(`Invalid numberingSystem : ${numberingSystem}`);
      const hour12 = getOption(options, 'hour12', undefined, undefined, 'boolean');
      let hourCycle = getOption(options, 'hourCycle', ['h11', 'h12', 'h23', 'h24'], undefined);
      // Either hour option drops the tag's hc, even one asking the same (as V8 does).
      const hourOption = hour12 !== undefined || hourCycle !== undefined;
      if (hour12 !== undefined) hourCycle = hour12 ? 'h12' : 'h23';
      else if (hourCycle === undefined && ['h11', 'h12', 'h23', 'h24'].includes(keywords.hc)) hourCycle = keywords.hc;
      const timeZone = options.timeZone === undefined ? systemZone() : canonicalTimeZone(options.timeZone);
      const f = {};
      f.weekday = getOption(options, 'weekday', ['narrow', 'short', 'long'], undefined);
      f.era = getOption(options, 'era', ['narrow', 'short', 'long'], undefined);
      f.year = getOption(options, 'year', ['2-digit', 'numeric'], undefined);
      f.month = getOption(options, 'month', ['2-digit', 'numeric', 'narrow', 'short', 'long'], undefined);
      f.day = getOption(options, 'day', ['2-digit', 'numeric'], undefined);
      f.dayPeriod = getOption(options, 'dayPeriod', ['narrow', 'short', 'long'], undefined);
      f.hour = getOption(options, 'hour', ['2-digit', 'numeric'], undefined);
      f.minute = getOption(options, 'minute', ['2-digit', 'numeric'], undefined);
      f.second = getOption(options, 'second', ['2-digit', 'numeric'], undefined);
      f.fractionalSecondDigits = getNumberOption(options, 'fractionalSecondDigits', 1, 3, undefined);
      f.timeZoneName = getOption(options, 'timeZoneName', ['short', 'long', 'shortOffset', 'longOffset', 'shortGeneric', 'longGeneric'], undefined);
      getOption(options, 'formatMatcher', ['basic', 'best fit'], 'best fit');
      const dateStyle = getOption(options, 'dateStyle', ['full', 'long', 'medium', 'short'], undefined);
      const timeStyle = getOption(options, 'timeStyle', ['full', 'long', 'medium', 'short'], undefined);
      const keys = { ca: taken(keywords, 'ca', ['gregory'], calendar), hc: taken(keywords, 'hc', ['h11', 'h12', 'h23', 'h24'], undefined, hourOption), nu: taken(keywords, 'nu', ['latn'], numberingSystem) };
      const s = { locale: localeWith(locale, keys), calendar: 'gregory', numberingSystem: 'latn', timeZone, dateStyle, timeStyle };
      if (dateStyle || timeStyle) {
        for (const k of Object.keys(f)) if (f[k] !== undefined) throw new TypeError(`Can't set option ${k} when ${dateStyle ? 'dateStyle' : 'timeStyle'} is used`);
        if (required === 'date' && !dateStyle) throw new TypeError('Invalid option : timeStyle');
        if (required === 'time' && !timeStyle) throw new TypeError('Invalid option : dateStyle');
        const style = {};
        if (dateStyle) Object.assign(style, { full: { weekday: 'long', year: 'numeric', month: 'long', day: 'numeric' }, long: { year: 'numeric', month: 'long', day: 'numeric' }, medium: { year: 'numeric', month: 'short', day: 'numeric' }, short: { year: '2-digit', month: 'numeric', day: 'numeric' } }[dateStyle]);
        if (timeStyle) Object.assign(style, { hour: 'numeric', minute: '2-digit' }, timeStyle !== 'short' ? { second: '2-digit' } : {}, timeStyle === 'full' ? { timeZoneName: 'long' } : timeStyle === 'long' ? { timeZoneName: 'short' } : {});
        Object.assign(f, style);
      } else {
        let needDefaults = true;
        if (required !== 'time' && DATE_FIELDS.some((k) => k !== 'era' && f[k] !== undefined)) needDefaults = false;
        if (required !== 'date' && TIME_FIELDS.some((k) => f[k] !== undefined)) needDefaults = false;
        if (needDefaults && (defaults === 'date' || defaults === 'all')) Object.assign(f, { year: 'numeric', month: 'numeric', day: 'numeric' });
        if (needDefaults && (defaults === 'time' || defaults === 'all')) Object.assign(f, { hour: 'numeric', minute: 'numeric', second: 'numeric' });
      }
      if (f.hour) s.hourCycle = hourCycle ?? 'h12';
      s.pattern = patternFor(f, s.hourCycle, dateStyle);
      s.tokens = tokensOf(s.pattern, f, s.hourCycle);
      s.fields = f;
      dateTimeState.set(this, s);
    }
    const dateTimeFormat = (that, method) => {
      const s = dateTimeState.get(that);
      if (!s) throw new TypeError(`Method Intl.DateTimeFormat.prototype.${method} called on incompatible receiver`);
      return s;
    };
    function toTime(date) {
      const t = date === undefined ? Date.now() : Number(date instanceof Date ? date.getTime() : date);
      if (!Number.isFinite(t) || Math.abs(t) > 8.64e15) throw new RangeError('Invalid time value');
      return Math.trunc(t) + 0;
    }
    // The flexible day periods: noon at 12 o'clock exactly (to the minute and the second the pattern shows).
    const FLEXIBLE_PERIODS = (h, noon) => noon ? 'noon' : h < 12 ? 'in the morning' : h < 18 ? 'in the afternoon' : h < 21 ? 'in the evening' : 'at night';
    // A time's fields in the formatter's zone.
    function localFields(s, t) {
      const local = new Date(t + s.timeZone.offset(t));
      return {
        year: local.getUTCFullYear(), month: local.getUTCMonth(), day: local.getUTCDate(), weekday: local.getUTCDay(),
        H: local.getUTCHours(), mi: local.getUTCMinutes(), sec: local.getUTCSeconds(), ms: local.getUTCMilliseconds(),
      };
    }
    // A time's parts by a pattern's tokens (the letter's count its width: 1 to 3 a short name, 4 long, 5 narrow).
    function formatTokens(s, tokens, t) {
      const { year, month, day, weekday, H, mi, sec, ms } = localFields(s, t);
      const eraYear = year > 0 ? year : 1 - year;
      const width = (n) => n === 4 ? 'long' : n === 5 ? 'narrow' : 'short';
      const number = (x, n) => n === 2 ? pad2(x % 100) : String(x);
      const parts = [];
      for (const k of tokens) {
        if (k.lit !== undefined) {
          parts.push({ type: 'literal', value: k.lit });
          continue;
        }
        const n = k.n;
        switch (k.ch) {
          case 'G': parts.push({ type: 'era', value: ERAS[width(n)][year > 0 ? 1 : 0] }); break;
          case 'y': parts.push({ type: 'year', value: number(eraYear, n) }); break;
          case 'M': case 'L': parts.push({ type: 'month', value: n <= 2 ? number(month + 1, n) : nameOf(MONTHS, month, width(n)) }); break;
          case 'E': case 'c': parts.push({ type: 'weekday', value: nameOf(WEEKDAYS, weekday, width(n)) }); break;
          case 'd': parts.push({ type: 'day', value: number(day, n) }); break;
          case 'h': parts.push({ type: 'hour', value: number(H % 12 || 12, n) }); break;
          case 'K': parts.push({ type: 'hour', value: number(H % 12, n) }); break;
          case 'H': parts.push({ type: 'hour', value: number(H, n) }); break;
          case 'k': parts.push({ type: 'hour', value: number(H || 24, n) }); break;
          case 'm': parts.push({ type: 'minute', value: number(mi, n) }); break;
          case 's': parts.push({ type: 'second', value: number(sec, n) }); break;
          case 'S': parts.push({ type: 'fractionalSecond', value: String(ms).padStart(3, '0').slice(0, n) }); break;
          case 'a': parts.push({ type: 'dayPeriod', value: H < 12 ? 'AM' : 'PM' }); break;
          case 'B': {
            const noon = H === 12 && (mi === 0 || !tokens.some((x) => x.ch === 'm')) && (sec === 0 || !tokens.some((x) => x.ch === 's'));
            parts.push({ type: 'dayPeriod', value: n === 5 && noon ? 'n' : FLEXIBLE_PERIODS(H, noon) });
            break;
          }
          case 'z': parts.push({ type: 'timeZoneName', value: zoneName(s.timeZone, t, n === 4 ? 'long' : 'short') }); break;
          case 'O': parts.push({ type: 'timeZoneName', value: zoneName(s.timeZone, t, n === 4 ? 'longOffset' : 'shortOffset') }); break;
          case 'v': parts.push({ type: 'timeZoneName', value: zoneName(s.timeZone, t, n === 4 ? 'longGeneric' : 'shortGeneric') }); break;
        }
      }
      return parts;
    }
    const dateTimeParts = (s, t) => formatTokens(s, s.tokens, t);

    // ---- Date ranges: ICU's DateIntervalFormat (dtitvfmt.cpp), over CLDR's intervalFormats for en. V8 asks it for the
    // pattern's skeleton; it finds the largest field that differs (era to millisecond); the interval pattern of the
    // skeleton nearest the asked one for that field (its widths made the asked ones), or for the skeleton with the
    // field added; else both dates in full (a date's own fields first when only the time differs), between en dashes.
    // An interval pattern's first half is the start's, the second the end's, from the first field that repeats.
    const INTERVALS = {
      Bh: { a: 'h B – h B', h: 'h – h B' }, Bhm: { a: 'h:mm B – h:mm B', h: 'h:mm – h:mm B', m: 'h:mm – h:mm B' },
      d: { d: 'd – d' }, Gy: { G: 'y G – y G', y: 'y – y G' }, GyM: { G: 'M/y G – M/y G', M: 'M/y – M/y G', y: 'M/y – M/y G' },
      GyMd: { d: 'M/d/y – M/d/y G', G: 'M/d/y G – M/d/y G', M: 'M/d/y – M/d/y G', y: 'M/d/y – M/d/y G' },
      GyMEd: { d: 'E, M/d/y – E, M/d/y G', G: 'E, M/d/y G – E, M/d/y G', M: 'E, M/d/y – E, M/d/y G', y: 'E, M/d/y – E, M/d/y G' },
      GyMMM: { G: 'MMM y G – MMM y G', M: 'MMM – MMM y G', y: 'MMM y – MMM y G' },
      GyMMMd: { d: 'MMM d – d, y G', G: 'MMM d, y G – MMM d, y G', M: 'MMM d – MMM d, y G', y: 'MMM d, y – MMM d, y G' },
      GyMMMEd: { d: 'E, MMM d – E, MMM d, y G', G: 'E, MMM d, y G – E, MMM d, y G', M: 'E, MMM d – E, MMM d, y G', y: 'E, MMM d, y – E, MMM d, y G' },
      h: { a: 'h a – h a', h: 'h – h a' }, H: { h: 'HH – HH' }, hm: { a: 'h:mm a – h:mm a', h: 'h:mm – h:mm a', m: 'h:mm – h:mm a' },
      Hm: { h: 'HH:mm – HH:mm', m: 'HH:mm – HH:mm' }, hmv: { a: 'h:mm a – h:mm a v', h: 'h:mm – h:mm a v', m: 'h:mm – h:mm a v' },
      Hmv: { h: 'HH:mm – HH:mm v', m: 'HH:mm – HH:mm v' }, hv: { a: 'h a – h a v', h: 'h – h a v' }, Hv: { h: 'HH – HH v' },
      M: { M: 'M – M' }, Md: { d: 'M/d – M/d', M: 'M/d – M/d' }, MEd: { d: 'E, M/d – E, M/d', M: 'E, M/d – E, M/d' },
      MMM: { M: 'MMM – MMM' }, MMMd: { d: 'MMM d – d', M: 'MMM d – MMM d' }, MMMEd: { d: 'E, MMM d – E, MMM d', M: 'E, MMM d – E, MMM d' },
      y: { y: 'y – y' }, yM: { M: 'M/y – M/y', y: 'M/y – M/y' }, yMd: { d: 'M/d/y – M/d/y', M: 'M/d/y – M/d/y', y: 'M/d/y – M/d/y' },
      yMEd: { d: 'E, M/d/y – E, M/d/y', M: 'E, M/d/y – E, M/d/y', y: 'E, M/d/y – E, M/d/y' },
      yMMM: { M: 'MMM – MMM y', y: 'MMM y – MMM y' }, yMMMd: { d: 'MMM d – d, y', M: 'MMM d – MMM d, y', y: 'MMM d, y – MMM d, y' },
      yMMMEd: { d: 'E, MMM d – E, MMM d, y', M: 'E, MMM d – E, MMM d, y', y: 'E, MMM d, y – E, MMM d, y' },
      yMMMM: { M: 'MMMM – MMMM y', y: 'MMMM y – MMMM y' },
    };
    const RANGE_DASH = ' – ';
    // A skeleton as its letters' counts, and back (in CLDR's order, the table's keys).
    const countsOf = (skeleton) => {
      const c = {};
      for (const ch of skeleton) c[ch] = (c[ch] || 0) + 1;
      return c;
    };
    const skeletonOf = (c) => [...'GyMEdBahHKkmsSzvO'].map((ch) => ch.repeat(c[ch] || 0)).join('');
    let intervalSkeletons = null;
    // ICU's getBestSkeleton: the nearest of the table's skeletons (a field missing or extra 0x1000, a name against a
    // number 0x100, else the widths' difference), and whether it has other fields (-1), other widths (1), only another
    // letter for the same field (2: z for v, k for H, K for h) or is the same (0).
    function bestSkeleton(c) {
      intervalSkeletons ??= Object.keys(INTERVALS).map((k) => [k, countsOf(k)]);
      const input = Object.assign({}, c);
      let replaced = false;
      for (const [from, to] of [['z', 'v'], ['k', 'H'], ['K', 'h']]) {
        if (input[from]) {
          input[to] = (input[to] || 0) + input[from];
          delete input[from];
          replaced = true;
        }
      }
      let best = null, bestDistance = Infinity, info = 0;
      for (const [key, k] of intervalSkeletons) {
        let distance = 0, difference = 1;
        for (const ch of new Set([...Object.keys(input), ...Object.keys(k)])) {
          const a = input[ch] || 0, b = k[ch] || 0;
          if (a === b) continue;
          if (!a || !b) {
            difference = -1;
            distance += 0x1000;
          } else if (ch === 'M' && (a <= 2) !== (b <= 2)) distance += 0x100;
          else distance += Math.abs(a - b);
        }
        if (distance < bestDistance) {
          best = key;
          bestDistance = distance;
          info = difference;
        }
        if (distance === 0) {
          info = 0;
          break;
        }
      }
      if (replaced && info !== -1) info = 2;
      return best === null ? null : { key: best, info };
    }
    // A pattern in ICU's syntax (no quotes in these) as tokens.
    function parsePattern(pattern) {
      const tokens = [];
      for (const m of pattern.matchAll(/([A-Za-z])\1*|[^A-Za-z]+/g)) tokens.push(/[A-Za-z]/.test(m[0][0]) ? { ch: m[0][0], n: m[0].length } : { lit: m[0] });
      return tokens;
    }
    // ICU's adjustFieldWidth: a field of the pattern as wide as the best skeleton's widened to the asked one's (with
    // the asked letter for the zone and the hour).
    function adjustWidths(asked, best, pattern, info) {
      const input = countsOf(asked), have = countsOf(best);
      let tokens = parsePattern(pattern.replace(/ – /g, RANGE_DASH));
      if (info === 2) {
        const swap = { v: input.z ? 'z' : 'v', H: input.k ? 'k' : 'H', h: input.K ? 'K' : 'h' };
        if (input.z) have.z = have.v;
        tokens = tokens.map((k) => k.ch && swap[k.ch] ? { ch: swap[k.ch], n: k.n } : k);
      }
      if (tokens.some((k) => k.ch === 'a') && !have.a) have.a = 1;
      return tokens.map((k) => k.ch && have[k.ch] === k.n && (input[k.ch] || 0) > k.n ? { ch: k.ch, n: input[k.ch] } : k);
    }
    // An interval pattern's halves: the second from the first field whose letter came before.
    function splitInterval(tokens) {
      const seen = new Set();
      const at = tokens.findIndex((k) => k.ch && (seen.has(k.ch) || (seen.add(k.ch), false)));
      return at < 0 ? { first: tokens, second: [] } : { first: tokens.slice(0, at), second: tokens.slice(at) };
    }
    // SimpleDateFormat's levels (the larger the finer), and isFieldUnitIgnored: every field of the pattern coarser
    // than the one that differs (then the range is the start alone).
    const LETTER_LEVEL = { G: 0, y: 10, M: 20, L: 20, E: 30, c: 30, d: 30, a: 40, h: 50, H: 50, K: 50, k: 50, m: 60, s: 70, S: 80, z: 0, v: 0, O: 0, B: -1 };
    const FIELD_LEVEL = { G: 0, y: 10, M: 20, d: 30, a: 40, h: 50, m: 60, s: 70, S: 80 };
    const fieldIgnored = (letters, field) => [...letters].every((ch) => !(FIELD_LEVEL[field] <= LETTER_LEVEL[ch]));
    // The best pattern for a skeleton (DateFormat::getBestPattern): its fields resolved as the constructor resolves them,
    // but for the hour's width, CLDR's (ICU matches it only when asked to, as V8 does for the formatter's own pattern).
    function bestPattern(s, skeleton) {
      const c = countsOf(skeleton), f = {};
      const named = (n) => n === 4 ? 'long' : n === 5 ? 'narrow' : 'short';
      if (c.G) f.era = named(c.G);
      if (c.y) f.year = c.y === 2 ? '2-digit' : 'numeric';
      if (c.M) f.month = c.M === 1 ? 'numeric' : c.M === 2 ? '2-digit' : named(c.M);
      if (c.E) f.weekday = named(c.E);
      if (c.d) f.day = c.d === 2 ? '2-digit' : 'numeric';
      const hour = c.h || c.H || c.K || c.k;
      if (hour) f.hour = 'numeric';
      if (c.m) f.minute = c.m === 2 ? '2-digit' : 'numeric';
      if (c.s) f.second = c.s === 2 ? '2-digit' : 'numeric';
      if (c.S) f.fractionalSecondDigits = c.S;
      if (c.B) f.dayPeriod = named(c.B);
      if (c.z) f.timeZoneName = c.z === 4 ? 'long' : 'short';
      if (c.v) f.timeZoneName = c.v === 4 ? 'longGeneric' : 'shortGeneric';
      if (c.O) f.timeZoneName = c.O === 4 ? 'longOffset' : 'shortOffset';
      return tokensOf(patternFor(f, s.hourCycle), f, s.hourCycle);
    }
    // DateIntervalFormat::initializePattern, for the formatter's pattern: an interval pattern ({first, second}) or the
    // pattern of a fallback ({fallback}) by the field that differs, and the date's and the time's own patterns.
    function rangeState(s) {
      if (s.range) return s.range;
      const r = { patterns: {}, date: null, time: null };
      const fields = s.tokens.filter((k) => k.ch);
      const skeleton = fields.map((k) => k.ch.repeat(k.n)).join('');
      // The date's and the time's skeletons, as they are and normalized (a number's width, a short name's, the zone's
      // dropped: M, E, d, h, H, m, z, v of one letter; an offset, O, in neither).
      const c = countsOf(skeleton);
      const dateSkeleton = fields.filter((k) => 'GyMEd'.includes(k.ch)).map((k) => k.ch.repeat(k.n)).join('');
      const timeSkeleton = fields.filter((k) => 'ahHKkmsSBzv'.includes(k.ch)).map((k) => k.ch.repeat(k.n)).join('');
      const normalDate = (c.G ? 'G'.repeat(c.G) : '') + (c.y ? 'y'.repeat(c.y) : '') + (c.M ? c.M < 3 ? 'M' : 'M'.repeat(c.M) : '') + (c.E ? c.E <= 3 ? 'E' : 'E'.repeat(c.E) : '') + (c.d ? 'd' : '');
      const normalTime = ['K', 'k', 's', 'S', 'B'].map((ch) => ch.repeat(c[ch] || 0)).join('') + (c.H ? 'H' : c.h ? 'h' : '') + (c.m ? 'm' : '') + (c.z ? 'z' : '') + (c.v ? 'v' : '');
      const set = (field, asked, best, pattern, info) => { r.patterns[field] = splitInterval(adjustWidths(asked, best, pattern, info)); };
      // setIntervalPattern: the field's pattern in the best skeleton, or in the skeleton with the field added.
      const ext = { asked: '', best: '' };
      function setIntervalPattern(field, asked, best, info, extend) {
        let pattern = INTERVALS[best]?.[field];
        if (!pattern) {
          if (fieldIgnored(best, field)) return false;
          if (field === 'a') {
            const hour = INTERVALS[best]?.h;
            if (hour) set('a', asked, best, hour, info);
            return false;
          }
          if (extend) {
            ext.asked = field + asked;
            ext.best = skeletonOf(countsOf(field + best));
            pattern = INTERVALS[ext.best]?.[field];
            if (!pattern && info === 0) {
              const other = bestSkeleton(countsOf(ext.best));
              if (other && other.info !== -1) {
                pattern = INTERVALS[other.key]?.[field];
                best = other.key;
              }
              info = other ? other.info : info;
            }
            if (pattern && info !== -1) best = ext.best;
          }
        }
        if (pattern) set(field, asked, best, pattern, info);
        return extend && ext.asked !== '';
      }
      // setSeparateDateTimePtn: the time's interval patterns when there is a time, else the date's.
      let found = false;
      const asked = timeSkeleton ? normalTime : normalDate;
      const best = bestSkeleton(countsOf(asked));
      if (best) {
        // (For a range of one day, the date and the time of the normalized skeletons: a short zone name, numbers of
        // the date at their narrowest.)
        if (dateSkeleton) r.date = bestPattern(s, normalDate);
        if (timeSkeleton) r.time = bestPattern(s, normalTime + (c.a ? 'a' : ''));
        if (best.info !== -1) {
          found = true;
          if (!timeSkeleton) {
            let a = asked, b = best.key;
            setIntervalPattern('d', a, b, best.info, true);
            if (setIntervalPattern('M', a, b, best.info, true)) {
              a = ext.asked;
              b = ext.best;
            }
            setIntervalPattern('y', a, b, best.info, true);
            setIntervalPattern('G', a, b, best.info, true);
          } else {
            for (const field of ['m', 'h', 'a']) setIntervalPattern(field, asked, best.key, best.info, false);
          }
        }
      }
      // A time alone: its fallback when the day differs is the date and the time (yMd and it).
      const timeAlone = () => {
        const p = bestPattern(s, 'yMd' + timeSkeleton);
        for (const field of ['d', 'M', 'y']) r.patterns[field] = { fallback: p };
        r.patterns.G = { fallback: bestPattern(s, 'GyMd' + timeSkeleton) };
      };
      if (!found) {
        if (timeSkeleton && !dateSkeleton) timeAlone();
      } else if (timeSkeleton && !dateSkeleton) timeAlone();
      else if (timeSkeleton && dateSkeleton) {
        // Both: when the day differs, both dates in full (a field of the date it lacks added); else the date, then the
        // time's interval.
        let full = skeleton;
        for (const field of ['d', 'M', 'y', 'G']) {
          if (dateSkeleton.includes(field)) continue;
          full = field + full;
          r.patterns[field] = { fallback: bestPattern(s, full) };
        }
        const date = bestPattern(s, dateSkeleton);
        for (const field of ['a', 'h', 'm']) {
          const p = r.patterns[field];
          if (!p || !p.first) continue;
          r.patterns[field] = splitInterval([...date, { lit: ', ' }, ...p.first, ...p.second]);
        }
      }
      return s.range = r;
    }
    // The parts of a range, each with its source: ICU's spans, from the first field that repeats to the last, in each
    // half (FormattedDateInterval, addOverlapSpans); the rest shared.
    function dateRangeParts(s, x, y) {
      const r = rangeState(s);
      const a = localFields(s, x), b = localFields(s, y);
      const value = (v) => ({ G: v.year > 0 ? 1 : 0, y: v.year, M: v.month, d: v.day, a: v.H < 12, h: v.H % 12, m: v.mi, s: v.sec, S: v.ms });
      const va = value(a), vb = value(b);
      const field = ['G', 'y', 'M', 'd', 'a', 'h', 'm', 's', 'S'].find((k) => va[k] !== vb[k]);
      const single = () => dateTimeParts(s, x).map((p) => ({ ...p, source: 'shared' }));
      if (!field) return single();
      const sameDay = 'ahmsS'.includes(field);
      const both = (tokens) => sameDay && r.date && r.time
        ? [...formatTokens(s, r.date, x), { type: 'literal', value: ', ' }, ...formatTokens(s, r.time, x), { type: 'literal', value: RANGE_DASH }, ...formatTokens(s, r.time, y)]
        : [...formatTokens(s, tokens, x), { type: 'literal', value: RANGE_DASH }, ...formatTokens(s, tokens, y)];
      const p = r.patterns[field];
      let parts;
      if (!p) {
        if (fieldIgnored(s.tokens.filter((k) => k.ch).map((k) => k.ch).join(''), field)) return single();
        parts = both(s.tokens);
      } else if (p.fallback) parts = both(p.fallback);
      else parts = [...formatTokens(s, p.first, x), ...formatTokens(s, p.second, y)];
      // Adjacent literals as one (ICU's text between two fields).
      const merged = [];
      for (const part of parts) {
        const last = merged[merged.length - 1];
        if (last && last.type === 'literal' && part.type === 'literal') last.value += part.value;
        else merged.push({ ...part });
      }
      let s1a = Infinity, s1b = -1, s2a = Infinity, s2b = -1;
      for (let i = 0; i < merged.length; i++) {
        if (merged[i].type === 'literal') continue;
        for (let j = i + 1; j < merged.length; j++) {
          if (merged[j].type !== merged[i].type) continue;
          s1a = Math.min(s1a, i);
          s1b = Math.max(s1b, i);
          s2a = Math.min(s2a, j);
          s2b = Math.max(s2b, j);
          break;
        }
      }
      return merged.map((part, i) => ({ ...part, source: i >= s1a && i <= s1b ? 'startRange' : i >= s2a && i <= s2b ? 'endRange' : 'shared' }));
    }
    defineGetter(DateTimeFormat.prototype, 'format', function () {
      const s = dateTimeFormat(this, 'format');
      if (!s.bound) {
        const bound = (date) => joinParts(dateTimeParts(s, toTime(date)));
        Object.defineProperty(bound, 'name', { value: '' });
        s.bound = bound;
      }
      return s.bound;
    });
    defineMethods(DateTimeFormat.prototype, {
      formatToParts(date) { return dateTimeParts(dateTimeFormat(this, 'formatToParts'), toTime(date)); },
      formatRange(a, b) { return joinParts(this.formatRangeToParts(a, b)); },
      formatRangeToParts(a, b) {
        const s = dateTimeFormat(this, 'formatRangeToParts');
        if (a === undefined || b === undefined) throw new TypeError('startDate or endDate is undefined');
        return dateRangeParts(s, toTime(a), toTime(b));
      },
      resolvedOptions() {
        const s = dateTimeFormat(this, 'resolvedOptions');
        const out = { locale: s.locale, calendar: s.calendar, numberingSystem: s.numberingSystem, timeZone: s.timeZone.name };
        if (s.hourCycle) {
          out.hourCycle = s.hourCycle;
          out.hour12 = s.hourCycle === 'h11' || s.hourCycle === 'h12';
        }
        if (s.dateStyle || s.timeStyle) {
          if (s.dateStyle) out.dateStyle = s.dateStyle;
          if (s.timeStyle) out.timeStyle = s.timeStyle;
          return out;
        }
        for (const k of ['weekday', 'era', 'year', 'month', 'day', 'dayPeriod', 'hour', 'minute', 'second', 'fractionalSecondDigits', 'timeZoneName']) {
          if (s.fields[k] !== undefined) out[k] = s.fields[k];
        }
        return out;
      },
    });
    defineMethods(DateTimeFormat, localesOf());
    defineTag(DateTimeFormat.prototype, 'Intl.DateTimeFormat');

    // ---- Relative times (en), lists (en), display names (the code).
    const RELATIVE = {
      long: { year: ['year', 'years'], quarter: ['quarter', 'quarters'], month: ['month', 'months'], week: ['week', 'weeks'], day: ['day', 'days'], hour: ['hour', 'hours'], minute: ['minute', 'minutes'], second: ['second', 'seconds'] },
      short: { year: ['yr.', 'yr.'], quarter: ['qtr.', 'qtrs.'], month: ['mo.', 'mo.'], week: ['wk.', 'wk.'], day: ['day', 'days'], hour: ['hr.', 'hr.'], minute: ['min.', 'min.'], second: ['sec.', 'sec.'] },
      narrow: { year: ['y', 'y'], quarter: ['q', 'q'], month: ['mo', 'mo'], week: ['w', 'w'], day: ['d', 'd'], hour: ['h', 'h'], minute: ['m', 'm'], second: ['s', 's'] },
    };
    const RELATIVE_AUTO = {
      long: { year: ['last year', 'this year', 'next year'], quarter: ['last quarter', 'this quarter', 'next quarter'], month: ['last month', 'this month', 'next month'], week: ['last week', 'this week', 'next week'], day: ['yesterday', 'today', 'tomorrow'], hour: [null, 'this hour', null], minute: [null, 'this minute', null], second: [null, 'now', null] },
      short: { year: ['last yr.', 'this yr.', 'next yr.'], quarter: ['last qtr.', 'this qtr.', 'next qtr.'], month: ['last mo.', 'this mo.', 'next mo.'], week: ['last wk.', 'this wk.', 'next wk.'], day: ['yesterday', 'today', 'tomorrow'], hour: [null, 'this hour', null], minute: [null, 'this minute', null], second: [null, 'now', null] },
    };
    RELATIVE_AUTO.narrow = RELATIVE_AUTO.short;
    const relativeState = new WeakMap();
    function RelativeTimeFormat(locales, options) {
      if (!new.target) throw new TypeError("Constructor Intl.RelativeTimeFormat requires 'new'");
      const { locale, keywords } = resolveLocale(locales);
      options = toOptions(options);
      getOption(options, 'localeMatcher', ['lookup', 'best fit'], 'best fit');
      const numberingSystem = getOption(options, 'numberingSystem', undefined, undefined);
      if (numberingSystem !== undefined && !/^[a-z\d]{3,8}(-[a-z\d]{3,8})*$/i.test(numberingSystem)) throw new RangeError(`Invalid numberingSystem : ${numberingSystem}`);
      const style = getOption(options, 'style', ['long', 'short', 'narrow'], 'long');
      const numeric = getOption(options, 'numeric', ['always', 'auto'], 'always');
      relativeState.set(this, { locale: localeWith(locale, { nu: taken(keywords, 'nu', ['latn'], numberingSystem) }), style, numeric, nf: numberFormat(new NumberFormat(locale)) });
    }
    const relative = (that, method) => {
      const s = relativeState.get(that);
      if (!s) throw new TypeError(`Method Intl.RelativeTimeFormat.prototype.${method} called on incompatible receiver`);
      return s;
    };
    function relativeParts(s, value, unit) {
      const v = Number(value);
      if (!Number.isFinite(v)) throw new RangeError('Invalid number value');
      let u = String(unit);
      if (u.endsWith('s')) u = u.slice(0, -1);
      if (!(u in RELATIVE.long)) throw new RangeError(`Invalid unit argument for format() '${unit}'`);
      if (s.numeric === 'auto' && (v === -1 || v === 0 || v === 1) && !(Object.is(v, -0) && false)) {
        const word = RELATIVE_AUTO[s.style][u][Object.is(v, -0) ? 1 : v + 1];
        if (word) return [{ type: 'literal', value: word }];
      }
      const past = v < 0 || Object.is(v, -0);
      const body = numberParts(s.nf, Math.abs(v)).map((p) => ({ ...p, unit: u }));
      const words = RELATIVE[s.style][u][pluralOf(body, 'cardinal') === 'one' ? 0 : 1];
      const space = s.style === 'narrow' && !['day', 'month'].includes(u) || s.style === 'narrow' ? '' : ' ';
      return past ? [...body, { type: 'literal', value: `${space}${words} ago` }] : [{ type: 'literal', value: 'in ' }, ...body, { type: 'literal', value: `${space}${words}` }];
    }
    defineMethods(RelativeTimeFormat.prototype, {
      format(value, unit) { return joinParts(relativeParts(relative(this, 'format'), value, unit)); },
      formatToParts(value, unit) { return relativeParts(relative(this, 'formatToParts'), value, unit); },
      resolvedOptions() {
        const s = relative(this, 'resolvedOptions');
        return { locale: s.locale, style: s.style, numeric: s.numeric, numberingSystem: 'latn' };
      },
    });
    defineMethods(RelativeTimeFormat, localesOf());
    defineTag(RelativeTimeFormat.prototype, 'Intl.RelativeTimeFormat');

    const LIST_WORDS = { conjunction: { long: ' and ', short: ' & ', narrow: null }, disjunction: { long: ' or ', short: ' or ', narrow: ' or ' }, unit: { long: null, short: null, narrow: null } };
    const listState = new WeakMap();
    function ListFormat(locales, options) {
      if (!new.target) throw new TypeError("Constructor Intl.ListFormat requires 'new'");
      const { locale } = resolveLocale(locales);
      options = toOptions(options);
      getOption(options, 'localeMatcher', ['lookup', 'best fit'], 'best fit');
      const type = getOption(options, 'type', ['conjunction', 'disjunction', 'unit'], 'conjunction');
      const style = getOption(options, 'style', ['long', 'short', 'narrow'], 'long');
      listState.set(this, { locale, type, style });
    }
    const listFormat = (that, method) => {
      const s = listState.get(that);
      if (!s) throw new TypeError(`Method Intl.ListFormat.prototype.${method} called on incompatible receiver`);
      return s;
    };
    function listParts(s, list) {
      if (list === undefined) return [];
      const items = [];
      for (const x of list) {
        if (typeof x !== 'string') throw new TypeError(`Iterable yielded ${String(x)} which is not a string`);
        items.push(x);
      }
      const word = LIST_WORDS[s.type][s.style];
      const separator = s.type === 'unit' && s.style === 'narrow' ? ' ' : ', ';
      const parts = [];
      items.forEach((x, i) => {
        if (i > 0) {
          const last = i === items.length - 1;
          const text = !last || !word ? separator : items.length === 2 ? word : ',' + word;
          parts.push({ type: 'literal', value: text });
        }
        parts.push({ type: 'element', value: x });
      });
      return parts;
    }
    defineMethods(ListFormat.prototype, {
      format(list) { return joinParts(listParts(listFormat(this, 'format'), list)); },
      formatToParts(list) { return listParts(listFormat(this, 'formatToParts'), list); },
      resolvedOptions() {
        const s = listFormat(this, 'resolvedOptions');
        return { locale: s.locale, type: s.type, style: s.style };
      },
    });
    defineMethods(ListFormat, localesOf());
    defineTag(ListFormat.prototype, 'Intl.ListFormat');

    // ---- DurationFormat (ECMA-402's, en's: units of NumberFormat joined as ListFormat's units, or digital as 1:02:03).
    const NAMED_STYLES = ['long', 'short', 'narrow'];
    // Each unit: its field, NumberFormat's unit, its styles, its style in a digital duration.
    const DURATION_UNITS = [
      ['years', 'year', NAMED_STYLES, 'short'], ['months', 'month', NAMED_STYLES, 'short'], ['weeks', 'week', NAMED_STYLES, 'short'],
      ['days', 'day', NAMED_STYLES, 'short'], ['hours', 'hour', [...NAMED_STYLES, 'numeric', '2-digit'], 'numeric'],
      ['minutes', 'minute', [...NAMED_STYLES, 'numeric', '2-digit'], 'numeric'], ['seconds', 'second', [...NAMED_STYLES, 'numeric', '2-digit'], 'numeric'],
      ['milliseconds', 'millisecond', [...NAMED_STYLES, 'numeric'], 'numeric'], ['microseconds', 'microsecond', [...NAMED_STYLES, 'numeric'], 'numeric'],
      ['nanoseconds', 'nanosecond', [...NAMED_STYLES, 'numeric'], 'numeric'],
    ];
    const durationState = new WeakMap();
    function DurationFormat(locales, options) {
      if (!new.target) throw new TypeError("Constructor Intl.DurationFormat requires 'new'");
      const { locale, keywords } = resolveLocale(locales);
      if (options === undefined) options = Object.create(null);
      else if (options === null || typeof options !== 'object' && typeof options !== 'function') throw new TypeError('Options must be an object');
      getOption(options, 'localeMatcher', ['lookup', 'best fit'], 'best fit');
      const numberingSystem = getOption(options, 'numberingSystem', undefined, undefined);
      if (numberingSystem !== undefined && !/^[a-z\d]{3,8}(-[a-z\d]{3,8})*$/i.test(numberingSystem)) throw new RangeError(`Invalid numberingSystem : ${numberingSystem}`);
      const style = getOption(options, 'style', [...NAMED_STYLES, 'digital'], 'short');
      const s = { locale: localeWith(locale, { nu: taken(keywords, 'nu', ['latn'], numberingSystem) }), numberingSystem: 'latn', style, units: {}, fractionalDigits: undefined };
      let previous = '';
      for (const [unit, , styles, digital] of DURATION_UNITS) {
        // GetDurationUnitOptions: a unit without a style takes the duration's (digital: its own, hidden at zero but
        // the clock's), or numeric after a numeric one; milliseconds and below then are the seconds' fraction.
        let unitStyle = getOption(options, unit, styles, undefined);
        let display = 'always';
        if (unitStyle === undefined) {
          if (style === 'digital') {
            if (unit !== 'hours' && unit !== 'minutes' && unit !== 'seconds') display = 'auto';
            unitStyle = digital;
          } else if (previous === 'fractional' || previous === 'numeric' || previous === '2-digit') {
            if (unit !== 'minutes' && unit !== 'seconds') display = 'auto';
            unitStyle = 'numeric';
          } else {
            display = 'auto';
            unitStyle = style;
          }
        }
        if (unitStyle === 'numeric' && (unit === 'milliseconds' || unit === 'microseconds' || unit === 'nanoseconds')) {
          unitStyle = 'fractional';
          display = 'auto';
        }
        display = getOption(options, `${unit}Display`, ['auto', 'always'], display);
        if (display === 'always' && unitStyle === 'fractional') throw new RangeError(`${unit}Display can't be "always" when ${unit} is numeric`);
        if (previous === 'fractional' && unitStyle !== 'fractional') throw new RangeError(`${unit} must be numeric after a numeric smaller unit`);
        if ((previous === 'numeric' || previous === '2-digit') && !['fractional', 'numeric', '2-digit'].includes(unitStyle)) {
          throw new RangeError(`${unit} must be numeric or 2-digit after a numeric unit`);
        }
        if ((unit === 'minutes' || unit === 'seconds') && (previous === 'numeric' || previous === '2-digit')) unitStyle = '2-digit';
        s.units[unit] = { style: unitStyle, display };
        if (unit !== 'years' && unit !== 'months' && unit !== 'weeks' && unit !== 'days' && unit !== 'nanoseconds') previous = unitStyle;
      }
      s.fractionalDigits = getNumberOption(options, 'fractionalDigits', 0, 9, undefined);
      durationState.set(this, s);
    }
    const durationFormat = (that, method) => {
      const s = durationState.get(that);
      if (!s) throw new TypeError(`Method Intl.DurationFormat.prototype.${method} called on incompatible receiver`);
      return s;
    };
    // ToDurationRecord: an object's integral fields (in their alphabetical order, as the spec reads them), all of
    // one sign, within a Temporal duration's limits.
    const DURATION_FIELDS = ['days', 'hours', 'microseconds', 'milliseconds', 'minutes', 'months', 'nanoseconds', 'seconds', 'weeks', 'years'];
    function durationRecord(input) {
      if (input === null || typeof input !== 'object' && typeof input !== 'function') {
        if (typeof input === 'string') throw new RangeError(`Invalid object : ${input}`);
        throw new TypeError('Duration argument must be an object');
      }
      const r = {};
      let any = false;
      for (const name of DURATION_FIELDS) {
        const v = input[name];
        if (v === undefined) {
          r[name] = 0;
          continue;
        }
        any = true;
        const n = +v;
        if (!Number.isInteger(n)) throw new RangeError('Number not integral');
        r[name] = n;
      }
      if (!any) throw new TypeError('Duration argument must contain at least one date/time field');
      let sign = 0;
      for (const name of DURATION_FIELDS) {
        const v = Math.sign(r[name]);
        if (v && sign && v !== sign) throw new RangeError('Mixed-sign values not allowed as duration fields');
        sign ||= v;
      }
      if (Math.abs(r.years) >= 2 ** 32 || Math.abs(r.months) >= 2 ** 32 || Math.abs(r.weeks) >= 2 ** 32) throw new RangeError('Invalid duration');
      const nanos = ((BigInt(r.days) * 24n + BigInt(r.hours)) * 60n + BigInt(r.minutes)) * 60_000_000_000n + BigInt(r.seconds) * 1_000_000_000n
        + BigInt(r.milliseconds) * 1_000_000n + BigInt(r.microseconds) * 1000n + BigInt(r.nanoseconds);
      if ((nanos < 0n ? -nanos : nanos) >= 2n ** 53n * 1_000_000_000n) throw new RangeError('Invalid duration');
      return r;
    }
    const durationSign = (r) => {
      for (const [unit] of DURATION_UNITS) if (r[unit]) return Math.sign(r[unit]);
      return 0;
    };
    // A unit's value with the fractional units below it as its decimals (ComputeFractionalDigits, exactly: 5 seconds
    // and 999000001 nanoseconds are 5.999000001).
    function withFraction(s, r, unit) {
      let total = BigInt(r[unit]) * 1_000_000_000n, exponent = 3;
      for (const [below] of DURATION_UNITS.slice(DURATION_UNITS.findIndex((u) => u[0] === unit) + 1)) {
        if (s.units[below].style !== 'fractional') continue;
        total += BigInt(r[below]) * 10n ** BigInt(9 - exponent);
        exponent += 3;
      }
      if (total === 0n) return 0;
      const negative = total < 0n, digits = (negative ? -total : total).toString().padStart(10, '0');
      return new ExactDecimal(negative, `${digits.slice(0, -9)}.${digits.slice(-9)}`);
    }
    const isZeroValue = (v) => !(v instanceof ExactDecimal) && v === 0;
    const fractionOptions = (s, o) => {
      o.maximumFractionDigits = s.fractionalDigits ?? 9;
      o.minimumFractionDigits = s.fractionalDigits ?? 0;
      o.roundingMode = 'trunc';
    };
    const unitParts = (s, options, value, unit) => numberParts(numberState.get(new NumberFormat(s.locale, options)), value).map((p) => ({ type: p.type, value: p.value, unit }));
    // FormatNumericUnits: hours, minutes and seconds as a clock, from the first of them that is numeric.
    function numericParts(s, r, first, signDisplayed) {
      const parts = [];
      let hours = r.hours, minutes = r.minutes;
      const seconds = r.milliseconds || r.microseconds || r.nanoseconds ? withFraction(s, r, 'seconds') : r.seconds;
      const hoursShown = first === 'hours' && (hours !== 0 || s.units.hours.display === 'always');
      const secondsShown = !isZeroValue(seconds) || s.units.seconds.display === 'always';
      const minutesShown = (first === 'hours' || first === 'minutes') && (hoursShown && secondsShown || minutes !== 0 || s.units.minutes.display === 'always');
      const options = (unit) => {
        const o = { numberingSystem: s.numberingSystem, useGrouping: false };
        if (s.units[unit].style === '2-digit') o.minimumIntegerDigits = 2;
        if (!signDisplayed) o.signDisplay = 'never';
        return o;
      };
      if (hoursShown) {
        if (signDisplayed && hours === 0 && durationSign(r) === -1) hours = -0;
        parts.push(...unitParts(s, options('hours'), hours, 'hour'));
        signDisplayed = false;
      }
      if (minutesShown) {
        if (signDisplayed && minutes === 0 && durationSign(r) === -1) minutes = -0;
        if (hoursShown) parts.push({ type: 'literal', value: ':' });
        parts.push(...unitParts(s, options('minutes'), minutes, 'minute'));
        signDisplayed = false;
      }
      if (secondsShown) {
        if (minutesShown) parts.push({ type: 'literal', value: ':' });
        const o = options('seconds');
        fractionOptions(s, o);
        parts.push(...unitParts(s, o, seconds, 'second'));
      }
      return parts;
    }
    // PartitionDurationFormatPattern: each unit shown (not zero, or always) as NumberFormat says it, until the clock;
    // the sign once, on the first; then the units joined as a list.
    function durationParts(s, r) {
      const lists = [];
      let signDisplayed = true;
      for (let i = 0; i < DURATION_UNITS.length; i++) {
        const [unit, numberUnit] = DURATION_UNITS[i];
        const { style, display } = s.units[unit];
        if (style === 'numeric' || style === '2-digit') {
          const parts = numericParts(s, r, unit, signDisplayed);
          if (parts.length) lists.push(parts);
          break;
        }
        let value = r[unit];
        const o = {};
        let last = false;
        if ((unit === 'seconds' || unit === 'milliseconds' || unit === 'microseconds') && s.units[DURATION_UNITS[i + 1][0]].style === 'fractional') {
          value = withFraction(s, r, unit);
          fractionOptions(s, o);
          last = true;
        }
        if (display === 'always' || !isZeroValue(value)) {
          o.numberingSystem = s.numberingSystem;
          if (signDisplayed) {
            signDisplayed = false;
            if (isZeroValue(value) && durationSign(r) === -1) value = -0;
          } else o.signDisplay = 'never';
          o.style = 'unit';
          o.unit = numberUnit;
          o.unitDisplay = style;
          lists.push(unitParts(s, o, value, numberUnit));
        }
        if (last) break;
      }
      const list = listParts(listState.get(new ListFormat(s.locale, { type: 'unit', style: s.style === 'digital' ? 'short' : s.style })), lists.map(joinParts));
      const out = [];
      let at = 0;
      for (const part of list) {
        if (part.type === 'element') out.push(...lists[at++]);
        else out.push({ type: 'literal', value: part.value });
      }
      return out;
    }
    defineMethods(DurationFormat.prototype, {
      format(duration) {
        const s = durationFormat(this, 'format');
        return joinParts(durationParts(s, durationRecord(duration)));
      },
      formatToParts(duration) {
        const s = durationFormat(this, 'formatToParts');
        return durationParts(s, durationRecord(duration)).map((p) => (p.unit ? { type: p.type, value: p.value, unit: p.unit } : { type: p.type, value: p.value }));
      },
      resolvedOptions() {
        const s = durationFormat(this, 'resolvedOptions');
        const out = { locale: s.locale, numberingSystem: s.numberingSystem, style: s.style };
        for (const [unit] of DURATION_UNITS) {
          out[unit] = s.units[unit].style === 'fractional' ? 'numeric' : s.units[unit].style;
          out[`${unit}Display`] = s.units[unit].display;
        }
        if (s.fractionalDigits !== undefined) out.fractionalDigits = s.fractionalDigits;
        return out;
      },
    });
    defineMethods(DurationFormat, localesOf());
    defineTag(DurationFormat.prototype, 'Intl.DurationFormat');

    const displayState = new WeakMap();
    function DisplayNames(locales, options) {
      if (!new.target) throw new TypeError("Constructor Intl.DisplayNames requires 'new'");
      const { locale } = resolveLocale(locales);
      options = toOptions(options);
      const style = getOption(options, 'style', ['narrow', 'short', 'long'], 'long');
      const type = getOption(options, 'type', ['language', 'region', 'script', 'currency', 'calendar', 'dateTimeField'], undefined);
      if (type === undefined) throw new TypeError('Required option type is missing');
      const fallback = getOption(options, 'fallback', ['code', 'none'], 'code');
      const languageDisplay = type === 'language' ? getOption(options, 'languageDisplay', ['dialect', 'standard'], 'dialect') : undefined;
      displayState.set(this, { locale, style, type, fallback, languageDisplay });
    }
    defineMethods(DisplayNames.prototype, {
      of(code) {
        const s = displayState.get(this);
        if (!s) throw new TypeError('Method Intl.DisplayNames.prototype.of called on incompatible receiver');
        const c = String(code);
        if (s.type === 'currency' && CURRENCIES[c.toUpperCase()]) {
          // (CLDR's display name: its singular, each word capitalized.)
          return CURRENCIES[c.toUpperCase()][2].replace(/(^| )(\w)/g, (x, space, letter) => space + letter.toUpperCase());
        }
        return s.fallback === 'code' ? (s.type === 'language' ? canonicalTag(c) : s.type === 'region' || s.type === 'currency' ? c.toUpperCase() : c) : undefined;
      },
      resolvedOptions() {
        const s = displayState.get(this);
        const out = { locale: s.locale, style: s.style, type: s.type, fallback: s.fallback };
        if (s.languageDisplay) out.languageDisplay = s.languageDisplay;
        return out;
      },
    });
    defineMethods(DisplayNames, localesOf());
    defineTag(DisplayNames.prototype, 'Intl.DisplayNames');

    // ---- Locale.
    const LIKELY = { en: 'Latn-US', fr: 'Latn-FR', de: 'Latn-DE', es: 'Latn-ES', it: 'Latn-IT', pt: 'Latn-BR', nl: 'Latn-NL', sv: 'Latn-SE',
      da: 'Latn-DK', nb: 'Latn-NO', fi: 'Latn-FI', pl: 'Latn-PL', cs: 'Latn-CZ', tr: 'Latn-TR', ru: 'Cyrl-RU', uk: 'Cyrl-UA', el: 'Grek-GR',
      he: 'Hebr-IL', ar: 'Arab-EG', fa: 'Arab-IR', hi: 'Deva-IN', th: 'Thai-TH', ja: 'Jpan-JP', ko: 'Kore-KR', zh: 'Hans-CN', vi: 'Latn-VN',
      id: 'Latn-ID', hu: 'Latn-HU', ro: 'Latn-RO', bg: 'Cyrl-BG', ur: 'Arab-PK' };
    const RTL = ['ar', 'he', 'fa', 'ur', 'ps', 'sd', 'ug', 'yi', 'dv', 'ckb', 'syr'];
    const localeState = new WeakMap();
    function Locale(tag, options) {
      if (!new.target) throw new TypeError("Constructor Intl.Locale requires 'new'");
      if (typeof tag !== 'string' && (typeof tag !== 'object' || tag === null)) throw new TypeError('First argument to Intl.Locale constructor can\'t be empty or missing');
      const text = canonicalTag(tag instanceof Locale ? tag.toString() : String(tag));
      options = toOptions(options);
      const u = text.indexOf('-u-');
      const base = (u < 0 ? text : text.slice(0, u)).split('-');
      const keywords = u < 0 ? {} : resolveLocale('en-u-' + text.slice(u + 3)).keywords;
      const s = { language: base[0], script: undefined, region: undefined, variants: [], keywords };
      for (const p of base.slice(1)) {
        if (p.length === 4 && /^[A-Z][a-z]{3}$/.test(p)) s.script = p;
        else if (/^([A-Z]{2}|\d{3})$/.test(p)) s.region = p;
        else s.variants.push(p);
      }
      const language = getOption(options, 'language', undefined, undefined);
      if (language !== undefined) s.language = language.toLowerCase();
      const script = getOption(options, 'script', undefined, undefined);
      if (script !== undefined) s.script = script[0].toUpperCase() + script.slice(1).toLowerCase();
      const region = getOption(options, 'region', undefined, undefined);
      if (region !== undefined) s.region = region.toUpperCase();
      for (const [option, key] of [['calendar', 'ca'], ['collation', 'co'], ['hourCycle', 'hc'], ['caseFirst', 'kf'], ['numberingSystem', 'nu']]) {
        const v = getOption(options, option, option === 'hourCycle' ? ['h11', 'h12', 'h23', 'h24'] : option === 'caseFirst' ? ['upper', 'lower', 'false'] : undefined, undefined);
        if (v !== undefined) s.keywords[key] = v;
      }
      const numeric = getOption(options, 'numeric', undefined, undefined, 'boolean');
      if (numeric !== undefined) s.keywords.kn = String(numeric);
      // The first day of the week: a weekday's name, or its number (0 and 7 Sunday).
      let firstDay = options.firstDayOfWeek;
      if (firstDay !== undefined) {
        firstDay = String(firstDay);
        if (/^[0-7]$/.test(firstDay)) firstDay = WEEKDAY_KEYS[Number(firstDay) % 7];
        if (!/^[a-z\d]{3,8}(-[a-z\d]{3,8})*$/i.test(firstDay)) throw new RangeError(`Incorrect locale information provided: ${firstDay}`);
        s.keywords.fw = firstDay.toLowerCase();
      }
      localeState.set(this, s);
    }
    const localeOf = (that) => {
      const s = localeState.get(that);
      if (!s) throw new TypeError('Method Intl.Locale.prototype method called on incompatible receiver');
      return s;
    };
    const baseName = (s) => [s.language, s.script, s.region, ...s.variants].filter(Boolean).join('-');
    const localeString = (s) => {
      const keys = Object.keys(s.keywords).sort((a, b) => (a < b ? -1 : a > b ? 1 : 0));
      return baseName(s) + (keys.length ? '-u-' + keys.map((k) => s.keywords[k] === 'true' ? k : k + '-' + s.keywords[k]).join('-') : '');
    };
    const WEEKDAY_KEYS = ['sun', 'mon', 'tue', 'wed', 'thu', 'fri', 'sat'];
    const localeGetters = {
      baseName: (s) => baseName(s), language: (s) => s.language, script: (s) => s.script, region: (s) => s.region,
      calendar: (s) => s.keywords.ca, caseFirst: (s) => s.keywords.kf, collation: (s) => s.keywords.co, firstDayOfWeek: (s) => s.keywords.fw,
      hourCycle: (s) => s.keywords.hc, numeric: (s) => s.keywords.kn === 'true', numberingSystem: (s) => s.keywords.nu,
    };
    const localeInfo = {
      textInfo: (s) => ({ direction: RTL.includes(s.language) ? 'rtl' : 'ltr' }),
      weekInfo: (s) => {
        const named = WEEKDAY_KEYS.indexOf(s.keywords.fw);
        const firstDay = named >= 0 ? named || 7 : s.region === 'US' || s.region === undefined && s.language === 'en' ? 7 : 1;
        return { firstDay, weekend: [6, 7] };
      },
      hourCycles: (s) => [s.keywords.hc ?? (s.region === 'US' || s.language === 'en' && !s.region ? 'h12' : 'h23')],
      calendars: (s) => [s.keywords.ca ?? 'gregory'], collations: (s) => [s.keywords.co ?? 'emoji', 'eor'].slice(0, s.keywords.co ? 1 : 2),
      numberingSystems: (s) => [s.keywords.nu ?? 'latn'], timeZones: () => undefined,
    };
    for (const name of Object.keys(localeGetters)) {
      defineGetter(Locale.prototype, name, function () { return localeGetters[name](localeOf(this)); });
    }
    defineMethods(Locale.prototype, {
      toString() { return localeString(localeOf(this)); },
      maximize() {
        const s = localeOf(this);
        const likely = (LIKELY[s.language] ?? 'Latn-US').split('-');
        return new Locale(localeString(Object.assign({}, s, { script: s.script ?? likely[0], region: s.region ?? likely[1] })));
      },
      minimize() {
        const s = localeOf(this);
        const likely = (LIKELY[s.language] ?? '').split('-');
        return new Locale(localeString(Object.assign({}, s, { script: s.script === likely[0] ? undefined : s.script, region: s.region === likely[1] && (s.script === undefined || s.script === likely[0]) ? undefined : s.region })));
      },
      getTextInfo() { return localeInfo.textInfo(localeOf(this)); },
      getWeekInfo() { return localeInfo.weekInfo(localeOf(this)); },
      getHourCycles() { return localeInfo.hourCycles(localeOf(this)); },
      getCalendars() { return localeInfo.calendars(localeOf(this)); },
      getCollations() { return localeInfo.collations(localeOf(this)); },
      getNumberingSystems() { return localeInfo.numberingSystems(localeOf(this)); },
      getTimeZones() { return undefined; },
    });
    defineTag(Locale.prototype, 'Intl.Locale');

    // ---- Segmenter: extended grapheme clusters (UAX #29's rules but the Indic conjuncts' and emoji's finest), words
    // (letters and digits with the apostrophes and points between them), sentences (after . ! ? and the spaces past).
    const segmenterState = new WeakMap();
    function Segmenter(locales, options) {
      if (!new.target) throw new TypeError("Constructor Intl.Segmenter requires 'new'");
      const { locale } = resolveLocale(locales);
      options = toOptions(options);
      getOption(options, 'localeMatcher', ['lookup', 'best fit'], 'best fit');
      const granularity = getOption(options, 'granularity', ['grapheme', 'word', 'sentence'], 'grapheme');
      segmenterState.set(this, { locale, granularity });
    }
    const EXTEND = /^(?:[\p{M}\u{1f3fb}-\u{1f3ff}\u{e0020}-\u{e007f}]|\u200c|\u200d)$/u; // ZWNJ and ZWJ as alternatives, each alone
    const isRegional = (cp) => cp >= 0x1f1e6 && cp <= 0x1f1ff;
    const VIRAMA = /^[्্੍્୍்్್്්္្]$/u;
    const hangul = (cp) => cp >= 0x1100 && cp <= 0x115f || cp >= 0xa960 && cp <= 0xa97c ? 'L' : cp >= 0x1160 && cp <= 0x11a7 || cp >= 0xd7b0 && cp <= 0xd7c6 ? 'V'
      : cp >= 0x11a8 && cp <= 0x11ff || cp >= 0xd7cb && cp <= 0xd7fb ? 'T' : cp >= 0xac00 && cp <= 0xd7a3 ? (cp - 0xac00) % 28 === 0 ? 'LV' : 'LVT' : '';
    function graphemeBreaks(str) {
      const breaks = [0];
      let prev = -1, prevChar = '', regional = 0, afterVirama = false, afterZwj = false;
      for (let i = 0; i < str.length;) {
        const cp = str.codePointAt(i);
        const c = String.fromCodePoint(cp);
        let join = false;
        if (prev >= 0) {
          const ph = hangul(prev), h = hangul(cp);
          if (prev === 0x0d && cp === 0x0a) join = true;
          else if (prev === 0x0d || prev === 0x0a || cp === 0x0d || cp === 0x0a || /[\p{Cc}]/u.test(prevChar) || /[\p{Cc}]/u.test(c)) join = false;
          else if (ph === 'L' && (h === 'L' || h === 'V' || h === 'LV' || h === 'LVT')) join = true;
          else if ((ph === 'LV' || ph === 'V') && (h === 'V' || h === 'T')) join = true;
          else if ((ph === 'LVT' || ph === 'T') && h === 'T') join = true;
          else if (EXTEND.test(c)) join = true;
          else if (afterZwj && /\p{Extended_Pictographic}/u.test(c)) join = true;
          else if (isRegional(prev) && isRegional(cp) && regional % 2 === 1) join = true;
          else if (afterVirama && /\p{L}/u.test(c)) join = true;
        }
        if (!join && i > 0) breaks.push(i);
        regional = isRegional(cp) ? (join ? regional + 1 : 1) : 0;
        afterVirama = VIRAMA.test(c) || afterVirama && EXTEND.test(c) && cp !== 0x200d;
        afterZwj = cp === 0x200d;
        prev = cp;
        prevChar = c;
        i += cp > 0xffff ? 2 : 1;
      }
      if (str.length) breaks.push(str.length);
      else breaks.length = 0;
      return breaks;
    }
    const WORD_CHAR = /^[\p{L}\p{Nd}\p{Nl}\p{M}\p{Pc}‍]$/u;
    function wordBreaks(str) {
      const g = graphemeBreaks(str);
      const breaks = [], wordLike = [];
      const charAt = (k) => str.slice(g[k], g[k + 1]);
      const isWord = (k) => k >= 0 && k < g.length - 1 && WORD_CHAR.test(String.fromCodePoint(charAt(k).codePointAt(0)));
      const ideograph = (k) => /^[\p{Script=Han}\p{Script=Hiragana}\p{Script=Katakana}]/u.test(charAt(k));
      for (let k = 0; k < g.length - 1;) {
        const start = k;
        if (isWord(k)) {
          k++;
          if (!ideograph(start)) {
            while (k < g.length - 1) {
              if (isWord(k) && !ideograph(k)) { k++; continue; }
              const c = charAt(k);
              // (A mark that shows nothing, a soft hyphen for one, goes with what it follows.)
              if (/^\p{Cf}$/u.test(c) && c !== '\u200B') { k++; continue; }
              // An apostrophe or a middle dot between two letters (can't; not a point nor a colon, in Chromium's rules),
              // a point, a comma or an apostrophe between two digits (3.14).
              const before = charAt(k - 1), after = charAt(k + 1);
              if (isWord(k + 1) && !ideograph(k + 1) && (/^['\u2018\u2019\xB7\u0387\u2024\u2027\uFE52]$/.test(c) && /^\p{L}/u.test(before) && /^\p{L}/u.test(after)
                || /^[.,;'\u2018\u2019\u2024\uFE52\u066C]$/.test(c) && /^\p{Nd}/u.test(before) && /^\p{Nd}/u.test(after))) { k += 2; continue; }
              break;
            }
          }
          breaks.push(g[start]);
          wordLike.push(/[\p{L}\p{N}\p{M}]/u.test(str.slice(g[start], g[k])));
        } else {
          const space = /^[^\S\r\n]/u.test(charAt(k));
          k++;
          if (space) while (k < g.length - 1 && /^\s/u.test(charAt(k)) && !/^[\r\n]/.test(charAt(k))) k++;
          breaks.push(g[start]);
          wordLike.push(false);
        }
      }
      breaks.push(str.length);
      return { breaks: str.length ? breaks : [], wordLike };
    }
    function sentenceBreaks(str) {
      const breaks = [0];
      // (A run of terminators is tried from its first one only: from each of the others the same match fails again.)
      const re = /(?<![.!?。！？])[.!?。！？]+['"’”)\]]*\s+|\n+/gu;
      let m;
      while ((m = re.exec(str))) {
        const end = m.index + m[0].length;
        if (end < str.length) breaks.push(end);
      }
      if (str.length) breaks.push(str.length);
      else breaks.length = 0;
      return breaks;
    }
    function segmentsOf(s, str) {
      if (s.granularity === 'word') return wordBreaks(str);
      return { breaks: s.granularity === 'sentence' ? sentenceBreaks(str) : graphemeBreaks(str), wordLike: null };
    }
    function segmentData(s, str, seg, k) {
      const index = seg.breaks[k];
      const data = { segment: str.slice(index, seg.breaks[k + 1]), index, input: str };
      if (seg.wordLike) data.isWordLike = seg.wordLike[k];
      return data;
    }
    const SegmentsPrototype = {};
    defineMethods(SegmentsPrototype, {
      containing(index) {
        const { s, str, seg } = segmentsState.get(this);
        let n = Math.trunc(Number(index) || 0);
        if (n < 0 || n >= str.length) return undefined;
        let k = 0;
        while (k + 1 < seg.breaks.length - 1 && seg.breaks[k + 1] <= n) k++;
        return segmentData(s, str, seg, k);
      },
      [Symbol.iterator]() {
        const { s, str, seg } = segmentsState.get(this);
        let k = 0;
        const iterator = Object.create(SegmentIteratorPrototype);
        segmentsState.set(iterator, {
          next() {
            if (k >= seg.breaks.length - 1) return { value: undefined, done: true };
            return { value: segmentData(s, str, seg, k++), done: false };
          },
        });
        return iterator;
      },
    });
    const SegmentIteratorPrototype = Object.create(Object.getPrototypeOf(Object.getPrototypeOf([][Symbol.iterator]())));
    defineMethods(SegmentIteratorPrototype, { next() { return segmentsState.get(this).next(); } });
    defineTag(SegmentIteratorPrototype, 'Segmenter String Iterator');
    const segmentsState = new WeakMap();
    defineMethods(Segmenter.prototype, {
      segment(string) {
        const s = segmenterState.get(this);
        if (!s) throw new TypeError('Method Intl.Segmenter.prototype.segment called on incompatible receiver');
        const str = String(string);
        const segments = Object.create(SegmentsPrototype);
        segmentsState.set(segments, { s, str, seg: segmentsOf(s, str) });
        return segments;
      },
      resolvedOptions() {
        const s = segmenterState.get(this);
        if (!s) throw new TypeError('Method Intl.Segmenter.prototype.resolvedOptions called on incompatible receiver');
        return { locale: s.locale, granularity: s.granularity };
      },
    });
    defineMethods(Segmenter, localesOf());
    defineTag(Segmenter.prototype, 'Intl.Segmenter');

    // ---- Intl, and the built-ins that are its (ECMA-402 replaces their definitions).
    const intl = {};
    defineMethods(intl, {
      Collator, NumberFormat, DateTimeFormat, PluralRules, RelativeTimeFormat, ListFormat, DisplayNames, DurationFormat, Locale, Segmenter,
      getCanonicalLocales(locales) { return canonicalizeLocaleList(locales); },
      supportedValuesOf(key) {
        const values = {
          calendar: ['gregory'], collation: ['default'], currency: Object.keys(CURRENCIES).sort((a, b) => (a < b ? -1 : a > b ? 1 : 0)), numberingSystem: ['latn'],
          timeZone: ZONES.split(';').map((row) => row.slice(0, row.indexOf(' '))), unit: Object.keys(UNITS).sort((a, b) => (a < b ? -1 : a > b ? 1 : 0)),
        }[String(key)];
        if (!values) throw new RangeError(`Invalid key : ${String(key)}`);
        return values.slice();
      },
    });
    defineTag(intl, 'Intl');
    for (const [ctor, length] of [[Collator, 0], [NumberFormat, 0], [DateTimeFormat, 0], [PluralRules, 0], [RelativeTimeFormat, 0], [ListFormat, 0], [DisplayNames, 2], [DurationFormat, 0], [Locale, 1], [Segmenter, 0]]) {
      Object.defineProperty(ctor, 'length', { value: length });
      Object.defineProperty(ctor, 'prototype', { writable: false, enumerable: false, configurable: false });
    }
    Object.defineProperty(G, 'Intl', { value: intl, writable: true, configurable: true, enumerable: false });

    const defaultCollator = { s: null };
    defineMethods(String.prototype, {
      localeCompare(that, locales, options) {
        if (this === undefined || this === null) throw new TypeError('String.prototype.localeCompare called on null or undefined');
        if (locales === undefined && options === undefined) {
          defaultCollator.s ??= collatorState.get(new Collator());
          return collate(defaultCollator.s, String(this), String(that));
        }
        return collate(collatorState.get(new Collator(locales, options)), String(this), String(that));
      },
    });
    const defaultNumber = { s: null };
    defineMethods(Number.prototype, {
      toLocaleString(locales, options) {
        const x = Number.prototype.valueOf.call(this);
        if (locales === undefined && options === undefined) return joinParts(numberParts(defaultNumber.s ??= numberState.get(new NumberFormat()), x));
        return joinParts(numberParts(numberState.get(new NumberFormat(locales, options)), x));
      },
    });
    if (typeof BigInt === 'function') {
      defineMethods(BigInt.prototype, {
        toLocaleString(locales, options) {
          return joinParts(numberParts(numberState.get(new NumberFormat(locales, options)), BigInt.prototype.valueOf.call(this)));
        },
      });
    }
    setLength(String.prototype.localeCompare, 1);
    setLength(Number.prototype.toLocaleString, 0);
    if (typeof BigInt === 'function') setLength(BigInt.prototype.toLocaleString, 0);
    const localeDate = (date, locales, options, required, defaults) => {
      const t = Date.prototype.getTime.call(date);
      if (Number.isNaN(t)) return 'Invalid Date';
      const f = Reflect.construct(DateTimeFormat, [locales, options, required, defaults]);
      return joinParts(dateTimeParts(dateTimeState.get(f), t));
    };
    defineMethods(Date.prototype, {
      toLocaleString(locales, options) { return localeDate(this, locales, options, 'any', 'all'); },
      toLocaleDateString(locales, options) { return localeDate(this, locales, options, 'date', 'date'); },
      toLocaleTimeString(locales, options) { return localeDate(this, locales, options, 'time', 'time'); },
    });
    for (const name of ['toLocaleString', 'toLocaleDateString', 'toLocaleTimeString']) setLength(Date.prototype[name], 0);
  })();
