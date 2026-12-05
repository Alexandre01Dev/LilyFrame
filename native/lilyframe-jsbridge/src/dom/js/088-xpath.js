  // ---- XPath 1.0 and the DOM's XPathEvaluator (document.evaluate), as Edge has them: the expression language over the
  // DOM's nodes (attributes as nodes; no doctype, no namespace nodes), its core functions, and XPathResult's ten types.
  // In an HTML document a name test without a prefix matches HTML elements whatever their case. ----
  // Declared by an earlier file of this one scope (lib.rs concatenates the files), assigned here:
  /* global childrenChanged:writable, characterDataChanged:writable, attributeSteps:writable */

  const XPATH_ELEMENT = 1, XPATH_ATTRIBUTE = 2, XPATH_TEXT = 3, XPATH_CDATA = 4, XPATH_PI = 7, XPATH_COMMENT = 8;
  const XPATH_DOCUMENT = 9, XPATH_DOCTYPE = 10, XPATH_FRAGMENT = 11;
  // A version of the DOM: an iterator result goes invalid when the tree changes after it was made.
  let xpathVersion = 0;
  {
    const children = childrenChanged;
    childrenChanged = (id) => { xpathVersion++; children(id); };
    const data = characterDataChanged;
    characterDataChanged = (id) => { xpathVersion++; data(id); };
    const attribute = attributeSteps;
    attributeSteps = (e, local, ns, old, value) => { xpathVersion++; attribute(e, local, ns, old, value); };
  }
  const xpathError = (message) => fail('SyntaxError', `The string '${message}' is not a valid XPath expression.`);

  // -- The lexer (XPath 1.0 §3.7: a name before '(' is a function or node type, before '::' an axis; after anything but
  // an operator or '@', '::', '(', '[', ',', '*' multiplies and a name is an operator name).
  const XP_OPERATOR_NAMES = new Set(['and', 'or', 'mod', 'div']);
  const XP_NODE_TYPES = new Set(['comment', 'text', 'processing-instruction', 'node']);
  const XP_AXES = new Set(['ancestor', 'ancestor-or-self', 'attribute', 'child', 'descendant', 'descendant-or-self', 'following',
    'following-sibling', 'namespace', 'parent', 'preceding', 'preceding-sibling', 'self']);
  const XP_NAME_START = /[A-Za-z_À-ÖØ-öø-˿Ͱ-ͽͿ-῿‌-‍⁰-↏Ⰰ-⿯、-퟿豈-﷏ﷰ-�]/;
  const XP_NAME_CHAR = /[-.0-9A-Za-z_·À-ÖØ-öø-ͽͿ-῿‌-‍‿-⁀⁰-↏Ⰰ-⿯、-퟿豈-﷏ﷰ-�]/;
  function xpathTokens(source) {
    const tokens = [];
    let i = 0;
    const s = source;
    const ncname = () => {
      const start = i;
      if (i >= s.length || !XP_NAME_START.test(s[i])) return null;
      i++;
      while (i < s.length && XP_NAME_CHAR.test(s[i])) i++;
      return s.slice(start, i);
    };
    const skip = () => { while (i < s.length && /[\x20\t\r\n]/.test(s[i])) i++; };
    const operatorContext = () => {
      const last = tokens[tokens.length - 1];
      return last && !(last.k === '@' || last.k === '::' || last.k === '(' || last.k === '[' || last.k === ',' || last.k === 'op');
    };
    for (;;) {
      skip();
      if (i >= s.length) break;
      const c = s[i];
      const two = s.slice(i, i + 2);
      if (two === '..' ) { tokens.push({ k: '..' }); i += 2; continue; }
      if (two === '::') { tokens.push({ k: '::' }); i += 2; continue; }
      if (two === '//') { tokens.push({ k: 'op', v: '//' }); i += 2; continue; }
      if (two === '!=' || two === '<=' || two === '>=') { tokens.push({ k: 'op', v: two }); i += 2; continue; }
      if ('()[],@'.includes(c)) { tokens.push({ k: c }); i++; continue; }
      if (c === '.' && !/[0-9]/.test(s[i + 1] || '')) { tokens.push({ k: '.' }); i++; continue; }
      if (c === '/' || c === '|' || c === '+' || c === '=' || c === '<' || c === '>') { tokens.push({ k: 'op', v: c }); i++; continue; }
      if (c === '-') { tokens.push({ k: 'op', v: '-' }); i++; continue; }
      if (c === '*') {
        tokens.push(operatorContext() ? { k: 'op', v: '*' } : { k: 'name', prefix: null, local: '*' });
        i++;
        continue;
      }
      if (c === '"' || c === "'") {
        const end = s.indexOf(c, i + 1);
        if (end < 0) throw xpathError(source);
        tokens.push({ k: 'lit', v: s.slice(i + 1, end) });
        i = end + 1;
        continue;
      }
      if (/[0-9.]/.test(c)) {
        const m = /^(\d+(\.\d*)?|\.\d+)/.exec(s.slice(i));
        tokens.push({ k: 'num', v: Number(m[0]) });
        i += m[0].length;
        continue;
      }
      if (c === '$') {
        i++;
        let name = ncname();
        if (name === null) throw xpathError(source);
        if (s[i] === ':' && s[i + 1] !== ':') { i++; const local = ncname(); if (local === null) throw xpathError(source); name += ':' + local; }
        tokens.push({ k: 'var', v: name });
        continue;
      }
      const name = ncname();
      if (name === null) throw xpathError(source);
      if (operatorContext() && XP_OPERATOR_NAMES.has(name)) { tokens.push({ k: 'op', v: name }); continue; }
      // A QName or prefix:* (no space around the colon).
      let prefix = null, local = name;
      if (s[i] === ':' && s[i + 1] !== ':') {
        if (s[i + 1] === '*') { prefix = name; local = '*'; i += 2; }
        else {
          const save = i;
          i++;
          const second = ncname();
          if (second === null) { i = save; throw xpathError(source); }
          prefix = name;
          local = second;
        }
      }
      const at = i;
      skip();
      const next = s[i];
      const after = s.slice(i, i + 2);
      i = at;
      if (prefix === null && local !== '*' && after === '::') { tokens.push({ k: 'axis', v: local }); continue; }
      if (local !== '*' && next === '(') {
        tokens.push(prefix === null && XP_NODE_TYPES.has(local) ? { k: 'type', v: local } : { k: 'fn', v: prefix ? prefix + ':' + local : local });
        continue;
      }
      tokens.push({ k: 'name', prefix, local });
    }
    return tokens;
  }

  // -- The parser: an expression tree.
  function xpathParse(source) {
    const tokens = xpathTokens(source);
    let p = 0;
    const peek = (k, v) => p < tokens.length && tokens[p].k === k && (v === undefined || tokens[p].v === v);
    const take = (k, v) => { if (!peek(k, v)) throw xpathError(source); return tokens[p++]; };
    const binary = (next, ops, type) => () => {
      let left = next();
      while (p < tokens.length && tokens[p].k === 'op' && ops.includes(tokens[p].v)) {
        const op = tokens[p++].v;
        left = { t: type, op, a: left, b: next() };
      }
      return left;
    };
    const predicates = () => {
      const list = [];
      while (peek('[')) { p++; list.push(expr()); take(']'); }
      return list;
    };
    const step = () => {
      if (peek('.')) { p++; return { axis: 'self', test: { type: 'node' }, preds: [] }; }
      if (peek('..')) { p++; return { axis: 'parent', test: { type: 'node' }, preds: [] }; }
      let axis = 'child';
      if (peek('@')) { p++; axis = 'attribute'; }
      else if (peek('axis')) {
        axis = tokens[p++].v;
        if (!XP_AXES.has(axis)) throw xpathError(source);
        take('::');
      }
      let test;
      if (peek('name')) {
        const t = tokens[p++];
        test = { type: 'name', prefix: t.prefix, local: t.local };
      } else if (peek('type')) {
        const kind = tokens[p++].v;
        take('(');
        let target = null;
        if (kind === 'processing-instruction' && peek('lit')) target = tokens[p++].v;
        take(')');
        test = { type: kind === 'processing-instruction' ? 'pi' : kind, target };
      } else throw xpathError(source);
      return { axis, test, preds: predicates() };
    };
    const descendantStep = () => ({ axis: 'descendant-or-self', test: { type: 'node' }, preds: [] });
    const relative = (steps) => {
      steps.push(step());
      while (peek('op', '/') || peek('op', '//')) {
        if (tokens[p++].v === '//') steps.push(descendantStep());
        steps.push(step());
      }
      return steps;
    };
    const stepStart = () => peek('.') || peek('..') || peek('@') || peek('axis') || peek('name') || peek('type');
    const primary = () => {
      if (peek('var')) return { t: 'var', name: tokens[p++].v };
      if (peek('(')) { p++; const e = expr(); take(')'); return e; }
      if (peek('lit')) return { t: 'lit', v: tokens[p++].v };
      if (peek('num')) return { t: 'num', v: tokens[p++].v };
      if (peek('fn')) {
        const name = tokens[p++].v;
        take('(');
        const args = [];
        if (!peek(')')) {
          args.push(expr());
          while (peek(',')) { p++; args.push(expr()); }
        }
        take(')');
        return { t: 'fn', name, args };
      }
      throw xpathError(source);
    };
    const path = () => {
      if (peek('op', '/')) {
        p++;
        return { t: 'path', filter: null, absolute: true, steps: stepStart() ? relative([]) : [] };
      }
      if (peek('op', '//')) {
        p++;
        return { t: 'path', filter: null, absolute: true, steps: relative([descendantStep()]) };
      }
      if (stepStart()) return { t: 'path', filter: null, absolute: false, steps: relative([]) };
      const filter = { t: 'filter', primary: primary(), preds: predicates() };
      if (peek('op', '/') || peek('op', '//')) {
        const steps = tokens[p++].v === '//' ? [descendantStep()] : [];
        return { t: 'path', filter, absolute: false, steps: relative(steps) };
      }
      return filter.preds.length ? filter : filter.primary;
    };
    const union = binary(path, ['|'], 'union');
    const unary = () => {
      if (peek('op', '-')) { p++; return { t: 'neg', a: unary() }; }
      return union();
    };
    const multiplicative = binary(unary, ['*', 'div', 'mod'], 'arith');
    const additive = binary(multiplicative, ['+', '-'], 'arith');
    const relational = binary(additive, ['<', '>', '<=', '>='], 'cmp');
    const equality = binary(relational, ['=', '!='], 'cmp');
    const and = binary(equality, ['and'], 'and');
    const or = binary(and, ['or'], 'or');
    function expr() { return or(); }
    if (!tokens.length) throw xpathError(source);
    const tree = expr();
    if (p !== tokens.length) throw xpathError(source);
    return tree;
  }

  // -- The data model over the DOM's nodes.
  const xpNodeType = (n) => n.nodeType;
  const xpIsAttr = (n) => n.nodeType === XPATH_ATTRIBUTE;
  function xpChildren(n) {
    if (xpIsAttr(n)) return [];
    const out = [];
    for (let c = n.firstChild; c; c = c.nextSibling) if (c.nodeType !== XPATH_DOCTYPE) out.push(c);
    return out;
  }
  const xpParent = (n) => (xpIsAttr(n) ? n.ownerElement : n.parentNode);
  function xpDescendants(n, out) {
    for (const c of xpChildren(n)) { out.push(c); xpDescendants(c, out); }
    return out;
  }
  function xpAttributes(n) {
    if (n.nodeType !== XPATH_ELEMENT) return [];
    return Array.from(n.attributes).filter((a) => a.namespaceURI !== XMLNS_NS);
  }
  function xpFollowing(n) {
    const out = [];
    let start = n;
    if (xpIsAttr(n)) {
      const owner = n.ownerElement;
      if (!owner) return out;
      xpDescendants(owner, out);
      start = owner;
    }
    for (let a = start; a; a = xpParent(a)) {
      if (xpIsAttr(a)) continue;
      for (let s = a.nextSibling; s; s = s.nextSibling) {
        if (s.nodeType === XPATH_DOCTYPE) continue;
        out.push(s);
        xpDescendants(s, out);
      }
    }
    return out;
  }
  function xpPreceding(n) {
    // Reverse document order: nearest first.
    const out = [];
    let start = xpIsAttr(n) ? n.ownerElement : n;
    for (let a = start; a; a = xpParent(a)) {
      for (let s = a.previousSibling; s; s = s.previousSibling) {
        if (s.nodeType === XPATH_DOCTYPE) continue;
        const below = xpDescendants(s, []);
        for (let i = below.length - 1; i >= 0; i--) out.push(below[i]);
        out.push(s);
      }
    }
    return out;
  }
  // A node's nodes along an axis, in the axis's order (reverse axes nearest first).
  function xpAxis(axis, n) {
    switch (axis) {
      case 'child': return xpChildren(n);
      case 'descendant': return xpDescendants(n, []);
      case 'descendant-or-self': return [n, ...xpDescendants(n, [])];
      case 'parent': { const p = xpParent(n); return p ? [p] : []; }
      case 'ancestor': case 'ancestor-or-self': {
        const out = axis === 'ancestor-or-self' ? [n] : [];
        for (let a = xpParent(n); a; a = xpParent(a)) out.push(a);
        return out;
      }
      case 'following-sibling': {
        const out = [];
        if (!xpIsAttr(n)) for (let s = n.nextSibling; s; s = s.nextSibling) if (s.nodeType !== XPATH_DOCTYPE) out.push(s);
        return out;
      }
      case 'preceding-sibling': {
        const out = [];
        if (!xpIsAttr(n)) for (let s = n.previousSibling; s; s = s.previousSibling) if (s.nodeType !== XPATH_DOCTYPE) out.push(s);
        return out;
      }
      case 'following': return xpFollowing(n);
      case 'preceding': return xpPreceding(n);
      case 'attribute': return xpAttributes(n);
      case 'self': return [n];
      default: return []; // namespace: no namespace nodes
    }
  }
  const XP_REVERSE = new Set(['ancestor', 'ancestor-or-self', 'preceding', 'preceding-sibling']);
  function xpDocumentOf(n) {
    if (n.nodeType === XPATH_DOCUMENT) return n;
    return n.ownerDocument;
  }
  function xpIsHtmlDocument(n) {
    const doc = xpDocumentOf(n);
    return !!doc && documents.get(idOf(doc))?.kind === 'html';
  }
  function xpTest(test, n, axis, ctx) {
    switch (test.type) {
      case 'node': return true;
      case 'text': return n.nodeType === XPATH_TEXT || n.nodeType === XPATH_CDATA;
      case 'comment': return n.nodeType === XPATH_COMMENT;
      case 'pi': return n.nodeType === XPATH_PI && (test.target === null || n.target === test.target);
      default: break;
    }
    const principal = axis === 'attribute' ? XPATH_ATTRIBUTE : XPATH_ELEMENT;
    if (n.nodeType !== principal) return false;
    if (test.local === '*' && test.prefix === null) return true;
    const ns = test.prefix === null ? null : ctx.resolve(test.prefix);
    if (test.local === '*') return n.namespaceURI === ns;
    if (test.prefix === null && principal === XPATH_ELEMENT && ctx.html) {
      // HTML: the default element namespace is HTML's, and HTML elements' names compare whatever their case.
      if (n.namespaceURI === HTML_NS) return n.localName === asciiLowerXp(test.local);
      return n.namespaceURI === null && n.localName === test.local;
    }
    if (test.prefix === null && principal === XPATH_ATTRIBUTE && ctx.html && n.ownerElement && n.ownerElement.namespaceURI === HTML_NS) {
      return n.namespaceURI === null && n.localName === asciiLowerXp(test.local);
    }
    return n.localName === test.local && n.namespaceURI === ns;
  }
  const asciiLowerXp = (s) => s.replace(/[A-Z]+/g, (c) => c.toLowerCase());
  function xpSort(nodes) {
    const seen = new Set();
    const unique = [];
    for (const n of nodes) if (!seen.has(n)) { seen.add(n); unique.push(n); }
    // Document order, an attribute right after its element (before the element's children), attributes in their
    // element's order: each node as (the node or the attribute's element, 0 or the attribute's place + 1).
    const key = (n) => {
      if (!xpIsAttr(n) || !n.ownerElement) return [n, 0];
      return [n.ownerElement, Array.prototype.indexOf.call(n.ownerElement.attributes, n) + 1];
    };
    return unique.sort((a, b) => {
      if (a === b) return 0;
      const [x, i] = key(a), [y, j] = key(b);
      if (x === y) return i - j;
      const r = x.compareDocumentPosition(y);
      return r & 4 ? -1 : r & 2 ? 1 : 0;
    });
  }

  // -- Values: node-sets (arrays in document order), strings, numbers, booleans.
  function xpStringValue(n) {
    switch (n.nodeType) {
      case XPATH_ELEMENT: case XPATH_DOCUMENT: case XPATH_FRAGMENT: {
        let s = '';
        for (const d of xpDescendants(n, [])) if (d.nodeType === XPATH_TEXT || d.nodeType === XPATH_CDATA) s += d.data;
        return s;
      }
      case XPATH_ATTRIBUTE: return n.value;
      default: return n.nodeValue ?? '';
    }
  }
  const xpIsNodes = (v) => Array.isArray(v);
  function xpString(v) {
    if (xpIsNodes(v)) return v.length ? xpStringValue(v[0]) : '';
    if (typeof v === 'boolean') return v ? 'true' : 'false';
    if (typeof v === 'number') return xpNumberString(v);
    return v;
  }
  function xpNumberString(n) {
    if (Number.isNaN(n)) return 'NaN';
    if (n === 0) return '0';
    if (!Number.isFinite(n)) return n > 0 ? 'Infinity' : '-Infinity';
    const s = String(n);
    if (!/e/i.test(s)) return s;
    // No exponent in XPath: the decimal digits written out.
    const [mantissa, exponent] = s.split(/e/i);
    const negative = mantissa.startsWith('-');
    const digits = mantissa.replace('-', '').replace('.', '');
    const point = (mantissa.replace('-', '').indexOf('.') < 0 ? mantissa.replace('-', '').length : mantissa.replace('-', '').indexOf('.')) + Number(exponent);
    let out;
    if (point <= 0) out = '0.' + '0'.repeat(-point) + digits;
    else if (point >= digits.length) out = digits + '0'.repeat(point - digits.length);
    else out = digits.slice(0, point) + '.' + digits.slice(point);
    return (negative ? '-' : '') + out;
  }
  function xpNumber(v) {
    if (typeof v === 'number') return v;
    if (typeof v === 'boolean') return v ? 1 : 0;
    const s = xpString(v);
    return /^[\x20\t\r\n]*-?(\d+(\.\d*)?|\.\d+)[\x20\t\r\n]*$/.test(s) ? Number(s.trim()) : Number.NaN;
  }
  function xpBoolean(v) {
    if (xpIsNodes(v)) return v.length > 0;
    if (typeof v === 'number') return v !== 0 && !Number.isNaN(v);
    if (typeof v === 'string') return v.length > 0;
    return v;
  }
  function xpCompare(op, a, b) {
    const atom = (x, y) => {
      if (op === '=' || op === '!=') {
        let eq;
        if (typeof x === 'boolean' || typeof y === 'boolean') eq = xpBoolean(x) === xpBoolean(y);
        else if (typeof x === 'number' || typeof y === 'number') eq = xpNumber(x) === xpNumber(y);
        else eq = xpString(x) === xpString(y);
        return op === '=' ? eq : !eq;
      }
      const l = xpNumber(x), r = xpNumber(y);
      return op === '<' ? l < r : op === '>' ? l > r : op === '<=' ? l <= r : l >= r;
    };
    if (xpIsNodes(a) && xpIsNodes(b)) {
      const right = b.map(xpStringValue);
      return a.some((n) => { const s = xpStringValue(n); return right.some((t) => atom(s, t)); });
    }
    if (xpIsNodes(a) || xpIsNodes(b)) {
      const [nodes, other, flipped] = xpIsNodes(a) ? [a, b, false] : [b, a, true];
      if (typeof other === 'boolean') return flipped ? atom(other, xpBoolean(nodes)) : atom(xpBoolean(nodes), other);
      return nodes.some((n) => {
        const s = xpStringValue(n);
        const v = typeof other === 'number' ? xpNumber(s) : s;
        return flipped ? atom(other, v) : atom(v, other);
      });
    }
    return atom(a, b);
  }
  const xpRound = (n) => (Number.isNaN(n) || !Number.isFinite(n) || n === 0 ? n : n < 0 && n >= -0.5 ? -0 : Math.floor(n + 0.5));

  // -- Evaluation: ctx = { node, position, size, resolve, html, variables }.
  function xpNodes(v) {
    // Edge's words, as a SyntaxError (a node-set needed and something else given).
    if (!xpIsNodes(v)) throw fail('SyntaxError', 'Type conversion failed while evaluating the expression.');
    return v;
  }
  function xpSteps(nodes, steps, ctx) {
    let current = nodes;
    for (const s of steps) {
      const next = [];
      for (const n of current) {
        let list = xpAxis(s.axis, n).filter((m) => xpTest(s.test, m, s.axis, ctx));
        for (const pred of s.preds) list = xpFilter(list, pred, ctx);
        for (const m of list) next.push(m);
      }
      current = xpSort(next);
    }
    return current;
  }
  // Predicate filtering: positions in the list's order (an axis's, or document order for a filter expression).
  function xpFilter(list, pred, ctx) {
    const out = [];
    const size = list.length;
    list.forEach((n, i) => {
      const v = xpEval(pred, { ...ctx, node: n, position: i + 1, size });
      if (typeof v === 'number' ? v === i + 1 : xpBoolean(v)) out.push(n);
    });
    return out;
  }
  function xpEval(e, ctx) {
    switch (e.t) {
      case 'lit': return e.v;
      case 'num': return e.v;
      // The DOM's API binds no variable: Edge gives an unbound one as the empty string.
      case 'var': return ctx.variables.has(e.name) ? ctx.variables.get(e.name) : '';
      case 'or': return xpBoolean(xpEval(e.a, ctx)) || xpBoolean(xpEval(e.b, ctx));
      case 'and': return xpBoolean(xpEval(e.a, ctx)) && xpBoolean(xpEval(e.b, ctx));
      case 'cmp': return xpCompare(e.op, xpEval(e.a, ctx), xpEval(e.b, ctx));
      case 'arith': {
        const a = xpNumber(xpEval(e.a, ctx)), b = xpNumber(xpEval(e.b, ctx));
        switch (e.op) {
          case '+': return a + b;
          case '-': return a - b;
          case '*': return a * b;
          case 'div': return a / b;
          default: return a % b;
        }
      }
      case 'neg': return -xpNumber(xpEval(e.a, ctx));
      case 'union': return xpSort([...xpNodes(xpEval(e.a, ctx)), ...xpNodes(xpEval(e.b, ctx))]);
      case 'filter': {
        let v = xpEval(e.primary, ctx);
        for (const pred of e.preds) v = xpFilter(xpSort(xpNodes(v)), pred, ctx);
        return v;
      }
      case 'path': {
        let start;
        if (e.filter) start = xpSort(xpNodes(xpEval(e.filter, ctx)));
        else if (e.absolute) {
          // The root of the context node's tree (its document when it is in one).
          let root = ctx.node;
          for (let p = xpParent(root); p; p = xpParent(p)) root = p;
          start = [root];
        } else start = [ctx.node];
        return xpSteps(start, e.steps, ctx);
      }
      case 'fn': return xpCall(e, ctx);
      default: throw xpathError(String(e.t));
    }
  }
  function xpCall(e, ctx) {
    const args = e.args;
    const arity = (min, max = min) => {
      if (args.length < min || args.length > max) throw fail('SyntaxError', `The function ${e.name}() takes ${min === max ? min : min + ' to ' + max} arguments.`);
    };
    const value = (i) => xpEval(args[i], ctx);
    const str = (i) => (i < args.length ? xpString(value(i)) : xpStringValue(ctx.node));
    const firstNode = () => {
      if (!args.length) return ctx.node;
      const nodes = xpNodes(value(0));
      return nodes.length ? nodes[0] : null;
    };
    switch (e.name) {
      case 'last': arity(0); return ctx.size;
      case 'position': arity(0); return ctx.position;
      case 'count': arity(1); return xpNodes(value(0)).length;
      case 'id': {
        arity(1);
        const v = value(0);
        const words = (xpIsNodes(v) ? v.map(xpStringValue).join(' ') : xpString(v)).split(/[\x20\t\r\n]+/).filter(Boolean);
        const doc = xpDocumentOf(ctx.node);
        const out = [];
        if (doc) for (const w of words) { const found = doc.getElementById(w); if (found) out.push(found); }
        return xpSort(out);
      }
      case 'local-name': { arity(0, 1); const n = firstNode(); return n && (n.nodeType === XPATH_ELEMENT || n.nodeType === XPATH_ATTRIBUTE) ? n.localName : n && n.nodeType === XPATH_PI ? n.target : ''; }
      case 'namespace-uri': { arity(0, 1); const n = firstNode(); return n && (n.nodeType === XPATH_ELEMENT || n.nodeType === XPATH_ATTRIBUTE) ? n.namespaceURI ?? '' : ''; }
      case 'name': {
        arity(0, 1);
        const n = firstNode();
        if (!n) return '';
        if (n.nodeType === XPATH_ELEMENT) return n.prefix ? n.prefix + ':' + n.localName : n.localName;
        if (n.nodeType === XPATH_ATTRIBUTE) return n.name;
        return n.nodeType === XPATH_PI ? n.target : '';
      }
      case 'string': arity(0, 1); return str(0);
      case 'concat': if (args.length < 2) arity(2); return args.map((a, i) => xpString(value(i))).join('');
      case 'starts-with': arity(2); return str(0).startsWith(str(1));
      case 'contains': arity(2); return str(0).includes(str(1));
      case 'substring-before': { arity(2); const s = str(0), t = str(1); const at = s.indexOf(t); return at < 0 ? '' : s.slice(0, at); }
      case 'substring-after': { arity(2); const s = str(0), t = str(1); const at = s.indexOf(t); return at < 0 ? '' : s.slice(at + t.length); }
      case 'substring': {
        arity(2, 3);
        const s = [...str(0)];
        const start = xpRound(xpNumber(value(1)));
        const end = args.length === 3 ? start + xpRound(xpNumber(value(2))) : Infinity;
        let out = '';
        s.forEach((c, i) => { const p = i + 1; if (p >= start && p < end) out += c; });
        return out;
      }
      case 'string-length': arity(0, 1); return [...str(0)].length;
      case 'normalize-space': arity(0, 1); return str(0).replace(/[\x20\t\r\n]+/g, ' ').replace(/^ | $/g, '');
      case 'translate': {
        arity(3);
        const s = [...str(0)], from = [...str(1)], to = [...str(2)];
        let out = '';
        for (const c of s) {
          const at = from.indexOf(c);
          if (at < 0) out += c;
          else if (at < to.length) out += to[at];
        }
        return out;
      }
      case 'boolean': arity(1); return xpBoolean(value(0));
      case 'not': arity(1); return !xpBoolean(value(0));
      case 'true': arity(0); return true;
      case 'false': arity(0); return false;
      case 'lang': {
        arity(1);
        const want = asciiLowerXp(str(0));
        for (let n = ctx.node; n; n = xpParent(n)) {
          if (n.nodeType !== XPATH_ELEMENT) continue;
          const lang = n.getAttributeNS(XML_NS, 'lang');
          if (lang !== null) { const l = asciiLowerXp(lang); return l === want || l.startsWith(want + '-'); }
        }
        return false;
      }
      case 'number': arity(0, 1); return args.length ? xpNumber(value(0)) : xpNumber(xpStringValue(ctx.node));
      case 'sum': arity(1); return xpNodes(value(0)).reduce((t, n) => t + xpNumber(xpStringValue(n)), 0);
      case 'floor': arity(1); return Math.floor(xpNumber(value(0)));
      case 'ceiling': arity(1); return Math.ceil(xpNumber(value(0)));
      case 'round': arity(1); return xpRound(xpNumber(value(0)));
      default: throw fail('SyntaxError', `The function ${e.name}() is not an XPath function.`);
    }
  }

  // -- The DOM's API.
  const XPATH_TYPES = ['ANY_TYPE', 'NUMBER_TYPE', 'STRING_TYPE', 'BOOLEAN_TYPE', 'UNORDERED_NODE_ITERATOR_TYPE',
    'ORDERED_NODE_ITERATOR_TYPE', 'UNORDERED_NODE_SNAPSHOT_TYPE', 'ORDERED_NODE_SNAPSHOT_TYPE', 'ANY_UNORDERED_NODE_TYPE',
    'FIRST_ORDERED_NODE_TYPE'];
  const xpathResults = new WeakMap(); // XPathResult -> { type, value, nodes, index, version }
  class XPathResult {
    constructor() { throw new TypeError('Illegal constructor'); }
    get resultType() { return xpathResults.get(this).type; }
    get numberValue() { const r = xpathRead(this, [1], 'number'); return r.value; }
    get stringValue() { const r = xpathRead(this, [2], 'string'); return r.value; }
    get booleanValue() { const r = xpathRead(this, [3], 'boolean'); return r.value; }
    get singleNodeValue() { const r = xpathRead(this, [8, 9], 'a single node'); return r.nodes[0] ?? null; }
    get invalidIteratorState() {
      const r = xpathResults.get(this);
      return (r.type === 4 || r.type === 5) && r.version !== xpathVersion;
    }
    get snapshotLength() { return xpathRead(this, [6, 7], 'a snapshot').nodes.length; }
    iterateNext() {
      const r = xpathRead(this, [4, 5], 'an iterator');
      if (r.version !== xpathVersion) throw fail('InvalidStateError', 'The document has mutated since the result was returned.');
      return r.index < r.nodes.length ? r.nodes[r.index++] : null;
    }
    snapshotItem(index) {
      const r = xpathRead(this, [6, 7], 'a snapshot');
      index = Number(index) >>> 0;
      return index < r.nodes.length ? r.nodes[index] : null;
    }
  }
  function xpathRead(result, types, what) {
    const r = xpathResults.get(result);
    if (!r) throw new TypeError('Illegal invocation');
    if (!types.includes(r.type)) throw new TypeError(`The result type is not ${what}.`);
    return r;
  }
  XPATH_TYPES.forEach((name, i) => {
    Object.defineProperty(XPathResult, name, { value: i, enumerable: true });
    Object.defineProperty(XPathResult.prototype, name, { value: i, enumerable: true });
  });
  Object.defineProperty(XPathResult.prototype, Symbol.toStringTag, { value: 'XPathResult', configurable: true });
  function xpathResolverFor(resolver) {
    return (prefix) => {
      let uri = null;
      if (resolver !== null && resolver !== undefined) {
        uri = typeof resolver === 'function' ? resolver(prefix) : resolver.lookupNamespaceURI(prefix);
        if (uri !== null && uri !== undefined) uri = String(uri);
      }
      if (uri === null || uri === undefined) throw fail('NamespaceError', `The prefix '${prefix}' has no namespace.`);
      return uri;
    };
  }
  function xpathEvaluate(tree, contextNode, resolver, type, result) {
    if (!(contextNode instanceof G.Node)) throw new TypeError("Failed to execute 'evaluate': parameter 2 is not of type 'Node'.");
    type = Number(type) & 0xffff;
    if (type > 9) throw fail('NotSupportedError', 'The type is not a valid XPathResult type.');
    void result;
    const ctx = { node: contextNode, position: 1, size: 1, resolve: resolver, html: xpIsHtmlDocument(contextNode), variables: new Map() };
    const value = xpEval(tree, ctx);
    if (type === 0) type = xpIsNodes(value) ? 4 : typeof value === 'number' ? 1 : typeof value === 'string' ? 2 : 3;
    const r = Object.create(XPathResult.prototype);
    const state = { type, value: null, nodes: [], index: 0, version: xpathVersion };
    if (type === 1) state.value = xpNumber(value);
    else if (type === 2) state.value = xpString(value);
    else if (type === 3) state.value = xpBoolean(value);
    else {
      if (!xpIsNodes(value)) throw new TypeError('The XPath result is not a node-set and cannot be converted to the requested type.');
      state.nodes = type === 8 || type === 9 ? value.slice(0, 1) : value.slice();
    }
    xpathResults.set(r, state);
    return r;
  }
  const xpathExpressions = new WeakMap(); // XPathExpression -> { tree, resolve }
  class XPathExpression {
    constructor() { throw new TypeError('Illegal constructor'); }
    evaluate(contextNode, type = 0, result = null) {
      const e = xpathExpressions.get(this);
      if (!e) throw new TypeError('Illegal invocation');
      return xpathEvaluate(e.tree, contextNode, e.resolve, type, result);
    }
  }
  Object.defineProperty(XPathExpression.prototype, Symbol.toStringTag, { value: 'XPathExpression', configurable: true });
  function xpathCreate(expression, resolver) {
    const e = Object.create(XPathExpression.prototype);
    xpathExpressions.set(e, { tree: xpathParse(String(expression)), resolve: xpathResolverFor(resolver) });
    return e;
  }
  const xpathMethods = {
    createExpression(expression, resolver = null) {
      if (arguments.length < 1) throw new TypeError("Failed to execute 'createExpression': 1 argument required, but only 0 present.");
      return xpathCreate(expression, resolver);
    },
    createNSResolver(nodeResolver) { return nodeResolver; },
    evaluate(expression, contextNode, resolver = null, type = 0, result = null) {
      if (arguments.length < 2) throw new TypeError(`Failed to execute 'evaluate': 2 arguments required, but only ${arguments.length} present.`);
      return xpathEvaluate(xpathParse(String(expression)), contextNode, xpathResolverFor(resolver), type, result);
    },
  };
  class XPathEvaluator {}
  for (const [name, fn] of Object.entries(xpathMethods)) {
    Object.defineProperty(XPathEvaluator.prototype, name, { value: fn, writable: true, configurable: true });
    Object.defineProperty(Document.prototype, name, { value: fn, writable: true, configurable: true });
  }
  Object.defineProperty(XPathEvaluator.prototype, Symbol.toStringTag, { value: 'XPathEvaluator', configurable: true });
  G.XPathResult = XPathResult;
  G.XPathExpression = XPathExpression;
  G.XPathEvaluator = XPathEvaluator;
