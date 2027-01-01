  // ---- HTML elements: reflection, the interfaces by tag, forms, styles, dataset, focus, activation. ----
  // Declared by an earlier file of this one scope (lib.rs concatenates the files), assigned here:
  /* global attributeSteps:writable, allowConstruct:writable, retargetedActive:writable, cloningHooked:writable */
  /* global cloningSteps:writable, focusTakenOut:writable, focusDropped:writable */

  const STATE_CHECKED = 1 << 2, STATE_FOCUS = 1 << 3, STATE_HOVER = 1 << 4, STATE_ACTIVE = 1 << 5, STATE_DEFINED = 1 << 6;
  const STATE_TARGET = 1 << 7, STATE_INDETERMINATE = 1 << 8, STATE_FOCUS_VISIBLE = 1 << 9, STATE_CHECKED_DIRTY = 1 << 10;

  const getA = (e, a) => N.getAttrNS(e, '', a);
  const setA = (e, a, v) => setAttributeValue(e, a, v, null, '');
  const removeA = (e, a) => removeAttributeByName(e, a);
  const toLong = (v) => {
    const n = Number(v);
    return Number.isFinite(n) ? (Math.trunc(n) | 0) : 0;
  };
  // HTML's rules for parsing integers (leading whitespace, a sign, digits).
  function parseInteger(s) {
    const m = /^[\t\n\f\r ]*([-+]?)(\d+)/.exec(s);
    if (!m) return null;
    const n = Number.parseInt(m[2], 10) * (m[1] === '-' ? -1 : 1);
    return n >= -2147483648 && n <= 2147483647 ? n : null;
  }
  const parseNonNegative = (s) => {
    const n = parseInteger(s);
    return n === null || n < 0 ? null : n;
  };

  // Reflection: 'prop' (string attribute prop lower-cased), 'prop:type' or 'prop:type:attr'.
  //   s string, b boolean, u URL, l long, n non-negative long (unsigned long), p positive long (> 0, default 1),
  //   t a DOMTokenList (its default: the tokens it supports, for supports()), ?s a nullable string.
  function reflect(cls, specs, defaults = {}) {
    for (const spec of specs.trim().split(/\s+/)) {
      const [prop, type = 's', attr0] = spec.split(':');
      const attr = attr0 || prop.toLowerCase();
      const def = defaults[prop];
      let d;
      switch (type) {
        case 's': d = { get() { return getA(this[ID], attr) ?? ''; }, set(v) { setA(this[ID], attr, String(v)); } }; break;
        case '?s': d = { get() { return getA(this[ID], attr); }, set(v) { if (v === null) removeA(this[ID], attr); else setA(this[ID], attr, String(v)); } }; break;
        case 'b': d = { get() { return getA(this[ID], attr) !== null; }, set(v) { if (v) setA(this[ID], attr, ''); else removeA(this[ID], attr); } }; break;
        case 'u': d = {
          get() {
            const v = getA(this[ID], attr);
            if (v === null) return '';
            return addressIn(N.owner(this[ID]), v) ?? v;
          },
          set(v) { setA(this[ID], attr, String(v)); },
        }; break;
        case 'l': d = {
          get() { const n = parseInteger(getA(this[ID], attr) ?? ''); return n === null ? (def ?? 0) : n; },
          set(v) { setA(this[ID], attr, String(toLong(v))); },
        }; break;
        case 'n': d = {
          get() { const n = parseNonNegative(getA(this[ID], attr) ?? ''); return n === null ? (def ?? 0) : n; },
          set(v) {
            v = Number(v) >>> 0;
            setA(this[ID], attr, String(v > 2147483647 ? (def ?? 0) : v));
          },
        }; break;
        case 'p': d = {
          get() { const n = parseNonNegative(getA(this[ID], attr) ?? ''); return n === null || n === 0 ? (def ?? 1) : n; },
          set(v) {
            v = Number(v) >>> 0;
            if (v === 0) throw fail('IndexSizeError', 'The value must be positive.');
            setA(this[ID], attr, String(v > 2147483647 ? (def ?? 1) : v));
          },
        }; break;
        case 't': d = { get() { return tokenListOf(this[ID], attr, def); }, set(v) { setA(this[ID], attr, String(v)); } }; break;
      }
      Object.defineProperty(cls.prototype, prop, { get: d.get, set: d.set, enumerable: true, configurable: true });
    }
  }
  // ARIA's attributes as properties of every element (ARIA 1.3, "ARIA reflection"; the list is Chrome 152's, tests/aria.json):
  // strings, null for one that is not there; null or undefined takes it away, and no value is checked. (Those whose value is an
  // element or a list of them, `ariaLabelledByElements` and seven more, are not here.)
  const ARIA = (
    'Atomic AutoComplete Busy BrailleLabel BrailleRoleDescription Checked ColCount ColIndex ColSpan Current Description ' +
    'Disabled Expanded HasPopup Hidden Invalid KeyShortcuts Label Level Live Modal MultiLine MultiSelectable Orientation ' +
    'Placeholder PosInSet Pressed ReadOnly Relevant Required RoleDescription RowCount RowIndex RowSpan Selected SetSize ' +
    'Sort ValueMax ValueMin ValueNow ValueText ColIndexText RowIndexText'
  ).split(' ').map((name) => 'aria' + name).concat('role');
  // `read`: its value of what has it; `write`: its new one, null for none.
  function ariaProperties(to, read, write) {
    for (const name of ARIA) {
      const own = { get [name]() { return read(this, name); }, set [name](v) { write(this, name, v === null || v === undefined ? null : String(v)); } };
      Object.defineProperty(to, name, Object.getOwnPropertyDescriptor(own, name));
    }
    return to;
  }
  const ariaAttribute = (name) => (name === 'role' ? name : 'aria-' + name.slice(4).toLowerCase());
  ariaProperties(Element.prototype, (e, name) => getA(e[ID], ariaAttribute(name)), (e, name, v) => { if (v === null) removeA(e[ID], ariaAttribute(name)); else setA(e[ID], ariaAttribute(name), v); });
  // An enumerated attribute: its keywords (the first the canonical form of each), the missing and invalid defaults.
  function enumerated(cls, prop, attr, keywords, missing = '', invalid = missing) {
    Object.defineProperty(cls.prototype, prop, {
      get() {
        const v = getA(this[ID], attr);
        if (v === null) return missing;
        const k = asciiLower(v);
        return keywords.includes(k) ? k : invalid;
      },
      set(v) { if (v === null && missing === null) removeA(this[ID], attr); else setA(this[ID], attr, String(v)); },
      enumerable: true, configurable: true,
    });
  }

  // ---- The CSSOM's style declarations (an element's style attribute, parsed and written back). ----

  const CSS_PROPERTIES = (
    'accent-color align-content align-items align-self alignment-baseline all animation animation-composition animation-delay ' +
    'animation-direction animation-duration animation-fill-mode animation-iteration-count animation-name animation-play-state ' +
    'animation-timing-function appearance aspect-ratio backdrop-filter backface-visibility background background-attachment ' +
    'background-blend-mode background-clip background-color background-image background-origin background-position ' +
    'background-position-x background-position-y background-repeat background-size baseline-shift block-size border border-block ' +
    'border-block-color border-block-end border-block-end-color border-block-end-style border-block-end-width border-block-start ' +
    'border-block-start-color border-block-start-style border-block-start-width border-block-style border-block-width border-bottom ' +
    'border-bottom-color border-bottom-left-radius border-bottom-right-radius border-bottom-style border-bottom-width border-collapse ' +
    'border-color border-end-end-radius border-end-start-radius border-image border-image-outset border-image-repeat border-image-slice ' +
    'border-image-source border-image-width border-inline border-inline-color border-inline-end border-inline-end-color ' +
    'border-inline-end-style border-inline-end-width border-inline-start border-inline-start-color border-inline-start-style ' +
    'border-inline-start-width border-inline-style border-inline-width border-left border-left-color border-left-style border-left-width ' +
    'border-radius border-right border-right-color border-right-style border-right-width border-spacing border-start-end-radius ' +
    'border-start-start-radius border-style border-top border-top-color border-top-left-radius border-top-right-radius border-top-style ' +
    'border-top-width border-width bottom box-decoration-break box-shadow box-sizing break-after break-before break-inside caption-side ' +
    'caret-color clear clip clip-path clip-rule color color-interpolation color-interpolation-filters color-scheme column-count ' +
    'column-fill column-gap column-rule column-rule-color column-rule-style column-rule-width column-span column-width columns contain ' +
    'contain-intrinsic-block-size contain-intrinsic-height contain-intrinsic-inline-size contain-intrinsic-size contain-intrinsic-width ' +
    'container container-name container-type content content-visibility counter-increment counter-reset counter-set cursor cx cy d ' +
    'direction display dominant-baseline empty-cells field-sizing fill fill-opacity fill-rule filter flex flex-basis flex-direction flex-flow ' +
    'flex-grow flex-shrink flex-wrap float flood-color flood-opacity font font-family font-feature-settings font-kerning ' +
    'font-optical-sizing font-palette font-size font-size-adjust font-stretch font-style font-synthesis font-variant ' +
    'font-variant-alternates font-variant-caps font-variant-east-asian font-variant-ligatures font-variant-numeric ' +
    'font-variation-settings font-weight forced-color-adjust gap grid grid-area grid-auto-columns grid-auto-flow grid-auto-rows ' +
    'grid-column grid-column-end grid-column-start grid-row grid-row-end grid-row-start grid-template grid-template-areas ' +
    'grid-template-columns grid-template-rows height hyphenate-character hyphenate-limit-chars hyphens image-orientation image-rendering inline-size inset ' +
    'inset-block inset-block-end inset-block-start inset-inline inset-inline-end inset-inline-start isolation justify-content ' +
    'justify-items justify-self left letter-spacing lighting-color line-break line-height list-style list-style-image ' +
    'list-style-position list-style-type margin margin-block margin-block-end margin-block-start margin-bottom margin-inline ' +
    'margin-inline-end margin-inline-start margin-left margin-right margin-top marker marker-end marker-mid marker-start mask mask-clip ' +
    'mask-composite mask-image mask-mode mask-origin mask-position mask-repeat mask-size mask-type math-depth math-style max-block-size ' +
    'max-height max-inline-size max-width min-block-size min-height min-inline-size min-width mix-blend-mode object-fit object-position ' +
    'offset offset-distance offset-path offset-rotate opacity order orphans outline outline-color outline-offset outline-style ' +
    'outline-width overflow overflow-anchor overflow-clip-margin overflow-wrap overflow-x overflow-y overscroll-behavior ' +
    'overscroll-behavior-block overscroll-behavior-inline overscroll-behavior-x overscroll-behavior-y padding padding-block ' +
    'padding-block-end padding-block-start padding-bottom padding-inline padding-inline-end padding-inline-start padding-left ' +
    'padding-right padding-top paint-order perspective perspective-origin ' +
    'place-content place-items place-self pointer-events position print-color-adjust quotes r resize right rotate row-gap ' +
    'ruby-position rx ry scale scroll-behavior scroll-margin scroll-margin-block scroll-margin-bottom scroll-margin-inline ' +
    'scroll-margin-left scroll-margin-right scroll-margin-top scroll-padding scroll-padding-block scroll-padding-bottom ' +
    'scroll-padding-inline scroll-padding-left scroll-padding-right scroll-padding-top scroll-snap-align scroll-snap-stop ' +
    'scroll-snap-type scrollbar-color scrollbar-gutter scrollbar-width shape-image-threshold shape-margin shape-outside shape-rendering ' +
    'stop-color stop-opacity stroke stroke-dasharray stroke-dashoffset stroke-linecap stroke-linejoin stroke-miterlimit stroke-opacity ' +
    'stroke-width tab-size table-layout text-align text-align-last text-anchor text-combine-upright text-decoration ' +
    'text-decoration-color text-decoration-line text-decoration-skip-ink text-decoration-style text-decoration-thickness text-emphasis ' +
    'text-emphasis-color text-emphasis-position text-emphasis-style text-indent text-orientation text-overflow text-rendering ' +
    'text-shadow text-size-adjust text-transform text-underline-offset text-underline-position text-wrap top touch-action transform ' +
    'transform-box transform-origin transform-style transition transition-behavior transition-delay transition-duration ' +
    'transition-property transition-timing-function translate unicode-bidi user-select vector-effect vertical-align ' +
    'view-transition-name visibility white-space white-space-collapse widows width will-change word-break word-spacing ' +
    'writing-mode x y z-index zoom -webkit-box-orient ' +
    '-webkit-font-smoothing -webkit-line-clamp -webkit-tap-highlight-color ' +
    '-webkit-text-fill-color -webkit-text-stroke -webkit-text-stroke-width -webkit-text-stroke-color ' +
    '-webkit-box-align -webkit-box-pack -webkit-box-flex -webkit-user-drag ' +
    // (Those the compiler draws that were not here: a script that set one was not heard, and `in` said it was not there.)
    'app-region baseline-source -webkit-text-decorations-in-effect font-synthesis-small-caps font-synthesis-style font-synthesis-weight font-variant-emoji ' +
    'font-variant-position initial-letter object-view-box offset-anchor offset-position overflow-block overflow-inline ruby-align ' +
    'scroll-margin-block-end scroll-margin-block-start scroll-margin-inline-end scroll-margin-inline-start scroll-padding-block-end ' +
    'scroll-padding-block-start scroll-padding-inline-end scroll-padding-inline-start text-autospace text-justify text-spacing-trim ' +
    'text-wrap-mode text-wrap-style ' +
    // (And those it came to draw since: `'animationTimeline' in style` is how a page asks.)
    'anchor-name anchor-scope position-try-order animation-range animation-range-end animation-range-start animation-timeline border-shape column-height column-wrap ' +
    'corner-block-end-shape corner-block-start-shape corner-bottom-left-shape corner-bottom-right-shape corner-bottom-shape ' +
    'corner-end-end-shape corner-end-start-shape corner-inline-end-shape corner-inline-start-shape corner-left-shape ' +
    'corner-right-shape corner-shape corner-start-end-shape corner-start-start-shape corner-top-left-shape corner-top-right-shape ' +
    'corner-top-shape interpolate-size position-anchor position-area position-try position-try-fallbacks position-visibility ' +
    'scroll-marker-group scroll-timeline scroll-timeline-axis scroll-timeline-name text-box text-box-edge text-box-trim ' +
    'timeline-scope view-timeline view-timeline-axis view-timeline-inset view-timeline-name ' +
    'buffered-rendering color-rendering column-rule-break column-rule-inset column-rule-inset-cap column-rule-inset-cap-end ' +
    'column-rule-inset-cap-start column-rule-inset-end column-rule-inset-junction column-rule-inset-junction-end ' +
    'column-rule-inset-junction-start column-rule-inset-start column-rule-visibility-items dynamic-range-limit ' +
    'flex-line-count math-shift overlay page page-orientation row-rule row-rule-break row-rule-color row-rule-inset ' +
    'row-rule-inset-cap row-rule-inset-cap-end row-rule-inset-cap-start row-rule-inset-end row-rule-inset-junction ' +
    'row-rule-inset-junction-end row-rule-inset-junction-start row-rule-inset-start row-rule-style ' +
    'row-rule-visibility-items row-rule-width ruby-overhang rule rule-break rule-color rule-inset rule-inset-cap ' +
    'rule-inset-end rule-inset-junction rule-inset-start rule-overlap rule-style rule-visibility-items rule-width size ' +
    'speak text-decoration-inset text-fit view-transition-class view-transition-group').split(' ');
  // Those a browser has and this engine draws nothing of: kept and read back as any other, but not said to be there
  // (`in`, `CSS.supports`: the compiler's supported.txt), so that a page keeps what it has for a browser without them.
  const CSS_KEPT = (
    'animation-trigger caret-animation caret-shape font-language-override frame-sizing interactivity ' +
    'interest-delay interest-delay-end interest-delay-start margin-trim page-margin-safety reading-flow ' +
    'reading-order scroll-axis-lock scroll-initial-target scroll-target-group timeline-trigger ' +
    'timeline-trigger-activation-range timeline-trigger-activation-range-end timeline-trigger-activation-range-start ' +
    'timeline-trigger-active-range timeline-trigger-active-range-end timeline-trigger-active-range-start ' +
    'timeline-trigger-name timeline-trigger-source trigger-scope view-transition-scope window-drag').split(' ');
  const CSS_DRAWN = new Set(CSS_PROPERTIES), CSS_KNOWN = new Set([...CSS_PROPERTIES, ...CSS_KEPT]);
  const camel = (p) => p.replace(/^-webkit-/, 'webkit-').replace(/-([a-z])/g, (_, c) => c.toUpperCase());
  const dashed = (p) => (p.startsWith('--') ? p : p.replace(/[A-Z]/g, (c) => '-' + c.toLowerCase()).replace(/^webkit-/, '-webkit-'));

  // Whether a browser throws a value away (css.refused: the host's compiler, from Chromium's own answers): the element
  // keeps what it had, `style.left = 'NaNpx'` changes nothing. The numbers of an animated value change at each frame, not
  // its shape: an answer is kept by the shape, a number standing for all of its kind (0, whole, to one, past one). A host
  // that does not answer: the value is kept, as before.
  const VALUES_REFUSED = new Map();
  const NUMBERS = /(?<![\w#.\\]|[\w\\]-)(?:\d+\.?\d*|\.\d+)/g;
  const numberShape = (n) => { const v = Number(n); return v === 0 ? '0' : !n.includes('.') ? '1' : v <= 1 ? '.5' : '1.5'; };
  function refusedValue(name, value) {
    if (value.length > 256 || (name.charCodeAt(0) === 45 && name.charCodeAt(1) === 45)) return false;
    // (A page in quirks mode writes lengths without a unit, and colours without their #.)
    if (N.quirks(mainDocument) === 1 && /(?:^|\s)[-+.]?[\da-f][\da-f.]*(?:$|\s)/i.test(value)) return false;
    const key = name + '\n' + value.replace(NUMBERS, numberShape);
    let refused = VALUES_REFUSED.get(key);
    if (refused === undefined) {
      refused = hostCall('css.refused', key) === 'true';
      if (VALUES_REFUSED.size >= 4096) VALUES_REFUSED.clear();
      VALUES_REFUSED.set(key, refused);
    }
    return refused;
  }

  // A value whose end leaves a bracket or a string open has it closed, as the end of a text closes it: written in the style
  // attribute as it is, it would take the declarations after it.
  function endedValue(value) {
    let open = '', quote = 0;
    for (let i = 0; i < value.length; i++) {
      const c = value.charCodeAt(i);
      if (c === 92) i++;
      else if (quote) { if (c === quote) quote = 0; }
      else if (c === 34 || c === 39) quote = c;
      else if (c === 40) open = ')' + open;
      else if (c === 91) open = ']' + open;
      else if (c === 123) open = '}' + open;
      else if (open && (c === 41 || c === 93 || c === 125)) open = open.slice(1);
    }
    return quote || open ? value + (quote ? String.fromCharCode(quote) : '') + open : value;
  }

  // Properties by their old names (`-webkit-box-shadow`, `grid-gap`, `page-break-after`): another name of the property,
  // which is what is kept, listed and written; what each reads otherwise in its value is said in the compiler's
  // old_names.rs, whose table this is (OLD_NAMES).
  const RENAMED = new Map(OLD_NAMES.trim().split('\n').map((line) => { const [old, name, rule] = line.split(' '); return [old, { name, rule }]; }));
  // What a computed value is called by an old name.
  const OLD_WORDS = { '-webkit-text-orientation': { mixed: 'vertical-right' }, 'page-break-after': { page: 'always' }, 'page-break-before': { page: 'always' },
    '-webkit-column-break-after': { column: 'always' }, '-webkit-column-break-before': { column: 'always' } };
  const standardName = (name) => RENAMED.get(name)?.name ?? name;
  const propertyName = (property) => (property.startsWith('--') ? property : standardName(property.toLowerCase()));
  // Those with a value of their own in a style, next to the new name's (its computed value is one).
  const OWN_NAMES = new Set(['-webkit-box-decoration-break', '-webkit-text-orientation', '-webkit-writing-mode']);
  const isRenamed = (name) => RENAMED.has(name) && !OWN_NAMES.has(name);
  const declaredName = (property) => { const name = property.startsWith('--') ? property : property.toLowerCase(); return isRenamed(name) ? standardName(name) : name; };
  // What a script names a property by, found once (it writes the same few at each frame of an animation): its name here, the old
  // name it is said by, whether it is one of its page's own, and whether there is none of that name.
  const namedBy = new Map();
  function namedAs(property) {
    const known = namedBy.get(property);
    if (known) return known;
    const custom = property.startsWith('--'), old = custom ? '' : property.toLowerCase(), name = declaredName(property);
    const found = { custom, old, name, by: !custom && old !== name, unknown: !custom && !CSS_KNOWN.has(name) && !/^-(webkit|moz|ms|o)-/.test(name) };
    if (namedBy.size < 2048) namedBy.set(property, found);
    return found;
  }
  // Shorthands of old that say less than the property they are of: their value is not read as its.
  const READ_APART = new Set(['after', 'before', 'inside'].flatMap((at) => [`page-break-${at}`, `-webkit-column-break-${at}`]));
  // A declaration by an old name: drawn by the new one, read back from what was written (the last two, for `css.read`).
  const renamed = (old, said, value, important) => [standardName(old), value, important, old, said];
  const asWritten = (decls) => (decls.some((d) => d.length > 3) ? decls.map((d) => (d.length > 3 ? [d[3], d[4], d[2]] : d)) : decls);
  // Those the host gives (`css.read`), to be a style's own.
  const taken = (list) => list.map((d) => (isRenamed(d[0]) ? renamed(d[0], d[1], renamedValue(d[0], d[1]) ?? d[1], d[2]) : d));
  function renamedValue(old, value) {
    const rule = RENAMED.get(old)?.rule;
    if (!rule || /^(?:inherit|initial|unset|revert|revert-layer|revert-rule)$/i.test(value) || /(?:^|[\s,(])(?:var|env|attr|if|--[\w-]+)\(/i.test(value)) return value;
    const each = (change) => splitValue(value, ',').map((part) => change(part.trim())).join(', ');
    const parts = (text) => splitValue(text, ' ').map((part) => part.trim()).filter(Boolean);
    const word = value.toLowerCase();
    switch (rule) {
      // (Of the last layer alone.)
      case 'twice': { const all = splitValue(value, ',').map((part) => part.trim()), part = all.pop(); return [...all, parts(part).length === 1 && /^(?:[-+.\d]|calc\()/i.test(part) ? `${part} ${part}` : part].join(', '); }
      case 'slash': return !value.includes('/') && parts(value).length === 2 ? parts(value).join(' / ') : value;
      case 'box': return each((part) => (/^(?:content|padding|border)$/i.test(part) ? `${part}-box` : part));
      case 'pixels': return /^[-+]?(?:\d+\.?\d*|\.\d+)(?:e[-+]?\d+)?$/i.test(value) ? `${value}px` : /^calc\([-+*/().\d\s]*\)$/i.test(value) ? `calc(1px * (${value.slice(5, -1)}))` : value;
      case 'turned': return word === 'sideways-right' ? 'sideways' : word === 'vertical-right' ? 'mixed' : value;
      default: // page, column, avoid
        if (word === 'auto' || word === 'avoid') return value;
        if (rule !== 'avoid' && word === 'always') return rule;
        return rule === 'page' && (word === 'left' || word === 'right') ? value : null;
    }
  }

  // Declarations of a style attribute: [[name, value, important]], tolerant to errors like CSS's parser.
  function parseDeclarations(text) {
    const out = [];
    let i = 0;
    const n = text.length;
    while (i < n) {
      // A declaration up to a ';' outside parentheses and strings.
      let depth = 0, quote = '', j = i;
      for (; j < n; j++) {
        const c = text[j];
        if (quote) {
          if (c === '\\') j++;
          else if (c === quote) quote = '';
        } else if (c === '"' || c === "'") quote = c;
        else if (c === '(' || c === '[' || c === '{') depth++;
        else if ((c === ')' || c === ']' || c === '}') && depth > 0) depth--;
        else if (c === ';' && depth === 0) break;
      }
      const decl = text.slice(i, j);
      i = j + 1;
      const colon = decl.indexOf(':');
      if (colon < 0) continue;
      let name = decl.slice(0, colon).trim();
      let value = decl.slice(colon + 1).trim();
      if (!name.startsWith('--')) name = name.toLowerCase();
      if (!name) continue;
      let important = false;
      const m = /!\s*important\s*$/i.exec(value);
      if (m) {
        important = true;
        value = value.slice(0, m.index).trim();
      }
      if (value === '' && !name.startsWith('--')) continue;
      let old = null, said = value;
      if (isRenamed(name)) {
        old = name;
        value = renamedValue(name, value);
        name = standardName(name);
        if (value === null) continue;
      }
      if (!name.startsWith('--') && !CSS_KNOWN.has(name) && !/^-(webkit|moz|ms|o)-/.test(name)) continue;
      value = endedValue(value);
      if (refusedValue(name, value)) continue;
      const k = out.findIndex((d) => d[0] === name);
      if (k >= 0 && out[k][2] && !important) continue;
      if (k >= 0) out.splice(k, 1);
      out.push(old ? renamed(old, endedValue(said), value, important) : [name, value, important]);
    }
    return out;
  }
  // A value as a browser writes it back, where that is not what was written: its numbers in six digits, a `stroke-dasharray`'s
  // commas, the sides and the corners of an `inset()` said once. (For a host that does not say: `css.read`.)
  const LONG_NUMBER = /\d\.\d{3,}|\d{5,}\.\d|\d[eE][-+]?\d/;
  const SHAPED = new Set(['clip-path', 'offset-path', 'shape-outside', 'object-view-box']);
  function readBack(name, value) {
    if (name.startsWith('--') || value.includes('var(')) return value;
    let said = value;
    if (LONG_NUMBER.test(value)) {
      // (Not in a string, an address, a colour's `#` or a name.)
      said = value.replace(/"(?:[^"\\]|\\.)*"|'(?:[^'\\]|\\.)*'|url\([^)]*\)|#[\w-]+|-?[A-Za-z_][\w-]*|(?:\d+\.?\d*|\.\d+)(?:[eE][-+]?\d+)?/g, (part) => {
        if (!/^[\d.]/.test(part) || (!part.includes('.') && !/e/i.test(part))) return part;
        const n = Number(part), text = n.toPrecision(6);
        return Math.abs(n) >= 999999.5 ? `${Number(text).toExponential().replace(/e\+(\d)$/, 'e+0$1')}` : String(Number(text));
      });
    }
    if (name === 'stroke-dasharray') return splitValue(said.replace(/,/g, ' '), ' ').filter(Boolean).join(', ');
    if (SHAPED.has(name) && /(?:inset|rect|xywh)\(/.test(said)) {
      const once = (text) => { const s = splitValue(text, ' ').filter(Boolean).map((side) => (side === '0' ? '0px' : side)); return s.length > 4 ? text.trim() : sidesOf([s[0], s[1] ?? s[0], s[2] ?? s[0], s[3] ?? s[1] ?? s[0]]); };
      return said.replace(/\b(inset|rect|xywh)\(([^()]*)\)/, (whole, shape, inside) => {
        const [sides, round] = inside.split(' round ');
        const written = shape === 'inset' ? once(sides) : sides.trim();
        if (round === undefined) return `${shape}(${written})`;
        const [across, down] = round.split('/').map(once);
        const corners = down === undefined || down === across ? across : `${across} / ${down}`;
        return corners === '0px' ? `${shape}(${written})` : `${shape}(${written} round ${corners})`;
      });
    }
    return said;
  }
  // ---- A style read back. ----
  // The page is drawn from what was written; what a script reads of it is as a browser keeps it (CSSOM §6.7): each value in
  // one writing, a shorthand by its longhands (the compiler's written.rs, asked by `css.read`). What says itself already, a
  // length, a keyword, a move, is read here.
  let shorthands;
  // Each shorthand's longhands; none for a host that does not say.
  function shorthandTable() {
    if (!shorthands) {
      const lines = hostCall('css.shorthands', '');
      shorthands = new Map(typeof lines === 'string' ? lines.split('\n').map((line) => { const [name, ...of] = line.split(' '); return [name, of]; }) : []);
    }
    return shorthands;
  }
  const longhandsOf = (name) => shorthandTable().get(name) ?? [name];
  // Whether two properties say something of the same one.
  function overlaps(a, b) {
    if (a === b) return true;
    const of = shorthandTable().get(a), other = shorthandTable().get(b);
    return of ? (other ? of.some((x) => other.includes(x)) : of.includes(b)) : other ? other.includes(a) : false;
  }
  const PLAIN_LENGTHS = new Set(('left top right bottom width height min-width min-height max-width max-height margin-top margin-right margin-bottom margin-left ' +
    'padding-top padding-right padding-bottom padding-left font-size letter-spacing flex-basis row-gap column-gap stroke-dashoffset').split(' '));
  const PLAIN_NUMBERS = new Set('opacity z-index order flex-grow flex-shrink line-height'.split(' '));
  const PLAIN_WORDS = new Set('display visibility position pointer-events cursor box-sizing float overflow-x overflow-y user-select will-change'.split(' '));
  const PLAIN_NUMBER = '(?:0|-?[1-9]\\d{0,5}|-?(?!0\\.0000)(?:0|[1-9]\\d{0,5})\\.\\d{0,8}[1-9])';
  const PLAIN_LENGTH = `${PLAIN_NUMBER}(?:px|%|em|rem|vw|vh)`;
  const IS_LENGTH = new RegExp(`^${PLAIN_LENGTH}$`), IS_NUMBER = new RegExp(`^${PLAIN_NUMBER}$`), IS_WORD = /^(?:none|block|flex|grid|inline|inline-block|inline-flex|contents|hidden|visible|absolute|relative|fixed|static|sticky|auto|all|default|pointer|text|move|grab|grabbing|border-box|content-box|left|right|scroll|clip|transform|opacity)$/;
  const PLAIN_MOVE = `(?:translate(?:3d|X|Y|Z)?\\(${PLAIN_LENGTH}(?:, ${PLAIN_LENGTH})*\\)|scale(?:X|Y)?\\(${PLAIN_NUMBER}(?:, ${PLAIN_NUMBER})?\\)|rotate\\(${PLAIN_NUMBER}deg\\))`;
  const IS_MOVE = new RegExp(`^${PLAIN_MOVE}(?: ${PLAIN_MOVE})*$`);
  const PLAIN_COLORS = new Set('color background-color border-top-color border-right-color border-bottom-color border-left-color outline-color'.split(' '));
  const PLAIN_LEVEL = '(?:\\d|[1-9]\\d|1\\d\\d|2[0-4]\\d|25[0-5])';
  const IS_COLOR = new RegExp(`^(?:rgb\\(${PLAIN_LEVEL}, ${PLAIN_LEVEL}, ${PLAIN_LEVEL}\\)|black|white|red|green|blue|gray|yellow|orange|transparent)$`);
  // A number of six digits at most, as a browser writes it (a script's have all of theirs: `0.4123711340206186`).
  const shortened = (value) => (value.includes('.') ? value.replace(/\d*\.\d+/g, (number) => (+number >= 1e-4 ? String(+(+number).toPrecision(6)) : number)) : value);
  // How a value is read back, where that is seen from it; null where the host is asked.
  function plainOf(name, value) {
    if (name.startsWith('--')) return value;
    const said = shortened(value);
    if (PLAIN_LENGTHS.has(name)) return IS_LENGTH.test(said) || said === 'auto' ? said : null;
    if (PLAIN_NUMBERS.has(name)) return IS_NUMBER.test(said) ? said : null;
    if (PLAIN_COLORS.has(name)) return IS_COLOR.test(said) ? said : null;
    if (name === 'transform') return said === 'none' || IS_MOVE.test(said) ? said : null;
    if (name === 'margin' || name === 'padding') {
      const sides = said.split(' ');
      if (sides.length > 4 || !sides.every((side) => IS_LENGTH.test(side))) return null;
      if (sides.length === 4 && sides[3] === sides[1]) sides.pop();
      if (sides.length === 3 && sides[2] === sides[0]) sides.pop();
      if (sides.length === 2 && sides[1] === sides[0]) sides.pop();
      return sides.join(' ');
    }
    return PLAIN_WORDS.has(name) && IS_WORD.test(said) ? said : null;
  }
  // The same of a whole style: what a shorthand may say together with others is not (`top`, `right`, `bottom` and `left`).
  const IN_GROUPS = /^(?:top|margin(?:-top)?|padding(?:-top)?|row-gap|overflow-x|flex-grow|border-top-color)$/;
  function plainStyle(decls) {
    let groups = false, text = '';
    for (const d of decls) {
      const said = d.length > 3 ? null : plainOf(d[0], d[1]);
      if (said === null) return null;
      if (IN_GROUPS.test(d[0])) groups = true;
      text += `${text && ' '}${d[0]}: ${said}${d[2] ? ' !important' : ''};`;
    }
    return !groups || decls.length < 2 ? text : null;
  }
  // What the host says of a style, kept as long as it says the same: its text, its longhands, its properties asked for.
  function styleSaid(s) {
    if (s.said && s.said.of === s.decls && s.said.count === s.version) return s.said;
    const all = hostJson('css.read', hostStringify({ d: asWritten(s.decls) }));
    const text = all ? all.t : serializeDeclarations(s.decls.map(([k, v, imp]) => [k, readBack(k, v), imp]));
    return s.said = { of: s.decls, count: s.version, text, list: all?.l, values: new Map() };
  }
  function propertySaid(s, name) {
    const said = styleSaid(s);
    let one = said.values.get(name);
    if (!one) said.values.set(name, one = hostJson('css.read', hostStringify({ d: asWritten(s.decls), p: name })) ?? ['', false]);
    return one;
  }
  // The property `name` of a style: its value and whether it is important, or null when nothing says it.
  function propertyOf(s, asked) {
    const name = declaredName(asked), d = s.decls.find((x) => x[0] === name);
    if (name.startsWith('--')) return d ? [d[1], d[2]] : null;
    const others = s.decls.length > (d ? 1 : 0) && s.decls.some((x) => x !== d && (x[0] === 'all' || overlaps(x[0], name)));
    if (!others) {
      if (!d) return null;
      const said = d.length < 4 ? plainOf(name, d[1]) : null;
      if (said !== null) return [said, d[2]];
    }
    return styleSaid(s).list ? propertySaid(s, READ_APART.has(asked) ? asked : name) : d ? [readBack(name, d[1]), d[2]] : null;
  }
  // Its longhands, in their order: names, values, importance.
  function longhandList(s) {
    const table = s.decls.length ? shorthandTable() : null;
    return s.decls.some((d) => table.has(d[0])) ? styleSaid(s).list ?? s.decls : s.decls;
  }
  const serializeDeclarations = (decls) => decls.map(([k, v, imp]) => `${k}: ${v}${imp ? ' !important' : ''};`).join(' ');

  const NONE = Object.freeze([]);
  const styleState = new WeakMap(); // declaration -> { element, text, decls, computed }
  class CSSStyleDeclaration {
    constructor() { throw new TypeError('Illegal constructor'); }
    get cssText() {
      const decls = declarations(this), s = styleState.get(this);
      return s.computed ? serializeDeclarations(decls) : plainStyle(decls) ?? styleSaid(s).text;
    }
    set cssText(v) {
      const s = styleState.get(this);
      if (s.readOnly) throw fail('NoModificationAllowedError', 'The declaration is read-only.');
      s.decls = parseDeclarations(v === null ? '' : String(v));
      writeStyle(this);
    }
    get length() { return declarationList(this).length; }
    item(index) { const d = declarationList(this)[index >>> 0]; return d ? d[0] : ''; }
    getPropertyValue(property) {
      const name = propertyName(String(property));
      const { value } = styleState.get(this);
      if (value) {
        const said = value(name);
        return OLD_WORDS[property]?.[said] ?? said;
      }
      declarations(this);
      return propertyOf(styleState.get(this), String(property))?.[0] ?? '';
    }
    getPropertyPriority(property) {
      if (styleState.get(this).readOnly) return '';
      declarations(this);
      property = String(property);
      return propertyOf(styleState.get(this), property.startsWith('--') ? property : property.toLowerCase())?.[1] ? 'important' : '';
    }
    setProperty(property, value, priority = '') {
      const s = styleState.get(this);
      if (s.readOnly) throw fail('NoModificationAllowedError', 'The declaration is read-only.');
      property = String(property);
      const { custom, old, name, by, unknown } = namedAs(property);
      if (unknown) return;
      // (A custom property may be empty: written with a space alone.)
      const given = value === null || value === undefined ? '' : String(value);
      value = given.trim();
      if (value === '' && (given === '' || !custom)) return void this.removeProperty(property);
      priority = String(priority);
      if (priority !== '' && priority.toLowerCase() !== 'important') return;
      const said = value;
      if (by) value = renamedValue(old, value);
      let norm = value === null ? null : normalizeValue(name, value);
      if (norm === null) return;
      norm = endedValue(norm);
      if (refusedValue(name, norm)) return;
      const imp = priority !== '', one = by ? renamed(old, endedValue(said), norm, imp) : [name, norm, imp];
      const decls = declarations(this);
      let k = -1;
      for (let i = 0; i < decls.length; i++) {
        if (decls[i][0] === name) { k = i; break; }
      }
      // (One that says something of the same after it, or as important as it is not: each longhand by itself, for the cascade.)
      // (Written again among the same ones: found once.)
      const alone = custom || decls.length === (k >= 0 ? 1 : 0) || k >= 0 && s.alone?.of === decls && s.alone.names.has(name);
      const others = alone ? NONE : decls.filter((d, i) => i !== k && overlaps(d[0], name));
      if (!others.length && !alone) {
        if (s.alone?.of !== decls) s.alone = { of: decls, names: new Set() };
        s.alone.names.add(name);
      } else if (k < 0 && others.length) s.alone = undefined;
      if (others.length && (k >= 0 || others.some((d) => d[2] !== imp))) {
        const list = taken(styleSaid(s).list ?? decls).filter((d) => d[1] !== ''), at = list.findIndex((d) => d[0] === name);
        s.decls = at < 0 ? [...list, one] : list.map((d, i) => (i === at ? one : d));
      } else if (k >= 0) {
        if (decls[k][1] === norm && decls[k][2] === imp && decls[k][3] === one[3] && decls[k][4] === one[4]) return;
        decls[k] = one;
      } else {
        decls.push(one);
      }
      writeStyle(this);
      // A lone surrogate is kept by the JS string, not by the attribute (U+FFFD there, wtf8.rs): read back from it.
      if (!wellFormed(norm)) s.dirty = true;
    }
    removeProperty(property) {
      const s = styleState.get(this);
      if (s.readOnly) throw fail('NoModificationAllowedError', 'The declaration is read-only.');
      const name = declaredName(String(property));
      const decls = declarations(this);
      const k = decls.findIndex((x) => x[0] === name);
      const others = decls.length > (k >= 0 ? 1 : 0) && !name.startsWith('--') && decls.some((d, i) => i !== k && overlaps(d[0], name));
      if (k < 0 && !others) return '';
      const old = propertyOf(s, name)?.[0] ?? '';
      // (A longhand of a shorthand written: the others are left.)
      const gone = others ? longhandsOf(name) : null, list = others ? styleSaid(s).list : null;
      s.decls = list ? taken(list).filter((d) => !gone.includes(d[0])) : decls.filter((_, i) => i !== k);
      writeStyle(this);
      return old;
    }
    get parentRule() { return null; }
    get cssFloat() { return this.getPropertyValue('float'); }
    set cssFloat(v) { this.setProperty('float', v); }
    *[Symbol.iterator]() { for (const d of declarationList(this)) yield d[0]; }
  }
  // What a browser keeps of a value set by script: numbers alone are only for unitless properties.
  const UNITLESS = new Set(['opacity', 'z-index', 'flex', 'flex-line-count', 'reading-order', 'flex-grow', 'flex-shrink', 'order', 'line-height', 'font-weight', 'zoom',
    'orphans', 'widows', 'column-count', 'fill-opacity', 'stroke-opacity', 'stop-opacity', 'flood-opacity', 'stroke-miterlimit',
    'animation-iteration-count', 'tab-size', 'hyphenate-limit-chars', 'scale', 'line-clamp', '-webkit-line-clamp', 'grid-row', 'grid-column', 'grid-row-start',
    'grid-row-end', 'grid-column-start', 'grid-column-end', 'grid-area', 'math-depth', 'shape-image-threshold', 'aspect-ratio',
    'animation', 'baseline-shift', 'border-image', 'border-image-outset', 'border-image-slice', 'border-image-width', 'columns', 'cx', 'cy',
    'font-size-adjust', 'initial-letter', 'r', 'rx', 'ry', 'stroke-dasharray', 'stroke-dashoffset', 'stroke-width', 'x', 'y',
    '-webkit-box-flex', '-webkit-box-ordinal-group', '-webkit-border-image', '-webkit-mask-box-image', '-webkit-mask-box-image-outset', '-webkit-mask-box-image-slice', '-webkit-mask-box-image-width']);
  // (Bound now: a page replacing String.prototype.isWellFormed later changes nothing here.)
  const wellFormed = typeof String.prototype.isWellFormed === 'function'
    ? Function.prototype.call.bind(String.prototype.isWellFormed)
    : (text) => !/[\uD800-\uDFFF]/.test(text);
  function normalizeValue(name, value) {
    if (name.charCodeAt(0) === 45 && name.charCodeAt(1) === 45) return value;
    const len = value.length;
    if (len > 0) {
      const last = value.charCodeAt(len - 1);
      // Bare numeric literals must end in '.' (46) or '0'..'9' (48..57); values like '440px', '100%', 'none' skip regex.
      if (last !== 46 && (last < 48 || last > 57)) return value;
    }
    if (/^-?(\d+(?:\.\d*)?|\.\d+)(e[-+]?\d+)?$/i.test(value)) {
      if (UNITLESS.has(name)) return String(Number(value));
      return Number(value) === 0 ? '0px' : null;
    }
    return value;
  }
  // The properties by every name script uses (backgroundColor, background-color, webkitTransform, WebkitTransform):
  // a declaration is a proxy reading them from this table (one table, not a getter and setter per property).
  const CSS_NAMES = new Map();
  for (const p of CSS_PROPERTIES) {
    CSS_NAMES.set(camel(p), p);
    if (p.startsWith('-webkit-')) CSS_NAMES.set('W' + camel(p).slice(1), p);
    if (p.includes('-')) CSS_NAMES.set(p, p);
  }
  for (const [old, { name }] of RENAMED) {
    const script = old.startsWith('-epub-') ? old.slice(1).replace(/-([a-z])/g, (_, c) => c.toUpperCase()) : camel(old);
    for (const written of [old, script, old.startsWith('-') ? script[0].toUpperCase() + script.slice(1) : script]) CSS_NAMES.set(written, OWN_NAMES.has(old) ? old : name);
  }
  const INDEX = /^(0|[1-9]\d*)$/;
  const styleHandler = {
    get(t, k, r) {
      if (typeof k === 'string' && !(k in t)) {
        const p = CSS_NAMES.get(k);
        if (p) return CSSStyleDeclaration.prototype.getPropertyValue.call(r, p);
        if (INDEX.test(k)) return declarationList(declarationOfTarget.get(t))[k]?.[0];
      }
      return Reflect.get(t, k, r);
    },
    set(t, k, v, r) {
      if (typeof k === 'string' && !(k in t)) {
        const p = CSS_NAMES.get(k);
        if (p) { CSSStyleDeclaration.prototype.setProperty.call(r, p, v); return true; }
      }
      return Reflect.set(t, k, v, r);
    },
    has(t, k) { return (typeof k === 'string' && CSS_NAMES.has(k)) || k in t; },
    getOwnPropertyDescriptor(t, k) {
      if (typeof k === 'string' && CSS_NAMES.has(k) && !(k in t)) return { value: CSSStyleDeclaration.prototype.getPropertyValue.call(declarationOfTarget.get(t), CSS_NAMES.get(k)), writable: true, enumerable: true, configurable: true };
      return Reflect.getOwnPropertyDescriptor(t, k);
    },
  };
  const declarationOfTarget = new WeakMap();
  function makeDeclaration(state) {
    const target = Object.create(CSSStyleDeclaration.prototype);
    const decl = new Proxy(target, styleHandler);
    styleState.set(target, state);
    styleState.set(decl, state);
    declarationOfTarget.set(target, decl);
    return decl;
  }
  function declarations(decl) {
    const s = styleState.get(decl);
    if (s.computed) return s.computed();
    if (s.element && s.dirty) {
      s.dirty = false;
      const text = getA(s.element, 'style') ?? '';
      if (text !== s.text) {
        s.text = text;
        s.decls = parseDeclarations(text);
      }
    }
    return s.decls;
  }
  function declarationList(decl) {
    const decls = declarations(decl), s = styleState.get(decl);
    return s.computed ? decls : longhandList(s);
  }
  // The elements whose attribute has what a script wrote, not yet as it is read: said anew before it is (`settleStyle`).
  // Nothing of it is looked at when it is written: an animation writes a hundred of them at each frame, and reads none.
  const unsettled = new Map(); // element -> its style's state
  const MOST_UNSETTLED = 16384;
  function sayAnew(id, s, of = s) {
    unsettled.delete(id);
    s.waits = false;
    const plain = plainStyle(of.decls);
    if (plain === s.text) return;
    // (The element of that number is another since.)
    if (N.getAttrNS(id, '', 'style') !== s.text) return;
    const { text, list } = plain === null ? styleSaid(of) : { text: plain, list: NONE };
    if (!list || text === s.text) return;
    N.setAttrNS(id, '', '\u0001:style', text);
    s.text = text;
  }
  settleStyle = (id) => { const s = unsettled.size && unsettled.get(id); if (s) sayAnew(id, s); };
  settleStyles = () => { for (const [id, s] of unsettled) sayAnew(id, s); };
  function writeStyle(decl) {
    const s = styleState.get(decl);
    if (!s.element) {
      s.version = (s.version ?? 0) + 1;
      return;
    }
    const text = serializeDeclarations(s.decls);
    // (What an observer is told it said before is as it was read.)
    const heard = observesOldValues();
    if (heard && s.waits && !s.plain) sayAnew(s.element, s, { decls: parseDeclarations(s.text) });
    s.text = text;
    s.dirty = false;
    s.version = (s.version ?? 0) + 1;
    s.writing = true;
    try { setA(s.element, 'style', text); } finally { s.writing = false; }
    s.plain = heard && plainStyle(s.decls) === text;
    if (s.waits) return;
    if (unsettled.size >= MOST_UNSETTLED) settleStyles();
    s.waits = true;
    unsettled.set(s.element, s);
  }
  // (By the element's wrapper, which each declaration holds: `pins`, perNode.)
  const styles = new WeakMap();
  {
    const prevStyleAttr = attributeSteps;
    attributeSteps = (e, local, ns, old, value) => {
      if (ns === null && local === 'style') {
        const w = liveWrapper(e);
        const decl = w && styles.get(w);
        if (decl) {
          const st = styleState.get(decl);
          if (st && !st.writing) st.dirty = true;
        }
      }
      prevStyleAttr(e, local, ns, old, value);
    };
  }
  const styleOf = (id) => perNode(styles, id, () => makeDeclaration({ element: id, text: null, dirty: true, writing: false, decls: [] }));
  // getComputedStyle's resolved values. A host that compiles the page answers each longhand (`computed`: the compiler's
  // resolved.rs), one property at a time (a script reads a few of an element's 200), kept until something changes, as the
  // boxes are; the shorthands, the logical properties and the aliases are written here from the longhands. Another host's
  // answers (`style`, `overflow`) are read as before (`computedDeclarations`).
  const PHYSICAL = ['top', 'right', 'bottom', 'left'];
  const CORNERS = ['top-left', 'top-right', 'bottom-right', 'bottom-left'];
  // Each logical property's physical one, left to right then right to left (the lines are laid out horizontal).
  const LOGICAL = new Map();
  for (const [axis, start, end] of [['inline', 'left', 'right'], ['block', 'top', 'bottom']]) {
    const mirrored = axis === 'inline';
    for (const [edge, a, b] of [['start', start, end], ['end', end, start]]) {
      const put = (logical, write) => LOGICAL.set(logical, [write(a), write(mirrored ? b : a)]);
      for (const box of ['margin', 'padding', 'scroll-margin', 'scroll-padding']) put(`${box}-${axis}-${edge}`, (s) => `${box}-${s}`);
      put(`inset-${axis}-${edge}`, (s) => s);
      put(`border-${axis}-${edge}`, (s) => `border-${s}`);
      for (const part of ['width', 'style', 'color']) put(`border-${axis}-${edge}-${part}`, (s) => `border-${s}-${part}`);
    }
    const size = mirrored ? 'width' : 'height';
    for (const limit of ['', 'min-', 'max-', 'contain-intrinsic-']) LOGICAL.set(`${limit}${axis}-size`, [limit + size, limit + size]);
    LOGICAL.set(`overscroll-behavior-${axis}`, Array(2).fill(`overscroll-behavior-${mirrored ? 'x' : 'y'}`));
  }
  for (const [block, y] of [['start', 'top'], ['end', 'bottom']]) {
    for (const [inline, x, mirror] of [['start', 'left', 'right'], ['end', 'right', 'left']]) {
      LOGICAL.set(`border-${block}-${inline}-radius`, [`border-${y}-${x}-radius`, `border-${y}-${mirror}-radius`]);
    }
  }
  // A value taken apart at its spaces, or its commas, outside parentheses and strings.
  function splitValue(text, at) {
    const out = [];
    let depth = 0, quote = '', from = 0;
    for (let i = 0; i < text.length; i++) {
      const c = text[i];
      if (quote) {
        if (c === '\\') i++;
        else if (c === quote) quote = '';
      } else if (c === '"' || c === "'") quote = c;
      else if (c === '(') depth++;
      else if (c === ')') depth--;
      else if (c === at && depth === 0) { out.push(text.slice(from, i).trim()); from = i + 1; }
    }
    out.push(text.slice(from).trim());
    return out;
  }
  const pairOf = (a, b) => (a === b ? a : `${a} ${b}`);
  const sidesOf = ([top, right, bottom, left]) => (right !== left ? `${top} ${right} ${bottom} ${left}`
    : top !== bottom ? `${top} ${right} ${bottom}` : pairOf(top, right));
  const present = (...parts) => parts.filter(Boolean).join(' ');
  const SHORTHANDS = new Map();
  const shorthand = (names, write) => { for (const name of names.split(' ')) SHORTHANDS.set(name, (v) => write(v, name)); };
  shorthand('margin padding scroll-margin scroll-padding', (v, name) => sidesOf(PHYSICAL.map((s) => v(`${name}-${s}`))));
  shorthand('inset', (v) => sidesOf(PHYSICAL.map(v)));
  shorthand('border-width border-style border-color', (v, name) => sidesOf(PHYSICAL.map((s) => v(`border-${s}-${name.slice(7)}`))));
  shorthand('border-top border-right border-bottom border-left outline', (v, name) => present(v(`${name}-width`), v(`${name}-style`), v(`${name}-color`)));
  // (Each gap's own; no style is not said.)
  shorthand('column-rule', (v) => {
    const [widths, styles, colors] = ['width', 'style', 'color'].map((part) => splitValue(v(`column-rule-${part}`), ','));
    const of = (list, i) => list[i % list.length];
    // (A repeated one: the others are repeated with it.)
    const repeated = (one) => /^repeat\(([^,]+), ?(.*)\)$/.exec(one);
    return widths.map((width, i) => {
      const all = [width, of(styles, i), of(colors, i)], times = all.map(repeated).find(Boolean);
      const [w, style, color] = all.map((one) => repeated(one)?.[2] ?? one);
      const line = present(w, style !== 'none' && style, color);
      return times ? `repeat(${times[1]}, ${line})` : line;
    }).join(', ');
  });
  const same = (values) => (values.every((x) => x === values[0]) ? values[0] : '');
  shorthand('border', (v) => same(PHYSICAL.map((s) => v(`border-${s}`))));
  shorthand('border-inline border-block', (v, name) => same([v(`${name}-start`), v(`${name}-end`)]));
  shorthand('margin-inline margin-block padding-inline padding-block inset-inline inset-block scroll-margin-inline scroll-margin-block ' +
    'scroll-padding-inline scroll-padding-block', (v, name) => pairOf(v(`${name}-start`), v(`${name}-end`)));
  shorthand('border-inline-width border-inline-style border-inline-color border-block-width border-block-style border-block-color',
    (v, name) => { const [, axis, part] = name.split('-'); return pairOf(v(`border-${axis}-start-${part}`), v(`border-${axis}-end-${part}`)); });
  shorthand('border-radius', (v) => {
    const corners = CORNERS.map((c) => splitValue(v(`border-${c}-radius`), ' '));
    const x = sidesOf(corners.map((c) => c[0])), y = sidesOf(corners.map((c) => c[1] ?? c[0]));
    return x === y ? x : `${x} / ${y}`;
  });
  shorthand('border-image', (v) => (v('border-image-source') === 'none' ? 'none'
    : `${v('border-image-source')} ${v('border-image-slice')} / ${v('border-image-width')} / ${v('border-image-outset')} ${v('border-image-repeat')}`));
  shorthand('overflow overscroll-behavior', (v, name) => pairOf(v(`${name}-x`), v(`${name}-y`)));
  shorthand('gap', (v) => pairOf(v('row-gap'), v('column-gap')));
  shorthand('place-content place-items place-self', (v, name) => pairOf(v(`align-${name.slice(6)}`), v(`justify-${name.slice(6)}`)));
  shorthand('flex', (v) => present(v('flex-grow'), v('flex-shrink'), v('flex-basis')));
  shorthand('flex-flow', (v) => present(v('flex-direction'), v('flex-wrap')));
  shorthand('columns', (v) => {
    const width = v('column-width'), count = v('column-count'), height = v('column-height');
    const across = present(width !== 'auto' && width, count !== 'auto' && count) || 'auto';
    return !height || height === 'auto' ? across : `${across} / ${height}`;
  });
  shorthand('list-style', (v) => present(v('list-style-position'), v('list-style-image'), v('list-style-type')));
  shorthand('container', (v) => (v('container-type') === 'normal' ? v('container-name') : `${v('container-name')} / ${v('container-type')}`));
  shorthand('-webkit-text-stroke', (v) => present(v('-webkit-text-stroke-width'), v('-webkit-text-stroke-color')));
  shorthand('text-decoration', (v) => {
    const thickness = v('text-decoration-thickness'), style = v('text-decoration-style'), color = v('text-decoration-color');
    const line = v('text-decoration-line');
    return present(line !== 'none' && line, thickness !== 'auto' && thickness, style !== 'solid' && style, color !== v('color') && color) || 'none';
  });
  shorthand('text-wrap', (v) => (v('text-wrap-mode') === 'nowrap' ? 'nowrap' : v('text-wrap-style') === 'auto' ? 'wrap' : v('text-wrap-style')));
  const STRETCHES = { '50%': 'ultra-condensed', '62.5%': 'extra-condensed', '75%': 'condensed', '87.5%': 'semi-condensed', '112.5%': 'semi-expanded',
    '125%': 'expanded', '150%': 'extra-expanded', '200%': 'ultra-expanded' };
  shorthand('font', (v) => {
    const style = v('font-style'), caps = v('font-variant-caps'), weight = v('font-weight'), line = v('line-height');
    // (What the shorthand cannot say makes it say nothing.)
    if (!['normal', 'small-caps'].includes(caps) || v('font-variant-numeric') !== 'normal' || v('font-variant-ligatures') !== 'normal') return '';
    return present(style !== 'normal' && style, caps === 'small-caps' && caps, weight !== '400' && weight, STRETCHES[v('font-stretch')],
      v('font-size') + (line === 'normal' ? '' : ` / ${line}`), v('font-family'));
  });
  shorthand('background', (v) => {
    const layers = Object.fromEntries(['image', 'repeat', 'attachment', 'position', 'size', 'origin', 'clip'].map((p) => [p, splitValue(v(`background-${p}`), ',')]));
    // (A list shorter than the pictures' goes on from its start.)
    const of = (part, i) => layers[part][i % layers[part].length];
    return layers.image.map((image, i) => present(i === layers.image.length - 1 && v('background-color'), image, of('repeat', i), of('attachment', i),
      `${of('position', i)} / ${of('size', i)}`, of('origin', i), of('clip', i))).join(', ');
  });
  shorthand('background-position-x background-position-y', (v, name) => splitValue(v('background-position'), ',')
    .map((p) => splitValue(p, ' ')[name.endsWith('x') ? 0 : 1] ?? '50%').join(', '));
  shorthand('transition', (v) => {
    const [durations, easings, delays, behaviors] = ['duration', 'timing-function', 'delay', 'behavior'].map((p) => splitValue(v(`transition-${p}`) || 'normal', ','));
    return splitValue(v('transition-property'), ',').map((property, i) => {
      const duration = durations[i % durations.length], easing = easings[i % easings.length], delay = delays[i % delays.length];
      const behavior = behaviors[i % behaviors.length];
      const times = present((duration !== '0s' || delay !== '0s') && duration, easing !== 'ease' && easing, delay !== '0s' && delay, behavior !== 'normal' && behavior);
      return present((property !== 'all' || !times) && property, times);
    }).join(', ');
  });
  shorthand('animation', (v) => {
    const parts = [['duration', '0s'], ['timing-function', 'ease', /^(?:ease(?:-in|-out|-in-out)?|linear|step-(?:start|end))$/], ['delay', '0s'],
      ['iteration-count', '1', /^infinite$/], ['direction', 'normal', /^(?:normal|(?:alternate-)?reverse|alternate)$/],
      ['fill-mode', 'none', /^(?:forwards|backwards|both)$/], ['play-state', 'running', /^(?:running|paused)$/]]
      .map(([p, initial, words]) => [splitValue(v(`animation-${p}`), ','), initial, words]);
    return splitValue(v('animation-name'), ',').map((name, i) => {
      // (One of no name says nothing of it; one named as a word of another part has that part said before it.)
      const [duration, ...rest] = parts.map(([list, initial, words]) => { const x = list[i % list.length]; return x === initial && !words?.test(name) ? '' : x; });
      return present(duration || (rest[1] && '0s'), ...rest, name !== 'none' && name) || 'none';
    }).join(', ');
  });
  // The grid lines: an end left out when it is what its start says of it (CSS Grid 1 §8.4).
  const implied = (start) => (/^-?\d|^auto$|^span$|\s/.test(start) ? 'auto' : start);
  const linesOf = (lines) => {
    while (lines.length > 1 && lines[lines.length - 1] === implied(lines[lines.length === 4 ? 1 : lines.length === 3 ? 0 : 0])) lines.pop();
    return lines.join(' / ');
  };
  shorthand('grid-row grid-column', (v, name) => linesOf([v(`${name}-start`), v(`${name}-end`)]));
  shorthand('grid-area', (v) => linesOf([v('grid-row-start'), v('grid-column-start'), v('grid-row-end'), v('grid-column-end')]));
  // What the compiler does not read, at its initial value.
  const UNREAD = new Map(Object.entries({ 'text-decoration-skip-ink': 'auto', 'transition-behavior': 'normal', 'animation-composition': 'replace',
    'text-size-adjust': 'auto', 'text-emphasis-style': 'none', 'text-orientation': 'mixed',
    'scrollbar-gutter': 'auto', 'column-fill': 'balance', 'column-span': 'none', 'math-style': 'normal', 'image-orientation': 'from-image',
    'box-decoration-break': 'slice', 'forced-color-adjust': 'auto' }));
  // How a property is written from the longhands (`v` gives each); undefined for a longhand.
  function composed(name) {
    const write = SHORTHANDS.get(name);
    if (write) return write;
    const logical = LOGICAL.get(name);
    if (logical) return (v) => v(logical[v('direction') === 'rtl' ? 1 : 0]);
  }
  // The addresses in a value against the page's own, as the browser has them.
  const withAddresses = (value, id) => (value.includes('url("') ? value.replace(/url\("((?:[^"\\]|\\.)*)"\)/g, (whole, address) => {
    if (address.startsWith('#') || /^data:/i.test(address)) return whole;
    try { return `url("${new URL(address, documentBaseURL(N.owner(id))).href}")`; } catch { return whole; }
  }) : value);
  function resolvedStyle(id, pseudo) {
    const own = ownResolvedStyle(id, pseudo);
    // (Of the page the element is in now: `getComputedStyle` of one of another page of this world.)
    const of = () => layoutPage(id)?.resolvedStyle(id, pseudo) ?? own;
    return { readOnly: true, computed: () => of().computed(), value: (name) => of().value(name) };
  }
  function ownResolvedStyle(id, pseudo) {
    const ask = (name) => { const h = N.hostId(id); return numberIsNaN(h) ? undefined : hostJson('computed', `${h}\t${pseudo}\t${name}`); };
    // The values known since the last change; `own`: a host that does not resolve them, whose answers are these declarations.
    const kept = () => {
      if (!layoutCacheOn || shadowIncludingRoot(id) !== N.main()) return { values: new Map(), own: null };
      let of = computedDeclsCache.get(id);
      if (!of) computedDeclsCache.set(id, of = new Map());
      let known = of.get(pseudo);
      if (!known) of.set(pseudo, known = { values: new Map(), own: null });
      return known;
    };
    const older = (known) => known.own ?? (known.own = pseudo ? [] : computedDeclarations(id));
    const valueIn = (known, name) => {
      const hit = known.values.get(name);
      if (hit !== undefined) return hit;
      const write = composed(name);
      if (write && !known.own) valueIn(known, 'display'); // (Whether the host answers.)
      let found;
      if (write && !known.own) found = write((longhand) => valueIn(known, longhand));
      else {
        found = known.own ? undefined : ask(name);
        if (typeof found !== 'string') return older(known).find((d) => d[0] === name)?.[1] ?? '';
        found = found === '' ? UNREAD.get(name) ?? '' : withAddresses(found, id);
      }
      known.values.set(name, found);
      return found;
    };
    const value = (name) => {
      if (!isConnected(id)) return '';
      forceLayout();
      return valueIn(kept(), name);
    };
    const computed = () => {
      if (!isConnected(id)) return [];
      forceLayout();
      const all = ask('');
      if (!all || typeof all !== 'object') return older(kept());
      return Object.entries(all).map(([name, v]) => [name, withAddresses(v, id), false]).sort((a, b) => (a[0] < b[0] ? -1 : 1));
    };
    return { readOnly: true, computed, value };
  }
  // By the element's wrapper, each pseudo-element's under its name.
  const computedStyles = new WeakMap();
  function computedStyle(id, pseudo = '') {
    const w = wrap(id);
    let of = computedStyles.get(w);
    if (!of) computedStyles.set(w, of = new Map());
    let decl = of.get(pseudo);
    if (!decl) {
      of.set(pseudo, decl = makeDeclaration(resolvedStyle(id, pseudo)));
      pins.set(decl, w);
    }
    return decl;
  }
  function computedDeclarations(id) {
    // What the host's layout resolves (used margins, borders, paddings: the page laid out first, as for the boxes)
    // wins over the element's own style, which says the rest.
    const answer = hostJson('style', String(N.hostId(id)));
    const own = getA(id, 'style') ? parseDeclarations(getA(id, 'style')) : [];
    if (answer && typeof answer === 'object') {
      for (const [k, v] of Object.entries(answer)) {
        const at = own.findIndex((d) => d[0] === k);
        if (at >= 0) own[at] = [k, String(v), false];
        else own.push([k, String(v), false]);
      }
    }
    if (!own.some((d) => d[0] === 'display')) own.push(['display', defaultDisplay(id), false]);
    if (!own.some((d) => d[0] === 'visibility')) own.push(['visibility', 'visible', false]);
    // Zoom: 1, Chromium's initial value, whatever the style says: the core applies none (the compiler leaves `zoom`
    // out), so 1 is what the page is drawn at and what its boxes measure. VS Code multiplies a menu's anchor by every
    // ancestor's zoom unless it reads '1' (getDomNodeZoomLevel): with '' its gear's menu opened at 0,0.
    const zoomAt = own.findIndex((d) => d[0] === 'zoom');
    if (zoomAt >= 0) own[zoomAt] = ['zoom', '1', false];
    else own.push(['zoom', '1', false]);
    // Overflow as the element's style computes it, both axes (the core keeps one value): the host's `overflow`, known
    // before any layout (the core's number); from a host without it, the layout's: visible for a box that does not
    // scroll, auto for one that does. Bootstrap's ScrollSpy watches the viewport when its element's overflow-y is
    // visible, the element otherwise.
    const overflow = ['overflow', 'overflow-x', 'overflow-y'].filter((p) => !own.some((d) => d[0] === p));
    if (overflow.length) {
      const h = N.hostId(id);
      const kind = numberIsNaN(h) ? undefined : hostJson('overflow', String(h));
      const l = typeof kind === 'number' ? null : layoutOf(id);
      const laid = typeof kind === 'number' ? ['visible', 'hidden', 'scroll', 'auto', 'clip'][kind] ?? 'visible' : l && l.flags & 1 ? 'auto' : 'visible';
      const ownValue = (p) => own.find((d) => d[0] === p)?.[1];
      const both = ownValue('overflow')?.trim().split(/\s+/);
      const x = ownValue('overflow-x') ?? both?.[0] ?? laid;
      const y = ownValue('overflow-y') ?? both?.[1] ?? both?.[0] ?? laid;
      for (const p of overflow) own.push([p, p === 'overflow-x' ? x : p === 'overflow-y' ? y : x === y ? x : x + ' ' + y, false]);
    }
    return own;
  }
  const INLINE = new Set(['a', 'abbr', 'b', 'bdi', 'bdo', 'br', 'cite', 'code', 'data', 'dfn', 'em', 'i', 'img', 'kbd', 'label', 'mark', 'q',
    's', 'samp', 'small', 'span', 'strong', 'sub', 'sup', 'time', 'u', 'var', 'wbr', 'input', 'button', 'select', 'textarea', 'svg']);
  function defaultDisplay(id) {
    if (getA(id, 'hidden') !== null) return 'none';
    const local = localNameOf(id);
    if (['script', 'style', 'template', 'head', 'meta', 'link', 'title', 'noscript'].includes(local)) return 'none';
    if (local === 'li') return 'list-item';
    if (local === 'table') return 'table';
    if (local === 'tr') return 'table-row';
    if (local === 'td' || local === 'th') return 'table-cell';
    return INLINE.has(local) ? 'inline' : 'block';
  }

  // ---- dataset (DOMStringMap). ----

  class DOMStringMap {
    constructor() { throw new TypeError('Illegal constructor'); }
  }
  const datasets = new WeakMap(); // element's wrapper -> its dataset
  const datasetOf = (id) => perNode(datasets, id, () => makeDataset(id));
  function makeDataset(id) {
    let d;
    const toAttr = (key) => 'data-' + key.replace(/[A-Z]/g, (c) => '-' + c.toLowerCase());
    const toKey = (attr) => attr.slice(5).replace(/-([a-z])/g, (_, c) => c.toUpperCase());
    const keys = () => {
      const out = [];
      for (let i = 0, n = N.attrCount(id); i < n; i++) {
        const name = N.attrAt(id, i, 4);
        if (name.startsWith('data-') && !N.attrAt(id, i, 0) && !/[A-Z]/.test(name)) out.push(toKey(name));
      }
      return out;
    };
    d = new Proxy(Object.create(DOMStringMap.prototype), {
      get(t, key) {
        if (typeof key !== 'string' || key in t) return Reflect.get(t, key);
        const v = getA(id, toAttr(key));
        return v === null ? undefined : v;
      },
      set(t, key, value) {
        if (typeof key !== 'string') return Reflect.set(t, key, value);
        if (/-[a-z]/.test(key)) throw fail('SyntaxError', `'${key}' is not a valid dataset key.`);
        const attr = toAttr(key);
        if (!validAttributeName(attr)) throw fail('InvalidCharacterError', `'${attr}' is not a valid attribute name.`);
        setA(id, attr, String(value));
        return true;
      },
      deleteProperty(t, key) {
        if (typeof key === 'string') removeA(id, toAttr(key));
        return true;
      },
      has(t, key) { return typeof key === 'string' ? getA(id, toAttr(key)) !== null || key in t : key in t; },
      ownKeys() { return keys(); },
      getOwnPropertyDescriptor(t, key) {
        if (typeof key !== 'string') return undefined;
        const v = getA(id, toAttr(key));
        return v === null ? undefined : { value: v, writable: true, enumerable: true, configurable: true };
      },
    });
    return d;
  }

  // ---- HTMLElement. ----

  let constructCustom = (_self, _newTarget) => { throw new TypeError('Illegal constructor'); };
  class HTMLElement extends Element {
    constructor() {
      allowConstruct++;
      try { super(); } finally { allowConstruct--; }
      return constructCustom(this, new.target);
    }
    get innerText() { return innerTextOf(this[ID]); }
    set innerText(v) { setInnerText(this[ID], v === null ? '' : String(v)); }
    get outerText() { return innerTextOf(this[ID]); }
    set outerText(v) {
      const id = this[ID];
      if (!N.parent(id)) throw fail('NoModificationAllowedError', 'The element has no parent.');
      const fragment = N.createFragment(N.owner(id));
      textWithBreaks(fragment, v === null ? '' : String(v));
      replaceChildId(id, fragment, N.parent(id));
    }
    get dataset() { return datasetOf(this[ID]); }
    get style() { return styleOf(this[ID]); }
    set style(v) { styleOf(this[ID]).cssText = v; }
    get tabIndex() {
      const n = parseInteger(getA(this[ID], 'tabindex') ?? '');
      if (n !== null) return n;
      return focusableByDefault(this[ID]) ? 0 : -1;
    }
    set tabIndex(v) { setA(this[ID], 'tabindex', String(toLong(v))); }
    click() { clickElement(this, false); }
    focus(options) { focusElement(this[ID], focusedStill(options)); }
    blur() { if (focused === this[ID]) focusElement(0); }
    get isContentEditable() { return editMode(this[ID]) !== ''; }
    get contentEditable() {
      const v = getA(this[ID], 'contenteditable');
      if (v === null) return 'inherit';
      const k = asciiLower(v);
      return k === '' || k === 'true' ? 'true' : k === 'false' ? 'false' : k === 'plaintext-only' ? 'plaintext-only' : 'inherit';
    }
    set contentEditable(v) {
      const k = asciiLower(String(v));
      if (k === 'inherit') removeA(this[ID], 'contenteditable');
      else if (k === 'true' || k === 'false' || k === 'plaintext-only') setA(this[ID], 'contenteditable', k);
      else throw fail('SyntaxError', 'contentEditable is true, false, plaintext-only or inherit.');
    }
    // From the layout (ABI 26) when the host gives it: the core's offset parent, its root read as body (the CSSOM's
    // rule); null for body, html, a fixed box and one with no box.
    get offsetParent() {
      const id = this[ID];
      if (!isConnected(id)) return null;
      const l = layoutOf(id);
      if (!l) return wrap(N.parent(id) || 0);
      if (isHtml(id, 'body') || isHtml(id, 'html') || l.offsetParent < 0) return null;
      const p = N.byHostId(l.offsetParent);
      if (!p) return null;
      if (isHtml(p, 'html')) {
        const doc = N.owner(id);
        const body = N.elements(doc, 1, 'body')[0];
        return body ? wrap(body) : wrap(p);
      }
      return wrap(p);
    }
    // (The body's own are 0: what is in it is told from the page's corner, its margin in it.)
    get offsetTop() { if (isHtml(this[ID], 'body')) return 0; const l = layoutOf(this[ID]); return Math.round(l ? l.offsetY : boxOf(this[ID]).top); }
    get offsetLeft() { if (isHtml(this[ID], 'body')) return 0; const l = layoutOf(this[ID]); return Math.round(l ? l.offsetX : boxOf(this[ID]).left); }
    get offsetWidth() { const l = layoutOf(this[ID]); return Math.round(l ? l.width : boxOf(this[ID]).width); }
    get offsetHeight() { const l = layoutOf(this[ID]); return Math.round(l ? l.height : boxOf(this[ID]).height); }
    get hidden() {
      const v = getA(this[ID], 'hidden');
      return v === null ? false : asciiLower(v) === 'until-found' ? 'until-found' : true;
    }
    set hidden(v) {
      if (v === 'until-found') setA(this[ID], 'hidden', 'until-found');
      else if (v) setA(this[ID], 'hidden', '');
      else removeA(this[ID], 'hidden');
    }
    get accessKeyLabel() { return ''; }
    attachInternals() { return attachInternals(this[ID]); }
    showPopover(options) { showPopover(this[ID], idOf(options?.source ?? null) || 0, 'showPopover'); }
    hidePopover() { if (popoverReady(this[ID], true, 'hidePopover')) hidePopover(this[ID], true, true, null); }
    togglePopover(options) {
      const id = this[ID], given = typeof options === 'object' && options !== null;
      const force = given ? options.force : options;
      const shown = popoverOpen.has(id);
      popoverReady(id, shown, 'togglePopover');
      if (shown && !force) hidePopover(id, true, true, null);
      else if (!shown && (force === undefined || force)) showPopover(id, given ? idOf(options.source ?? null) || 0 : 0, 'togglePopover');
      return popoverOpen.has(id);
    }
    get autofocus() { return getA(this[ID], 'autofocus') !== null; }
    set autofocus(v) { if (v) setA(this[ID], 'autofocus', ''); else removeA(this[ID], 'autofocus'); }
  }
  reflect(HTMLElement, 'title lang accessKey:s:accesskey nonce inert:b translate:s draggable:s spellcheck:s autocapitalize ' +
    'enterKeyHint:s:enterkeyhint inputMode:s:inputmode writingSuggestions:s:writingsuggestions');
  enumerated(HTMLElement, 'dir', 'dir', ['ltr', 'rtl', 'auto']);
  enumerated(HTMLElement, 'popover', 'popover', ['auto', 'manual', 'hint'], null, 'manual');
  Object.defineProperty(HTMLElement.prototype, 'translate', {
    get() {
      for (let e = this[ID]; e && N.kind(e) === 1; e = N.parent(e)) {
        const v = getA(e, 'translate');
        if (v !== null && (asciiLower(v) === 'yes' || v === '')) return true;
        if (v !== null && asciiLower(v) === 'no') return false;
      }
      return true;
    },
    set(v) { setA(this[ID], 'translate', v ? 'yes' : 'no'); },
    enumerable: true, configurable: true,
  });
  Object.defineProperty(HTMLElement.prototype, 'draggable', {
    get() {
      const v = asciiLower(getA(this[ID], 'draggable') ?? '');
      if (v === 'true') return true;
      if (v === 'false') return false;
      return isHtml(this[ID], 'img') || (isHtml(this[ID], 'a') && getA(this[ID], 'href') !== null);
    },
    set(v) { setA(this[ID], 'draggable', v ? 'true' : 'false'); },
    enumerable: true, configurable: true,
  });
  Object.defineProperty(HTMLElement.prototype, 'spellcheck', {
    get() {
      for (let n = this[ID]; n && N.kind(n) === 1; n = N.parent(n)) {
        const v = asciiLower(getA(n, 'spellcheck') ?? 'default');
        if (v === 'false') return false;
        if (v === 'true' || v === '') return true;
      }
      return true;
    },
    set(v) { setA(this[ID], 'spellcheck', v ? 'true' : 'false'); },
    enumerable: true, configurable: true,
  });
  // The states an element is in that no attribute tells, in words, for `:state()` and `:user-valid`: kept by the tree for the
  // selectors scripts ask, told to the host for the style sheets'. By element: a set of them.
  const statedOf = new Map();
  let fieldChanges = 0; // How many times something of a field changed that no change of the document says (`tellFields`).
  function setStated(id, word, on) {
    fieldChanges++;
    const words = statedOf.get(id);
    if ((words?.has(word) ?? false) === on) return;
    if (!words) statedOf.set(id, new Set([word]));
    else if (on) words.add(word);
    else if (words.delete(word) && !words.size) statedOf.delete(id);
    N.setAttrNS(id, '', '\u0002:states', [...(statedOf.get(id) ?? [])].join(' '));
    tellStated(id);
  }
  const tellStated = (id) => { hostProperty(id, 'states', statedOf.has(id) ? [...statedOf.get(id)].join(' ') : null); };
  // A field its user has changed, or whose form was to be sent (`:user-valid`, `:user-invalid`): so until its form is reset.
  const isField = (id) => isHtml(id, 'input') || isHtml(id, 'select') || isHtml(id, 'textarea');
  function changedByUser(id) { if (isField(id)) setStated(id, 'user', true); }
  // The states a custom element says it is in (`ElementInternals.states`), each a word (its spaces are written U+0001).
  const customStates = new WeakMap(); // CustomStateSet -> [its element, its names]
  let makingStates = false;
  class CustomStateSet {
    constructor() { if (!makingStates) throw new TypeError('Illegal constructor'); }
    get size() { return customStates.get(this)[1].size; }
    has(name) { return customStates.get(this)[1].has(String(name)); }
    add(name) {
      const [id, names] = customStates.get(this);
      name = String(name);
      names.add(name);
      setStated(id, stateWord(name), true);
    }
    delete(name) {
      const [id, names] = customStates.get(this);
      name = String(name);
      if (!names.delete(name)) return false;
      setStated(id, stateWord(name), false);
      return true;
    }
    clear() { for (const name of [...customStates.get(this)[1]]) this.delete(name); }
    forEach(callback, thisArg) { for (const name of customStates.get(this)[1]) callback.call(thisArg, name, name, this); }
    entries() { return customStates.get(this)[1].entries(); }
    keys() { return this.values(); }
    values() { return customStates.get(this)[1].values(); }
    [Symbol.iterator]() { return this.values(); }
  }
  const stateWord = (name) => `state(${name.replace(/[\t\n\f\r ]/g, '\u0001')})`;
  function statesFor(id) {
    makingStates = true;
    try { const states = new CustomStateSet(); customStates.set(states, [id, new Set()]); return states; } finally { makingStates = false; }
  }
  const internals = new WeakMap(); // element's wrapper -> its ElementInternals
  const internalsOf = new WeakMap(); // ElementInternals -> [its element, its states, what it says of its role and state (a Map)]
  let makingInternals = false;
  // (Its part in a form is not done: what it is told of a value or a validity goes nowhere.)
  class ElementInternals {
    constructor() { if (!makingInternals) throw new TypeError("Failed to construct 'ElementInternals': Illegal constructor"); }
    get form() { return wrap(formOwner(internalsOf.get(this)[0])); }
    get willValidate() { return false; }
    get validity() { return validityOf(internalsOf.get(this)[0]); }
    get validationMessage() { return ''; }
    get labels() { return staticList([]); }
    get states() { return internalsOf.get(this)[1]; }
    get shadowRoot() { const sr = shadowOf.get(internalsOf.get(this)[0]); return sr ? wrap(sr) : null; }
    checkValidity() { return true; }
    reportValidity() { return true; }
    setFormValue(value) {}
    setValidity(flags) {}
  }
  // (Kept there: no attribute of its element's is written.)
  ariaProperties(ElementInternals.prototype, (i, name) => internalsOf.get(i)[2].get(name) ?? null, (i, name, v) => internalsOf.get(i)[2].set(name, v));
  function attachInternals(id) {
    if (internals.has(wrap(id))) throw fail('NotSupportedError', 'ElementInternals were already attached.');
    makingInternals = true;
    let i;
    try { i = new ElementInternals(); } finally { makingInternals = false; }
    internalsOf.set(i, [id, statesFor(id), new Map()]);
    perNode(internals, id, () => i);
    return i;
  }

  // innerText (no layout: a block's text on its own lines, <br> a line break).
  function innerTextOf(id) {
    if (!isConnected(id)) return N.string(id, 4);
    let out = '';
    const walk = (n) => {
      for (let c = N.first(n); c; c = N.next(c)) {
        const k = N.kind(c);
        if (k === 3 || k === 4) out += N.string(c, 3).replace(/[\t\n\r ]+/g, ' ');
        else if (k === 1) {
          const local = localNameOf(c);
          if (local === 'br') { out += '\n'; continue; }
          if (['script', 'style', 'template', 'head', 'noscript'].includes(local) || getA(c, 'hidden') !== null) continue;
          const block = !INLINE.has(local);
          if (block && out && !out.endsWith('\n')) out += '\n';
          walk(c);
          if (block && out && !out.endsWith('\n')) out += '\n';
        }
      }
    };
    walk(id);
    // Each line without the spaces around it, then no line break at either end.
    return stripEnds(out.split('\n').map((line) => stripEnds(line, / /)).join('\n'), /\n/);
  }
  function textWithBreaks(parent, text) {
    const doc = N.owner(parent);
    const lines = text.replace(/\r\n?/g, '\n').split('\n');
    lines.forEach((line, i) => {
      if (i > 0) N.insert(parent, N.createElement(doc, HTML_NS, 'br'), 0);
      if (line) N.insert(parent, N.createText(doc, 3, line), 0);
    });
  }
  function setInnerText(id, text) {
    const fragment = N.createFragment(N.owner(id));
    textWithBreaks(fragment, text);
    replaceAll(N.first(fragment) ? fragment : 0, id);
  }

  // ---- Focus. ----

  // (`focusShadowed`: in a shadow tree.)
  let focused = 0, focusShadowed = false;
  const holdsFocus = (node) => focused !== 0 && (N.contains(node, focused) || (focusShadowed && hostIncludingInclusiveAncestor(node, focused)));
  // Where Tab goes on from when nothing has the focus: what had it last, the text pressed, or the place of what was taken
  // out (`gone`: `at` is what comes before it). Blink's sequential focus navigation starting point.
  let focusStart = null;
  const FOCUSABLE = new Set(['button', 'input', 'select', 'textarea', 'iframe', 'object', 'embed', 'summary']);
  function focusableByDefault(id) {
    if (N.ns(id) !== 1) return false;
    const local = localNameOf(id);
    if (FOCUSABLE.has(local)) return !(local === 'input' && asciiLower(getA(id, 'type') ?? '') === 'hidden');
    if ((local === 'a' || local === 'area') && getA(id, 'href') !== null) return true;
    // (By a press or a script; Tab goes to what it holds: focusNext, 09-host.js.)
    return local === 'dialog' && getA(id, 'open') !== null;
  }
  function isFocusable(id) {
    if (!id || N.kind(id) !== 1 || !isConnected(id)) return false;
    return takesFocus(id) && !isInert(id);
  }
  function takesFocus(id) {
    if (isDisabledControl(id)) return false;
    if (selectPopup && isHtml(id, 'option') && inPicker(id)) return true;
    if (getA(id, 'tabindex') !== null && parseInteger(getA(id, 'tabindex')) !== null) return true;
    // (A link being edited is text: it takes no focus from its editor, and is not followed.)
    if (focusableByDefault(id)) return !['a', 'area'].includes(localNameOf(id)) || !editingHost(id);
    const v = getA(id, 'contenteditable');
    return v !== null && asciiLower(v) !== 'false';
  }
  // Whether what a script focuses matches `:focus-visible` (its ring), as Blink: unless a press (`pressed`) was the last
  // of the user's to move the focus, with no key since (`keyed`).
  const focusRing = { pressed: false, keyed: false };
  const isEdited = (id) => N.ns(id) === 1 && ['input', 'textarea', 'select'].includes(localNameOf(id));
  // A key pressed: what has the focus shows it from now on.
  function keyShowsFocus({ key, ctrlKey, altKey, metaKey }) {
    if (ctrlKey || altKey || metaKey || ['Shift', 'Control', 'Alt', 'Meta', 'CapsLock'].includes(key)) return;
    focusRing.keyed = true;
    if (!focused || N.matches(focused, ':focus-visible')) return;
    N.setState(focused, STATE_FOCUS_VISIBLE, true);
    const h = N.hostId(focused);
    if (!numberIsNaN(h)) hostCall('focus', `${h} visible`);
  }
  // The focus and the pages in pages. What an iframe shows has it or has not (`pageFocus`; a window's own page has it, but
  // from when an iframe that held it is taken out to the next thing that takes it: Blink has no focused frame then): its
  // window hears `focus` and `blur` for it, and so does the window around, as the focus goes into the iframe or leaves it;
  // the iframe element hears of it only from a script that focuses it (Blink's FocusController, asked of Chromium 152).
  let pageFocus = true;
  let frameHeard = false;
  const showsPage = (id) => id !== 0 && isHtml(id, 'iframe');
  function windowFocus(on) { fireEvent(G, new FocusEvent(on ? 'focus' : 'blur')); }
  // The host's word: the page around gave the focus to this page's iframe, or took it.
  function givePageFocus(on) {
    if (on) {
      if (!pageFocus) { pageFocus = true; windowFocus(true); }
      return;
    }
    // (With it in an iframe of its own, its window has heard already.)
    const further = showsPage(focused);
    if (further) focusDropped(focused); else if (focused) focusElement(0);
    if (pageFocus) { pageFocus = false; if (!further) windowFocus(false); }
  }
  // `preventScroll` of a FocusOptions.
  function focusedStill(options) {
    if (options === undefined || options === null) return false;
    if (typeof options !== 'object' && typeof options !== 'function') throw new TypeError("Failed to execute 'focus' on 'HTMLElement': The provided value is not of type 'FocusOptions'.");
    return !!options.preventScroll;
  }
  // (`still`: the page is not scrolled to it. `by`: 'press' or 'tab' when the user moves the focus; a script does otherwise.)
  function focusElement(id, still = false, by) {
    if (id) {
      id = focusedFor(id, by);
      if (!id) return;
    }
    if (id === focused) return;
    if (by && by !== 'gone') focusRing.pressed = by === 'press';
    if (selectPopup && selectPopup.id !== id && !(id && inPicker(id))) closeSelectPopup();
    if (message && message.id !== id) closeMessage();
    invalidateLayoutCache();
    settleComposition();
    const old = focused, enters = showsPage(id), left = showsPage(old), told = !left || frameHeard;
    // (From one iframe to another, moved there by the user: the focus is never in this window. A script's goes through it.)
    const across = left && enters && !!by;
    // (A page that takes it itself, its script's or a press's: the page around is told by the host.)
    const lost = !pageFocus && !frameWorld;
    if (id && !pageFocus) { pageFocus = true; if (!lost || !enters) windowFocus(true); }
    if (old) {
      N.setState(old, STATE_FOCUS | STATE_FOCUS_VISIBLE, false);
      focused = 0;
      // (Not an iframe whose page took it, or that Tab came to: this page's own focus had been elsewhere.)
      if (told) focusStart = { at: wrap(old), gone: false };
      // (The host's focus goes too, its :focus and :focus-within with it: before the events, whose handlers may focus
      // something else. Nothing to say when another element of the host's takes it.)
      if (!id || numberIsNaN(N.hostId(id))) hostCall('blur', '');
      commitTyped(old);
      if (left && by !== 'gone' && !across) windowFocus(true);
      if (told) {
        // (Where the focus goes or comes from is said of an iframe that a script focused alone.)
        const to = enters && by ? 0 : id;
        fireFocus(old, 'blur', to);
        fireFocus(old, 'focusout', to);
      }
    }
    if (id) {
      focused = id;
      focusShadowed = shadowRoots.has(N.root(id));
      // (An iframe is never `:focus`: its page has it.)
      if (!enters) N.setState(id, STATE_FOCUS, true);
      const edited = isEdited(id), ring = !enters && by !== 'press' && (!focusRing.pressed || focusRing.keyed);
      if (edited || ring) N.setState(id, STATE_FOCUS_VISIBLE, true);
      const h = N.hostId(id);
      // (A field always shows it: for the host, `visible` is one that Tab reached, whose text it selects.)
      const typed = isTextField(id) || isHtml(id, 'input') && ['date', 'month', 'week', 'time', 'datetime-local'].includes(inputType(id));
      if (!numberIsNaN(h)) hostCall('focus', (typed ? by === 'tab' : ring) ? `${h} visible` : String(h));
      // (Tab selects what an input holds; the caret of a text area, or of what a script or a press focuses, is where it was.)
      if (isTextField(id)) {
        if (by === 'tab' && isHtml(id, 'input')) selectInField(id, 0, fieldText(id).length, 'none', SELECT);
        else showSelection(id);
        // (Told each time, moved or not.)
        tellSelection(id, MOVED);
      }
      // (Before its events: their handlers find the page where it goes.)
      if (!still) showFocused(id);
      if (enters) {
        frameHeard = !by;
        if (by === 'press') focusStart = { at: wrap(id), gone: false };
        if (!across && !lost) windowFocus(false);
      }
      if (!enters || !by) {
        fireFocus(id, 'focus', told ? old : 0);
        fireFocus(id, 'focusin', told ? old : 0);
      }
      selectionFollowsFocus(id, by);
    }
  }
  // What took the focus is brought in view, as Blink does it (Element::focus): its caret in a text area or an editing
  // host, else all of it. Nothing scrolled before: Tab went on under the window's edge, and what was typed next with it.
  // Not laid out yet, it is looked at once more at the next frame, if it has the focus still (`focusOwed`).
  let focusOwed = 0;
  function showFocused(id, again = true) {
    focusOwed = 0;
    if (!layoutCacheOn || inDocument(id) !== N.main()) return;
    const l = layoutOf(id);
    if (!l || l.none) {
      if (again && layoutCacheOn) { focusOwed = id; queueRenderingStep(); }
      return;
    }
    const area = isHtml(id, 'textarea'), host = !area && editingHost(id) === id;
    const caret = area ? fieldCaret(id) : host ? caretInHost(id) : null;
    // (An editing host may scroll itself; the lines of a text area the host's field moves.)
    if (caret) bringIntoView(id, host ? id : flatParent(id), caretArea(caret), 'shown', 'nearest');
    else scrollIntoViewOf(id, 'shown', 'nearest');
  }
  function fieldCaret(id) {
    const r = hostJson('field.caret', String(N.hostId(id)));
    return Array.isArray(r) ? new DOMRect(r[0], r[1], 0, r[2]) : null;
  }
  // The caret of the field the user types in, or moves it in with a key (`moved`), is brought in view by the host once the
  // page is laid out with it: no layout is made for it at each letter.
  function showTyped(id, moved = false) {
    // (A length is asked of what the user wrote alone, not of what a command did.)
    if (id && !moved && !commanded && (getA(id, 'minlength') !== null || getA(id, 'maxlength') !== null)) setStated(id, 'typed', true);
    if (id && id === focused && !commanded && inDocument(id) === N.main()) hostCall('field.show', moved ? 'moved' : 'typed');
  }
  // What has the focus once it is given to `id`: itself, or what its shadow tree leaves it to; 0 where nothing takes it.
  function focusedFor(id, by) {
    const sr = shadowOf.get(id);
    if (sr && shadowRoots.get(sr).delegatesFocus && !isFocusable(id)) {
      const inner = N.elements(sr, 0, '').find(isFocusable);
      if (inner) id = inner;
    }
    // (What does not show takes no focus from a script; a press or Tab found it shown.)
    return isFocusable(id) && (by || id === focused || canShow(id)) ? id : 0;
  }

  // ---- The attribute `autofocus`: what a page gives the focus as it first shows. ----

  // The elements put in the page with it, the last put in last; the next frame looks at them (07-window.js), until one
  // takes the focus or something else had it first: null from then on, for good. (An iframe's page: none yet.)
  let autofocused = realmParent ? null : new Set();
  function autofocusInserted(id) {
    if (frameWorld) autofocused = null;
    if (!autofocused || inDocument(id) !== N.main()) return;
    const e = wrap(id);
    autofocused.delete(e);
    autofocused.add(e);
    queueRenderingStep();
  }
  function flushAutofocus() {
    // (An address that names a place of the page is where the user goes.)
    if (focused || targetElement) { autofocused = null; return; }
    for (const e of autofocused) {
      autofocused.delete(e);
      const id = inDocument(e[ID]) === N.main() ? focusedFor(e[ID]) : 0;
      if (!id) continue;
      autofocused = null;
      focusElement(id);
      return;
    }
  }
  // Whether what a script focuses shows: as Blink, which lays the page out for it (Element::focus). True where the host
  // cannot say. (An area shows by its picture, a canvas' content by the canvas.)
  function canShow(id) {
    if (!layoutCacheOn || inDocument(id) !== N.main() || isHtml(id, 'area') || isRendered(id)) return true;
    for (let n = flatParent(id); n; n = flatParent(n)) if (isHtml(n, 'canvas')) return isRendered(n);
    return false;
  }
  // What has the focus and can keep it no more (disabled, inert, shown no more) loses it, as at the end of a rendering in
  // Blink: what is typed next went on into it, hidden. (The host asks, the page laid out: 'unshown', 09-host.js.)
  // `unseen`: it has a box all the same that the host does not show, under one whose contents are skipped maybe.
  function keepFocus(unseen) {
    if (focused && !(isFocusable(focused) && canShow(focused) && !(unseen && skipped(focused)))) focusElement(0);
  }
  function skipped(id) {
    for (let n = flatParent(id); n && N.kind(n) === 1; n = flatParent(n)) if (getComputedStyle(wrap(n)).contentVisibility === 'hidden') return true;
    return false;
  }
  focusTakenOut = (node, within) => {
    if (!holdsFocus(node) || (within && node === focused)) return false;
    // (The last before it in the page: Tab goes on from there.)
    let before = within ? node : N.prev(node);
    if (!within && !before) before = N.parent(node);
    else if (!within) while (N.last(before)) before = N.last(before);
    while (before && N.kind(before) !== 1) before = N.prev(before) || N.parent(before);
    const shown = showsPage(focused);
    focusElement(0, null, 'gone');
    const at = focusStart ? idOf(focusStart.at) : 0;
    if (!shown || (at && (N.contains(node, at) || hostIncludingInclusiveAncestor(node, at)))) focusStart = before ? { at: wrap(before), gone: true } : null;
    if (shown && !focused && !frameWorld) pageFocus = false;
    return true;
  };
  focusDropped = (node, within) => {
    if (!holdsFocus(node) || (within && node === focused)) return;
    N.setState(focused, STATE_FOCUS | STATE_FOCUS_VISIBLE, false);
    focused = 0;
    hostCall('blur', '');
  };
  const KEEPS_FOCUS = new Set(['disabled', 'inert', 'tabindex', 'href', 'type', 'contenteditable']);
  {
    const previous = attributeSteps;
    attributeSteps = (e, local, ns, old, value) => {
      previous(e, local, ns, old, value);
      if (focused && ns === null && KEEPS_FOCUS.has(local) && !isFocusable(focused)) queueTask(() => keepFocus());
    };
  }
  // The text control the user types in and its value before the first edit (09-host.js's editText). Left, or its form sent
  // by Enter, it has its change event, as Blink's DispatchFormControlChangeEvent: not when its value is again what it
  // was, whoever set it.
  let typing = null;
  // The slider the user moves and its value before (09-host.js's slide), told the same way.
  let slid = null;
  function commitSlid() {
    const { id, from } = slid;
    slid = null;
    changedByUser(id);
    if (inputValue(id) !== from) fireSimple(id, 'change', { bubbles: true });
  }
  function commitTyped(id) {
    if (slid && slid.id === id) commitSlid();
    if (!typing || typing.id !== id) return;
    const { from } = typing;
    typing = null;
    // (Whatever it says now, the same as before too.)
    changedByUser(id);
    if (wrap(id).value !== from) fireSimple(id, 'change', { bubbles: true });
  }
  function fireFocus(id, type, related) {
    const bubbles = type === 'focusin' || type === 'focusout';
    fireEvent(wrap(id), new FocusEvent(type, { bubbles, composed: true, relatedTarget: related ? wrap(related) : null }));
  }
  retargetedActive = (root) => {
    if (!focused) return null;
    let n = focused;
    while (n) {
      if (N.root(n) === root) return wrap(n);
      const r = N.root(n);
      const s = shadowRoots.get(r);
      if (!s) return null;
      n = s.host;
    }
    return null;
  };

  // ---- Form controls. ----

  const controls = new Map(); // element id -> { value, dirty, checked, checkedDirty, selected, selectedDirty, ... }
  const control = (id) => {
    let c = controls.get(id);
    if (!c) controls.set(id, (c = {}));
    return c;
  };
  function isDisabledControl(id) {
    if (N.ns(id) !== 1) return false;
    const local = localNameOf(id);
    if (!['button', 'input', 'select', 'textarea', 'fieldset', 'optgroup', 'option'].includes(local) && !formAssociatedCustom(id)) return false;
    return N.matches(id, ':disabled') === true;
  }
  // `formAssociations`: how many of the page's own elements became a field so far.
  let formAssociatedCustom = (_id) => false, formAssociations = 0;
  const INPUT_TYPES = ['hidden', 'text', 'search', 'tel', 'url', 'email', 'password', 'date', 'month', 'week', 'time', 'datetime-local',
    'number', 'range', 'color', 'checkbox', 'radio', 'file', 'submit', 'image', 'reset', 'button'];
  const inputType = (id) => {
    const t = asciiLower(getA(id, 'type') ?? '');
    return INPUT_TYPES.includes(t) ? t : 'text';
  };
  function valueMode(type) {
    if (['hidden', 'submit', 'image', 'reset', 'button'].includes(type)) return 'default';
    if (type === 'checkbox' || type === 'radio') return 'default/on';
    if (type === 'file') return 'filename';
    return 'value';
  }
  // A slider's numbers (input type=range): the rules of the compiler's slider.rs, as Blink's StepRange has them. Its
  // range, its step (0: any value), where its steps start from (its least value, else the value it was given), and the
  // most decimals its values have.
  const numberOf = (text) => (text !== null && /^-?(?:\d+(?:\.\d+)?|\.\d+)(?:e[-+]?\d+)?$/i.test(text) && Number.isFinite(+text) ? +text + 0 : null);
  const decimalsOf = (n) => { const [m, e] = String(n).split('e'); return Math.max(0, (m.split('.')[1] ?? '').length - (e | 0)); };
  function sliderOf(id, read = (name) => getA(id, name)) {
    const least = numberOf(read('min')), min = least ?? 0, asked = read('step'), given = numberOf(asked);
    const step = asked !== null && asciiLower(asked) === 'any' ? 0 : given > 0 ? given : 1;
    const base = least ?? numberOf(read('value')) ?? 0;
    return { min, max: Math.max(min, numberOf(read('max')) ?? 100), step, base, decimals: Math.min(100, Math.max(decimalsOf(step), decimalsOf(base))) };
  }
  // The value nearest to `v` in the range and on the steps; in the range alone when no step falls there.
  function sliderValue({ min, max, step, base, decimals }, v) {
    const held = Math.max(min, Math.min(max, v));
    // (Blink writes a number with 15 digits.)
    if (!step) return +held.toPrecision(15);
    // (0.1 three times is 0.3; halfway goes away from the steps' start, whatever the division's last bit says.)
    const tidy = (n) => +n.toFixed(decimals) + 0;
    const n = (held - base) / step, far = Math.abs(n);
    let on = tidy(base + Math.sign(n) * Math.round(far + 1e-12 * Math.max(1, far)) * step);
    if (on > max) on = tidy(on - step);
    else if (on < min) on = tidy(on + step);
    return on < min || on > max ? held : on;
  }
  const isSlider = (id) => isHtml(id, 'input') && inputType(id) === 'range';
  function sliderText(id, text, read) {
    const s = sliderOf(id, read);
    return String(sliderValue(s, numberOf(text) ?? s.min + (s.max - s.min) / 2));
  }
  // A slider's attribute `local` (its min, max or step) was `old`: the value it had stays, as near as it may, whether a
  // script gave it or not (Blink's SanitizeValueInResponseToMinOrMaxAttributeChange): one made with a max of 1000 is at
  // 50, where the page's source would have it at 500.
  function sliderChanged(id, local, old) {
    const c = control(id);
    if (c.dirty) return setInputValue(id, c.value, false);
    c.kept = sliderText(id, c.kept ?? sliderText(id, getA(id, 'value'), (name) => (name === local ? old : getA(id, name))));
    hostProperty(id, 'value', c.kept);
  }
  function sanitize(type, v, id) {
    switch (type) {
      case 'text': case 'search': case 'tel': case 'password': return v.replace(/[\r\n]/g, '');
      case 'url': return v.replace(/[\r\n]/g, '').trim();
      case 'email': return v.replace(/[\r\n]/g, '').split(',').map((s) => s.trim()).join(',');
      case 'number': return /^-?(\d+(?:\.\d+)?|\.\d+)(e[-+]?\d+)?$/i.test(v) && Number.isFinite(+v) ? v : '';
      case 'range': return sliderText(id, v);
      case 'color': return /^#[0-9a-f]{6}$/i.test(v) ? v.toLowerCase() : '#000000';
      case 'date': return /^\d{4,}-\d\d-\d\d$/.test(v) ? v : '';
      case 'month': return /^\d{4,}-\d\d$/.test(v) ? v : '';
      case 'week': return /^\d{4,}-W\d\d$/.test(v) ? v : '';
      case 'time': return /^\d\d:\d\d(:\d\d(\.\d{1,3})?)?$/.test(v) ? v : '';
      case 'datetime-local': return /^\d{4,}-\d\d-\d\dT\d\d:\d\d(:\d\d(\.\d{1,3})?)?$/.test(v) ? v.replace('T', 'T') : '';
    }
    return v;
  }
  function inputValue(id) {
    const type = inputType(id);
    const mode = valueMode(type);
    const c = controls.get(id);
    if (mode === 'value') {
      if (c && type === 'range' && c.dirty) return sliderText(id, c.value);
      return c && c.dirty ? c.value : sanitize(type, c?.kept ?? getA(id, 'value') ?? '', id);
    }
    if (mode === 'default') return getA(id, 'value') ?? '';
    if (mode === 'default/on') return getA(id, 'value') ?? 'on';
    return c && c.files && c.files.length ? 'C:\\fakepath\\' + c.files[0].name : '';
  }
  function setInputValue(id, v, fromUser) {
    const type = inputType(id);
    const mode = valueMode(type);
    if (mode === 'value') {
      const c = control(id);
      const old = inputValue(id);
      forgetShown(id);
      fieldChanges++;
      c.value = sanitize(type, v, id);
      c.dirty = true;
      if (statedOf.size) setStated(id, 'typed', false);
      if (old !== c.value) caretToEnd(id, c.value.length);
      if (!fromUser) hostProperty(id, 'value', c.value);
    } else if (mode === 'default' || mode === 'default/on') setA(id, 'value', v);
    else if (v === '') setFiles(id, []);
    else throw fail('InvalidStateError', 'A file input may only be cleared.');
  }
  // What the user writes in a text control. A number field shows what is no number yet (`-`, `1e`) for its user to go on from,
  // its value none meanwhile (`validity.badInput`).
  function writeValue(id, text) {
    if (!isHtml(id, 'input') || inputType(id) !== 'number') { wrap(id).value = text; return; }
    const kept = text.replace(/^\+(?=[\d.])/, '');
    setInputValue(id, kept);
    if (kept === '' || control(id).value !== '') return;
    control(id).shown = kept;
    setStated(id, 'bad', true);
    hostProperty(id, 'value', kept);
  }
  function forgetShown(id) {
    const c = controls.get(id);
    if (c?.shown === undefined) return;
    c.shown = undefined;
    setStated(id, 'bad', false);
  }
  function checkedness(id) {
    const c = controls.get(id);
    return c && c.checkedDirty ? !!c.checked : getA(id, 'checked') !== null;
  }
  function setIndeterminate(id, on) {
    control(id).indeterminate = !!on;
    N.setState(id, STATE_INDETERMINATE, !!on);
    hostProperty(id, 'indeterminate', !!on);
  }
  function setCheckedness(id, on, fromUser) {
    const c = control(id);
    fieldChanges++;
    c.checked = !!on;
    c.checkedDirty = true;
    N.setState(id, STATE_CHECKED_DIRTY, true);
    N.setState(id, STATE_CHECKED, !!on);
    if (on && inputType(id) === 'radio') for (const other of radioGroup(id)) if (other !== id && checkedness(other)) setCheckedness(other, false, fromUser);
    if (!fromUser) hostProperty(id, 'checked', !!on);
  }
  function radioGroup(id) {
    const name = getA(id, 'name');
    if (!name) return [id];
    const form = formOwner(id);
    const root = N.root(id);
    return N.elements(root, 1, 'input').filter((e) => inputType(e) === 'radio' && getA(e, 'name') === name && formOwner(e) === form);
  }
  function formOwner(id) {
    const f = getA(id, 'form');
    if (f !== null && f !== undefined && N.ns(id) === 1 && !isHtml(id, 'img')) {
      const root = N.root(id);
      const byId = N.elements(root, 3, f)[0];
      return byId && isHtml(byId, 'form') ? byId : 0;
    }
    for (let p = N.parent(id); p; p = N.parent(p)) if (isHtml(p, 'form')) return p;
    return 0;
  }
  // An option's selectedness, and the select's rules (one selected in a single select, the first enabled by default).
  function optionSelected(id) {
    const c = controls.get(id);
    if (c && c.selectedDirty) return !!c.selected;
    const select = selectOf(id);
    if (select && !isMultiple(select)) return displayedOption(select) === id;
    return getA(id, 'selected') !== null;
  }
  const isMultiple = (select) => getA(select, 'multiple') !== null;
  function selectOf(option) {
    let p = N.parent(option);
    if (p && isHtml(p, 'optgroup')) p = N.parent(p);
    return p && isHtml(p, 'select') ? p : 0;
  }
  const optionsOf = (select) => N.elements(select, 1, 'option').filter((o) => selectOf(o) === select);
  function displayedOption(select) {
    const options = optionsOf(select);
    let chosen = 0;
    for (const o of options) {
      const c = controls.get(o);
      const sel = c && c.selectedDirty ? c.selected : getA(o, 'selected') !== null;
      if (sel) chosen = o;
    }
    if (chosen) return chosen;
    const size = parseNonNegative(getA(select, 'size') ?? '') || 1;
    if (size > 1) return 0;
    return options.find((o) => !N.matches(o, ':disabled')) || 0;
  }
  let choices = 0; // How many times an option was chosen or not (`selectedOptions`): no change of the document says it.
  function setSelectedState(option, on, notify) {
    const c = control(option);
    choices++;
    fieldChanges++;
    const was = c.selectedDirty ? c.selected : getA(option, 'selected') !== null;
    c.selected = !!on;
    c.selectedDirty = true;
    N.setState(option, STATE_CHECKED_DIRTY, true);
    N.setState(option, STATE_CHECKED, !!on);
    // The host derives a collapsed caption from the last selected attribute. Clear
    // the previous one too when stepping back to an earlier option.
    if (notify && (was || on)) hostProperty(option, 'selected', !!on);
  }
  function setOptionSelected(option, on, fromUser) {
    const select = selectOf(option);
    if (select && !isMultiple(select) && on) {
      for (const o of optionsOf(select)) if (o !== option) setSelectedState(o, false, !fromUser);
    }
    setSelectedState(option, on, !fromUser);
    if (hasSelectedContent) copySelected(select);
  }
  let hasSelectedContent = false; // An element of this name was put in the page (`copySelected`, 0895-select.js).
  function textareaValue(id) {
    const c = controls.get(id);
    return c && c.dirty ? c.value : N.string(id, 4).replace(/\r\n?/g, '\n');
  }
  // A property the host shows but no attribute carries (a control's value, checkedness, selectedness).
  let hostProperty = () => {};
  // A text control's selection (start, end) changed: the host's field shows its caret there.
  let hostSelection = () => {};
  // A remote or blob <img> whose bytes have arrived in the host's image store: restyled so its picture shows.
  let hostImageReady = () => {};
  // Something the window's `load` may wait for came, or is awaited no more (09-host.js).
  let loadMayCome = () => {};
  // ---- What is wrong with a field (HTML §4.10.21): judged by the function the style sheets ask (`N.judge`, src/fields.rs). ----
  const VALIDITY = ['valueMissing', 'typeMismatch', 'patternMismatch', 'tooLong', 'tooShort', 'rangeUnderflow', 'rangeOverflow', 'stepMismatch', 'badInput', 'customError'];
  const NOT_JUDGED = 1 << 15, HAS_RANGE = 1 << 14, OUT_OF_RANGE = 1 << 5 | 1 << 6, WRONG = (1 << VALIDITY.length) - 1;
  const customMessages = new Map(); // field -> the message a script gave it (setCustomValidity)
  // The flags of a field, and what its user is told in `language`.
  function judged(id, language = '') {
    const tag = N.ns(id) === 1 ? localNameOf(id) : '', at = (name) => getA(id, name) ?? '\u0002', has = (name) => getA(id, name) !== null;
    const kind = tag === 'input' ? inputType(id) : tag === 'button' ? (activatesForm(id) ? 'submit' : 'button') : '', states = statedOf.get(id);
    let value = tag === 'textarea' ? textareaValue(id) : tag === 'input' && kind !== 'file' ? inputValue(id) : '', least = at('min');
    let marks = (has('required') ? 'r' : '') + (has('multiple') ? 'm' : '') + (has('readonly') ? 'o' : '') + (isDisabledControl(id) ? 'd' : '') + (states?.has('typed') ? 't' : '') + (states?.has('bad') ? 'b' : '') + (customMessages.has(id) ? 'u' : '');
    if (kind === 'file' ? control(id).files?.length : (kind === 'checkbox' || kind === 'radio') && checkedness(id)) marks += 'c';
    if (kind === 'radio' && getA(id, 'name')) {
      const group = radioGroup(id);
      marks += 'n' + (group.some((e) => getA(e, 'required') !== null) ? 'g' : '') + (group.some(checkedness) ? 'k' : '');
    }
    if (tag === 'select') {
      const options = optionsOf(id), chosen = options.filter(optionSelected);
      if (chosen.length) marks += 'c' + (chosen.length === 1 && chosen[0] === options[0] ? 'f' : '') + (N.parent(chosen[0]) === id ? 'w' : '');
      value = chosen.length ? wrap(chosen[0]).value : '';
      least = getA(id, 'size') ?? '';
    }
    for (let e = N.parent(id); e; e = N.parent(e)) if (isHtml(e, 'datalist')) { marks += 'l'; break; }
    const parts = [tag, kind, marks, value, at('value'), least, at('max'), at('step'), at('pattern'), at('minlength'), at('maxlength'), language];
    const [flags, told] = N.judge(parts.map((part) => (part.includes('\u0001') ? part.replaceAll('\u0001', ' ') : part)).join('\u0001')).split('\u0001');
    return [+flags, told];
  }
  // (A button of a type that is none sends its form.)
  const activatesForm = (id) => !['reset', 'button'].includes(asciiLower(getA(id, 'type') ?? (commands(id) ? 'button' : 'submit')));
  const isRight = ([flags]) => (flags & NOT_JUDGED) !== 0 || (flags & WRONG) === 0;
  const validityOwners = new WeakMap(), validities = new WeakMap(); // ValidityState -> its field; a field's wrapper -> its own
  let makingValidity = false;
  class ValidityState { constructor() { if (!makingValidity) throw new TypeError('Illegal constructor'); } }
  VALIDITY.concat('valid').forEach((name, bit) => Object.defineProperty(ValidityState.prototype, name, {
    get() { const [flags] = judged(validityOwners.get(this)); return name === 'valid' ? (flags & WRONG) === 0 : (flags & 1 << bit) !== 0; }, enumerable: true, configurable: true,
  }));
  function validityOf(id) {
    const known = validities.get(wrap(id));
    if (known) return known;
    makingValidity = true;
    try { const state = new ValidityState(); validityOwners.set(state, id); return perNode(validities, id, () => state); } finally { makingValidity = false; }
  }
  // Whether a field is right; else it hears `invalid`, and goes with the `unheard` where nothing refused that.
  function checkField(id, unheard) {
    if (isRight(judged(id))) return true;
    if (fireEvent(wrap(id), new Event('invalid', { cancelable: true }))) unheard?.push(id);
    return false;
  }
  // All of a form's (one that a page takes out of it meanwhile hears nothing).
  function checkForm(form, unheard) {
    let right = true;
    for (const e of [...formElements(form)]) if (formOwner(e) === form && !checkField(e, unheard)) right = false;
    return right;
  }
  const toldOf = (id) => { const [flags, told] = judged(id, pageLanguages[0]); return flags & NOT_JUDGED ? '' : customMessages.get(id) ?? told; };
  // The first of those wrong that can take the focus does, what is wrong told under it (0894-validity.js).
  function reportFields(unheard) {
    let shown = false;
    for (const id of unheard) {
      if (!isConnected(id)) continue;
      if (!isFocusable(id) || !isRendered(id)) hostCall('console', ['error', `An invalid form control with name='${getA(id, 'name') ?? ''}' is not focusable.`]);
      else if (!shown) {
        shown = true;
        wrap(id).scrollIntoView({ block: 'nearest' });
        focusElement(id);
        if (!isRight(judged(id))) showMessage(id);
      }
    }
  }
  // `:valid`, `:in-range` and their like in a selector scripts ask: what each field and each form is now, in words (`Dom::stated`).
  // (Not of a class or an attribute that has the word: `.is-invalid`, `[aria-invalid]`.)
  const ASKS_FIELDS = /:(?:user-)?(?:in)?valid(?![\w-])|:(?:in|out-of)-range(?![\w-])/i;
  // Said once for as long as neither the document nor a field changes; and of the one field `matches()` asks of, itself alone
  // (`alone`: a selector of nothing around it).
  const toldFields = { top: 0, version: -1, changes: -1 };
  const sayStates = (id, words) => N.setAttrNS(id, '', '\u0002:states', [...(statedOf.get(id) ?? []), ...words].join(' '));
  // Whether a field is right, said in its words; undefined for one that is not judged.
  function tellField(id) {
    const [flags] = judged(id);
    if (flags & NOT_JUDGED) { sayStates(id, NONE); return undefined; }
    const is = flags & WRONG ? 'invalid' : 'valid';
    sayStates(id, [is, ...(statedOf.get(id)?.has('user') ? [`user-${is}`] : []), ...(flags & HAS_RANGE ? [flags & OUT_OF_RANGE ? 'out-of-range' : 'in-range'] : [])]);
    return is === 'valid';
  }
  function tellFields(root, selector, alone = false) {
    if (!ASKS_FIELDS.test(selector)) return selector;
    const top = N.root(root), version = N.version();
    if (toldFields.top === top && toldFields.version === version && toldFields.changes === fieldChanges) return selector;
    if (alone && !/[\s>+~]|:has\(/i.test(selector.trim())) {
      if (['input', 'select', 'textarea', 'button'].some((tag) => isHtml(root, tag))) { tellField(root); return selector; }
      if (!isHtml(root, 'form') && !isHtml(root, 'fieldset')) return selector;
    }
    const all = (tag) => (isHtml(top, tag) ? [top, ...N.elements(top, 1, tag)] : N.elements(top, 1, tag)), wrong = [];
    for (const tag of ['input', 'select', 'textarea', 'button']) for (const id of all(tag)) if (tellField(id) === false) wrong.push(id);
    const forms = new Set(wrong.map((e) => formOwner(e)));
    for (const id of all('form')) sayStates(id, [forms.has(id) ? 'invalid' : 'valid']);
    for (const id of all('fieldset')) sayStates(id, [wrong.some((e) => N.contains(id, e)) ? 'invalid' : 'valid']);
    Object.assign(toldFields, { top, version, changes: fieldChanges });
    return selector;
  }
  // Form controls' resets (form.reset()) and clones (cloning steps).
  function resetControl(id) {
    controls.delete(id);
    fieldChanges++;
    if (statedOf.size) for (const word of ['user', 'typed', 'chosen', 'bad']) setStated(id, word, false);
    N.setState(id, STATE_CHECKED_DIRTY | STATE_CHECKED, false);
    choices++;
  }
  cloningHooked = () => controls.size > 0 || alreadyStarted.size > 0 || statedOf.size > 0;
  cloningSteps = (from, to) => {
    if (statedOf.get(from)?.has('user')) setStated(to, 'user', true);
    const c = controls.get(from);
    if (c) {
      const { selection, ...copied } = c;
      void selection;
      controls.set(to, copied);
      if (copied.files) setFiles(to, [...copied.files]);
      if (c.checkedDirty || c.selectedDirty) {
        N.setState(to, STATE_CHECKED_DIRTY, true);
        N.setState(to, STATE_CHECKED, !!(c.checked ?? c.selected));
      }
    }
    if (alreadyStarted.has(from)) alreadyStarted.add(to);
  };

  // Activation behavior (a click's): checkboxes and radios, labels, submit and reset buttons, summaries, links.
  const clicking = new Set();
  function activationOf(id) {
    if (N.kind(id) !== 1 || N.ns(id) !== 1) return null;
    const local = localNameOf(id);
    if (local === 'select') {
      const owned = selectPopup?.id === id;
      const managed = getA(id, 'aria-expanded') === 'true';
      return { run(event) {
        if (!eventTrusted.has(event) || event.button > 0) return;
        if (owned && inPicker(idOf(event.target))) return;
        if (owned) closeSelectPopup();
        else if (!managed && getA(id, 'aria-expanded') !== 'true') openSelectPopup(id);
      } };
    }
    // (A row of a list box: chosen alone, Ctrl adding or taking away and Shift going to it where several can be.)
    if (local === 'option' && !(selectPopup && inPicker(id))) {
      const list = selectOf(id);
      if (list && (isMultiple(list) || (parseNonNegative(getA(list, 'size') ?? '') || 1) > 1)) {
        return { run(event) { if (eventTrusted.has(event) && !(event.button > 0)) chooseRow(list, id, event); } };
      }
    }
    if (local === 'option' && selectPopup && inPicker(id)) {
      return { run(event) { if (eventTrusted.has(event) && !(event.button > 0)) commitChoice(selectPopup.id, id); } };
    }
    if (local === 'input') {
      const type = inputType(id);
      if (type === 'checkbox' || type === 'radio') {
        let before, beforeGroup;
        return {
          pre() {
            before = checkedness(id);
            if (type === 'checkbox') {
              setCheckedness(id, !before, false);
              const c = control(id);
              c.wasIndeterminate = !!c.indeterminate;
              if (c.indeterminate) setIndeterminate(id, false);
            } else {
              beforeGroup = radioGroup(id).find(checkedness) || 0;
              setCheckedness(id, true, false);
            }
          },
          canceled() {
            if (type === 'checkbox') {
              setCheckedness(id, before, false);
              const c = control(id);
              if (c.wasIndeterminate) setIndeterminate(id, true);
            } else if (beforeGroup) setCheckedness(beforeGroup, true, false);
            else if (!before) setCheckedness(id, false, false);
          },
          run(event) {
            if (event && eventTrusted.has(event)) changedByUser(id);
            if (!isConnected(id)) return;
            if (type === 'radio' && before) return;
            fireSimple(id, 'input', { bubbles: true, composed: true });
            fireSimple(id, 'change', { bubbles: true });
          },
        };
      }
      if (type === 'button') return { run() { if (!isDisabledControl(id)) activateTarget(id); } };
      if (type === 'file') return { run() { chooseFiles(id); } };
      if (type === 'submit' || type === 'image') return { run() { if (!isDisabledControl(id)) submitForm(formOwner(id), id); } };
      if (type === 'reset') return { run() { const f = formOwner(id); if (f) resetForm(f); } };
      return null;
    }
    if (local === 'button') {
      const type = asciiLower(getA(id, 'type') ?? (commands(id) ? 'button' : 'submit'));
      return {
        run() {
          if (isDisabledControl(id)) return;
          const f = formOwner(id);
          if (!f || type === 'button') activateTarget(id);
          if (type === 'submit' || !['reset', 'button'].includes(type)) submitForm(f, id);
          else if (type === 'reset' && f) resetForm(f);
        },
      };
    }
    if (local === 'label') {
      return {
        run(event) {
          const control = labelControl(id);
          if (!control) return;
          const target = idOf(event.target);
          if (target && (target === control || N.contains(control, target))) return;
          if (target && interactiveInside(target, id)) return;
          // (The focus first: Blink's HTMLLabelElement::DefaultEventHandler.)
          if (isFocusable(control)) focusElement(control, false, 'press');
          wrap(control).click();
        },
      };
    }
    if (local === 'summary') {
      return {
        run() {
          const details = N.parent(id);
          if (details && isHtml(details, 'details') && N.elements(details, 1, 'summary').find((s) => N.parent(s) === details) === id) {
            if (getA(details, 'open') === null) setA(details, 'open', '');
            else removeA(details, 'open');
          }
        },
      };
    }
    if ((local === 'a' || local === 'area') && getA(id, 'href') !== null) {
      return editingHost(id) ? null : { run() { followHyperlink(id); } };
    }
    return null;
  }
  function interactiveInside(target, label) {
    for (let n = target; n && n !== label; n = N.parent(n)) {
      if (N.ns(n) === 1 && ['a', 'button', 'input', 'select', 'textarea', 'details', 'embed', 'iframe', 'label'].includes(localNameOf(n))) return true;
    }
    return false;
  }
  const LABELABLE = new Set(['button', 'input', 'meter', 'output', 'progress', 'select', 'textarea']);
  function labelControl(label) {
    const f = getA(label, 'for');
    if (f !== null) {
      const root = N.root(label);
      const e = N.elements(root, 3, f)[0];
      return e && (LABELABLE.has(localNameOf(e)) && N.ns(e) === 1 && !(isHtml(e, 'input') && inputType(e) === 'hidden')) ? e : 0;
    }
    return N.elements(label, 0, '').find((e) => N.ns(e) === 1 && LABELABLE.has(localNameOf(e)) && !(isHtml(e, 'input') && inputType(e) === 'hidden')) || 0;
  }
  function fireSimple(id, type, init) {
    return fireEvent(wrap(id), new Event(type, init || {}));
  }
  function submitForm(form, submitter) {
    if (!form || submitting.has(form) || !isConnected(form)) return;
    submitting.add(form);
    for (const e of formElements(form)) changedByUser(e);
    try {
      if (getA(form, 'novalidate') === null && (!submitter || getA(submitter, 'formnovalidate') === null)) {
        const unheard = [];
        if (!checkForm(form, unheard)) return void reportFields(unheard);
      }
      const event = new SubmitEvent('submit', { bubbles: true, cancelable: true, submitter: submitter ? wrap(submitter) : null });
      if (!fireEvent(wrap(form), event)) return;
      const method = asciiLower(getA(submitter, 'formmethod') ?? getA(form, 'method') ?? 'get');
      if (method === 'dialog') {
        // It goes nowhere: the dialog it is in closes, its value the button's.
        let dialog = N.parent(form);
        while (dialog && !isHtml(dialog, 'dialog')) dialog = N.parent(dialog);
        if (dialog) closeDialog(dialog, submitter ? getA(submitter, 'value') : null, null);
        return;
      }
      const action = getA(submitter, 'formaction') ?? getA(form, 'action') ?? '';
      sendForm(form, submitter, action, asciiLower(getA(form, 'method') ?? 'get'));
    } finally {
      submitting.delete(form);
    }
  }
  const submitting = new Set();
  // A form that goes: told to the host, and to the script the host put before the page's own (a browser's preload, which
  // sends it: `lilyframe:form`, at the window, trusted as no event of the page is).
  // 0863-goes.js's: a form of an iframe's page, or one aimed at an iframe; then one no host sends, opened as a link is.
  let sendsForm = () => false, followForm = () => {};
  function sendForm(form, submitter, action, method) {
    if (sendsForm(form, submitter)) return;
    hostCall('submit', JSON.stringify({ action, method }));
    fireEvent(G, new CustomEvent('lilyframe:form', { detail: { form: wrap(form), submitter: submitter ? wrap(submitter) : null } }));
    followForm(form, submitter);
  }
  // Enter in a control that is no button (HTML's implicit submission, as Blink's HTMLFormElement::SubmitImplicitly): the
  // form's first submit button is clicked, and one that is disabled lets nothing go; a form without one goes when this
  // text field is its only one. From a control that holds no text (`fromText` false: a check box, a slider), the first
  // submit button that is not disabled, and nothing without one.
  function submitImplicitly(form, fromText) {
    let texts = 0;
    for (const e of N.elements(N.root(form), 0, '')) {
      const input = isHtml(e, 'input');
      if ((!input && !isHtml(e, 'button')) || formOwner(e) !== form) continue;
      const type = input ? inputType(e) : asciiLower(getA(e, 'type') ?? '');
      if (input ? type === 'submit' || type === 'image' : type !== 'reset' && type !== 'button') {
        if (!isDisabledControl(e)) { clickElement(wrap(e), true); return; }
        if (fromText) return;
      } else if (input && TEXT_INPUTS.has(type)) texts++;
    }
    if (fromText && texts === 1) submitForm(form, 0);
  }
  let followHyperlink = () => {};

  // A click without a pointer: the click() method's, or the user's own with a key (`byUser`: trusted, as Blink's
  // simulated click from the user agent).
  function clickElement(element, byUser) {
    const id = element[ID];
    if (isDisabledControl(id) || clicking.has(id)) return;
    clicking.add(id);
    try { fireSyntheticClick(element, byUser); } finally { clicking.delete(id); }
  }
  // The click() method: a synthetic MouseEvent with the activation behavior.
  function fireSyntheticClick(element, byUser) {
    const event = new PointerEvent('click', { bubbles: true, cancelable: true, composed: true, view: G, detail: 0, pointerId: -1 });
    syntheticClicks.add(event);
    if (byUser) fireEvent(element, event); else element.dispatchEvent(event);
  }
  const syntheticClicks = new WeakSet();

  // ---- The interfaces of HTML's elements. ----

  const HTML_INTERFACES = Object.create(null);
  function htmlInterface(name, tags, body) {
    const cls = body || class extends HTMLElement {};
    Object.defineProperty(cls, 'name', { value: name });
    for (const t of tags.split(' ')) if (t) HTML_INTERFACES[t] = cls;
    G[name] = cls;
    return cls;
  }
  const iface = (name, tags, members) => {
    const cls = htmlInterface(name, tags);
    if (members) members(cls);
    return cls;
  };
  class HTMLUnknownElement extends HTMLElement {}
  for (const t of ('abbr address article aside b bdi bdo cite code dd dfn dt em figcaption figure footer header hgroup i kbd main mark ' +
    'nav noscript rp rt ruby s samp search section small strong sub summary sup u var wbr acronym basefont big center nobr noembed ' +
    'noframes plaintext rb rtc strike tt').split(' ')) HTML_INTERFACES[t] = HTMLElement;

  iface('HTMLHtmlElement', 'html', (c) => reflect(c, 'version'));
  iface('HTMLHeadElement', 'head');
  iface('HTMLTitleElement', 'title', (c) => {
    Object.defineProperty(c.prototype, 'text', { get() { return N.string(this[ID], 4); }, set(v) { this.textContent = v; }, enumerable: true, configurable: true });
  });
  iface('HTMLBaseElement', 'base', (c) => {
    reflect(c, 'target');
    Object.defineProperty(c.prototype, 'href', {
      get() {
        const v = getA(this[ID], 'href');
        const fallback = documentURL(N.owner(this[ID]));
        if (v === null) return fallback;
        try { return new URL(v, fallback).href; } catch { return v; }
      },
      set(v) { setA(this[ID], 'href', String(v)); },
      enumerable: true, configurable: true,
    });
  });
  // The rel keywords relList.supports() answers true for: Chromium's (its RelList), so that a page's feature test takes
  // the path it takes in Electron (Vite's module preload polyfill asks for 'modulepreload' as it loads). A token list
  // with no supported tokens (sizes, blocking, classList) throws TypeError there, as the spec says.
  const LINK_REL = ['alternate', 'apple-touch-icon', 'apple-touch-icon-precomposed', 'canonical', 'dns-prefetch', 'icon', 'manifest',
    'modulepreload', 'next', 'preconnect', 'prefetch', 'preload', 'prerender', 'stylesheet'];
  const HYPERLINK_REL = ['noopener', 'noreferrer', 'opener'];
  // The sandbox flags iframe.sandbox.supports() answers true for: Chromium's (127), so a page's feature test does not
  // throw (YouTube's log sender tests each flag before it makes its frame).
  const IFRAME_SANDBOX = ['allow-downloads', 'allow-forms', 'allow-modals', 'allow-orientation-lock', 'allow-pointer-lock',
    'allow-popups', 'allow-popups-to-escape-sandbox', 'allow-presentation', 'allow-same-origin', 'allow-scripts',
    'allow-storage-access-by-user-activation', 'allow-top-navigation', 'allow-top-navigation-by-user-activation'];
  iface('HTMLLinkElement', 'link', (c) => {
    reflect(c, 'href:u rel relList:t:rel media hreflang type as:s sizes:t integrity imageSrcset:s:imagesrcset imageSizes:s:imagesizes ' +
      'referrerPolicy:s:referrerpolicy disabled:b fetchPriority:s:fetchpriority blocking:t charset rev target', { relList: LINK_REL });
    enumerated(c, 'crossOrigin', 'crossorigin', ['anonymous', 'use-credentials'], null, 'anonymous');
    Object.defineProperty(c.prototype, 'sheet', { get() { return null; }, configurable: true });
  });
  iface('HTMLMetaElement', 'meta', (c) => reflect(c, 'name content httpEquiv:s:http-equiv media scheme'));
  iface('HTMLStyleElement', 'style', (c) => {
    reflect(c, 'media type disabled:b blocking:t');
    // A style element a streaming parse has open has no sheet yet.
    Object.defineProperty(c.prototype, 'sheet', { get() { return streamOpenStyles.has(this[ID]) ? null : sheetOf(this[ID]); }, configurable: true });
  });
  let sheetOf = (_id) => null;
  const streamOpenStyles = new Set();
  iface('HTMLBodyElement', 'body', (c) => reflect(c, 'text link vLink:s:vlink aLink:s:alink bgColor:s:bgcolor background'));
  iface('HTMLHeadingElement', 'h1 h2 h3 h4 h5 h6', (c) => reflect(c, 'align'));
  iface('HTMLParagraphElement', 'p', (c) => reflect(c, 'align'));
  iface('HTMLHRElement', 'hr', (c) => reflect(c, 'align color noShade:b:noshade size width'));
  iface('HTMLPreElement', 'pre listing xmp', (c) => reflect(c, 'width:l'));
  iface('HTMLQuoteElement', 'blockquote q', (c) => reflect(c, 'cite:u'));
  iface('HTMLOListElement', 'ol', (c) => reflect(c, 'reversed:b start:l type compact:b', { start: 1 }));
  iface('HTMLUListElement', 'ul', (c) => reflect(c, 'compact:b type'));
  iface('HTMLMenuElement', 'menu', (c) => reflect(c, 'compact:b'));
  iface('HTMLLIElement', 'li', (c) => reflect(c, 'value:l type'));
  iface('HTMLDListElement', 'dl', (c) => reflect(c, 'compact:b'));
  iface('HTMLDivElement', 'div', (c) => reflect(c, 'align'));
  const anchor = (c) => {
    reflect(c, 'target download ping rel relList:t:rel hreflang type referrerPolicy:s:referrerpolicy', { relList: HYPERLINK_REL });
    hyperlinkUtils(c);
  };
  iface('HTMLAnchorElement', 'a', (c) => {
    anchor(c);
    reflect(c, 'coords charset name rev shape');
    Object.defineProperty(c.prototype, 'text', { get() { return N.string(this[ID], 4); }, set(v) { this.textContent = v; }, enumerable: true, configurable: true });
  });
  iface('HTMLDataElement', 'data', (c) => reflect(c, 'value'));
  iface('HTMLTimeElement', 'time', (c) => reflect(c, 'dateTime:s:datetime'));
  iface('HTMLSpanElement', 'span');
  iface('HTMLBRElement', 'br', (c) => reflect(c, 'clear'));
  iface('HTMLModElement', 'ins del', (c) => reflect(c, 'cite:u dateTime:s:datetime'));
  iface('HTMLPictureElement', 'picture');
  iface('HTMLSourceElement', 'source', (c) => reflect(c, 'src:u type srcset sizes media width:n height:n'));
  // An img element's image (the host draws it in the page; here its events, its sizes and, for a canvas, its pixels):
  // when its src or srcset is set, or the parser makes it, a load event as a task once the image's size is known, an
  // error event when there is none (no file, not an image, an empty URL); a newer request replaces an older. Images
  // load only in a document with a browsing context (not DOMParser's, a template's or a dropped stream node's).
  // When `net` is granted (or `src` is a `blob:` URL), remote/blob bytes are fetched and registered in the host's
  // image cache (`image.put`) before `load` fires so dynamic icons (e.g. Open VSX extension icons) display natively.
  // A request settles on a record of the image (imageRecordAt), kept by its URL in `imageResources`, the HTML Standard's
  // list of available images (another img of that URL, asked for the same way, finds it), never by an img's id, which a
  // freed node gives up:
  //   { url, kind, w, h, from, key?, bytes?, held, shown }: w and h the natural size as the image shows, turned by its
  //   EXIF orientation (Blink's naturalWidth respects it: html_image_element.cc). kind 'raster': an image the bridge
  //   decodes (src/image: decode.rs, the host's own decoder), its bytes asked for when a canvas first draws it, `from`
  //   'bytes' (kept with the record: a Blob's, captured as the request started, or a download the host keeps no copy
  //   of), 'data' (its URL parsed again), 'fetch' (the host's file) or 'kept' (the host's copy of a download, `key`).
  //   'svg': an SVG (svgRecord), `from` as a raster's. 'unknown': an image the bridge cannot read
  //   (another origin without 'net', a host that tells nothing but that it has the file): it loads, sized 0 x 0, and a
  //   canvas draws nothing of it, tainted all the same. `shown`: the host was given its bytes (image.put).
  // The img's own state, by id and forgotten with its node (09-host.js) as its pending request and its naturals are:
  // `imageStates`, { url: the absolute URL chosen, had: the record it had until its new one comes, rec: its record, null when
  // broken (`failed`: a fetch failed, which a canvas throws for; else nothing was asked: an empty URL), undefined while
  // pending; waiters: its decode() calls }.
  const imageRequests = new Map(); // img id -> its latest request (a number no other request had, of any img)
  let imageRequestCount = 0;
  const imageNaturals = new Map(); // img id -> [naturalWidth, naturalHeight]
  const imageStates = new Map(); // img id -> { url, rec, failed, waiters, lazy, waiting, nothing }
  // An img's requests are its document's: made by the realm that holds it, which keeps their state, whichever realm's
  // methods are used on the img (one made in an iframe, moved to the page, then given its src: it never loaded, the
  // iframe's realm finding it in no document of its own). Found by the realm's wrapper maker (shared.realms), so that
  // nothing more keeps a removed iframe's realm; this realm's own when the document's is gone or it is of no window.
  const ownImages = { requests: imageRequests, naturals: imageNaturals, states: imageStates, update: updateOwnImage, choose: chooseOwnImage, leave: leaveOwnImage, near: imageNear };
  makeWrapper.images = ownImages;
  const documentImages = (doc) => (shared.realmCount > 1 && shared.realms.get(doc)?.images) || ownImages;
  const imagesOf = (id) => documentImages(N.owner(id));
  const updateImageData = (id) => imagesOf(id).update(id);
  const imageResources = new Map(); // imageName -> its record (the list of available images: last used last)
  const MAX_IMAGE_RESOURCES = 256;
  const MAX_IMAGE_RESOURCE_BYTES = 64 * 1024 * 1024; // the bytes the records keep ('bytes'), at most
  let imageResourceBytes = 0;
  // The size as it shows, orientation and format of an image's bytes (a Uint8Array, or base64), natively; null for
  // what the bridge does not decode (an SVG, no image).
  const imageInfoOf = (source) => (typeof N.imageInfo === 'function' && source !== null && source !== undefined ? N.imageInfo(source) : null);
  // An SVG image's sides as its root says them, [width, height, ratio], -1 where it says none (src/image/svg.rs), of its bytes
  // or their base64, natively; null for what is no SVG.
  const svgSidesOf = (source) => (typeof N.svgInfo === 'function' && source !== null && source !== undefined ? N.svgInfo(source) : null);
  // The size of an SVG image where nothing says another, `w` by `h` being the default object size (CSS Images 3 §5.3): an img's
  // 300 by 150, or the canvas that draws it.
  function svgSizeIn(width, height, ratio, w, h) {
    if (width >= 0) return [width, height >= 0 ? height : ratio > 0 ? width / ratio : h];
    if (height >= 0) return [ratio > 0 ? height * ratio : w, height];
    return !(ratio > 0) ? [w, h] : w / h > ratio ? [h * ratio, h] : [w, w / ratio];
  }
  // The record of an SVG image: `sides`, svgSidesOf's, when its bytes were read (its size is then Edge 159's: whole pixels);
  // null, the size the host told, until a canvas draws it. `n`: its number, by which its drawings are kept (0864-canvas.js).
  let svgRecordCount = 0;
  function svgRecord(rec, sides) {
    rec.kind = 'svg';
    rec.n = ++svgRecordCount;
    rec.sides = sides;
    if (sides) {
      const size = svgSizeIn(sides[0], sides[1], sides[2], 300, 150);
      rec.w = Math.round(size[0]);
      rec.h = Math.round(size[1]);
    }
    return rec;
  }
  // Whether a Blob is typed as an SVG image: Blink takes one by its type alone, whatever its text.
  const isSvgType = (type) => /^image\/svg\+xml\s*(?:;|$)/i.test(type);
  // How an img asks for its image, by its `crossorigin` attribute (null for none): `no-cors`, `cors`, or `cors+` with the
  // user's cookies. What CORS let the page read is not what it was only let show: each has its own request and record.
  const imageMode = (crossOrigin) => (crossOrigin === null ? 'no-cors' : String(crossOrigin).toLowerCase() === 'use-credentials' ? 'cors+' : 'cors');
  const imageName = (href, crossOrigin) => (crossOrigin === null || !/^https?:/i.test(href) ? href : href + '\n' + imageMode(crossOrigin));
  // One its server says not to store is known while an img has it, or is given its address again; then the next asks anew,
  // as Chromium 152's does. (`holders`: the states of the imgs that have it, or had it until their new one comes.)
  function letGoOfImage(rec, state) {
    if (!rec || !rec.holders) return;
    rec.holders.delete(state);
    if (rec.holders.size > 0) return;
    if (blobImages.get(rec.url) === rec.holders) return queueTask(() => blobImageLeft(rec.url));
    queueTask(() => {
      const known = imageResources.get(rec.name);
      if (!rec.holders || rec.holders.size > 0 || known && known !== rec) return;
      if (known) { imageResources.delete(rec.name); imageResourceBytes -= rec.held; }
      hostCall('image.forget', rec.asked);
    });
  }
  // A blob: URL's image once its URL is revoked and no img has it any more: a page that shows a camera's pictures so, one URL
  // each, kept the last 64 MB of them, here and at the host. (What a style shows of it, the host knows.)
  const blobImages = new Map(); // blob: URL the host was given the image of -> the states of the imgs that have it
  function holdersOfBlob(url) {
    let holders = blobImages.get(url);
    if (!holders) blobImages.set(url, (holders = new Set()));
    return holders;
  }
  function blobImageLeft(url) {
    if (blobURLs.has(url) || blobImages.get(url)?.size !== 0) return;
    blobImages.delete(url);
    const known = imageResources.get(url);
    if (known) { imageResources.delete(url); imageResourceBytes -= known.held; }
    hostCall('image.revoke', url);
  }
  function rememberImage(rec) {
    const name = rec.name ?? rec.url;
    const old = imageResources.get(name);
    if (old) { imageResources.delete(name); imageResourceBytes -= old.held; }
    imageResources.set(name, rec);
    imageResourceBytes += rec.held;
    while (imageResources.size > 1 && (imageResources.size > MAX_IMAGE_RESOURCES || imageResourceBytes > MAX_IMAGE_RESOURCE_BYTES)) {
      const oldest = imageResources.keys().next().value;
      if (oldest === name) break;
      imageResourceBytes -= imageResources.get(oldest).held;
      imageResources.delete(oldest);
    }
    return rec;
  }
  const remoteImageCache = new Map(); // rawSrc -> Promise<record | null> | record | null
  const MAX_REMOTE_IMAGE_BYTES = 8 * 1024 * 1024;
  const MAX_REMOTE_IMAGE_CACHE = 512;
  function encodeImageBase64(bytes) {
    if (nativeBase64) return nativeBase64(bytes);
    let s = '';
    for (let i = 0; i < bytes.length; i += 0x8000) s += String.fromCharCode.apply(null, bytes.subarray(i, i + 0x8000));
    return btoaImpl(s);
  }
  // (`bytes` a Uint8Array, or base64 as the host gave it.)
  function putHostImage(rawKey, bytes) {
    if (!bytes || !bytes.length) return null;
    const base64 = typeof bytes === 'string';
    if ((base64 ? Math.floor(bytes.length * 3 / 4) : bytes.length) > MAX_REMOTE_IMAGE_BYTES) return null;
    const answer = hostCall('image.put', rawKey + '\n' + (base64 ? bytes : encodeImageBase64(bytes)));
    if (!answer || answer === '0') return null;
    try {
      const sz = JSON.parse(answer);
      return Array.isArray(sz) && sz.length === 2 ? [sz[0] | 0, sz[1] | 0] : null;
    } catch {
      return null;
    }
  }
  // A Blob's image given to the host under its blob: URL as the URL is made (URL.createObjectURL, 07-window.js): a style
  // may name the URL (a background, a list's marker, a border's image), which no img loads, and the host draws a CSS
  // image from the bytes it was given only. Blink's style loads a blob: URL's image as any other. Before, such a
  // background stayed blank: an img of the URL gave the host its bytes, nothing else did. A raster image by its bytes
  // (its header, natively, whatever the Blob's type says: Blink's decoders sniff it), an SVG by its type
  // (image/svg+xml, as Blink takes an SVG image), at most MAX_REMOTE_IMAGE_BYTES. A revoked URL's image stays with the
  // host while an img has it or a style shows it (`blobImageLeft`). `record`: blobData's { bytes, type }.
  function putBlobImage(url, record) {
    if (!record || !record.length || record.length > MAX_REMOTE_IMAGE_BYTES) return;
    if (!isSvgType(record.type) && !imageInfoOf(record.bytes)) return;
    if (putHostImage(url, record.bytes)) holdersOfBlob(url);
  }
  function rememberRemoteImage(key, value) {
    if (!remoteImageCache.has(key) && remoteImageCache.size >= MAX_REMOTE_IMAGE_CACHE) {
      const oldest = remoteImageCache.keys().next().value;
      if (oldest !== undefined) remoteImageCache.delete(oldest);
    }
    remoteImageCache.set(key, value);
  }
  function fetchRemoteImage(rawSrc, href) {
    const existing = remoteImageCache.get(rawSrc);
    if (existing !== undefined) return Promise.resolve(existing);
    const pending = new Promise((resolve) => {
      let reqId = 0, okStatus = false, aborted = false, loaded = 0;
      const chunks = [];
      try {
        reqId = netRequest(href, 'GET', [['accept', 'image/png,image/svg+xml,image/webp,image/*;q=0.8,*/*;q=0.5']], null, { redirect: 'follow' }, {
          head(ev) {
            okStatus = !ev.opaque && ev.status >= 200 && ev.status < 300;
            if (!okStatus) { aborted = true; netAbort(reqId); remoteImageCache.set(rawSrc, null); resolve(null); }
          },
          data(ev, chunk) {
            if (aborted || !okStatus || !chunk) return;
            if (loaded + chunk.length > MAX_REMOTE_IMAGE_BYTES) {
              aborted = true;
              chunks.length = 0;
              netAbort(reqId);
              remoteImageCache.set(rawSrc, null);
              resolve(null);
              return;
            }
            chunks.push(chunk);
            loaded += chunk.length;
          },
          end() {
            if (aborted) return;
            if (!okStatus || loaded === 0) { remoteImageCache.set(rawSrc, null); resolve(null); return; }
            const out = chunks.length === 1 ? chunks[0] : (() => {
              const b = new Uint8Array(loaded);
              let at = 0;
              for (const c of chunks) { b.set(c, at); at += c.length; }
              return b;
            })();
            chunks.length = 0;
            // (Its size as it shows from its bytes, natively: the bytes of another origin go through no built-in a
            // page may replace.)
            const info = imageInfoOf(out), sides = info ? null : svgSidesOf(out);
            const sz = putHostImage(rawSrc, out);
            // (The host keeps a copy: a canvas asks it for its bytes; when it keeps none, the record does. `cors`: with
            // 'net' the realm reads another origin's answers as its fetch does (076-net.js), so an img with a
            // crossorigin attribute leaves a canvas clean.)
            const rec = info && sz ? { url: href, kind: 'raster', w: info[0], h: info[1], from: 'kept', key: rawSrc, held: 0, shown: true, cors: true }
              : info ? { url: href, kind: 'raster', w: info[0], h: info[1], from: 'bytes', bytes: out, held: out.length, shown: false, cors: true }
              : sz ? svgRecord({ url: href, w: sz[0], h: sz[1], from: 'kept', key: rawSrc, held: 0, shown: true, cors: true }, sides)
              : sides ? svgRecord({ url: href, from: 'bytes', bytes: out, held: out.length, shown: false, cors: true }, sides) : null;
            remoteImageCache.set(rawSrc, rec);
            resolve(rec);
          },
          error() {
            if (aborted) return;
            aborted = true;
            chunks.length = 0;
            remoteImageCache.delete(rawSrc);
            resolve(null);
          },
        });
      } catch {
        remoteImageCache.delete(rawSrc);
        resolve(null);
      }
    });
    rememberRemoteImage(rawSrc, pending);
    return pending;
  }
  // The image at `href` (absolute; `raw`, the URL as written, names the host's own copy of a Blob's bytes), as a
  // record, or null when there is none. `blob`: a blob: URL's bytes and type, captured as the request started.
  // `crossOrigin`: the img's crossorigin attribute, null for none.
  function imageRecordAt(href, raw, doc, blob, crossOrigin = null) {
    const known = imageResources.get(imageName(href, crossOrigin));
    if (known) return rememberImage(known);
    if (href.startsWith('blob:')) {
      if (!blob) return null;
      const { bytes } = blob, info = imageInfoOf(bytes), sides = info || !isSvgType(blob.type) ? null : svgSidesOf(bytes);
      if (!info && !sides) return null;
      const sz = putHostImage(raw, bytes);
      const holders = holdersOfBlob(href);
      if (info) return rememberImage({ url: href, kind: 'raster', w: info[0], h: info[1], from: 'bytes', bytes, held: bytes.length, shown: !!sz, holders });
      return rememberImage(svgRecord({ url: href, from: 'bytes', bytes, held: bytes.length, shown: !!sz, holders }, sides));
    }
    if (href.startsWith('data:')) {
      // Its bytes sniffed whatever type it says (Blink's decoders know a format by its signature); an SVG only by its type.
      const body = dataImageSource(href);
      if (body === null) return null;
      const info = imageInfoOf(body);
      if (info) return rememberImage({ url: href, kind: 'raster', w: info[0], h: info[1], from: 'data', held: 0 });
      const sides = /^data:\s*image\/svg\+xml\s*[;,]/i.test(href) ? svgSidesOf(body) : null;
      return sides ? rememberImage(svgRecord({ url: href, from: 'data', held: 0 }, sides)) : null;
    }
    // Another origin's, without 'net': the host's, when it fetches the web for the page (otherOriginImage).
    const origin = originOfAddress(href);
    if (origin === null) return null;
    if (origin !== ownOrigin()) return otherOriginImage(href, raw, crossOrigin);
    // A file of the site, an app's or a granted folder's.
    const had = hostImage(href, crossOrigin);
    if (had !== undefined) return had;
    const path = sitePath(href);
    // A host that does not tell (an older one; an address an Electron app's main process answers, whose handler gave
    // no file): whether it has the file at all first ("1" or "0"; anything else, it cannot tell), so that a missing
    // image is not asked of the handler a second time; then its bytes, read natively and let go.
    const exists = hostCall('resource.exists', path);
    if (exists === '0' || exists === 0 || exists === false) return null;
    const fetched = imageFetch(href);
    if (fetched !== undefined) {
      if (fetched === null) return null;
      const info = imageInfoOf(fetched.source);
      if (info) return rememberImage({ url: href, kind: 'raster', w: info[0], h: info[1], from: 'fetch', held: 0 });
      const sides = /image\/svg\+xml/i.test(fetched.type) ? svgSidesOf(fetched.source) : null;
      return sides ? rememberImage(svgRecord({ url: href, from: 'fetch', held: 0 }, sides)) : null;
    }
    return { url: href, kind: 'unknown', w: 0, h: 0, held: 0 };
  }
  // What the host is asked of the image at `href` (`image.coming`, `image.size`): its address, and how it is asked for when
  // that is not as an img of the page's own origin asks.
  function askedImage(href, crossOrigin) {
    const own = (originOfAddress(href) ?? ownOrigin()) === ownOrigin();
    return own && (crossOrigin === null || !/^https?:/i.test(href)) ? sitePath(href) : href + '\n' + imageMode(crossOrigin);
  }
  // The record of the image the host has at `href`, by its size as it shows ("[w,h]", then 1 for an SVG, 1 for one the page
  // may read, 1 for one its server says not to store; "0": no file, or no image, null); undefined when it does not tell.
  // One of another origin is never read unless the host says so.
  function hostImage(href, crossOrigin) {
    const asked = askedImage(href, crossOrigin), own = (originOfAddress(href) ?? ownOrigin()) === ownOrigin();
    // (A page's own origin that is no site of the web's: its file, however it is asked for.)
    const answer = hostCall('image.size', asked) ?? (own && asked !== sitePath(href) ? hostCall('image.size', sitePath(href)) : null);
    if (answer === '0') return null;
    let size = null;
    if (typeof answer === 'string' && answer !== '') try { size = JSON.parse(answer); } catch { size = null; }
    if (!Array.isArray(size) || size.length < 2) return undefined;
    const [w, h, svg, may, passing] = size, readable = may === undefined ? own : may === 1;
    const rec = { url: href, name: imageName(href, crossOrigin), asked, kind: 'raster', w: w | 0, h: h | 0, held: 0, cors: !own && readable, tainted: !readable,
      from: own && readable ? 'fetch' : 'kept', key: href + '\n' + imageMode(crossOrigin), crossOrigin };
    if (svg) svgRecord(rec, null);
    if (passing) rec.holders = new Set();
    return rememberImage(rec);
  }
  // Another origin's image in a realm without 'net' (an iframe of another origin has none: trust.rs): the host's, when it
  // fetches the web for the page (an Electron app's main process does, through the page's session, for a page from the
  // web and its frames), asked as an img asks it (the HTML Standard's "create a potential-CORS request"): no-cors with
  // credentials, or cors with a crossorigin attribute, destination image, so that an opaque answer still brings its
  // bytes to the decoder, as Blink's renderer gets them. Its bytes are kept (the host shows them: image.put); `cors`:
  // CORS let it through (a canvas stays clean, 0864-canvas.js). The host refusing it (an error status, CORS's refusal,
  // the network's error): broken, its error event. A host that does not answer (none fetches the web): nothing to read
  // it with, as before (it loads, sized 0 x 0; drawn, it draws nothing and taints). Before, an iframe's images of
  // another origin all loaded so: Claude's sign-in challenge drew blank pictures. An img's request is answered later
  // when the host can (otherOriginImageLater: the realm runs meanwhile); this one waits for its answer.
  function otherOriginImage(href, raw, crossOrigin) {
    const fetched = imageFetch(href, { ...otherOriginRequest(crossOrigin), keep: raw });
    return otherOriginRecord(href, raw, crossOrigin, fetched, fetched ? fetched.kept : undefined);
  }
  function otherOriginRequest(crossOrigin) {
    const credentials = crossOrigin === null ? 'include' : String(crossOrigin).toLowerCase() === 'use-credentials' ? 'include' : 'same-origin';
    return { mode: crossOrigin === null ? 'no-cors' : 'cors', credentials, destination: 'image' };
  }
  // An img's request of another origin's image (http or https, not one known already), answered later by the host
  // (hostRequestLater, 07-window.js), `done` given its record (otherOriginImage's) in a task of its own: the realm runs
  // meanwhile, its timers and the user's input, and its other images are fetched at the same time, as Blink's renderer
  // fetches them. Claude's sign-in challenge (an iframe of another origin, its pictures fetched one at a time, each
  // while the whole window waited) took a click 5 to 10 s later. False: not such a request, or the host answers it at
  // once (imageRecordAt then asks it).
  // One the host fetches for the page to be built with is that very request (`image.coming`, as an image of the page's own
  // origin): made here too, each was downloaded twice. The script has its size, whether CORS let it through, and no more.
  // `says`: what the img says of its page (`referrerpolicy`, saysOf), before the name the host is asked by.
  function otherOriginImageLater(href, raw, crossOrigin, done, says = '') {
    if (!/^https?:/i.test(href) || imageResources.has(imageName(href, crossOrigin))) return false;
    if ((originOfAddress(href) ?? ownOrigin()) === ownOrigin()) return false;
    const asked = askedImage(href, crossOrigin), coming = hostCall('image.coming', says + asked);
    if (coming === '1' || coming === '0') {
      const take = () => done(imageResources.get(imageName(href, crossOrigin)) ?? hostImage(href, crossOrigin) ?? null);
      const came = () => (imageComing(href, crossOrigin, says) ? imageLater(asked, came) : take());
      if (coming === '1') imageLater(asked, came);
      else queueTask(take);
      return true;
    }
    // (`keep`: the host keeps the image's bytes, drawn by the address as written, and tells its size, `kept`: they never
    // come through the realm. One CORS let through that it does not keep comes as bytes; any other is broken.)
    const request = { url: href, method: 'GET', headers: {}, body: null, ...otherOriginRequest(crossOrigin), ...(says === '' ? {} : { policy: says.slice(5, -1) }), raw: true, keep: raw };
    return hostRequestLater(request, (r, body, kept) => done(otherOriginRecord(href, raw, crossOrigin, imageAnswer(r, body), kept))) > 0;
  }
  // otherOriginImage's record of the host's answer (imageFetch's). `kept`: the size of the image it kept, [w, h], and 1
  // for an SVG.
  function otherOriginRecord(href, raw, crossOrigin, fetched, kept) {
    const unknown = { url: href, kind: 'unknown', w: 0, h: 0, held: 0 };
    if (fetched === undefined) return unknown;
    const remember = (rec) => { rec.name = imageName(href, crossOrigin); return rememberImage(rec); };
    if (fetched === null) return null;
    const cors = crossOrigin !== null && fetched.response === 'cors', opaque = fetched.response === 'opaque';
    if (Array.isArray(kept) && kept.length >= 2) {
      const rec = { url: href, kind: 'raster', w: kept[0], h: kept[1], from: 'kept', key: href + (opaque ? '\nno-cors' : '\ncors'), held: 0, shown: true, cors, tainted: !cors };
      return remember(kept[2] ? svgRecord(rec, null) : rec);
    }
    const bytes = fetched.source;
    if (!fetched.given && typeof bytes !== 'string' || !bytes.length) return unknown;
    const info = imageInfoOf(bytes);
    const sz = putHostImage(raw, bytes);
    if (info && sz) return remember({ url: href, kind: 'raster', w: info[0], h: info[1], from: 'kept', key: raw, held: 0, shown: true, cors, tainted: !cors });
    if (info) return remember({ url: href, kind: 'raster', w: info[0], h: info[1], from: 'bytes', bytes, held: bytes.length, shown: false, cors, tainted: !cors });
    if (sz) return remember(svgRecord({ url: href, w: sz[0], h: sz[1], from: 'kept', key: raw, held: 0, shown: true, cors, tainted: !cors }, svgSidesOf(bytes)));
    return null;
  }
  // A data: URL's payload as N.imageInfo and N.imageDecode take it (base64 as it is, other text as its bytes), or null. Its
  // fragment is none of it: `…ggg==#2` was no base64, and no picture. (A drawing is written with a bare `#` in its colours, and
  // still shows: what follows its last `>` is the fragment.)
  function dataImageSource(href) {
    const m = /^data:([^,]*?)(?:(;\s*base64\s*),([^#]*)|,(.*)$)/is.exec(href);
    if (!m) return null;
    if (!m[2]) {
      const text = m[4], end = Math.max(text.lastIndexOf('>'), text.lastIndexOf('%3E'), text.lastIndexOf('%3e'));
      const fragment = end < 0 ? -1 : text.indexOf('#', end);
      return percentDecodeBytes(fragment < 0 ? text : text.slice(0, fragment));
    }
    return m[3].includes('%') ? bytesToBinary(percentDecodeBytes(m[3])) : m[3];
  }
  // The page's own origin, as the host gave it: none ('null') where it says so (a sandbox without allow-same-origin, a
  // data: page), its address's, or, for an about:blank or about:srcdoc page, that of the page that made it. Never its base
  // URL's nor anything its markup says: a page whose <base> named another site had that site's images as its own, and read
  // them back from a canvas; a srcdoc's still did.
  let ownAddress = null, ownAddressOrigin = 'null';
  const ofNoOrigin = () => opaqueOrigin || madeBy.opaque;
  function ownOrigin() { return ofNoOrigin() ? 'null' : addressOrigin(); }
  // (The same whatever the sandbox: what is around the page or serves it, never what it may read.)
  function addressOrigin() {
    const url = S.apply(S.mapGet, documents, [N.main()]).url;
    if (isAbout(url)) return madeBy.origin ?? pageAncestors[0] ?? 'null';
    if (url !== ownAddress) { ownAddressOrigin = originOfAddress(url); ownAddress = url; }
    return ownAddressOrigin;
  }
  // The host's answer for a file's bytes: { source: its base64 (or its text's bytes), type, response: the answer's type
  // ('basic', 'cors', 'opaque'), url: the address it ended at (after redirects; null when the host does not say) }, null
  // when it has none (an error status; `failed`: the request was refused, CORS's
  // refusal or the network's error, as an Electron app's main process says it for an img's), undefined when it does not
  // answer. `request`: the request's mode, credentials and destination, when not a fetch's own.
  function imageFetch(href, request) {
    return imageAnswer(hostJson('fetch', { url: href, method: 'GET', headers: {}, body: null, ...request }));
  }
  // (`body`: its body's bytes, when they came beside it.)
  function imageAnswer(r, body) {
    if (!r || typeof r !== 'object') return undefined;
    if (r.failed === true) return null;
    const status = r.status ?? 200;
    if (status !== 0 && (status < 200 || status > 299)) return null;
    const headers = r.headers || {};
    let type = '';
    for (const k of Object.keys(headers)) if (k.toLowerCase() === 'content-type') type = String(headers[k]);
    const source = body !== undefined ? body : typeof r.body64 === 'string' ? r.body64 : new TextEncoderImpl().encode(String(r.body ?? ''));
    return { source, given: body !== undefined, type, response: typeof r.type === 'string' ? r.type : 'basic', url: typeof r.url === 'string' ? r.url : null, kept: r.kept };
  }
  // Whether the page may read what is at `url`, an absolute address: it is of its origin (a page of none has its data: and
  // blob: addresses alone, and no realm loads another's blob:; to a file, every file is the host's own). An address that is
  // no URL is not.
  function readableByPage(url) {
    const record = parseURL(url, null);
    if (record === null) return false;
    if (record.scheme === 'data:') return true;
    return ofNoOrigin() ? record.scheme === 'blob:' : recordOrigin(record) === ownOrigin();
  }
  // An image's bytes when a canvas first draws it (src/dom/js/0864-canvas.js), as N.imageDecode takes them; null when
  // they are not to be had (the host let its copy go, or never kept one).
  // `foreign`: they are another origin's, which CORS did not let the page read, by what the host says of them or by the name
  // they are asked by (`answered_image_key`: an address, a line's end, whether CORS let them through), never by the
  // record alone: it goes through the page's Map methods, which may change it.
  const keptBytes = (key) => {
    key = '' + key;
    const at = S.apply(S.indexOf, key, ['\n']), b64 = hostCall('image.bytes', key);
    return { __proto__: null, bytes: typeof b64 === 'string' && b64 !== '' ? b64 : null, foreign: at >= 0 && !(S.apply(S.slice, key, [at + 1]) === 'cors' || S.apply(S.slice, key, [at + 1]) === 'cors+') };
  };
  const ownBytes = (bytes) => ({ __proto__: null, bytes, foreign: false });
  function imageBytesOf(rec) {
    switch (rec.from) {
      case 'bytes': return ownBytes(rec.bytes);
      case 'data': return ownBytes(dataImageSource(rec.url));
      case 'kept': return keptBytes(rec.key);
      // (`picture`: an image the page has, its bytes read from the host's copy rather than asked of the network again.
      // Asked as its img was: an answer that came opaque, its address sent on to another origin, is that origin's image,
      // which the host kept, and a canvas it is drawn into is tainted (`tainted`, 0864-canvas.js's imageSource), as one
      // that ended there otherwise, or that is not to be had any more.)
      case 'fetch': {
        const f = imageFetch(rec.url, { picture: true, ...otherOriginRequest(rec.crossOrigin ?? null) });
        if (!f) { if (shared.network) rec.tainted = true; return ownBytes(null); }
        const foreign = f.response === 'opaque' || !readableByPage(f.url ?? rec.url);
        if (foreign) rec.tainted = true;
        if (f.response === 'opaque') return keptBytes(rec.url + '\nno-cors');
        return { __proto__: null, bytes: f.source, foreign };
      }
      default: return ownBytes(null);
    }
  }
  // A srcset's candidates, [url, kind, value]: `w` a width, `x` a density (1 without a descriptor).
  function srcsetCandidates(text) {
    const found = [];
    let i = 0;
    while (i < text.length) {
      while (i < text.length && /[\s,]/.test(text[i])) i++;
      if (i >= text.length) break;
      let j = i;
      while (j < text.length && !/\s/.test(text[j])) j++;
      let url = text.slice(i, j);
      let descriptor = '';
      if (url.endsWith(',')) {
        url = stripEnd(url, /,/);
        i = j;
      } else {
        let k = j;
        while (k < text.length && text[k] !== ',') k++;
        descriptor = text.slice(j, k).trim();
        i = k + 1;
      }
      let m;
      if ((m = /^(\d+)w$/.exec(descriptor))) found.push([url, 'w', +m[1]]);
      else if ((m = /^((?:\d+(?:\.\d+)?|\.\d+)(?:e[+-]?\d+)?)x$/i.exec(descriptor))) found.push([url, 'x', +m[1]]);
      else if (descriptor === '') found.push([url, 'x', 1]);
    }
    return found;
  }
  // A sizes attribute's length in CSS px (the compiler's `source_size`): its first entry whose condition holds, 100vw
  // without one.
  function sourceSize(sizes) {
    const w = +G.innerWidth || 0, h = +G.innerHeight || 0;
    const entries = [];
    let depth = 0, from = 0;
    const text = sizes ?? '';
    for (let k = 0; k < text.length; k++) {
      if (text[k] === '(') depth++;
      else if (text[k] === ')') depth = Math.max(0, depth - 1);
      else if (text[k] === ',' && depth === 0) { entries.push(text.slice(from, k)); from = k + 1; }
    }
    entries.push(text.slice(from));
    for (const entry of entries) {
      const item = entry.trim();
      if (item === '') continue;
      // Its length is its last part, a function's call whole.
      let start = item.length;
      depth = 0;
      while (start > 0 && (depth > 0 || !/\s/.test(item[start - 1]))) {
        const c = item[--start];
        if (c === ')') { if (depth === 0 && start < item.length - 1) { start++; break; } depth++; } else if (c === '(') depth--;
      }
      const condition = item.slice(0, start).trim();
      if (condition !== '' && !evaluateMedia(condition)) continue;
      const px = mediaLength(item.slice(start), w, h);
      if (px !== null && px >= 0) return px;
    }
    return w;
  }
  // The image of a srcset, of its sizes and of a src for this screen, [url, density], as Blink picks it
  // (HTMLSrcsetParser's SelectionLogic; the compiler's `Compilation::pick`); null for none.
  function pickImage(srcset, sizes, src) {
    const parsed = srcset === null ? [] : srcsetCandidates(srcset);
    const widths = parsed.some((c) => c[1] === 'w');
    const size = widths ? sourceSize(sizes) : 0;
    const found = [];
    for (const [url, kind, value] of parsed) {
      const density = kind === 'w' ? (size > 0 ? value / size : 0) : value;
      if (density > 0 && Number.isFinite(density)) found.push([url, density]);
    }
    if (src !== null && src.trim() !== '' && !widths && !found.some((c) => c[1] === 1)) found.push([src, 1]);
    if (!found.length) return null;
    found.sort((a, b) => a[1] - b[1]);
    const each = found.filter((c, k) => k === 0 || found[k - 1][1] !== c[1]);
    const ratio = +G.devicePixelRatio || 1;
    let i = 0;
    while (i + 1 < each.length) {
      const next = each[i + 1][1];
      if (next < ratio) { i++; continue; }
      const current = each[i][1];
      if ((ratio <= 1 && ratio > current) || ratio >= Math.sqrt(current * next)) i++;
      break;
    }
    return each[i];
  }
  const pictureOf = (id) => {
    const parent = N.parent(id);
    return parent && N.kind(parent) === 1 && isHtml(parent, 'picture') ? parent : 0;
  };
  // The image an img shows, [url as written, density]: its picture's first source that is for this window and of a type
  // drawn here, else its own src and srcset. (The sources were not looked at: `currentSrc`, `naturalWidth`, and the
  // load events of a page's lazy pictures were those of the img's own src, when it had one.)
  function chosenImage(id) {
    const picture = pictureOf(id);
    if (picture) for (let s = N.first(picture); s && s !== id; s = N.next(s)) {
      if (N.kind(s) !== 1 || !isHtml(s, 'source')) continue;
      const srcset = N.getAttr(s, 'srcset');
      if (srcset === null || srcset.trim() === '') continue;
      if (/^image\/(?:jxl|heic)$/i.test((N.getAttr(s, 'type') ?? '').trim())) continue;
      const media = (N.getAttr(s, 'media') ?? '').trim();
      if (media !== '' && !evaluateMedia(media)) continue;
      const chosen = pickImage(srcset, N.getAttr(s, 'sizes'), null);
      if (chosen) return chosen;
    }
    return pickImage(N.getAttr(id, 'srcset'), N.getAttr(id, 'sizes'), N.getAttr(id, 'src')) ?? ['', 1];
  }
  // An img whose choice may be another one now (its sizes, its picture or a source of it changed): the image asked
  // again when it is; its density alone, when only that is.
  const chooseImageAgain = (id) => imagesOf(id).choose(id);
  function chooseOwnImage(id) {
    const state = imageStates.get(id);
    const [url, density] = chosenImage(id);
    if ((state ? state.raw : '') !== url.trim()) return updateOwnImage(id);
    if (!state || state.density === density) return;
    state.density = density;
    if (imageNaturals.has(id)) imageNaturals.set(id, naturalsOf(state.rec, density));
  }
  const choosePictureAgain = (picture) => {
    if (picture && N.kind(picture) === 1 && isHtml(picture, 'picture'))
      for (let c = N.first(picture); c; c = N.next(c)) if (N.kind(c) === 1 && isHtml(c, 'img')) chooseImageAgain(c);
  };
  {
    const previous = childrenChanged;
    childrenChanged = (parent) => { previous(parent); choosePictureAgain(parent); };
  }
  // An image's natural size in CSS px: its file's over its density.
  const naturalsOf = (rec, density) => (density === 1 ? [rec.w, rec.h] : [Math.floor(rec.w / density + 1e-6), Math.floor(rec.h / density + 1e-6)]);
  // The lazy images (`loading=lazy`) whose picture is not asked for yet: `waiting` of their state asks for it, called once
  // the host says that they are near the window (`__lily_images_near`) or they are lazy no more. Until then `complete` is
  // false, `currentSrc` empty, no event comes, and decode() is not settled; one a script made and put nowhere waits for
  // ever; one of an address that another image has asked for waits too until the page has it (Chromium 152, all of it).
  // Under a host that does not tell, they are asked for as the others are.
  let imagesWait;
  // The lazy images whose picture was asked for: whatever their src becomes, it is asked for at once. (One that was eager
  // then is not: made lazy since, it waits for its next.)
  const imagesWereNear = new Set();
  const isLazy = (id) => /^lazy$/i.test(N.getAttr(id, 'loading') ?? '');
  const hostTellsNear = () => (imagesWait ??= hostCall('images.wait', '') === '1');
  const waitsToBeNear = (id, href) => isLazy(id) && !imagesWereNear.has(id) && !imageResources.has(imageName(href, N.getAttr(id, 'crossorigin')));
  function imageNear(id) {
    const state = imageStates.get(id);
    if (state?.lazy) imagesWereNear.add(id);
    state?.waiting?.();
  }
  // decode() calls waiting on an img: each settled as its request settled (EncodingError when it is broken or its
  // pixels cannot be had), or rejected all when another request replaces it.
  const decodeRefused = () => fail('EncodingError', 'The source image cannot be decoded.');
  function settleDecode(state, resolve, reject) {
    const rec = state && state.rec;
    if (!rec) return reject(decodeRefused());
    // (A picture of the site: decoded once, by the host that draws it, which says when it can be drawn without waiting.)
    if (rec.kind === 'raster' && !/^(?:data|blob):/i.test(rec.url) && originOfAddress(rec.url) === ownOrigin()) {
      const asked = sitePath(rec.url), waiting = picturesDecoding.get(asked);
      if (waiting) return void waiting.push([resolve, reject]);
      if (hostCall('image.decode', asked) === '1') return void picturesDecoding.set(asked, [[resolve, reject]]);
    }
    if (rec.kind === 'raster' && !imagePixelsOf(rec)) return reject(decodeRefused());
    resolve();
  }
  // The decode() calls waiting for the host, by the site's path of their picture; what it says of them: each "1" or "0", then
  // the path, a tab between two.
  const picturesDecoding = new Map();
  function picturesDecoded(text) {
    for (const told of text.split('\t')) {
      const asked = told.slice(1), waiting = picturesDecoding.get(asked);
      picturesDecoding.delete(asked);
      for (const [resolve, reject] of waiting ?? []) if (told[0] === '1') resolve(); else reject(decodeRefused());
    }
  }
  // What an img has of its image, let go of: one freed with its node, then any other, whose decode() calls are refused.
  function dropImage(id) {
    const state = imageStates.get(id);
    imageNaturals.delete(id);
    if (!state) return undefined;
    imageStates.delete(id);
    letGoOfImage(state.rec, state);
    letGoOfImage(state.had, state);
    return state;
  }
  function forgetImage(id) {
    const before = dropImage(id);
    if (before?.waiting) imageRequests.delete(id);
    if (before) for (const [, reject] of before.waiters) reject(decodeRefused());
  }
  // It goes to another document: one on its way ends with no event.
  function leaveOwnImage(id) {
    imageRequests.delete(id);
    forgetImage(id);
  }
  const imagesIn = (root) => (isHtml(root, 'img') ? [root, ...N.elements(root, 1, 'img')] : N.elements(root, 1, 'img'));
  // A subtree (not its shadow trees) that came from another document, or is a copy: its images are asked for in this one,
  // and let go of in a document without a window (a template's contents), which asks for nothing; the pictures of its
  // styles and svg images are asked for too. `brings`: which of them it has; `old`: the document it came from, 0 for a copy.
  function picturesBrought(root, brings, old = 0) {
    if (brings & BRINGS_IMG) for (const img of imagesIn(root)) {
      if (old) documentImages(old).leave(img);
      updateImageData(img);
    }
    if (!(brings & BRINGS_PICTURE) || N.owner(root) !== N.main()) return;
    if (N.kind(root) === 1) { loadStyleImages(root); loadSvgImage(root); }
    for (const e of N.query(root, '[style*="url("], image', true)) { loadStyleImages(e); loadSvgImage(e); }
  }
  function updateOwnImage(id) {
    const doc = N.owner(id);
    if (doc !== N.main() && !isFrameDocument(doc)) return;
    const src = N.getAttr(id, 'src');
    const srcset = N.getAttr(id, 'srcset');
    const before = imageStates.get(id), had = before ? before.rec ?? before.had : null;
    forgetImage(id);
    // (Its picture on its way is no longer awaited, by its own events nor by the window's `load`: Chromium 152's, for a src
    // taken away. An address in its place is asked for below.)
    if (imageRequests.delete(id)) loadMayCome();
    if (src === null && srcset === null && !pictureOf(id)) return;
    const [chosen, density] = chosenImage(id);
    // (A picture whose sources are none for this window yet, a srcset of nothing, and no src: no image, no event.)
    if (src === null && chosen.trim() === '') return;
    // (Numbered across the images: a request of an img freed since finds its id given to another img, whose own
    // request has another number.)
    const n = ++imageRequestCount;
    imageRequests.set(id, n);
    const raw = chosen.trim();
    const href = raw === '' ? '' : addressIn(doc, raw) ?? '';
    // (`nothing`: there is no address to ask, and the image is complete, broken, before its `error` comes: at once for an
    // empty src, in a microtask for one that cannot be read, which currentSrc gives as it was written. Chromium 152.)
    const state = { url: href || raw, raw, density, rec: undefined, failed: false, waiters: [], lazy: false, waiting: null, nothing: chosen === '' && !src, had };
    if (had && had.holders) had.holders.add(state);
    imageStates.set(id, state);
    if (href === '' && !state.nothing) enqueueMicrotask(() => { state.nothing = true; });
    // A blob's bytes as the address is given (the URL may be revoked before its task runs: the image still loads).
    const blob = blobAt(href);
    if (href === '' || doc !== N.main() || !hostTellsNear()) return askImage(id, n, doc, state, href, blob);
    // Whether it waits to be near is known in a microtask, as Blink's (image_loader.cc): a script gives an img its src,
    // then its `loading`, and a far one was asked for in between. (Its wrapper held until then: see askImage.)
    const pin = liveWrapper(id);
    state.url = '';
    state.waiting = () => { state.waiting = null; state.url = href; askImage(id, n, doc, state, href, blob, pin); };
    enqueueMicrotask(() => {
      if (imageStates.get(id) !== state || !state.waiting) return;
      state.lazy = isLazy(id);
      if (!waitsToBeNear(id, href)) {
        // (Lazy, of an address the page has: it is lazy no more, as one that came near.)
        if (state.lazy) imagesWereNear.add(id);
        return state.waiting();
      }
      // (Its wrapper and its blob's bytes held no more: one put nowhere waits for ever, and goes with its page's last
      // reference to it; one whose blob: address is revoked meanwhile is broken once it is near, in Chromium too.)
      state.waiting = () => { state.waiting = null; state.url = href; askImage(id, n, doc, state, href, blobAt(href)); };
    });
  }
  function blobAt(href) {
    const record = href.startsWith('blob:') && blobURLs.has(href) ? blobData.get(blobURLs.get(href)) : null;
    return record ? { bytes: record.bytes, type: record.type } : null;
  }
  // The request `n` of an img of `doc`, for the image at `href` (none for ''), `blob` its bytes and type when it is a blob's.
  function askImage(id, n, doc, state, href, blob, pin = liveWrapper(id)) {
    const { raw } = state;
    // (The img's wrapper, held until the request ends: an image script made and let go of, `new Image()` given a src,
    // still loads and fires, its listeners kept with its wrapper.)
    const settle = (rec) => {
      if (imageRequests.get(id) !== n) return letGoOfImage(rec, state);
      imageRequests.delete(id);
      // (Moved out of an iframe's page that is gone, whose realm nobody told: asked for again by its new document's.)
      if (N.owner(id) !== doc) return letGoOfImage(rec, state);
      const had = state.had;
      state.rec = rec;
      state.had = null;
      if (rec !== had) letGoOfImage(had, state);
      if (rec && rec.holders) rec.holders.add(state);
      state.failed = !rec && href !== '';
      if (rec && (rec.w || rec.h)) imageNaturals.set(id, naturalsOf(rec, state.density));
      if (rec && rec.shown) hostImageReady(id);
      const waiting = state.waiters;
      state.waiters = [];
      for (const [resolve, reject] of waiting) settleDecode(state, resolve, reject);
      fireLoadOrError(id, rec ? 'load' : 'error', pin);
      loadMayCome();
    };
    // Another origin's, answered later by the host (its record in a task of its own), this realm running meanwhile: a
    // page from the web's asked of its network first (an Electron app's main process, as a renderer's go through its
    // session: the page's Referer, its cookies, its webRequest listeners), the bridge's own (`net`, which carries none
    // of them) only when the host does not answer it. (Before, a granted `net` took them first: a server checking the
    // Referer refused the pictures of Claude's page.) One known already is the one had, however it came.
    const crossOrigin = N.getAttr(id, 'crossorigin'), says = saysOf(id, true);
    if (href !== '' && otherOriginImageLater(href, raw, crossOrigin, settle, says)) return;
    if (href !== '' && doc === N.main() && !imageResources.has(imageName(href, crossOrigin)) && netRoute(href)) {
      fetchRemoteImage(raw, href).then((rec) => {
        queueTask(() => settle(rec ? rememberImage(rec) : null));
      }, () => {
        queueTask(() => settle(null));
      });
      return;
    }
    const request = () => {
      if (imageRequests.get(id) !== n) return;
      if (href !== '' && imageComing(href, crossOrigin, says)) return imageLater(askedImage(href, crossOrigin), request);
      settle(href === '' ? null : imageRecordAt(href, raw, doc, blob, crossOrigin));
    };
    queueTask(request);
  }
  // Whether the window's `load` waits for a picture still: an img asked for and not come, in the page or not, but for the
  // lazy ones (asked for at once here).
  function picturesHoldLoad() {
    for (const id of imageRequests.keys()) if ((N.getAttr(id, 'loading') ?? '').toLowerCase() !== 'lazy') return true;
    return false;
  }
  // Whether an image of the web is still to come: the host asks for it (an Electron app's main process, for a page from
  // the web) and answers at once, "1" while it has no answer. Asked for without it, its size kept the whole page
  // waiting for it.
  function imageComing(href, crossOrigin, says = '') {
    return /^https?:/i.test(href) && !imageResources.has(imageName(href, crossOrigin)) && hostCall('image.coming', says + askedImage(href, crossOrigin)) === '1';
  }
  // The requests of images still to come, by the address the host was asked for: made again once it says that the picture
  // came (`__lily_pictures_come`), or all together a little later, less often while none has come.
  const imagesLate = new Map();
  let imagesLateEvery = 50;
  let imagesLateTimer = false;
  function imageLater(address, request) {
    const waiting = imagesLate.get(address);
    if (waiting) waiting.push(request);
    else imagesLate.set(address, [request]);
    if (imagesLateTimer) return;
    imagesLateTimer = true;
    addTimer(() => {
      imagesLateTimer = false;
      const due = imagesLate.size;
      askLateImages([...imagesLate.keys()]);
      imagesLateEvery = due > 0 && imagesLate.size === due ? Math.min(imagesLateEvery * 2, 800) : 50;
    }, imagesLateEvery, [], false);
  }
  function askLateImages(addresses) {
    for (const address of addresses) {
      const due = imagesLate.get(address) ?? [];
      imagesLate.delete(address);
      for (const again of due) again();
    }
  }
  // The pictures of the web an element's style attribute names (a background's, a mask's, a border's image): asked of
  // the network as an img's are (the main process first, then the bridge's own `net`), each once, then every element of
  // the page whose style names one restyled once it has come (its record, as an img's: the host draws it from the bytes
  // it was given). Before, only an img fetched a picture of another origin: a background a script set,
  // `style="background-image: url(https://…)"` (React's style prop: Lunar Client's news cards), stayed grey unless an
  // img of the same address had loaded it.
  const STYLE_URLS = /url\(\s*(['"]?)(https?:\/\/[^'")\s]+)\1\s*\)/gi;
  const styleImagesAsked = new Set();
  // Whether what names a picture is to be drawn again for it: the host was given its bytes here. (One the host fetched itself
  // is brought in by the page, wherever it is named. Its style holds it, no img: it is not let go of with one.)
  function givenHere(rec) {
    if (rec) rec.holders = null;
    return !!rec && rec.shown === true;
  }
  function loadStyleImages(e, text = N.getAttr(e, 'style')) {
    if (!text || !text.includes('url(') || N.owner(e) !== N.main()) return;
    for (const m of text.matchAll(STYLE_URLS)) {
      const raw = m[2];
      if (styleImagesAsked.has(raw)) continue;
      styleImagesAsked.add(raw);
      const done = (rec) => queueTask(() => { if (givenHere(rec)) restyleNaming(raw); });
      if (imageResources.has(raw) || otherOriginImageLater(raw, raw, null, done)) continue;
      if (netRoute(raw)) fetchRemoteImage(raw, raw).then(done, () => {});
    }
  }
  function restyleNaming(raw) {
    for (const e of N.elements(N.main(), 0, '')) {
      const style = N.getAttr(e, 'style');
      if (style !== null && style.includes(raw)) hostImageReady(e);
    }
  }
  // The picture of the web an svg's `image` names (its href, xlink:href without one), asked of the network as an img's
  // is, then the image and those of the same address drawn again. (Speedtest's gauge: its colours are a picture cut by
  // the needle's path; asked by nothing, the gauge stayed grey.) Its address as written is the one the svg's markup
  // gives the host, so a picture of the page's own origin, which the host has as the page's files, is not asked again.
  const svgImagesAsked = new Set();
  // What an svg's element names: its `href`, its `xlink:href` without one; null without either.
  const svgHref = (e) => N.getAttr(e, 'href') ?? N.getAttrNS(e, XLINK_NS, 'href');
  const svgImageURL = (e) => (svgHref(e) ?? '').trim();
  function loadSvgImage(e) {
    if (N.kind(e) !== 1 || N.ns(e) !== 2 || localNameOf(e) !== 'image' || N.owner(e) !== N.main()) return;
    const raw = svgImageURL(e);
    if (raw === '' || svgImagesAsked.has(raw) || /^(?:data|blob):/i.test(raw)) return;
    const href = addressIn(N.main(), raw);
    if (href === null) return;
    svgImagesAsked.add(raw);
    const done = (rec) => queueTask(() => {
      if (!givenHere(rec)) return;
      for (const other of N.elements(N.main(), 2, 'image')) if (svgImageURL(other) === raw) hostImageReady(other);
    });
    if (otherOriginImageLater(href, raw, null, done)) return;
    if (!imageResources.has(href) && netRoute(href)) fetchRemoteImage(raw, href).then(done, () => {});
  }
  const IMAGE_SOURCE_ATTRIBUTES = new Set(['srcset', 'sizes', 'media', 'type']);
  {
    const previous = attributeSteps;
    attributeSteps = (e, local, ns, old, value) => {
      previous(e, local, ns, old, value);
      if (ns === null && (local === 'src' || local === 'srcset') && isHtml(e, 'img')) updateImageData(e);
      // (Asked for in another way, another request, and its `load` again: Chromium 152, "relevant mutations".)
      if (ns === null && local === 'crossorigin' && isHtml(e, 'img') && imageMode(old) !== imageMode(value)) updateImageData(e);
      if (ns === null && old !== value) {
        if (local === 'sizes' && isHtml(e, 'img')) chooseImageAgain(e);
        // (Lazy no more: asked for at the end of the script that made it so.)
        else if (local === 'loading' && !isLazy(e) && isHtml(e, 'img') && imagesOf(e).states.get(e)?.waiting) enqueueMicrotask(() => { if (!isLazy(e)) imagesOf(e).near(e); });
        else if (IMAGE_SOURCE_ATTRIBUTES.has(local) && isHtml(e, 'source')) choosePictureAgain(N.parent(e));
      }
      if (local === 'href' && value !== null) loadSvgImage(e);
      if (ns === null && local === 'style' && value !== null) loadStyleImages(e, value);
    };
  }
  iface('HTMLImageElement', 'img', (c) => {
    reflect(c, 'alt src:u srcset sizes useMap:s:usemap isMap:b:ismap referrerPolicy:s:referrerpolicy name lowsrc:u align hspace:n vspace:n longDesc:u:longdesc border fetchPriority:s:fetchpriority');
    enumerated(c, 'crossOrigin', 'crossorigin', ['anonymous', 'use-credentials'], null, 'anonymous');
    enumerated(c, 'decoding', 'decoding', ['sync', 'async', 'auto'], 'auto', 'auto');
    enumerated(c, 'loading', 'loading', ['lazy', 'eager'], 'eager', 'eager');
    // An img's width and height as Blink gives them (HTMLImageElement::width): an img with a box, its content box's
    // (laid out, untransformed); one without (not in the document, display none), its attribute, else its image's
    // natural size, else 0 (the HTML Standard: the natural size of an image not being rendered). Before, an img without
    // a box gave its box's 0: a page sizing a picture by a preloaded `new Image()`'s width and height (an aspect ratio
    // of 0 / 0) laid it out 0 high. A host that tells no layout: a connected img's box, as before.
    for (const p of ['width', 'height']) Object.defineProperty(c.prototype, p, {
      get() {
        const id = this[ID];
        const l = layoutOf(id);
        if (l && !l.none) {
          const [a, b] = p === 'width' ? [0, 2] : [1, 3];
          return Math.max(0, Math.round(l[p] - l.border[a] - l.border[b] - l.padding[a] - l.padding[b]));
        }
        const n = parseNonNegative(getA(id, p) ?? '');
        if (n !== null && n !== undefined) return n;
        if (!l && isConnected(id)) return Math.round(boxOf(id)[p]);
        return imagesOf(id).naturals.get(id)?.[p === 'width' ? 0 : 1] ?? 0;
      },
      set(v) { setA(this[ID], p, String(Number(v) >>> 0)); },
      enumerable: true, configurable: true,
    });
    Object.defineProperties(c.prototype, {
      naturalWidth: { get() { return imagesOf(this[ID]).naturals.get(this[ID])?.[0] ?? 0; }, configurable: true },
      naturalHeight: { get() { return imagesOf(this[ID]).naturals.get(this[ID])?.[1] ?? 0; }, configurable: true },
      complete: { get() { const images = imagesOf(this[ID]); return !images.requests.has(this[ID]) || images.states.get(this[ID])?.nothing === true; }, configurable: true },
      currentSrc: { get() { return imagesOf(this[ID]).states.get(this[ID])?.url ?? ''; }, configurable: true },
      x: { get() { return Math.round(boxOf(this[ID]).x); }, configurable: true },
      y: { get() { return Math.round(boxOf(this[ID]).y); }, configurable: true },
    });
    // Resolved once the image's pixels are had (decoded now, kept for a canvas), as Blink's decode() (image_loader.cc);
    // rejected with an EncodingError when it is broken, has no src, or is replaced by another request first.
    c.prototype.decode = function () {
      const id = this[ID];
      return new Promise((resolve, reject) => {
        const images = imagesOf(id), state = images.states.get(id);
        if (state && images.requests.has(id)) state.waiters.push([resolve, reject]);
        else settleDecode(state, resolve, reject);
      });
    };
  });
  iface('HTMLIFrameElement', 'iframe', (c) => {
    reflect(c, 'src:u srcdoc name sandbox:t allow allowFullscreen:b:allowfullscreen width height referrerPolicy:s:referrerpolicy align scrolling frameBorder:s:frameborder longDesc:u:longdesc marginHeight:s:marginheight marginWidth:s:marginwidth', { sandbox: IFRAME_SANDBOX });
    enumerated(c, 'loading', 'loading', ['lazy', 'eager'], 'eager', 'eager');
    Object.defineProperties(c.prototype, {
      contentWindow: { get() { return null; }, configurable: true },
      contentDocument: { get() { return null; }, configurable: true },
    });
    c.prototype.getSVGDocument = () => null;
  });
  iface('HTMLEmbedElement', 'embed', (c) => reflect(c, 'src:u type width height align name'));
  iface('HTMLObjectElement', 'object', (c) => {
    validated(c);
    reflect(c, 'data:u type name useMap:s:usemap width height align archive code declare:b hspace:n standby vspace:n codeBase:u:codebase codeType:s:codetype border');
    Object.defineProperties(c.prototype, {
      form: { get() { return wrap(formOwner(this[ID])); }, configurable: true },
      contentDocument: { get() { return null; }, configurable: true },
      contentWindow: { get() { return null; }, configurable: true },
    });
  });
  // Text tracks (HTML §4.8.11.11): a <track>'s and addTextTrack's, listed by their media element. No media is played
  // here, so no track's file is read: its cues are those a script adds. Before, a <track> had no `track` and textTracks
  // was always empty (svelte.dev reads `video.textTracks[0].cues` as it starts, and showed its error page).
  const TRACK_KINDS = ['subtitles', 'captions', 'descriptions', 'chapters', 'metadata'];
  const trackState = new WeakMap(); // TextTrack -> { element, kind, label, language, mode, cues, active, list }
  const cueState = new WeakMap(); // TextTrackCue -> { track }
  const indexed = (proto, items) => new Proxy(Object.create(proto), {
    get(t, key) {
      if (typeof key === 'string' && isIndex(key)) return items()[key];
      if (key === 'length') return items().length;
      return Reflect.get(t, key);
    },
    has: (t, key) => typeof key === 'string' && isIndex(key) ? +key < items().length : Reflect.has(t, key),
    ownKeys: (t) => [...items().keys()].map(String).concat(Reflect.ownKeys(t)),
    getOwnPropertyDescriptor(t, key) {
      if (typeof key !== 'string' || !isIndex(key)) return Reflect.getOwnPropertyDescriptor(t, key);
      return +key < items().length ? { value: items()[key], writable: false, enumerable: true, configurable: true } : undefined;
    },
    set: (t, key, value) => !(typeof key === 'string' && isIndex(key)) && Reflect.set(t, key, value),
  });
  class TextTrackCue extends EventTarget {
    constructor(startTime, endTime) {
      if (new.target === TextTrackCue) throw new TypeError('Illegal constructor');
      super();
      cueState.set(this, { track: null });
      Object.assign(this, { id: '', startTime: Number(startTime), endTime: Number(endTime), pauseOnExit: false });
    }
    get track() { return cueState.get(this).track; }
  }
  class VTTCue extends TextTrackCue {
    constructor(startTime, endTime, text) {
      if (arguments.length < 3) throw new TypeError(`Failed to construct 'VTTCue': 3 arguments required, but only ${arguments.length} present.`);
      super(startTime, endTime);
      Object.assign(this, { text: String(text), region: null, vertical: '', snapToLines: true, line: 'auto', lineAlign: 'start', position: 'auto', positionAlign: 'auto', size: 100, align: 'center' });
    }
    getCueAsHTML() { const f = wrap(N.main()).createDocumentFragment(); f.append(this.text.replace(/<[^>]*>/g, '')); return f; }
  }
  class TextTrackCueList {
    constructor() { throw new TypeError('Illegal constructor'); }
    getCueById(id) { id = String(id); return (id && [...this].find((c) => c.id === id)) || null; }
    [Symbol.iterator]() { return Array.prototype.values.call(this); }
  }
  class TextTrack extends EventTarget {
    constructor() { if (!allowConstruct) throw new TypeError('Illegal constructor'); super(); }
    get kind() { const s = trackState.get(this); return s.element ? wrap(s.element).kind : s.kind; }
    get label() { const s = trackState.get(this); return s.element ? getA(s.element, 'label') ?? '' : s.label; }
    get language() { const s = trackState.get(this); return s.element ? getA(s.element, 'srclang') ?? '' : s.language; }
    get id() { const s = trackState.get(this); return s.element ? getA(s.element, 'id') ?? '' : ''; }
    get inBandMetadataTrackDispatchType() { return ''; }
    get mode() { const s = trackState.get(this); return s.mode ?? (s.element && getA(s.element, 'default') !== null ? 'showing' : 'disabled'); }
    set mode(v) { if (['disabled', 'hidden', 'showing'].includes(String(v))) trackState.get(this).mode = String(v); }
    get cues() { return this.mode === 'disabled' ? null : trackState.get(this).cueList; }
    get activeCues() { return this.mode === 'disabled' ? null : trackState.get(this).activeList; }
    addCue(cue) {
      const c = cueState.get(cue);
      if (!c) throw new TypeError("Failed to execute 'addCue' on 'TextTrack': parameter 1 is not of type 'TextTrackCue'.");
      if (c.track) c.track.removeCue(cue);
      c.track = this;
      const { cues } = trackState.get(this);
      const at = cues.findIndex((o) => o.startTime > cue.startTime || (o.startTime === cue.startTime && o.endTime < cue.endTime));
      cues.splice(at < 0 ? cues.length : at, 0, cue);
    }
    removeCue(cue) {
      const { cues } = trackState.get(this);
      const at = cues.indexOf(cue);
      if (at < 0) throw fail('NotFoundError', "Failed to execute 'removeCue' on 'TextTrack': The specified cue is not listed in the TextTrack's list of cues.");
      cues.splice(at, 1);
      cueState.get(cue).track = null;
    }
  }
  class TextTrackList extends EventTarget {
    constructor() { throw new TypeError('Illegal constructor'); }
    getTrackById(id) { id = String(id); return (id && [...this].find((t) => t.id === id)) || null; }
    [Symbol.iterator]() { return Array.prototype.values.call(this); }
  }
  function makeTrack(state) {
    allowConstruct++;
    let track;
    try { track = new TextTrack(); } finally { allowConstruct--; }
    const cues = [];
    trackState.set(track, { element: 0, kind: 'subtitles', label: '', language: '', mode: null, cues, cueList: indexed(TextTrackCueList.prototype, () => cues), activeList: indexed(TextTrackCueList.prototype, () => []), ...state });
    return track;
  }
  // (Each kept by its element's wrapper, as the other lists of an element's: perNode.)
  const elementTracks = new WeakMap(), addedTracks = new WeakMap(), trackLists = new WeakMap();
  const trackOf = (id) => perNode(elementTracks, id, () => makeTrack({ element: id }));
  const addedTo = (id) => perNode(addedTracks, id, () => []);
  const tracksOf = (id) => childElementIds(id).filter((c) => isHtml(c, 'track')).map(trackOf).concat(addedTo(id));

  // ---- The media elements: their members, Media Source Extensions and Media Capabilities are src/media.js's, compiled
  // natively (__dom.mediaSetup) the first time one is reached or an element has something to play. ----
  let mediaApi = null;
  const MEDIA_GLOBALS = ['MediaError', 'TimeRanges', 'VideoPlaybackQuality', 'MediaSource', 'SourceBuffer', 'SourceBufferList', 'MediaCapabilities'];
  const mediaLazy = new Map();
  function media() {
    if (mediaApi) return mediaApi;
    mediaApi = N.mediaSetup()({
      G, N, ID, wrap, isHtml, getA, fail, constants, hostCall, hostCallBytes, hostRequest, hostFetch,
      netRoute, netRequest, netAbort, queueTask, fireEvent, Event, EventTarget, defineHandlers, isConnected, childIds,
      addTimer: addInternalTimer, dropTimer: (id) => timers.delete(id), requestFrame: requestAnimationFrame, parse: hostParse, stringify: hostStringify,
      indexed: (proto, items) => indexed(proto, items),
      urlOf: (id, src) => { try { return new URL(src, documentBaseURL(N.owner(id))).href; } catch { return null; } },
      // A blob: or data: address's bytes: null when there are none, undefined for another address.
      blobOf: (url) => {
        if (url.startsWith('blob:')) { const b = blobURLs.get(url); return b ? blobData.get(b) || null : null; }
        if (!url.startsWith('data:')) return undefined;
        const r = hostFetch(url);
        return r && { length: r.bytes.length, cut: (from, to) => [r.bytes.subarray(from, to)] };
      },
      hostOf: (id) => (inDocument(id) === mainDocument ? N.hostId(id) : 0),
      // Whether its document is a page's or a frame's: one without a window (a template's contents, a parser's) loads nothing.
      windowed: (id) => { const doc = N.owner(id); return doc === N.main() || isFrameDocument(doc); },
      newObjectURL: () => 'blob:' + ownOrigin() + '/' + systemUUID(),
      matches: (query) => matchMedia(query).matches,
      bytesOf: (base64) => base64ToBytes(base64),
      networkPage: () => networkPage, corsPage: () => corsPage, activated: () => hasBeenActive, activate: noteActivation,
      fullscreen: (el) => { el.requestFullscreen().catch(() => {}); },
    });
    for (const name of MEDIA_GLOBALS) {
      const d = Object.getOwnPropertyDescriptor(G, name);
      if (d && d.get === mediaLazy.get(name)) Object.defineProperty(G, name, { value: mediaApi.globals[name], writable: true, configurable: true, enumerable: false });
    }
    return mediaApi;
  }
  for (const name of MEDIA_GLOBALS) {
    const get = () => { media(); return G[name]; };
    mediaLazy.set(name, get);
    Object.defineProperty(G, name, {
      get, set(value) { Object.defineProperty(G, name, { value, writable: true, configurable: true, enumerable: false }); },
      configurable: true, enumerable: false,
    });
  }
  // An interface's members of media.js: `name` read only, `name=` written too, `name()` a method.
  function mediaMembers(C, names) {
    for (const spec of names.split(' ')) {
      const name = /^\w+/.exec(spec)[0];
      let d;
      const own = () => (d ??= Object.getOwnPropertyDescriptor(media().element, name));
      if (spec.endsWith('()')) {
        const f = { [name](...args) { return own().value.apply(this, args); } }[name];
        Object.defineProperty(C.prototype, name, { value: f, writable: true, enumerable: true, configurable: true });
      } else {
        const accessor = spec.endsWith('=')
          ? { get [name]() { return own().get.call(this); }, set [name](v) { own().set.call(this, v); } }
          : { get [name]() { return own().get.call(this); } };
        Object.defineProperty(C.prototype, name, Object.getOwnPropertyDescriptor(accessor, name));
      }
    }
  }
  const HTMLMediaElement = htmlInterface('HTMLMediaElement', '', class extends HTMLElement {
    get textTracks() { const id = this[ID]; return perNode(trackLists, id, () => indexed(TextTrackList.prototype, () => tracksOf(id))); }
    addTextTrack(kind, label = '', language = '') {
      if (!TRACK_KINDS.includes(String(kind))) throw new TypeError(`Failed to execute 'addTextTrack' on 'HTMLMediaElement': The provided value '${kind}' is not a valid enum value of type TextTrackKind.`);
      const track = makeTrack({ kind: String(kind), label: String(label), language: String(language), mode: 'hidden' });
      addedTo(this[ID]).push(track);
      return track;
    }
  });
  mediaMembers(HTMLMediaElement, 'error currentSrc networkState readyState seeking paused ended duration currentTime= volume= muted= playbackRate= ' +
    'defaultPlaybackRate= preservesPitch= buffered played seekable srcObject= mediaKeys play() pause() load() fastSeek() canPlayType() setMediaKeys()');
  reflect(HTMLMediaElement, 'src:u autoplay:b loop:b controls:b defaultMuted:b:muted');
  enumerated(HTMLMediaElement, 'preload', 'preload', ['none', 'metadata', 'auto'], 'metadata', 'metadata');
  enumerated(HTMLMediaElement, 'crossOrigin', 'crossorigin', ['anonymous', 'use-credentials'], null, 'anonymous');
  constants(HTMLMediaElement, { NETWORK_EMPTY: 0, NETWORK_IDLE: 1, NETWORK_LOADING: 2, NETWORK_NO_SOURCE: 3, HAVE_NOTHING: 0,
    HAVE_METADATA: 1, HAVE_CURRENT_DATA: 2, HAVE_FUTURE_DATA: 3, HAVE_ENOUGH_DATA: 4 });
  htmlInterface('HTMLVideoElement', 'video', class extends HTMLMediaElement {});
  mediaMembers(G.HTMLVideoElement, 'videoWidth videoHeight webkitDecodedFrameCount webkitDroppedFrameCount getVideoPlaybackQuality() requestVideoFrameCallback() cancelVideoFrameCallback()');
  reflect(G.HTMLVideoElement, 'width:n height:n poster:u playsInline:b:playsinline disablePictureInPicture:b:disablepictureinpicture');
  htmlInterface('HTMLAudioElement', 'audio', class extends HTMLMediaElement {});
  // A media element, or a source of one, put into the page: it has something to play, or nothing is done.
  function mediaInserted(id) {
    const tag = localNameOf(id);
    if (tag !== 'video' && tag !== 'audio' && tag !== 'source' || N.ns(id) !== 1) return;
    const e = tag === 'source' ? N.parent(id) : id;
    if (tag === 'source' ? !(isHtml(e, 'video') || isHtml(e, 'audio')) || N.getAttr(e, 'src') !== null
      : N.getAttr(id, 'src') === null && !childIds(id).some((c) => isHtml(c, 'source'))) return;
    media().inserted(e);
  }
  // The media elements of a subtree (not its shadow trees) that changed document.
  function mediaBrought(root) {
    if (!mediaApi) return;
    if (isHtml(root, 'video') || isHtml(root, 'audio')) mediaApi.adopted(root);
    for (const tag of ['video', 'audio']) for (const e of N.elements(root, 1, tag)) mediaApi.adopted(e);
  }
  const MEDIA_ATTRIBUTES = new Set(['src', 'crossorigin', 'preload', 'autoplay', 'loop']);
  function mediaAttribute(e, local, value) {
    if (MEDIA_ATTRIBUTES.has(local) && (mediaApi || local === 'src' && value !== null) && (isHtml(e, 'video') || isHtml(e, 'audio'))) media().attribute(e, local, value);
  }
  {
    const previousConnected = connectedSteps;
    connectedSteps = (id) => {
      previousConnected(id);
      if (N.kind(id) !== 1) return;
      mediaInserted(id);
      if (autofocused && N.getAttr(id, 'autofocus') !== null) autofocusInserted(id);
    };
    const previousDisconnected = disconnectedSteps;
    disconnectedSteps = (id) => { previousDisconnected(id); if (mediaApi && (isHtml(id, 'video') || isHtml(id, 'audio'))) mediaApi.removed(id); };
    const previousAttribute = attributeSteps;
    attributeSteps = (e, local, ns, old, value) => { previousAttribute(e, local, ns, old, value); if (ns === null) mediaAttribute(e, local, value); };
  }
  iface('HTMLTrackElement', 'track', (c) => {
    reflect(c, 'src:u srclang label default:b');
    enumerated(c, 'kind', 'kind', TRACK_KINDS, 'subtitles', 'metadata');
    Object.defineProperties(c.prototype, {
      track: { get() { return trackOf(this[ID]); }, enumerable: true, configurable: true },
      readyState: { get() { return 0; }, enumerable: true, configurable: true },
    });
    constants(c, { NONE: 0, LOADING: 1, LOADED: 2, ERROR: 3 });
  });
  iface('HTMLMapElement', 'map', (c) => {
    reflect(c, 'name');
    Object.defineProperty(c.prototype, 'areas', { get() { const id = this[ID]; return cachedCollection(id, '\u0004areas', () => liveList(HTMLCollection.prototype, () => N.elements(id, 1, 'area'), elementsMoved)); }, configurable: true });
  });
  iface('HTMLAreaElement', 'area', (c) => { reflect(c, 'alt coords shape noHref:b:nohref'); anchor(c); });
  // (The canvas element, its 2D context, ImageData, OffscreenCanvas and ImageBitmap: 0864-canvas.js.)
  iface('HTMLTemplateElement', 'template', (c) => {
    Object.defineProperty(c.prototype, 'content', { get() { return wrap(N.templateContent(this[ID])); }, configurable: true });
    reflect(c, 'shadowRootDelegatesFocus:b:shadowrootdelegatesfocus shadowRootClonable:b:shadowrootclonable shadowRootSerializable:b:shadowrootserializable');
    enumerated(c, 'shadowRootMode', 'shadowrootmode', ['open', 'closed']);
  });
  iface('HTMLSlotElement', 'slot', (c) => {
    reflect(c, 'name');
    c.prototype.assignedNodes = function (options) {
      const list = options && options.flatten ? flattenAssigned(this[ID]) : assignedNodesOf(this[ID]);
      return list.map(wrap);
    };
    c.prototype.assignedElements = function (options) { return this.assignedNodes(options).filter((n) => n.nodeType === 1); };
    c.prototype.assign = function (...nodes) {
      manualAssigned.set(this[ID], nodes.map((n) => idOf(n)));
      manualPins.set(this, nodes);
      slotsChanged(N.root(this[ID]));
    };
  });
  let slotsChanged = () => {};
  iface('HTMLDetailsElement', 'details', (c) => reflect(c, 'open:b name'));
  // A details element's open state changing queues a toggle event (coalesced: the first old state, the last new one).
  const pendingToggles = new Map();
  {
    const previous = attributeSteps;
    attributeSteps = (e, local, ns, old, value) => {
      previous(e, local, ns, old, value);
      if (ns !== null || local !== 'open' || !isHtml(e, 'details') || (old === null) === (value === null)) return;
      const oldState = old === null ? 'closed' : 'open';
      const newState = value === null ? 'closed' : 'open';
      const pending = pendingToggles.get(e);
      if (pending) { pending.newState = newState; return; }
      const entry = { oldState, newState };
      pendingToggles.set(e, entry);
      // (Its wrapper held until the task fires: a details script let go of keeps its listeners for it.)
      const pin = liveWrapper(e);
      queueTask(() => {
        pendingToggles.delete(e);
        if (entry.oldState !== entry.newState) fireEvent(pin || wrap(e), new ToggleEvent('toggle', { oldState: entry.oldState, newState: entry.newState }));
      });
    };
  }
  iface('HTMLDialogElement', 'dialog', (c) => {
    reflect(c, 'open:b');
    Object.defineProperty(c.prototype, 'returnValue', { get() { return control(this[ID]).returnValue ?? ''; }, set(v) { control(this[ID]).returnValue = String(v); }, configurable: true });
    Object.defineProperty(c.prototype, 'closedBy', { get() { return closedByOf(this[ID]); }, set(v) { setA(this[ID], 'closedby', String(v)); }, enumerable: true, configurable: true });
    // (0896-top-layer.js)
    c.prototype.show = function () { openDialog(this[ID], false, null); };
    c.prototype.showModal = function () { openDialog(this[ID], true, null); };
    c.prototype.close = function (value) { closeDialog(this[ID], value, null); };
    c.prototype.requestClose = function (value) { requestClose(this[ID], value, null, true); };
  });
  iface('HTMLScriptElement', 'script', (c) => {
    reflect(c, 'src:u type noModule:b:nomodule defer:b integrity charset event htmlFor:s:for referrerPolicy:s:referrerpolicy fetchPriority:s:fetchpriority blocking:t');
    enumerated(c, 'crossOrigin', 'crossorigin', ['anonymous', 'use-credentials'], null, 'anonymous');
    Object.defineProperty(c.prototype, 'text', {
      get() { let t = ''; for (let n = N.first(this[ID]); n; n = N.next(n)) if (N.kind(n) === 3) t += N.string(n, 3); return t; },
      set(v) { this.textContent = v; },
      enumerable: true, configurable: true,
    });
    Object.defineProperty(c.prototype, 'async', {
      get() { const s = control(this[ID]); return s.forceAsync !== false ? s.forceAsync === undefined ? !parserInserted.has(this[ID]) || getA(this[ID], 'async') !== null : true : getA(this[ID], 'async') !== null; },
      set(v) { control(this[ID]).forceAsync = false; if (v) setA(this[ID], 'async', ''); else removeA(this[ID], 'async'); },
      enumerable: true, configurable: true,
    });
    c.supports = (type) => type === 'classic' || type === 'module' || type === 'importmap';
  });
  const parserInserted = new Set();
  // The last row among a table section's children, or 0.
  const lastRowIn = (section) => {
    let x = N.last(section);
    while (x && !isHtml(x, 'tr')) x = N.prev(x);
    return x;
  };
  // The row a new one goes before at `index` of `rows` (0: after the last), and the row there is at `index` (-1: the last).
  // The rows past the index are not gone through: a table is often made, or emptied, row by row.
  const rowFor = (rows, index) => {
    if (index < -1 || (index > 0 && !rows[index - 1])) throw fail('IndexSizeError', 'The index is out of range.');
    return index === -1 ? 0 : idOf(rows[index]) ?? 0;
  };
  const rowAt = (rows, index, last) => {
    if (index === -1) return last();
    const row = index < 0 ? undefined : idOf(rows[index]);
    if (!row) throw fail('IndexSizeError', 'The index is out of range.');
    return row;
  };
  iface('HTMLTableElement', 'table', (c) => {
    reflect(c, 'align border frame rules summary width bgColor:s:bgcolor cellPadding:s:cellpadding cellSpacing:s:cellspacing');
    const child = (id, local) => childIds(id).find((x) => isHtml(x, local)) || 0;
    // What holds a table's rows, in its `rows`' order: its heads, its own rows and its bodies, its feet.
    const rowHolders = (id) => {
      const heads = [], own = [], feet = [];
      for (let x = N.first(id); x; x = N.next(x)) {
        if (isHtml(x, 'tr') || isHtml(x, 'tbody')) own.push(x);
        else if (isHtml(x, 'thead')) heads.push(x);
        else if (isHtml(x, 'tfoot')) feet.push(x);
      }
      return heads.concat(own, feet);
    };
    // (A live list's walk: as far as it is read.)
    const rowWalk = (id) => {
      const holders = rowHolders(id);
      let at = 0, section = null;
      return (out, last) => {
        while (out.length <= last) {
          if (section !== null) {
            if (section(out, last)) section = null;
          } else if (at < holders.length) {
            const holder = holders[at++];
            if (isHtml(holder, 'tr')) out.push(holder);
            else section = childWalk(holder, (x) => isHtml(x, 'tr'))();
          } else return true;
        }
        return false;
      };
    };
    // A table's last row, or 0, without going through the others.
    const lastRow = (id) => {
      const holders = rowHolders(id);
      for (let at = holders.length - 1; at >= 0; at--) {
        const row = isHtml(holders[at], 'tr') ? holders[at] : lastRowIn(holders[at]);
        if (row) return row;
      }
      return 0;
    };
    Object.defineProperties(c.prototype, {
      caption: {
        get() { return wrap(child(this[ID], 'caption')); },
        set(v) { const old = child(this[ID], 'caption'); if (old) removeNode(old); if (v) preInsert(idOf(v), this[ID], N.first(this[ID])); },
        configurable: true,
      },
      tHead: {
        get() { return wrap(child(this[ID], 'thead')); },
        set(v) {
          if (v !== null && !isHtml(idOf(v), 'thead')) throw fail('HierarchyRequestError', 'The value must be a thead element.');
          const old = child(this[ID], 'thead');
          if (old) removeNode(old);
          if (v) preInsert(idOf(v), this[ID], childIds(this[ID]).find((x) => N.kind(x) === 1 && !isHtml(x, 'caption') && !isHtml(x, 'colgroup')) || 0);
        },
        configurable: true,
      },
      tFoot: {
        get() { return wrap(child(this[ID], 'tfoot')); },
        set(v) {
          if (v !== null && !isHtml(idOf(v), 'tfoot')) throw fail('HierarchyRequestError', 'The value must be a tfoot element.');
          const old = child(this[ID], 'tfoot');
          if (old) removeNode(old);
          if (v) preInsert(idOf(v), this[ID], 0);
        },
        configurable: true,
      },
      tBodies: { get() { const id = this[ID]; return cachedCollection(id, '\u0004tbodies', () => liveList(HTMLCollection.prototype, childWalk(id, (x) => isHtml(x, 'tbody')), elementsMoved)); }, configurable: true },
      rows: {
        get() {
          const id = this[ID];
          return cachedCollection(id, '\u0004rows', () => liveList(HTMLCollection.prototype, () => rowWalk(id), elementsMoved));
        },
        configurable: true,
      },
    });
    const make = (table, local) => N.createElement(N.owner(table), HTML_NS, local);
    Object.assign(c.prototype, {
      createCaption() { let x = child(this[ID], 'caption'); if (!x) { x = make(this[ID], 'caption'); preInsert(x, this[ID], N.first(this[ID])); } return wrap(x); },
      deleteCaption() { const x = child(this[ID], 'caption'); if (x) removeNode(x); },
      createTHead() { let x = child(this[ID], 'thead'); if (!x) { x = make(this[ID], 'thead'); this.tHead = wrap(x); } return wrap(x); },
      deleteTHead() { const x = child(this[ID], 'thead'); if (x) removeNode(x); },
      createTFoot() { let x = child(this[ID], 'tfoot'); if (!x) { x = make(this[ID], 'tfoot'); preInsert(x, this[ID], 0); } return wrap(x); },
      deleteTFoot() { const x = child(this[ID], 'tfoot'); if (x) removeNode(x); },
      createTBody() {
        const x = make(this[ID], 'tbody');
        const bodies = childIds(this[ID]).filter((y) => isHtml(y, 'tbody'));
        preInsert(x, this[ID], bodies.length ? N.next(bodies[bodies.length - 1]) : 0);
        return wrap(x);
      },
      insertRow(index = -1) {
        const at = rowFor(this.rows, toLong(index));
        const tr = make(this[ID], 'tr'), last = at ? 0 : lastRow(this[ID]);
        if (at) preInsert(tr, N.parent(at), at);
        else if (last) preInsert(tr, N.parent(last), 0);
        else {
          const bodies = childIds(this[ID]).filter((y) => isHtml(y, 'tbody'));
          if (bodies.length) preInsert(tr, bodies[bodies.length - 1], 0);
          else { const tb = make(this[ID], 'tbody'); N.insert(tb, tr, 0); preInsert(tb, this[ID], 0); }
        }
        return wrap(tr);
      },
      deleteRow(index) {
        const row = rowAt(this.rows, toLong(index), () => lastRow(this[ID]));
        if (row) removeNode(row);
      },
    });
  });
  iface('HTMLTableCaptionElement', 'caption', (c) => reflect(c, 'align'));
  iface('HTMLTableColElement', 'col colgroup', (c) => reflect(c, 'span:p align ch:s:char chOff:s:charoff vAlign:s:valign width'));
  const sectionRows = (c) => {
    Object.defineProperty(c.prototype, 'rows', { get() { const id = this[ID]; return cachedCollection(id, '\u0004rows', () => liveList(HTMLCollection.prototype, childWalk(id, (x) => isHtml(x, 'tr')), elementsMoved)); }, configurable: true });
    c.prototype.insertRow = function (index = -1) {
      const at = rowFor(this.rows, toLong(index));
      const tr = N.createElement(N.owner(this[ID]), HTML_NS, 'tr');
      preInsert(tr, this[ID], at);
      return wrap(tr);
    };
    c.prototype.deleteRow = function (index) {
      const row = rowAt(this.rows, toLong(index), () => lastRowIn(this[ID]));
      if (row) removeNode(row);
    };
  };
  iface('HTMLTableSectionElement', 'thead tbody tfoot', (c) => { reflect(c, 'align ch:s:char chOff:s:charoff vAlign:s:valign'); sectionRows(c); });
  iface('HTMLTableRowElement', 'tr', (c) => {
    reflect(c, 'align ch:s:char chOff:s:charoff vAlign:s:valign bgColor:s:bgcolor');
    Object.defineProperties(c.prototype, {
      cells: { get() { const id = this[ID]; return cachedCollection(id, '\u0004cells', () => liveList(HTMLCollection.prototype, childWalk(id, (x) => isHtml(x, 'td') || isHtml(x, 'th')), elementsMoved)); }, configurable: true },
      rowIndex: {
        get() {
          let table = N.parent(this[ID]);
          if (table && !isHtml(table, 'table')) table = N.parent(table);
          if (!table || !isHtml(table, 'table')) return -1;
          return Array.prototype.indexOf.call(wrap(table).rows, this);
        },
        configurable: true,
      },
      sectionRowIndex: {
        get() {
          const p = N.parent(this[ID]);
          if (!p) return -1;
          return Array.prototype.indexOf.call(wrap(p).rows, this);
        },
        configurable: true,
      },
    });
    c.prototype.insertCell = function (index = -1) {
      const cells = this.cells;
      index = toLong(index);
      if (index < -1 || index > cells.length) throw fail('IndexSizeError', 'The index is out of range.');
      const td = N.createElement(N.owner(this[ID]), HTML_NS, 'td');
      preInsert(td, this[ID], index === -1 || index === cells.length ? 0 : idOf(cells[index]));
      return wrap(td);
    };
    c.prototype.deleteCell = function (index) {
      const cells = this.cells;
      index = toLong(index);
      if (index === -1) { if (cells.length) removeNode(idOf(cells[cells.length - 1])); return; }
      if (index < 0 || index >= cells.length) throw fail('IndexSizeError', 'The index is out of range.');
      removeNode(idOf(cells[index]));
    };
  });
  iface('HTMLTableCellElement', 'td th', (c) => {
    reflect(c, 'colSpan:p:colspan rowSpan:n:rowspan headers abbr scope align axis height width ch:s:char chOff:s:charoff noWrap:b:nowrap vAlign:s:valign bgColor:s:bgcolor', { rowSpan: 1 });
    Object.defineProperty(c.prototype, 'cellIndex', {
      get() { const p = N.parent(this[ID]); return p && isHtml(p, 'tr') ? Array.prototype.indexOf.call(wrap(p).cells, this) : -1; },
      configurable: true,
    });
  });

  // Forms.
  const LISTED = new Set(['button', 'fieldset', 'input', 'object', 'output', 'select', 'textarea']);
  // What a form's list of fields is as old as: an element that came or went, a field's name, id, owner or type.
  const fieldsAge = () => N.moved(2) + formAssociations;
  const formRecords = new WeakMap(); // a form's wrapper -> its FormFields
  const formRecord = (form) => formRecords.get(wrap(form));
  const formElements = (form) => formRecord(form).read().list;
  // The names that no field of any form ever had (N.fieldName), as asked since `asked`, the last change of one.
  const notFields = { asked: -1, names: new Set() };
  /**
   * A form's fields, by their place and by their names (`form.q`), which hide the form's own members (HTML's named properties
   * of a form): its wrapper is a Proxy with these for traps. Nothing is kept up as the page changes. A name read is first
   * looked for among those that fields have had, whatever their form (`className` is not one, and goes on to the form);
   * the form's own are listed when one is, once for as long as no field changes.
   */
  class FormFields {
    constructor(id) {
      this.id = id;
      this.age = -1;
      this.list = null; // its fields, in the tree's order
      this.fields = null; // name -> the field, or the fields, of this id or name
      this.images = null; // the same of its images, which are no fields: only for a name that is none's
      this.past = null; // name -> the element last given by it, which the form gives still once it has another
    }
    read() {
      const age = fieldsAge();
      if (age === this.age) return this;
      const { id } = this;
      this.age = age;
      this.list = N.elements(N.root(id), 0, '').filter((e) => N.ns(e) === 1 && (LISTED.has(localNameOf(e)) || formAssociatedCustom(e)) &&
        !(isHtml(e, 'input') && inputType(e) === 'image') && formOwner(e) === id);
      this.fields = this.images = null;
      if (this.past !== null) for (const [name, e] of this.past) if (formOwner(e[ID]) !== id) this.past.delete(name);
      return this;
    }
    // The elements of a name: undefined, one or an array of them.
    named(name) {
      if (this.fields === null) {
        this.fields = namesOfElements(this.list);
        this.images = namesOfElements(N.elements(this.id, 1, 'img').filter((e) => N.ns(e) === 1 && formOwner(e) === this.id));
      }
      return this.fields.get(name) ?? this.images.get(name);
    }
    // What the form gives by `key`, a string: undefined for what is its own or nobody's.
    given(t, key) {
      const c = key.charCodeAt(0);
      if (c <= 57 && c >= 48 && isIndex(key)) {
        const { list } = this.read();
        return +key < list.length ? wrap(list[+key]) : undefined;
      }
      const age = fieldsAge();
      if (age !== notFields.asked) { notFields.asked = age; notFields.names.clear(); }
      let found;
      if (key !== '' && !notFields.names.has(key)) {
        if (N.fieldName(key)) found = this.read().named(key);
        else {
          // (A page that asks for ever other names does not keep them all.)
          if (notFields.names.size >= 1000) notFields.names.clear();
          notFields.names.add(key);
        }
      }
      if (found === undefined) {
        // (Asked of that one alone: all of them listed again, a member read after a field was renamed took 33 ms in a form of
        // 40,000.)
        const past = this.past?.get(key);
        if (past === undefined || formOwner(past[ID]) === this.id) return past;
        this.past.delete(key);
        return undefined;
      }
      // (What the page defined for good is what it reads: a Proxy may not say otherwise.)
      if (Object.getOwnPropertyDescriptor(t, key)?.configurable === false) return undefined;
      const several = typeof found !== 'number', first = wrap(several ? found[0] : found);
      if (this.past?.get(key) !== first) (this.past ??= new Map()).set(key, first);
      return several ? fieldsOfName(this, key) : first;
    }
    get(t, key, receiver) {
      if (typeof key === 'string') {
        const given = this.given(t, key);
        if (given !== undefined) return given;
      } else if (key === ID) return this.id;
      return Reflect.get(t, key, receiver);
    }
    has(t, key) { return (typeof key === 'string' && this.given(t, key) !== undefined) || Reflect.has(t, key); }
    // (Its places are listed; its names are not, as in Chromium.)
    ownKeys(t) {
      const places = this.read().list.map((_, i) => String(i));
      return places.concat(Reflect.ownKeys(t).filter((k) => typeof k !== 'string' || !isIndex(k) || +k >= places.length));
    }
    getOwnPropertyDescriptor(t, key) {
      const value = typeof key === 'string' ? this.given(t, key) : undefined;
      return value === undefined ? Reflect.getOwnPropertyDescriptor(t, key) : { value, writable: false, enumerable: isIndex(key), configurable: true };
    }
    defineProperty(t, key, d) {
      if (typeof key === 'string' && (isIndex(key) || this.given(t, key) !== undefined)) return false;
      return Reflect.defineProperty(t, key, d);
    }
    // (`form.action = x` with a field of that name: the form's own setter.)
    set(t, key, value, receiver) {
      if (typeof key === 'string') {
        if (isIndex(key)) return false;
        if (this.given(t, key) !== undefined) {
          let d;
          for (let o = Object.getPrototypeOf(t); o !== null && d === undefined; o = Object.getPrototypeOf(o)) d = Object.getOwnPropertyDescriptor(o, key);
          if (typeof d?.set !== 'function') return false;
          Reflect.apply(d.set, receiver, [value]);
          return true;
        }
      }
      return Reflect.set(t, key, value, receiver);
    }
    deleteProperty(t, key) {
      if (typeof key === 'string' && this.given(t, key) !== undefined) return !isIndex(key);
      return Reflect.deleteProperty(t, key);
    }
    preventExtensions() { return false; }
  }
  // The elements of a list by their ids and names.
  function namesOfElements(list) {
    const by = new Map();
    const add = (name, e) => {
      const had = by.get(name);
      if (had === undefined) by.set(name, e);
      else if (typeof had === 'number') by.set(name, [had, e]);
      else had.push(e);
    };
    for (const e of list) {
      const id = N.getAttrNS(e, '', 'id'), name = N.getAttrNS(e, '', 'name');
      if (id) add(id, e);
      if (name && name !== id) add(name, e);
    }
    return by;
  }
  // The object of a node: a form's gives its fields.
  function nodeObject(object, id) {
    if (!isHtml(id, 'form')) return object;
    const fields = new FormFields(id), form = new Proxy(object, fields);
    formRecords.set(form, fields);
    return form;
  }
  const fieldsOfName = (record, name) => cachedCollection(record.id, '\u0006' + name, () => liveList(RadioNodeList.prototype, () => {
    const found = record.read().named(name);
    return found === undefined ? [] : typeof found === 'number' ? [found] : found;
  }, fieldsAge));
  class HTMLFormControlsCollection extends HTMLCollection {
    namedItem(name) { return controlsNamed(controlsForm.get(this), String(name)) ?? null; }
  }
  const controlsForm = new WeakMap(); // form.elements -> the form's FormFields
  function controlsNamed(record, name) {
    record.read().named('');
    const found = record.fields.get(name);
    return found === undefined ? undefined : typeof found === 'number' ? wrap(found) : fieldsOfName(record, name);
  }
  const controlsOf = (id) => cachedCollection(id, '\u0004elements', () => {
    const record = formRecord(id), byName = { get: (key) => controlsNamed(record, key), keys: () => (record.read().named(''), record.fields.keys()) };
    const list = liveList(HTMLFormControlsCollection.prototype, () => record.read().list, fieldsAge, byName);
    controlsForm.set(list, record);
    return list;
  });
  class RadioNodeList extends NodeList {
    get value() {
      for (const e of listItems(this)) if (isHtml(e, 'input') && inputType(e) === 'radio' && checkedness(e)) return inputValue(e);
      return '';
    }
    set value(v) {
      v = String(v);
      for (const e of listItems(this)) if (isHtml(e, 'input') && inputType(e) === 'radio' && inputValue(e) === v) { setCheckedness(e, true, false); return; }
    }
  }
  function resetForm(form) {
    if (!fireSimple(form, 'reset', { bubbles: true, cancelable: true })) return;
    for (const e of formElements(form)) {
      resetControl(e);
      if (isHtml(e, 'select')) for (const o of optionsOf(e)) resetControl(o);
      hostProperty(e, 'reset', true);
      if (isHtml(e, 'input') && inputType(e) === 'file') showFiles(e);
    }
  }
  iface('HTMLFormElement', 'form', (c) => {
    Object.defineProperty(c.prototype, Symbol.iterator, { value: Array.prototype[Symbol.iterator], writable: true, configurable: true });
    reflect(c, 'acceptCharset:s:accept-charset action:u autocomplete name noValidate:b:novalidate target rel relList:t:rel', { relList: HYPERLINK_REL });
    enumerated(c, 'method', 'method', ['get', 'post', 'dialog'], 'get', 'get');
    enumerated(c, 'enctype', 'enctype', ['application/x-www-form-urlencoded', 'multipart/form-data', 'text/plain'], 'application/x-www-form-urlencoded', 'application/x-www-form-urlencoded');
    Object.defineProperty(c.prototype, 'encoding', Object.getOwnPropertyDescriptor(c.prototype, 'enctype'));
    const METHOD = Object.getOwnPropertyDescriptor(c.prototype, 'method');
    Object.defineProperties(c.prototype, {
      elements: { get() { return controlsOf(this[ID]); }, configurable: true },
      length: { get() { return formElements(this[ID]).length; }, configurable: true },
    });
    Object.assign(c.prototype, {
      submit() { if (isConnected(this[ID])) sendForm(this[ID], 0, getA(this[ID], 'action') ?? '', METHOD.get.call(this)); },
      requestSubmit(submitter) {
        if (submitter !== undefined && submitter !== null) {
          const s = idOf(submitter);
          if (formOwner(s) !== this[ID]) throw fail('NotFoundError', 'The submitter is not owned by this form.');
          submitForm(this[ID], s);
        } else submitForm(this[ID], 0);
      },
      reset() { resetForm(this[ID]); },
      checkValidity() { return checkForm(this[ID]); },
      reportValidity() { const unheard = [], right = checkForm(this[ID], unheard); reportFields(unheard); return right; },
    });
  });
  iface('HTMLLabelElement', 'label', (c) => {
    reflect(c, 'htmlFor:s:for');
    Object.defineProperties(c.prototype, {
      control: { get() { return wrap(labelControl(this[ID])); }, configurable: true },
      form: { get() { const ctl = labelControl(this[ID]); return ctl ? wrap(formOwner(ctl)) : null; }, configurable: true },
    });
  });
  const labelsOf = (id) => staticList(N.elements(N.root(id), 1, 'label').filter((l) => labelControl(l) === id));
  const controlCommon = (c) => {
    Object.defineProperties(c.prototype, {
      form: { get() { return wrap(formOwner(this[ID])); }, configurable: true },
      labels: { get() { return labelsOf(this[ID]); }, configurable: true },
    });
    validated(c);
  };
  function validated(c) {
    Object.defineProperties(c.prototype, {
      validity: { get() { return validityOf(this[ID]); }, configurable: true },
      validationMessage: { get() { return toldOf(this[ID]); }, configurable: true },
      willValidate: { get() { return (judged(this[ID])[0] & NOT_JUDGED) === 0; }, configurable: true },
    });
    Object.assign(c.prototype, {
      checkValidity() { return checkField(this[ID]); },
      reportValidity() { const unheard = [], right = checkField(this[ID], unheard); reportFields(unheard); return right; },
      setCustomValidity(message) {
        if (arguments.length === 0) throw new TypeError(`Failed to execute 'setCustomValidity' on '${this.constructor.name}': 1 argument required, but only 0 present.`);
        message = String(message);
        if (message) customMessages.set(this[ID], message);
        else customMessages.delete(this[ID]);
        setStated(this[ID], 'custom', message !== '');
      },
    });
  }
  iface('HTMLInputElement', 'input', (c) => {
    reflect(c, 'accept alt autocomplete defaultChecked:b:checked dirName:s:dirname disabled:b formAction:u:formaction formNoValidate:b:formnovalidate ' +
      'formTarget:s:formtarget height:n max maxLength:l:maxlength min minLength:l:minlength multiple:b name pattern placeholder readOnly:b:readonly ' +
      'required:b size:p src:u step defaultValue:s:value width:n align useMap:s:usemap popoverTargetAction:s:popovertargetaction', { maxLength: -1, minLength: -1, size: 20 });
    enumerated(c, 'formEnctype', 'formenctype', ['application/x-www-form-urlencoded', 'multipart/form-data', 'text/plain'], '', 'application/x-www-form-urlencoded');
    enumerated(c, 'formMethod', 'formmethod', ['get', 'post', 'dialog'], '', 'get');
    controlCommon(c);
    Object.defineProperties(c.prototype, {
      type: { get() { return inputType(this[ID]); }, set(v) { setA(this[ID], 'type', String(v)); }, enumerable: true, configurable: true },
      value: { get() { return inputValue(this[ID]); }, set(v) { setInputValue(this[ID], v === null && valueMode(inputType(this[ID])) === 'value' ? '' : String(v), false); }, enumerable: true, configurable: true },
      checked: { get() { return checkedness(this[ID]); }, set(v) { setCheckedness(this[ID], !!v, false); }, enumerable: true, configurable: true },
      indeterminate: {
        get() { return !!control(this[ID]).indeterminate; },
        set(v) { setIndeterminate(this[ID], v); },
        enumerable: true, configurable: true,
      },
      valueAsNumber: {
        get() {
          const v = inputValue(this[ID]);
          const t = inputType(this[ID]);
          if (t === 'number' || t === 'range') return v === '' ? Number.NaN : +v;
          if (t === 'date' || t === 'datetime-local' || t === 'month' || t === 'time') { const d = Date.parse(t === 'time' ? '1970-01-01T' + v + 'Z' : v + (t === 'date' ? 'T00:00Z' : '')); return Number.isNaN(d) ? Number.NaN : d; }
          return Number.NaN;
        },
        set(n) { this.value = Number.isFinite(n) ? String(n) : ''; },
        enumerable: true, configurable: true,
      },
      valueAsDate: { get() { const n = this.valueAsNumber; return ['date', 'month', 'week', 'time'].includes(this.type) && !Number.isNaN(n) ? new Date(n) : null; }, set(d) { this.value = d ? d.toISOString().slice(0, 10) : ''; }, configurable: true },
      files: { get() { return inputType(this[ID]) === 'file' ? filesOf(this[ID]) : null; }, set(v) { if (inputType(this[ID]) === 'file' && v) setFiles(this[ID], Array.from(v)); }, enumerable: true, configurable: true },
      list: { get() { const l = getA(this[ID], 'list'); if (!l) return null; const e = N.elements(N.root(this[ID]), 3, l)[0]; return e && isHtml(e, 'datalist') ? wrap(e) : null; }, configurable: true },
      ...Object.fromEntries(['selectionStart', 'selectionEnd', 'selectionDirection'].map((name, i) => [name, {
        // (None in an address or a number, though the user selects in one.)
        get() { return SELECTABLE_INPUTS.has(inputType(this[ID])) ? selectionOf(this[ID])[i] : null; },
        set(v) {
          if (!SELECTABLE_INPUTS.has(inputType(this[ID]))) throw noSelection(this[ID], `Failed to set the '${name}' property on`);
          const s = [...selectionOf(this[ID])];
          s[i] = v;
          if (i === 0) s[1] = Math.max(v, s[1]);
          selectByScript(this[ID], ...s);
        },
        configurable: true,
      }])),
    });
    Object.assign(c.prototype, {
      select() { if (isTextField(this[ID])) selectInField(this[ID], 0, fieldText(this[ID]).length, 'none', SELECT); },
      setSelectionRange(start, end, direction = 'none') {
        if (!SELECTABLE_INPUTS.has(inputType(this[ID]))) throw noSelection(this[ID], "Failed to execute 'setSelectionRange' on");
        selectByScript(this[ID], start, end, direction);
      },
      setRangeText(text, start, end) {
        const v = inputValue(this[ID]);
        const [s0, e0] = selectionOf(this[ID]);
        start = start === undefined ? s0 : Number(start) >>> 0;
        end = end === undefined ? e0 : Number(end) >>> 0;
        setInputValue(this[ID], v.slice(0, start) + text + v.slice(end), false);
      },
      stepUp(n = 1) {
        if (inputType(this[ID]) === 'range') {
          const s = sliderOf(this[ID]);
          if (!s.step) throw fail('InvalidStateError', 'This form element does not have an allowed value step.');
          this.value = String(sliderValue(s, +inputValue(this[ID]) + (n | 0) * s.step));
          return;
        }
        const v = +inputValue(this[ID]) || 0; this.value = String(v + n * (+(getA(this[ID], 'step') ?? 1) || 1));
      },
      stepDown(n = 1) { this.stepUp(-n); },
      showPicker() {
        const id = this[ID];
        if (inputType(id) !== 'file') return;
        if (isDisabledControl(id)) throw fail('InvalidStateError', "Failed to execute 'showPicker' on 'HTMLInputElement': This input is disabled.");
        if (!transientActivation()) throw fail('NotAllowedError', "Failed to execute 'showPicker' on 'HTMLInputElement': HTMLInputElement::showPicker() requires a user gesture.");
        chooseFiles(id);
      },
    });
  });
  // The controls the user types text in, and the inputs whose selection a script may ask or set.
  const isTextField = (id) => isElementId(id) && (isHtml(id, 'textarea') || (isHtml(id, 'input') && TEXT_INPUTS.has(inputType(id))));
  const SELECTABLE_INPUTS = new Set(['text', 'search', 'tel', 'url', 'password']);
  const noSelection = (id, what) => fail('InvalidStateError', `${what} 'HTMLInputElement': The input element's type ('${inputType(id)}') does not support selection.`);
  const fieldText = (id) => (isHtml(id, 'textarea') ? textareaValue(id) : controls.get(id)?.shown ?? inputValue(id));
  // A text control's selection: [start, end, direction]. At its start until something moves it: only a value a script
  // sets, or what is typed, takes the caret to its end.
  function selectionOf(id) {
    const c = control(id), length = fieldText(id).length;
    if (!c.selection) c.selection = [0, 0, 'none'];
    else if (c.selection[1] > length) c.selection = [Math.min(c.selection[0], length), length, c.selection[2]];
    return c.selection;
  }
  // The control's own events of it, in a task, once for all that moved it meanwhile: `select` (what a script selected, or
  // the user) and `selectionchange`, as Blink's.
  const SELECT = 1, MOVED = 2;
  const selectionsToTell = new Map();
  function tellSelection(id, what) {
    const before = selectionsToTell.get(id);
    selectionsToTell.set(id, before | what);
    if (before !== undefined) return;
    const el = wrap(id);
    queueTask(() => {
      const all = selectionsToTell.get(id);
      selectionsToTell.delete(id);
      if (all & SELECT) fireEvent(el, new Event('select', { bubbles: true }));
      if (all & MOVED) fireEvent(el, new Event('selectionchange', { bubbles: true }));
    });
  }
  // Moves it, the host's field with it. `back`: the end that moves on, which the field keeps in sight, is its start.
  function selectInField(id, start, end, direction = 'none', what = 0, back = direction === 'backward') {
    const [s, e, d] = selectionOf(id);
    control(id).selection = [start, end, direction];
    showSelection(id, back);
    if (s !== start || e !== end || d !== direction) tellSelection(id, what | MOVED);
  }
  function showSelection(id, back = selectionOf(id)[2] === 'backward') {
    const [start, end] = selectionOf(id);
    hostSelection(id, ...(back ? [end, start] : [start, end]));
  }
  function selectByScript(id, start, end, direction) {
    const length = fieldText(id).length;
    end = Math.min(Number(end) >>> 0, length);
    start = Math.min(Number(start) >>> 0, end);
    selectInField(id, start, end, ['forward', 'backward'].includes(direction) ? direction : 'none', SELECT);
  }
  // (The host's field does the same with the value it is given.)
  function caretToEnd(id, length) {
    const [s, e, d] = selectionOf(id);
    control(id).selection = [length, length, 'none'];
    if (s !== length || e !== length || d !== 'none') tellSelection(id, MOVED);
  }
  iface('HTMLButtonElement', 'button', (c) => {
    reflect(c, 'disabled:b formAction:u:formaction formNoValidate:b:formnovalidate formTarget:s:formtarget name value popoverTargetAction:s:popovertargetaction');
    enumerated(c, 'type', 'type', ['submit', 'reset', 'button'], 'submit', 'submit');
    const { get: typeOf, set: setType } = Object.getOwnPropertyDescriptor(c.prototype, 'type');
    Object.defineProperty(c.prototype, 'type', {
      get() { return getA(this[ID], 'type') === null && commands(this[ID]) ? 'button' : typeOf.call(this); },
      set: setType, enumerable: true, configurable: true,
    });
    enumerated(c, 'formEnctype', 'formenctype', ['application/x-www-form-urlencoded', 'multipart/form-data', 'text/plain'], '', 'application/x-www-form-urlencoded');
    enumerated(c, 'formMethod', 'formmethod', ['get', 'post', 'dialog'], '', 'get');
    controlCommon(c);
  });
  class HTMLOptionsCollection extends HTMLCollection {
    get length() { return listItems(this).length; }
    set length(n) {
      const select = optionsOwner.get(this);
      const list = optionsOf(select);
      n = Number(n) >>> 0;
      if (n < list.length) for (const o of list.slice(n)) removeNode(o);
      else for (let i = list.length; i < n; i++) preInsert(N.createElement(N.owner(select), HTML_NS, 'option'), select, 0);
    }
    get selectedIndex() { return wrap(optionsOwner.get(this)).selectedIndex; }
    set selectedIndex(v) { wrap(optionsOwner.get(this)).selectedIndex = v; }
    add(element, before) { wrap(optionsOwner.get(this)).add(element, before); }
    remove(index) { wrap(optionsOwner.get(this)).remove(index); }
  }
  const optionsOwner = new WeakMap();
  iface('HTMLSelectElement', 'select', (c) => {
    reflect(c, 'autocomplete disabled:b multiple:b name required:b size:n', { size: 0 });
    controlCommon(c);
    Object.defineProperties(c.prototype, {
      type: { get() { return isMultiple(this[ID]) ? 'select-multiple' : 'select-one'; }, configurable: true },
      options: {
        get() {
          const id = this[ID];
          return cachedCollection(id, '\u0004options', () => {
            const l = liveList(HTMLOptionsCollection.prototype, () => optionsOf(id), elementsMoved);
            optionsOwner.set(l, id);
            return l;
          });
        },
        configurable: true,
      },
      length: { get() { return optionsOf(this[ID]).length; }, set(n) { this.options.length = n; }, configurable: true },
      selectedOptions: { get() { const id = this[ID]; return cachedCollection(id, '\u0004selected', () => liveList(HTMLCollection.prototype, () => optionsOf(id).filter(optionSelected), () => anyChange() + choices)); }, configurable: true },
      selectedIndex: {
        get() { return optionsOf(this[ID]).findIndex(optionSelected); },
        set(i) {
          const list = optionsOf(this[ID]);
          i = toLong(i);
          for (const o of list) setSelectedState(o, o === list[i], true);
          if (hasSelectedContent) copySelected(this[ID]);
          hostProperty(this[ID], 'selectedIndex', i);
        },
        configurable: true,
      },
      value: {
        get() { const o = optionsOf(this[ID]).find(optionSelected); return o ? wrap(o).value : ''; },
        set(v) {
          v = String(v);
          const list = optionsOf(this[ID]);
          const k = list.findIndex((o) => wrap(o).value === v);
          this.selectedIndex = k;
        },
        configurable: true,
      },
    });
    Object.assign(c.prototype, {
      item(i) { return this.options.item(i); },
      namedItem(name) { return this.options.namedItem(name); },
      add(element, before) {
        const id = this[ID];
        const e = idOf(element);
        if (N.contains(e, id)) throw fail('HierarchyRequestError', 'The element contains the select.');
        let ref = 0;
        if (typeof before === 'number') ref = idOf(this.options[before]) || 0;
        else if (before) ref = idOf(before);
        if (ref && !N.contains(id, ref)) throw fail('NotFoundError', 'The reference element is not in this select.');
        preInsert(e, ref ? N.parent(ref) : id, ref);
      },
      remove(index) {
        if (index === undefined) { if (N.parent(this[ID])) removeNode(this[ID]); return; }
        const o = optionsOf(this[ID])[toLong(index)];
        if (o) removeNode(o);
      },
      showPicker() {
        const id = this[ID];
        if (isDisabledControl(id)) throw fail('InvalidStateError', 'The select is disabled.');
        if (inDocument(id) !== mainDocument && isConnected(id)) throw fail('NotSupportedError', 'The picker requires a top-level page.');
        if (!transientActivation()) throw fail('NotAllowedError', 'Opening a picker needs a user gesture.');
        if (!isConnected(id) || !this.getBoundingClientRect().height) throw fail('NotSupportedError', 'The select is not rendered.');
        consumeActivation();
        openSelectPopup(id);
      },
      [Symbol.iterator]() { return this.options[Symbol.iterator](); },
    });
  });
  iface('HTMLDataListElement', 'datalist', (c) => {
    Object.defineProperty(c.prototype, 'options', { get() { const id = this[ID]; return cachedCollection(id, '\u0004options', () => liveList(HTMLCollection.prototype, () => N.elements(id, 1, 'option'), elementsMoved)); }, configurable: true });
  });
  iface('HTMLOptGroupElement', 'optgroup', (c) => reflect(c, 'disabled:b label'));
  const HTMLOptionElement = iface('HTMLOptionElement', 'option', (c) => {
    reflect(c, 'disabled:b defaultSelected:b:selected');
    Object.defineProperties(c.prototype, {
      value: { get() { return getA(this[ID], 'value') ?? this.text; }, set(v) { setA(this[ID], 'value', String(v)); }, enumerable: true, configurable: true },
      label: { get() { return getA(this[ID], 'label') ?? this.text; }, set(v) { setA(this[ID], 'label', String(v)); }, enumerable: true, configurable: true },
      text: {
        get() {
          let t = '';
          const walk = (n) => { for (let x = N.first(n); x; x = N.next(x)) { if (N.kind(x) === 3 || N.kind(x) === 4) t += N.string(x, 3); else if (N.kind(x) === 1 && !(isHtml(x, 'script') || (N.ns(x) === 2 && localNameOf(x) === 'script'))) walk(x); } };
          walk(this[ID]);
          return t.replace(/[\t\n\f\r ]+/g, ' ').trim();
        },
        set(v) { this.textContent = v; },
        enumerable: true, configurable: true,
      },
      selected: { get() { return optionSelected(this[ID]); }, set(v) { setOptionSelected(this[ID], !!v, false); }, enumerable: true, configurable: true },
      index: { get() { const s = selectOf(this[ID]); return s ? optionsOf(s).indexOf(this[ID]) : 0; }, configurable: true },
      form: { get() { const s = selectOf(this[ID]); return s ? wrap(formOwner(s)) : null; }, configurable: true },
    });
  });
  // Option(text, value, defaultSelected, selected): the legacy factory.
  function Option(text = '', value, defaultSelected = false, selected = false) {
    if (!new.target) throw new TypeError("Constructor Option requires 'new'");
    const o = N.createElement(currentDocumentId(), HTML_NS, 'option');
    if (text !== '') N.insert(o, N.createText(currentDocumentId(), 3, String(text)), 0);
    if (value !== undefined) N.setAttr(o, 'value', String(value));
    if (defaultSelected) N.setAttr(o, 'selected', '');
    const w = wrap(o);
    if (selected) w.selected = true;
    return w;
  }
  Option.prototype = HTMLOptionElement.prototype;
  iface('HTMLTextAreaElement', 'textarea', (c) => {
    reflect(c, 'autocomplete cols:p dirName:s:dirname disabled:b maxLength:l:maxlength minLength:l:minlength name placeholder readOnly:b:readonly required:b rows:p wrap', { cols: 20, rows: 2, maxLength: -1, minLength: -1 });
    controlCommon(c);
    Object.defineProperties(c.prototype, {
      type: { get() { return 'textarea'; }, configurable: true },
      defaultValue: { get() { return N.string(this[ID], 4); }, set(v) { this.textContent = v; }, enumerable: true, configurable: true },
      value: {
        get() { return textareaValue(this[ID]); },
        set(v) { const s = control(this[ID]), old = textareaValue(this[ID]); s.value = (v === null ? '' : String(v)).replace(/\r\n?/g, '\n'); s.dirty = true; fieldChanges++; if (statedOf.size) setStated(this[ID], 'typed', false); hostProperty(this[ID], 'value', s.value); if (old !== s.value) caretToEnd(this[ID], s.value.length); },
        enumerable: true, configurable: true,
      },
      textLength: { get() { return textareaValue(this[ID]).length; }, configurable: true },
      selectionStart: { get() { return selectionOf(this[ID])[0]; }, set(v) { const s = selectionOf(this[ID]); this.setSelectionRange(v, Math.max(v, s[1])); }, configurable: true },
      selectionEnd: { get() { return selectionOf(this[ID])[1]; }, set(v) { const s = selectionOf(this[ID]); this.setSelectionRange(s[0], v); }, configurable: true },
      selectionDirection: { get() { return selectionOf(this[ID])[2]; }, configurable: true },
    });
    Object.assign(c.prototype, {
      select() { selectInField(this[ID], 0, textareaValue(this[ID]).length, 'none', SELECT); },
      setSelectionRange(start, end, direction = 'none') { selectByScript(this[ID], start, end, direction); },
      setRangeText(text, start, end) {
        const v = textareaValue(this[ID]);
        const [s0, e0] = selectionOf(this[ID]);
        start = start === undefined ? s0 : Number(start) >>> 0;
        end = end === undefined ? e0 : Number(end) >>> 0;
        this.value = v.slice(0, start) + text + v.slice(end);
      },
    });
  });
  iface('HTMLOutputElement', 'output', (c) => {
    reflect(c, 'name htmlFor:t:for');
    controlCommon(c);
    Object.defineProperties(c.prototype, {
      type: { get() { return 'output'; }, configurable: true },
      value: { get() { return N.string(this[ID], 4); }, set(v) { this.textContent = v; }, configurable: true },
      defaultValue: { get() { return control(this[ID]).defaultValue ?? N.string(this[ID], 4); }, set(v) { control(this[ID]).defaultValue = String(v); }, configurable: true },
    });
  });
  iface('HTMLProgressElement', 'progress', (c) => {
    Object.defineProperties(c.prototype, {
      max: { get() { const v = Number.parseFloat(getA(this[ID], 'max') ?? ''); return v > 0 ? v : 1; }, set(v) { setA(this[ID], 'max', String(v)); }, configurable: true },
      value: { get() { const v = Number.parseFloat(getA(this[ID], 'value') ?? ''); return Number.isNaN(v) || v < 0 ? 0 : Math.min(v, this.max); }, set(v) { setA(this[ID], 'value', String(v)); }, configurable: true },
      position: { get() { return getA(this[ID], 'value') === null ? -1 : this.value / this.max; }, configurable: true },
      labels: { get() { return labelsOf(this[ID]); }, configurable: true },
    });
  });
  iface('HTMLMeterElement', 'meter', (c) => {
    for (const [p, d] of [['value', 0], ['min', 0], ['max', 1], ['low', Number.NaN], ['high', Number.NaN], ['optimum', Number.NaN]])
      Object.defineProperty(c.prototype, p, { get() { const v = Number.parseFloat(getA(this[ID], p) ?? ''); return Number.isNaN(v) ? (Number.isNaN(d) ? (p === 'low' ? this.min : p === 'high' ? this.max : (this.min + this.max) / 2) : d) : v; }, set(v) { setA(this[ID], p, String(v)); }, configurable: true });
    Object.defineProperty(c.prototype, 'labels', { get() { return labelsOf(this[ID]); }, configurable: true });
  });
  iface('HTMLFieldSetElement', 'fieldset', (c) => {
    reflect(c, 'disabled:b name');
    controlCommon(c);
    Object.defineProperties(c.prototype, {
      type: { get() { return 'fieldset'; }, configurable: true },
      elements: { get() { const id = this[ID]; return cachedCollection(id, '\u0004elements', () => liveList(HTMLCollection.prototype, () => N.elements(id, 0, '').filter((e) => N.ns(e) === 1 && LISTED.has(localNameOf(e))))); }, configurable: true },
    });
  });
  iface('HTMLLegendElement', 'legend', (c) => {
    reflect(c, 'align');
    Object.defineProperty(c.prototype, 'form', { get() { const p = N.parent(this[ID]); return p && isHtml(p, 'fieldset') ? wrap(formOwner(p)) : null; }, configurable: true });
  });
  iface('HTMLParamElement', 'param', (c) => reflect(c, 'name value type valueType:s:valuetype'));
  iface('HTMLFrameSetElement', 'frameset', (c) => reflect(c, 'cols rows'));
  iface('HTMLFrameElement', 'frame', (c) => reflect(c, 'name scrolling src:u frameBorder:s:frameborder longDesc:u:longdesc noResize:b:noresize marginHeight:s:marginheight marginWidth:s:marginwidth'));
  iface('HTMLMarqueeElement', 'marquee', (c) => { reflect(c, 'behavior bgColor:s:bgcolor direction height hspace:n loop:l scrollAmount:n:scrollamount scrollDelay:n:scrolldelay trueSpeed:b:truespeed vspace:n width', { loop: -1, scrollAmount: 6, scrollDelay: 85 }); c.prototype.start = c.prototype.stop = function () {}; });
  iface('HTMLDirectoryElement', 'dir', (c) => reflect(c, 'compact:b'));
  iface('HTMLFontElement', 'font', (c) => reflect(c, 'color face size'));
  iface('HTMLSelectedContentElement', 'selectedcontent');
  HTML_INTERFACES['image'] = HTMLUnknownElement;

  // URL decomposition of a and area (HTMLHyperlinkElementUtils).
  function hyperlinkUtils(cls) {
    const url = (e) => {
      const v = getA(e[ID], 'href');
      if (v === null) return null;
      try { return new URL(v, documentBaseURL(N.owner(e[ID]))); } catch { return null; }
    };
    Object.defineProperty(cls.prototype, 'href', {
      get() { const u = url(this); return u ? u.href : getA(this[ID], 'href') ?? ''; },
      set(v) { setA(this[ID], 'href', String(v)); },
      enumerable: true, configurable: true,
    });
    for (const part of ['protocol', 'username', 'password', 'host', 'hostname', 'port', 'pathname', 'search', 'hash']) {
      Object.defineProperty(cls.prototype, part, {
        get() { const u = url(this); return u ? u[part] : part === 'protocol' ? ':' : ''; },
        set(v) { const u = url(this); if (!u) return; u[part] = v; setA(this[ID], 'href', u.href); },
        enumerable: true, configurable: true,
      });
    }
    Object.defineProperty(cls.prototype, 'origin', { get() { const u = url(this); return u ? u.origin : ''; }, enumerable: true, configurable: true });
    cls.prototype.toString = function () { return this.href; };
  }

  // ---- SVG and MathML. ----

  class SVGElement extends Element {
    get dataset() { return datasetOf(this[ID]); }
    get style() { return styleOf(this[ID]); }
    set style(v) { styleOf(this[ID]).cssText = v; }
    get className() { return animatedString(this[ID], 'class'); }
    get ownerSVGElement() {
      for (let p = N.parent(this[ID]); p && N.kind(p) === 1; p = N.parent(p)) if (N.ns(p) === 2 && localNameOf(p) === 'svg') return wrap(p);
      return null;
    }
    get viewportElement() { return this.ownerSVGElement; }
    get tabIndex() { const n = parseInteger(getA(this[ID], 'tabindex') ?? ''); return n === null ? -1 : n; }
    set tabIndex(v) { setA(this[ID], 'tabindex', String(toLong(v))); }
    focus(options) { focusElement(this[ID], focusedStill(options)); }
    blur() { if (focused === this[ID]) focusElement(0); }
    get nonce() { return getA(this[ID], 'nonce') ?? ''; }
    set nonce(v) { setA(this[ID], 'nonce', String(v)); }
    get autofocus() { return getA(this[ID], 'autofocus') !== null; }
  }
  class SVGAnimatedString {}
  const animated = new WeakMap(); // element's wrapper -> Map(attribute -> its animated string)
  function animatedString(id, attr) {
    const w = wrap(id);
    let strings = animated.get(w);
    if (!strings) animated.set(w, (strings = new Map()));
    let a = strings.get(attr);
    if (!a) {
      const said = () => (attr === 'href' ? svgHref(id) : getA(id, attr));
      a = Object.freeze(Object.defineProperties(new SVGAnimatedString(), Object.getOwnPropertyDescriptors({
        get baseVal() { return said() ?? ''; },
        // (An address its element has as `xlink:href` alone is written there, Blink's SVGAnimatedHref.)
        set baseVal(v) { if (attr === 'href' && getA(id, attr) === null && said() !== null) setAttributeValue(id, 'href', String(v), 'xlink', XLINK_NS); else setA(id, attr, String(v)); },
        get animVal() { return said() ?? ''; },
      })));
      strings.set(attr, a);
      pins.set(a, w);
    }
    return a;
  }
  // (Their boxes, matrices, lengths and animated attributes: 0862-svg-geometry.js.)
  class SVGGraphicsElement extends SVGElement {}
  class SVGGeometryElement extends SVGGraphicsElement {}
  const SVG_INTERFACES = Object.create(null);
  const svgInterface = (name, base, tags) => {
    const cls = class extends base {};
    Object.defineProperty(cls, 'name', { value: name });
    for (const t of tags.split(' ')) SVG_INTERFACES[t] = cls;
    G[name] = cls;
    return cls;
  };
  const SVGSVGElement = svgInterface('SVGSVGElement', SVGGraphicsElement, 'svg');
  Object.assign(SVGSVGElement.prototype, {
    getElementById(id) { return this.querySelector('#' + CSS.escape(String(id))); }, suspendRedraw() { return 0; }, unsuspendRedraw() {},
    forceRedraw() {}, pauseAnimations() {}, unpauseAnimations() {}, getCurrentTime() { return 0; }, setCurrentTime() {},
  });
  svgInterface('SVGGElement', SVGGraphicsElement, 'g');
  svgInterface('SVGDefsElement', SVGGraphicsElement, 'defs');
  svgInterface('SVGUseElement', SVGGraphicsElement, 'use');
  svgInterface('SVGSymbolElement', SVGGraphicsElement, 'symbol');
  svgInterface('SVGImageElement', SVGGraphicsElement, 'image');
  svgInterface('SVGForeignObjectElement', SVGGraphicsElement, 'foreignObject');
  svgInterface('SVGSwitchElement', SVGGraphicsElement, 'switch');
  svgInterface('SVGAElement', SVGGraphicsElement, 'a');
  svgInterface('SVGTextContentElement', SVGGraphicsElement, 'textPath');
  svgInterface('SVGTextElement', SVGGraphicsElement, 'text');
  svgInterface('SVGTSpanElement', SVGGraphicsElement, 'tspan');
  svgInterface('SVGPathElement', SVGGeometryElement, 'path');
  svgInterface('SVGRectElement', SVGGeometryElement, 'rect');
  svgInterface('SVGCircleElement', SVGGeometryElement, 'circle');
  svgInterface('SVGEllipseElement', SVGGeometryElement, 'ellipse');
  svgInterface('SVGLineElement', SVGGeometryElement, 'line');
  svgInterface('SVGPolylineElement', SVGGeometryElement, 'polyline');
  svgInterface('SVGPolygonElement', SVGGeometryElement, 'polygon');
  svgInterface('SVGTitleElement', SVGElement, 'title');
  svgInterface('SVGDescElement', SVGElement, 'desc');
  svgInterface('SVGMetadataElement', SVGElement, 'metadata');
  svgInterface('SVGStyleElement', SVGElement, 'style');
  Object.defineProperties(svgInterface('SVGScriptElement', SVGElement, 'script').prototype, Object.getOwnPropertyDescriptors({
    get type() { return getA(this[ID], 'type') ?? ''; },
    set type(v) { setA(this[ID], 'type', String(v)); },
    get async() { return getA(this[ID], 'async') !== null; },
    set async(v) { if (v) setA(this[ID], 'async', ''); else removeAttributeByName(this[ID], 'async'); },
    get href() { return animatedString(this[ID], 'href'); },
  }));
  svgInterface('SVGLinearGradientElement', SVGElement, 'linearGradient');
  svgInterface('SVGRadialGradientElement', SVGElement, 'radialGradient');
  svgInterface('SVGStopElement', SVGElement, 'stop');
  svgInterface('SVGClipPathElement', SVGElement, 'clipPath');
  svgInterface('SVGMaskElement', SVGElement, 'mask');
  svgInterface('SVGPatternElement', SVGElement, 'pattern');
  svgInterface('SVGMarkerElement', SVGElement, 'marker');
  svgInterface('SVGFilterElement', SVGElement, 'filter');
  svgInterface('SVGViewElement', SVGElement, 'view');
  svgInterface('SVGAnimateElement', SVGElement, 'animate');
  svgInterface('SVGAnimateTransformElement', SVGElement, 'animateTransform');
  svgInterface('SVGAnimateMotionElement', SVGElement, 'animateMotion');
  svgInterface('SVGSetElement', SVGElement, 'set');
  class MathMLElement extends Element {
    get dataset() { return datasetOf(this[ID]); }
    get style() { return styleOf(this[ID]); }
    set style(v) { styleOf(this[ID]).cssText = v; }
    get tabIndex() { const n = parseInteger(getA(this[ID], 'tabindex') ?? ''); return n === null ? -1 : n; }
    set tabIndex(v) { setA(this[ID], 'tabindex', String(toLong(v))); }
    focus(options) { focusElement(this[ID], focusedStill(options)); }
    blur() { if (focused === this[ID]) focusElement(0); }
  }

  // The prototype a node's wrapper gets.
  let customPrototype = (_id) => null;
  function elementPrototype(id) {
    switch (N.ns(id)) {
      case 1: {
        const local = localNameOf(id);
        const custom = customPrototype(id);
        if (custom) return custom;
        const known = HTML_INTERFACES[local];
        if (known) return known.prototype;
        return validCustomElementName(local) ? HTMLElement.prototype : HTMLUnknownElement.prototype;
      }
      case 2: return (SVG_INTERFACES[localNameOf(id)] || SVGElement).prototype;
      case 3: return MathMLElement.prototype;
    }
    return Element.prototype;
  }
  function prototypeOf(id) {
    switch (N.kind(id)) {
      case 1: return elementPrototype(id);
      case 3: return Text.prototype;
      case 4: return CDATASection.prototype;
      case 7: return ProcessingInstruction.prototype;
      case 8: return Comment.prototype;
      case 9: return documentPrototype(id);
      case 10: return DocumentType.prototype;
      case 11: return shadowRoots.has(id) ? ShadowRoot.prototype : DocumentFragment.prototype;
    }
    return Node.prototype;
  }
