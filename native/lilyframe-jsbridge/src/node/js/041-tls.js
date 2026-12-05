
  // ---- tls: the system's TLS engine (tls.rs: SecureTransport on macOS) fed in memory, as Node feeds OpenSSL. A
  // TLSSocket wraps its transport (a net.Socket, or any Duplex: a proxy's tunnel), the bytes it receives go to the
  // engine, what the engine answers goes back to it, and the plaintext is this socket's (docs/node-isolate.md). ----

  let tlsShared = null;
  function tlsInternals() {
    if (tlsShared !== null) return tlsShared;
    const net = builtin('net');
    const crypto = builtin('crypto');

    // ---- PEM and DER: what certificates and keys are made of ----

    function pemBlocks(input, what) {
      const texts = [];
      const add = (v) => {
        if (v === undefined || v === null || v === false) return;
        if (Array.isArray(v)) { for (const x of v) add(x); return; }
        if (typeof v === 'string') texts.push(v);
        else if (v instanceof Uint8Array) texts.push(Buffer.from(v.buffer, v.byteOffset, v.byteLength).toString('latin1'));
        else if (typeof v === 'object' && typeof v.export === 'function') texts.push(String(v.export({ format: 'pem', type: v.type === 'private' ? 'pkcs8' : undefined })));
        else if (typeof v === 'object' && v.pem !== undefined) add(v.pem);
        else throw invalidArgType(what, 'of type string or an instance of Buffer, TypedArray, or DataView', v);
      };
      add(input);
      const blocks = [];
      const re = /-----BEGIN ([A-Z0-9 ]+)-----([\s\S]*?)-----END \1-----/g;
      for (const text of texts) {
        let m;
        let found = false;
        while ((m = re.exec(text)) !== null) {
          found = true;
          const body = m[2].split(/\r?\n/).filter((l) => l && !l.includes(':')).join('');
          blocks.push({ label: m[1], der: Buffer.from(body.replace(/\s+/g, ''), 'base64') });
        }
        // DER given as it is.
        if (!found && text.length && text.charCodeAt(0) === 0x30) blocks.push({ label: null, der: Buffer.from(text, 'latin1') });
      }
      return blocks;
    }
    const toPem = (der, label = 'CERTIFICATE') => {
      const b64 = Buffer.from(der).toString('base64');
      let out = `-----BEGIN ${label}-----\n`;
      for (let i = 0; i < b64.length; i += 64) out += b64.slice(i, i + 64) + '\n';
      return out + `-----END ${label}-----\n`;
    };

    function derNode(buf, at, end = buf.length) {
      if (at + 2 > end) throw new Error('truncated DER');
      const tag = buf[at];
      let len = buf[at + 1];
      let p = at + 2;
      if (len & 0x80) {
        const n = len & 0x7f;
        if (n === 0 || n > 4) throw new Error('bad DER length');
        len = 0;
        for (let i = 0; i < n; i++) len = len * 256 + buf[p++];
      }
      if (p + len > end) throw new Error('truncated DER');
      return { tag, at, start: p, end: p + len };
    }
    function derChildren(buf, node) {
      const out = [];
      let p = node.start;
      while (p < node.end) {
        const c = derNode(buf, p, node.end);
        out.push(c);
        p = c.end;
      }
      return out;
    }
    const derBytes = (buf, node) => buf.subarray(node.start, node.end);
    const derWhole = (buf, node) => buf.subarray(node.at, node.end);
    function derOid(buf, node) {
      const b = derBytes(buf, node);
      const parts = [Math.floor(b[0] / 40), b[0] % 40];
      let v = 0;
      for (let i = 1; i < b.length; i++) {
        v = v * 128 + (b[i] & 0x7f);
        if (!(b[i] & 0x80)) { parts.push(v); v = 0; }
      }
      return parts.join('.');
    }
    function derString(buf, node) {
      const b = derBytes(buf, node);
      if (node.tag === 0x1e) {
        let s = '';
        for (let i = 0; i + 1 < b.length; i += 2) s += String.fromCharCode((b[i] << 8) | b[i + 1]);
        return s;
      }
      return node.tag === 0x0c ? b.toString('utf8') : b.toString('latin1');
    }
    const unsignedHex = (b) => {
      let i = 0;
      while (i < b.length - 1 && b[i] === 0) i++;
      return Buffer.from(b.subarray(i)).toString('hex').toUpperCase();
    };

    // ---- Keys: what SecKeyCreateWithData takes (PKCS#1 for RSA; 04||X||Y||D for EC) ----

    const OID_RSA = '1.2.840.113549.1.1.1';
    const OID_EC = '1.2.840.10045.2.1';
    const CURVE_SIZES = { '1.2.840.10045.3.1.7': 32, '1.3.132.0.34': 48, '1.3.132.0.35': 66 };
    function ecFromSec1(der, curveOid) {
      const root = derNode(der, 0);
      const kids = derChildren(der, root);
      let d = derBytes(der, kids[1]);
      let curve = curveOid;
      let point = null;
      for (const k of kids.slice(2)) {
        if (k.tag === 0xa0) curve = derOid(der, derNode(der, k.start, k.end));
        if (k.tag === 0xa1) {
          const bits = derNode(der, k.start, k.end);
          point = derBytes(der, bits).subarray(1);
        }
      }
      const size = CURVE_SIZES[curve];
      if (!size) throw nodeError(Error, 'ERR_OSSL_UNSUPPORTED', `unsupported EC curve (${curve})`);
      if (!point) throw nodeError(Error, 'ERR_LILYFRAME_UNSUPPORTED', "an EC private key without its public key is not supported by LilyFrame's node runtime");
      if (d.length < size) d = Buffer.concat([Buffer.alloc(size - d.length), d]);
      return { kind: 'ec', bytes: Buffer.concat([point, d]), pub: Buffer.from(point).toString('hex').toUpperCase() };
    }
    // PKCS#1: its modulus is the public half, what the certificate has.
    function rsaKey(der) {
      const kids = derChildren(der, derNode(der, 0));
      return { kind: 'rsa', bytes: der, pub: unsignedHex(derBytes(der, kids[1])) };
    }
    function privateKey(input) {
      const blocks = pemBlocks(input, 'options.key');
      const b = blocks.find((x) => x.label === null || x.label.endsWith('PRIVATE KEY'));
      if (!b) throw nodeError(Error, 'ERR_OSSL_PEM_NO_START_LINE', 'error:0480006C:PEM routines::no start line');
      if (b.label === 'ENCRYPTED PRIVATE KEY' || (b.label === 'RSA PRIVATE KEY' && String(input).includes('ENCRYPTED'))) {
        throw nodeError(Error, 'ERR_LILYFRAME_UNSUPPORTED', "an encrypted private key (passphrase) is not supported by LilyFrame's node runtime");
      }
      if (b.label === 'RSA PRIVATE KEY') return rsaKey(b.der);
      if (b.label === 'EC PRIVATE KEY') return ecFromSec1(b.der, null);
      // PKCS#8 (or DER of one).
      const der = b.der;
      const kids = derChildren(der, derNode(der, 0));
      const alg = derChildren(der, kids[1]);
      const oid = derOid(der, alg[0]);
      const inner = Buffer.from(derBytes(der, kids[2]));
      if (oid === OID_RSA) return rsaKey(inner);
      if (oid === OID_EC) return ecFromSec1(inner, alg[1] && alg[1].tag === 0x06 ? derOid(der, alg[1]) : null);
      throw nodeError(Error, 'ERR_LILYFRAME_UNSUPPORTED', `a ${oid} private key is not supported by LilyFrame's node runtime (RSA and EC are)`);
    }
    const certificatesOf = (input, what) => pemBlocks(input, what).filter((b) => b.label === null || b.label === 'CERTIFICATE' || b.label === 'TRUSTED CERTIFICATE').map((b) => b.der);

    // ---- X.509: the certificate objects Node gives (getPeerCertificate) ----

    const NAME_KEYS = {
      '2.5.4.3': 'CN', '2.5.4.6': 'C', '2.5.4.7': 'L', '2.5.4.8': 'ST', '2.5.4.10': 'O', '2.5.4.11': 'OU', '2.5.4.5': 'serialNumber',
      '2.5.4.9': 'street', '2.5.4.17': 'postalCode', '2.5.4.12': 'title', '2.5.4.42': 'GN', '2.5.4.4': 'SN', '2.5.4.43': 'initials',
      '2.5.4.46': 'dnQualifier', '2.5.4.65': 'pseudonym', '1.2.840.113549.1.9.1': 'emailAddress', '0.9.2342.19200300.100.1.25': 'DC',
      '0.9.2342.19200300.100.1.1': 'UID', '2.5.4.97': 'organizationIdentifier', '2.5.4.15': 'businessCategory',
      '1.3.6.1.4.1.311.60.2.1.3': 'jurisdictionC', '1.3.6.1.4.1.311.60.2.1.2': 'jurisdictionST', '1.3.6.1.4.1.311.60.2.1.1': 'jurisdictionL',
    };
    const EKU_NAMES = {
      '1.3.6.1.5.5.7.3.1': '1.3.6.1.5.5.7.3.1', '1.3.6.1.5.5.7.3.2': '1.3.6.1.5.5.7.3.2',
    };
    const MONTHS = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'];
    function derTime(buf, node) {
      const t = derBytes(buf, node).toString('latin1');
      let y, rest;
      if (node.tag === 0x17) {
        y = +t.slice(0, 2);
        y += y < 50 ? 2000 : 1900;
        rest = t.slice(2);
      } else {
        y = +t.slice(0, 4);
        rest = t.slice(4);
      }
      return new Date(Date.UTC(y, +rest.slice(0, 2) - 1, +rest.slice(2, 4), +rest.slice(4, 6), +rest.slice(6, 8), +rest.slice(8, 10) || 0));
    }
    const opensslTime = (d) => {
      const p2 = (n) => String(n).padStart(2, '0');
      return `${MONTHS[d.getUTCMonth()]} ${String(d.getUTCDate()).padStart(2, ' ')} ${p2(d.getUTCHours())}:${p2(d.getUTCMinutes())}:${p2(d.getUTCSeconds())} ${d.getUTCFullYear()} GMT`;
    };
    function derName(buf, node) {
      const out = { __proto__: null };
      for (const set of derChildren(buf, node)) {
        for (const atv of derChildren(buf, set)) {
          const [type, value] = derChildren(buf, atv);
          const oid = derOid(buf, type);
          const key = NAME_KEYS[oid] || oid;
          const v = derString(buf, value);
          if (out[key] === undefined) out[key] = v;
          else if (Array.isArray(out[key])) out[key].push(v);
          else out[key] = [out[key], v];
        }
      }
      return out;
    }
    function ipText(b) {
      if (b.length === 4) return Array.from(b).join('.');
      if (b.length === 16) {
        const groups = [];
        for (let i = 0; i < 16; i += 2) groups.push(((b[i] << 8) | b[i + 1]).toString(16).toUpperCase());
        return groups.join(':');
      }
      return '<invalid>';
    }
    const fingerprint = (der, algorithm) => crypto.createHash(algorithm).update(der).digest('hex').toUpperCase().match(/.{2}/g).join(':');
    function parseCertificate(der) {
      der = Buffer.from(der);
      const cert = derNode(der, 0);
      const [tbsNode] = derChildren(der, cert);
      let tbs = derChildren(der, tbsNode);
      if (tbs[0].tag === 0xa0) tbs = tbs.slice(1);
      const [serial, , issuer, validity, subject, spki, ...more] = tbs;
      const [from, to] = derChildren(der, validity);
      const o = { __proto__: null };
      o.subject = derName(der, subject);
      o.issuer = derName(der, issuer);
      o.ca = false;
      const extensions = more.find((n) => n.tag === 0xa3);
      let eku;
      if (extensions) {
        for (const ext of derChildren(der, derNode(der, extensions.start, extensions.end))) {
          const parts = derChildren(der, ext);
          const oid = derOid(der, parts[0]);
          const value = parts[parts.length - 1];
          const inner = derNode(der, value.start, value.end);
          if (oid === '2.5.29.17') {
            const names = [];
            for (const g of derChildren(der, inner)) {
              const v = derBytes(der, g);
              switch (g.tag & 0x1f) {
                case 1: names.push(`email:${v.toString('latin1')}`); break;
                case 2: names.push(`DNS:${v.toString('latin1')}`); break;
                case 6: names.push(`URI:${v.toString('latin1')}`); break;
                case 7: names.push(`IP Address:${ipText(v)}`); break;
                default: break;
              }
            }
            o.subjectaltname = names.join(', ');
          } else if (oid === '2.5.29.19') {
            const bc = derChildren(der, inner);
            o.ca = bc.length > 0 && bc[0].tag === 0x01 && der[bc[0].start] !== 0;
          } else if (oid === '2.5.29.37') {
            eku = derChildren(der, inner).map((n) => EKU_NAMES[derOid(der, n)] || derOid(der, n));
          } else if (oid === '1.3.6.1.5.5.7.1.1') {
            const info = { __proto__: null };
            for (const ad of derChildren(der, inner)) {
              const [method, location] = derChildren(der, ad);
              const m = derOid(der, method);
              const key = m === '1.3.6.1.5.5.7.48.1' ? 'OCSP - URI' : m === '1.3.6.1.5.5.7.48.2' ? 'CA Issuers - URI' : m;
              (info[key] ||= []).push(derBytes(der, location).toString('latin1'));
            }
            o.infoAccess = info;
          }
        }
      }
      // The public key.
      const spkiParts = derChildren(der, spki);
      const alg = derChildren(der, spkiParts[0]);
      const algOid = derOid(der, alg[0]);
      const keyBits = derBytes(der, spkiParts[1]).subarray(1);
      if (algOid === OID_RSA) {
        const rsa = derChildren(keyBits, derNode(keyBits, 0));
        const n = derBytes(keyBits, rsa[0]);
        const e = derBytes(keyBits, rsa[1]);
        o.modulus = unsignedHex(n);
        let bits = 0;
        const hex = o.modulus;
        bits = (hex.length - 1) * 4 + Math.floor(Math.log2(Number.parseInt(hex[0], 16))) + 1;
        o.bits = bits;
        o.exponent = '0x' + BigInt('0x' + Buffer.from(e).toString('hex')).toString(16);
        o.pubkey = Buffer.from(derWhole(der, spki));
      } else if (algOid === OID_EC) {
        o.pubkey = Buffer.from(keyBits);
        const curve = alg[1] && alg[1].tag === 0x06 ? derOid(der, alg[1]) : '';
        const names = { '1.2.840.10045.3.1.7': ['prime256v1', 'P-256', 256], '1.3.132.0.34': ['secp384r1', 'P-384', 384], '1.3.132.0.35': ['secp521r1', 'P-521', 521] };
        if (names[curve]) {
          o.bits = names[curve][2];
          o.asn1Curve = names[curve][0];
          o.nistCurve = names[curve][1];
        }
      }
      const notBefore = derTime(der, from);
      const notAfter = derTime(der, to);
      o.valid_from = opensslTime(notBefore);
      o.valid_to = opensslTime(notAfter);
      o.validFromDate = notBefore;
      o.validToDate = notAfter;
      o.fingerprint = fingerprint(der, 'sha1');
      o.fingerprint256 = fingerprint(der, 'sha256');
      o.fingerprint512 = fingerprint(der, 'sha512');
      if (eku) o.ext_key_usage = eku;
      o.serialNumber = unsignedHex(derBytes(der, serial));
      o.raw = der;
      Object.defineProperty(o, kSelfIssued, { value: Buffer.compare(derWhole(der, subject), derWhole(der, issuer)) === 0 });
      return o;
    }
    const kSelfIssued = Symbol('selfIssued');

    // ---- checkServerIdentity, as Node's (RFC 6125: altnames first, CN without them; one wildcard in the first label) ----

    function canonicalizeIP(ip) {
      ip = String(ip).trim();
      if (net.isIPv4(ip)) return ip.split('.').map((n) => String(+n)).join('.');
      if (!ip.includes(':')) return ip;
      let groups;
      const [head, tail] = ip.split('::');
      const parse = (s) => (s ? s.split(':') : []);
      let h = parse(head);
      let t = tail === undefined ? [] : parse(tail);
      const fixV4 = (list) => {
        const last = list[list.length - 1];
        if (last && last.includes('.')) {
          const p = last.split('.').map(Number);
          list.splice(list.length - 1, 1, ((p[0] << 8) | p[1]).toString(16), ((p[2] << 8) | p[3]).toString(16));
        }
        return list;
      };
      h = fixV4(h);
      t = fixV4(t);
      if (tail === undefined) groups = h;
      else groups = [...h, ...Array(Math.max(0, 8 - h.length - t.length)).fill('0'), ...t];
      groups = groups.map((g) => Number.parseInt(g, 16).toString(16));
      // RFC 5952: the longest run of zeros (two or more) as '::'.
      let best = -1, bestLen = 1;
      for (let i = 0; i < groups.length;) {
        if (groups[i] !== '0') { i++; continue; }
        let j = i;
        while (j < groups.length && groups[j] === '0') j++;
        if (j - i > bestLen) { best = i; bestLen = j - i; }
        i = j;
      }
      if (best === -1) return groups.join(':');
      return `${groups.slice(0, best).join(':')}::${groups.slice(best + bestLen).join(':')}`;
    }
    const unfqdn = (host) => host.replace(/[.]$/, '');
    // A-Z only: String#toLowerCase is locale-sensitive.
    const splitHost = (host) => unfqdn(host).replace(/[A-Z]/g, (c) => String.fromCharCode(32 + c.charCodeAt(0))).split('.');
    function checkHost(hostParts, pattern, wildcards) {
      if (!pattern) return false;
      const patternParts = splitHost(pattern);
      if (hostParts.length !== patternParts.length) return false;
      if (patternParts.includes('')) return false;
      const isBad = (s) => /[^!-\u007F]/u.test(s);
      if (patternParts.some(isBad)) return false;
      for (let i = hostParts.length - 1; i > 0; i -= 1) if (hostParts[i] !== patternParts[i]) return false;
      const hostSubdomain = hostParts[0];
      const patternSubdomain = patternParts[0];
      const patternSubdomainParts = patternSubdomain.split('*', 3);
      if (patternSubdomainParts.length === 1 || patternSubdomain.includes('xn--')) return hostSubdomain === patternSubdomain;
      if (!wildcards) return false;
      if (patternSubdomainParts.length > 2) return false;
      if (patternParts.length <= 2) return false;
      const [prefix, suffix] = patternSubdomainParts;
      if (prefix.length + suffix.length > hostSubdomain.length) return false;
      if (!hostSubdomain.startsWith(prefix)) return false;
      if (!hostSubdomain.endsWith(suffix)) return false;
      return true;
    }
    // Any JSON string literal (ECMA-404), as an escaped altname is written.
    // eslint-disable-next-line no-control-regex
    const jsonStringPattern = /^"(?:[^"\\\u0000-\u001f]|\\(?:["\\/bfnrt]|u[0-9a-fA-F]{4}))*"/;
    function splitEscapedAltNames(altNames) {
      const result = [];
      let currentToken = '';
      let offset = 0;
      while (offset !== altNames.length) {
        const nextSep = altNames.indexOf(',', offset);
        const nextQuote = altNames.indexOf('"', offset);
        if (nextQuote !== -1 && (nextSep === -1 || nextQuote < nextSep)) {
          currentToken += altNames.substring(offset, nextQuote);
          const match = jsonStringPattern.exec(altNames.substring(nextQuote));
          if (!match) throw nodeError(Error, 'ERR_TLS_CERT_ALTNAME_FORMAT', 'Invalid subject alternative name string');
          currentToken += JSON.parse(match[0]);
          offset = nextQuote + match[0].length;
        } else if (nextSep !== -1) {
          currentToken += altNames.substring(offset, nextSep);
          result.push(currentToken);
          currentToken = '';
          offset = nextSep + 2;
        } else {
          currentToken += altNames.substring(offset);
          offset = altNames.length;
        }
      }
      result.push(currentToken);
      return result;
    }
    // Node 26's: the name as url.domainToASCII has it (an IPv6 address is not one: it is matched as a DNS name).
    function checkServerIdentity(hostname, cert) {
      const subject = cert.subject;
      const altNames = cert.subjectaltname;
      const dnsNames = [];
      const ips = [];
      hostname = '' + hostname;
      const hostnameASCII = builtin('url').domainToASCII(hostname);
      hostname = unfqdn(hostname);
      const hostnameASCIIWithoutFQDN = unfqdn(hostnameASCII);
      if (altNames) {
        const names = altNames.includes('"') ? splitEscapedAltNames(altNames) : altNames.split(', ');
        for (const name of names) {
          if (name.startsWith('DNS:')) dnsNames.push(name.slice(4));
          else if (name.startsWith('IP Address:')) ips.push(canonicalizeIP(name.slice(11)));
        }
      }
      let valid = false;
      let reason = 'Unknown reason';
      if (net.isIP(hostnameASCIIWithoutFQDN)) {
        valid = ips.includes(canonicalizeIP(hostnameASCIIWithoutFQDN));
        if (!valid) reason = `IP: ${hostname} is not in the cert's list: ` + ips.join(', ');
      } else if (dnsNames.length > 0 || (subject && subject.CN)) {
        const hostParts = splitHost(hostnameASCIIWithoutFQDN);
        const wildcard = (pattern) => checkHost(hostParts, pattern, true);
        if (dnsNames.length > 0) {
          valid = dnsNames.some(wildcard);
          if (!valid) reason = `Host: ${hostname}. is not in the cert's altnames: ${altNames}`;
        } else {
          const cn = subject.CN;
          if (Array.isArray(cn)) valid = cn.some(wildcard);
          else if (cn) valid = wildcard(cn);
          if (!valid) reason = `Host: ${hostname}. is not cert's CN: ${cn}`;
        }
      } else {
        reason = 'Cert does not contain a DNS name';
      }
      if (!valid) {
        const e = nodeError(Error, 'ERR_TLS_CERT_ALTNAME_INVALID', `Hostname/IP does not match certificate's altnames: ${reason}`);
        e.reason = reason;
        e.host = hostname;
        e.cert = cert;
        return e;
      }
      return undefined;
    }

    // ---- Why a chain was not trusted, in OpenSSL's words (what Node reports) ----

    let systemRoots = null;
    const systemRootDers = () => (systemRoots ??= lf.tlsRoots().map((d) => Buffer.from(d)));
    function verifyError(info, ctx) {
      const peer = info.peer.map((d) => parseCertificate(d));
      const leaf = peer[0];
      const err = (code, message) => {
        const e = new Error(message);
        e.code = code;
        return e;
      };
      if (!leaf) return err('UNABLE_TO_GET_ISSUER_CERT', 'unable to get issuer certificate');
      const last = peer[peer.length - 1];
      const anchors = ctx && ctx.ca ? (ctx.caOnly ? ctx.ca : [...ctx.ca, ...systemRootDers()]) : systemRootDers();
      const anchored = anchors.some((a) => Buffer.compare(Buffer.from(a), last.raw) === 0);
      if (!anchored) {
        if (peer.length === 1 && leaf[kSelfIssued]) return err('DEPTH_ZERO_SELF_SIGNED_CERT', 'self-signed certificate');
        if (last[kSelfIssued]) return err('SELF_SIGNED_CERT_IN_CHAIN', 'self-signed certificate in certificate chain');
        if (peer.length === 1) return err('UNABLE_TO_VERIFY_LEAF_SIGNATURE', 'unable to verify the first certificate');
        return err('UNABLE_TO_GET_ISSUER_CERT_LOCALLY', 'unable to get local issuer certificate');
      }
      const now = Date.now();
      for (const c of peer) {
        if (c.validToDate.getTime() < now) return err('CERT_HAS_EXPIRED', 'certificate has expired');
        if (c.validFromDate.getTime() > now) return err('CERT_NOT_YET_VALID', 'certificate is not yet valid');
      }
      const e = err('CERT_REJECTED', 'certificate rejected');
      e.reason = info.verifyMessage;
      return e;
    }

    // ---- SecureContext: what a session is made with ----

    // NODE_EXTRA_CA_CERTS: a PEM file of certificates trusted besides the system's roots, wherever no `ca` replaces
    // them (Node reads it as it starts; read here when the first context is made).
    let extraCerts;
    function extraCACerts() {
      if (extraCerts !== undefined) return extraCerts;
      extraCerts = null;
      const file = process.env.NODE_EXTRA_CA_CERTS;
      if (file) {
        try {
          const ders = certificatesOf(builtin('fs').readFileSync(file), 'NODE_EXTRA_CA_CERTS');
          if (ders.length) extraCerts = ders;
        } catch (e) {
          process.emitWarning(`Ignoring extra certs from \`${file}\`, load failed: ${e.message}`);
        }
      }
      return extraCerts;
    }

    const VERSIONS = { TLSv1: 4, 'TLSv1.1': 7, 'TLSv1.2': 8, 'TLSv1.3': 10 };
    const VERSION_NAMES = { 4: 'TLSv1', 7: 'TLSv1.1', 8: 'TLSv1.2', 10: 'TLSv1.3' };
    class SecureContext {
      constructor(options = {}) {
        const self = this;
        this.ca = null;
        this.caOnly = true;
        this.chain = [];
        this.key = null;
        this.minVersion = options.minVersion || tls.DEFAULT_MIN_VERSION;
        this.maxVersion = options.maxVersion || tls.DEFAULT_MAX_VERSION;
        if (options.secureProtocol) {
          const m = /^TLSv1(?:_(\d))?_method$/.exec(options.secureProtocol);
          if (m) this.minVersion = this.maxVersion = m[1] ? `TLSv1.${m[1]}` : 'TLSv1';
        }
        for (const v of [this.minVersion, this.maxVersion]) {
          if (VERSIONS[v] === undefined) throw nodeError(TypeError, 'ERR_TLS_INVALID_PROTOCOL_VERSION', `${v} is not a valid TLS protocol version`);
        }
        if (options.pfx) throw nodeError(Error, 'ERR_LILYFRAME_UNSUPPORTED', "pfx (PKCS#12) is not supported by LilyFrame's node runtime: give key and cert");
        if (options.ca) this.ca = certificatesOf(options.ca, 'options.ca');
        else if (extraCACerts()) { this.ca = extraCACerts().slice(); this.caOnly = false; }
        if (options.cert) this.chain = certificatesOf(options.cert, 'options.cert');
        if (options.key) {
          const keys = Array.isArray(options.key) ? options.key : [options.key];
          this.key = privateKey(keys[0] && keys[0].pem !== undefined ? keys[0].pem : keys[0]);
        }
        // What the engine will make of them, now: createSecureContext throws, as Node's does, not a later handshake.
        if (this.key && this.chain.length) {
          const leaf = parseCertificate(this.chain[0]);
          const pub = this.key.kind === 'rsa' ? leaf.modulus : leaf.pubkey && Buffer.from(leaf.pubkey).toString('hex').toUpperCase();
          if (pub !== this.key.pub) throw nodeError(Error, 'ERR_OSSL_X509_KEY_VALUES_MISMATCH', 'error:05800074:x509 certificate routines::key values mismatch');
          let id = 0;
          try {
            id = lf.tlsCreate(true, '', [], 0, 0, this.chain, this.key.kind, this.key.bytes, null, true, false);
          } catch (e) {
            throw /does not go with/.test(e.message)
              ? nodeError(Error, 'ERR_OSSL_X509_KEY_VALUES_MISMATCH', 'error:05800074:x509 certificate routines::key values mismatch')
              : nodeError(Error, 'ERR_LILYFRAME_UNSUPPORTED', e.message);
          } finally {
            if (id) lf.tlsFree(id);
          }
        }
        // Node's native context, for the modules that reach into it (VS Code's proxy agent adds the system's roots).
        this.context = {
          addCACert(cert) {
            const ders = certificatesOf(cert, 'cert');
            if (self.ca === null) { self.ca = []; self.caOnly = false; }
            self.ca.push(...ders);
          },
          addRootCerts() {},
          setCert(cert) { self.chain = certificatesOf(cert, 'cert'); },
          setKey(key) { self.key = privateKey(key); },
          setCiphers() {},
          setCipherSuites() {},
          setECDHCurve() {},
          setOptions() {},
          setSessionIdContext() {},
          setTicketKeys() {},
          getTicketKeys() { return Buffer.alloc(48); },
          addCRL() {},
          close() {},
        };
      }
    }
    const createSecureContext = (options) => new SecureContext(options || {});

    function alpnList(protocols) {
      if (protocols === undefined || protocols === null) return [];
      if (Array.isArray(protocols)) return protocols.map((p) => (typeof p === 'string' ? p : Buffer.from(p).toString('latin1')));
      if (protocols instanceof Uint8Array) {
        // The wire format: lengths and names.
        const out = [];
        const b = Buffer.from(protocols);
        for (let i = 0; i < b.length;) { const n = b[i]; out.push(b.toString('latin1', i + 1, i + 1 + n)); i += 1 + n; }
        return out;
      }
      throw invalidArgType('options.ALPNProtocols', 'an Array or an instance of Buffer, TypedArray, or DataView', protocols);
    }
    function convertALPNProtocols(protocols, out) {
      const list = alpnList(protocols);
      const parts = [];
      for (const p of list) {
        const b = Buffer.from(p);
        if (b.length > 255) throw nodeError(RangeError, 'ERR_OUT_OF_RANGE', `The byte length of the protocol at index ${parts.length} exceeds the maximum length. It must be <= 255. Received ${b.length}`);
        parts.push(Buffer.from([b.length]), b);
      }
      out.ALPNProtocols = Buffer.concat(parts);
    }

    const CIPHERS = {
      0x1301: ['TLS_AES_128_GCM_SHA256', 'TLS_AES_128_GCM_SHA256'], 0x1302: ['TLS_AES_256_GCM_SHA384', 'TLS_AES_256_GCM_SHA384'],
      0x1303: ['TLS_CHACHA20_POLY1305_SHA256', 'TLS_CHACHA20_POLY1305_SHA256'],
      0xc02b: ['ECDHE-ECDSA-AES128-GCM-SHA256', 'TLS_ECDHE_ECDSA_WITH_AES_128_GCM_SHA256'], 0xc02c: ['ECDHE-ECDSA-AES256-GCM-SHA384', 'TLS_ECDHE_ECDSA_WITH_AES_256_GCM_SHA384'],
      0xc02f: ['ECDHE-RSA-AES128-GCM-SHA256', 'TLS_ECDHE_RSA_WITH_AES_128_GCM_SHA256'], 0xc030: ['ECDHE-RSA-AES256-GCM-SHA384', 'TLS_ECDHE_RSA_WITH_AES_256_GCM_SHA384'],
      0xcca8: ['ECDHE-RSA-CHACHA20-POLY1305', 'TLS_ECDHE_RSA_WITH_CHACHA20_POLY1305_SHA256'], 0xcca9: ['ECDHE-ECDSA-CHACHA20-POLY1305', 'TLS_ECDHE_ECDSA_WITH_CHACHA20_POLY1305_SHA256'],
      0xc023: ['ECDHE-ECDSA-AES128-SHA256', 'TLS_ECDHE_ECDSA_WITH_AES_128_CBC_SHA256'], 0xc024: ['ECDHE-ECDSA-AES256-SHA384', 'TLS_ECDHE_ECDSA_WITH_AES_256_CBC_SHA384'],
      0xc027: ['ECDHE-RSA-AES128-SHA256', 'TLS_ECDHE_RSA_WITH_AES_128_CBC_SHA256'], 0xc028: ['ECDHE-RSA-AES256-SHA384', 'TLS_ECDHE_RSA_WITH_AES_256_CBC_SHA384'],
      0xc009: ['ECDHE-ECDSA-AES128-SHA', 'TLS_ECDHE_ECDSA_WITH_AES_128_CBC_SHA'], 0xc00a: ['ECDHE-ECDSA-AES256-SHA', 'TLS_ECDHE_ECDSA_WITH_AES_256_CBC_SHA'],
      0xc013: ['ECDHE-RSA-AES128-SHA', 'TLS_ECDHE_RSA_WITH_AES_128_CBC_SHA'], 0xc014: ['ECDHE-RSA-AES256-SHA', 'TLS_ECDHE_RSA_WITH_AES_256_CBC_SHA'],
      0x009c: ['AES128-GCM-SHA256', 'TLS_RSA_WITH_AES_128_GCM_SHA256'], 0x009d: ['AES256-GCM-SHA384', 'TLS_RSA_WITH_AES_256_GCM_SHA384'],
      0x003c: ['AES128-SHA256', 'TLS_RSA_WITH_AES_128_CBC_SHA256'], 0x003d: ['AES256-SHA256', 'TLS_RSA_WITH_AES_256_CBC_SHA256'],
      0x002f: ['AES128-SHA', 'TLS_RSA_WITH_AES_128_CBC_SHA'], 0x0035: ['AES256-SHA', 'TLS_RSA_WITH_AES_256_CBC_SHA'],
    };

    // ---- TLSSocket ----

    const kConnectOptions = Symbol('connect-options');
    const kEngineError = Symbol('engine-error');
    const kTransport = Symbol('transport');
    const disconnected = () => {
      const e = connReset('Client network socket disconnected before secure TLS connection was established');
      return e;
    };
    const connReset = (message) => { const e = new Error(message); e.code = 'ECONNRESET'; return e; };
    function tlsFailure(native) {
      const e = new Error(native && native.message ? native.message : 'TLS handshake failed');
      e.code = 'EPROTO';
      if (native && native.osstatus !== undefined) e.osstatus = native.osstatus;
      e.library = 'SecureTransport';
      e[kEngineError] = true;
      return e;
    }

    class TLSSocket extends net.Socket {
      constructor(socket, opts) {
        const tlsOptions = { ...opts };
        const allowHalfOpen = socket && typeof socket.allowHalfOpen === 'boolean' && !(socket instanceof net.Socket) ? socket.allowHalfOpen : !!tlsOptions.allowHalfOpen;
        super({ allowHalfOpen, highWaterMark: tlsOptions.highWaterMark });
        this._tlsOptions = tlsOptions;
        this._secureEstablished = false;
        this._securePending = false;
        this._newSessionPending = false;
        this._controlReleased = false;
        this.secureConnecting = true;
        this._SNICallback = null;
        this.servername = null;
        this.alpnProtocol = null;
        this.authorized = false;
        this.authorizationError = null;
        this.encrypted = true;
        this._tlsId = 0;
        this._pendingWrites = [];
        this._pendingFinal = null;
        this._peerEnded = false;
        this._head = Buffer.alloc(0);
        this._info = null;
        this.ssl = null;
        this._isServer = !!tlsOptions.isServer;
        this._requestCert = !!tlsOptions.requestCert;
        this._rejectUnauthorized = tlsOptions.rejectUnauthorized !== false;
        // The transport: the given one, or a socket of ours that connect() connects (allowHalfOpen: its end is ours).
        const transport = socket || new net.Socket({ allowHalfOpen: true });
        this[kTransport] = transport;
        this._parent = transport;
        if (transport instanceof net.Socket) this.connecting = transport.connecting || (transport._id === 0 && !socket);
        this._wrapTransport(transport);
        const ctx = (tlsOptions.secureContext || createSecureContext(tlsOptions));
        this._ctx = ctx;
        // A server's session now; a client's when it says hello (_start), with the name setServername gave.
        if (this._isServer) {
          const e = this._createSession();
          if (e) process.nextTick(() => this.destroy(e));
        }
        if (this._isServer && tlsOptions.handshakeTimeout > 0) {
          this._handshakeTimer = setTimeout(() => {
            this._handshakeTimer = null;
            this._emitTLSError(nodeError(Error, 'ERR_TLS_HANDSHAKE_TIMEOUT', 'TLS handshake timeout'));
          }, tlsOptions.handshakeTimeout);
          this._handshakeTimer.unref();
        }
        // A server side reads at once; a client once it has said hello (_start).
        if (this._isServer && transport.readable) process.nextTick(() => { if (!this.destroyed) this._flowTransport(); });
      }
      _wrapTransport(t) {
        this._onTData = (d) => this._feed(d);
        this._onTEnd = () => this._feed(null);
        this._onTError = (e) => {
          if (!this._secureEstablished) this._emitTLSError(e);
          else this.destroy(e);
        };
        this._onTClose = () => {
          if (!this.destroyed) {
            if (!this._secureEstablished) this._emitTLSError(this._isServer ? connReset('socket hang up') : disconnected());
            else this.destroy();
          }
        };
        this._onTConnect = () => {
          this.connecting = false;
          this.emit('connect');
          this._start();
        };
        this._onTDrain = () => this.emit('drain');
        this._onTTimeout = () => {};
        t.on('error', this._onTError);
        t.on('close', this._onTClose);
        t.on('end', this._onTEnd);
      }
      _flowTransport() {
        const t = this[kTransport];
        if (this._flowing) return;
        this._flowing = true;
        t.on('data', this._onTData);
        if (typeof t.resume === 'function') t.resume();
      }
      _createSession() {
        const ctx = this._ctx;
        try {
          this._tlsId = lf.tlsCreate(
            this._isServer, this._servername || '', alpnList(this._tlsOptions.ALPNProtocols), VERSIONS[ctx.minVersion], VERSIONS[ctx.maxVersion],
            ctx.chain, ctx.key ? ctx.key.kind : '', ctx.key ? ctx.key.bytes : null, ctx.ca, ctx.caOnly, this._isServer && this._requestCert,
          );
          return null;
        } catch (e) {
          return nodeError(Error, 'ERR_LILYFRAME_UNSUPPORTED', e.message);
        }
      }
      // The client's hello, once its transport is there.
      _start() {
        if (this.destroyed || this._started) return;
        this._started = true;
        if (!this._isServer) {
          const e = this._createSession();
          if (e) { this.destroy(e); return; }
        }
        this._flowTransport();
        if (!this._isServer) this._handle_fed(lf.tlsFeed(this._tlsId, Buffer.alloc(0)));
      }
      _feed(d) {
        if (this.destroyed || this._tlsId === 0) return;
        if (d === null) {
          // Before the handshake ended: a server's 'socket hang up' (tlsClientError); a client's end, which
          // tls.connect's 'end' listener (onConnectEnd) makes an error, as Node's.
          if (!this._secureEstablished) {
            if (this._isServer) this._emitTLSError(connReset('socket hang up'));
            else if (!this._peerEnded) {
              this._peerEnded = true;
              this.push(null);
              this.read(0);
            }
            return;
          }
          this._handle_fed(lf.tlsFeed(this._tlsId, null));
          if (!this._peerEnded) { this._peerEnded = true; this.push(null); }
          return;
        }
        if (this._head !== null) {
          const e = this._checkFirstRecord(d);
          if (e) { this._emitTLSError(e); return; }
        }
        this._handle_fed(lf.tlsFeed(this._tlsId, d));
      }
      // The first record's header, as OpenSSL's tls_validate_record_header has it: SecureTransport reads "GET " as one
      // 8 KB long, and waits for it.
      _checkFirstRecord(d) {
        this._head = Buffer.concat([this._head, d.subarray(0, 5 - this._head.length)]);
        if (this._head.length < 5) return null;
        const h = this._head;
        this._head = null;
        if (h[1] === 3 && h[0] >= 0x14 && h[0] <= 0x17) return null;
        const text = h.toString('latin1');
        let code = 'ERR_SSL_WRONG_VERSION_NUMBER', reason = 'wrong version number', n = '0A00010B';
        if (this._isServer && /^(GET |POST |HEAD |PUT )/.test(text)) { code = 'ERR_SSL_HTTP_REQUEST'; reason = 'http request'; n = '0A00009C'; }
        else if (this._isServer && text.startsWith('CONNE')) { code = 'ERR_SSL_HTTPS_PROXY_REQUEST'; reason = 'https proxy request'; n = '0A00009B'; }
        const e = new Error(`error:${n}:SSL routines:tls_validate_record_header:${reason}`);
        e[kEngineError] = true;
        e.library = 'SSL routines';
        e.reason = reason;
        e.code = code;
        return e;
      }
      _transportWrite(bytes, cb) {
        const t = this[kTransport];
        if (!bytes || bytes.length === 0) { if (cb) process.nextTick(cb); return true; }
        if (t.destroyed || t.writableEnded) { if (cb) process.nextTick(cb, uvError(info.errno.EPIPE, 'write')); return false; }
        return t.write(bytes, cb);
      }
      _handle_fed([state, out, plain, error]) {
        if (out) this._transportWrite(out);
        if (state === -1) {
          const e = tlsFailure(error);
          if (!this._secureEstablished) this._emitTLSError(e);
          else this.destroy(e);
          return;
        }
        if (state === 1) this._onHandshakeDone();
        if (this.destroyed) return;
        if (plain) {
          this.bytesRead += plain.length;
          this._touch();
          if (!this.push(Buffer.from(plain.buffer, plain.byteOffset, plain.byteLength))) {
            const t = this[kTransport];
            if (typeof t.pause === 'function') t.pause();
          }
        }
        if (state === 3 && !this._peerEnded) {
          this._peerEnded = true;
          this.push(null);
          this.read(0);
        }
      }
      _onHandshakeDone() {
        this._secureEstablished = true;
        if (this._handshakeTimer) { clearTimeout(this._handshakeTimer); this._handshakeTimer = null; }
        const i = lf.tlsInfo(this._tlsId);
        this._info = i;
        this.alpnProtocol = i.alpn || false;
        if (this._isServer) this.servername = i.servername || false;
        this.emit('secure');
        if (this.destroyed) return;
        // What was written before: sent now.
        const pending = this._pendingWrites.splice(0);
        for (const [chunk, cb] of pending) this._write(chunk, null, cb);
        if (this._pendingFinal) { const cb = this._pendingFinal; this._pendingFinal = null; this._final(cb); }
      }
      _emitTLSError(err) {
        if (this.destroyed) return;
        if (this._isServer) {
          const server = this._tlsOptions.server;
          if (!this._controlReleased && server && !this._tlsErrorEmitted) {
            this._tlsErrorEmitted = true;
            server.emit('tlsClientError', err, this);
          }
          this.destroy();
        } else if (err[kEngineError] && this._pendingWrites.length) {
          // A write waiting for the handshake gets the engine's error as Node's TLSWrap gives it to its write
          // request: libuv's EPROTO, of a write (an https request's head always waits so).
          const w = new Error(`write EPROTO ${err.message}`);
          w.errno = -info.errno.EPROTO;
          w.code = 'EPROTO';
          w.syscall = 'write';
          this.destroy(w);
        } else {
          this.destroy(err);
        }
      }
      _verifyError() {
        if (!this._info) return null;
        // A client that gave no certificate, to a server that asked for one: what OpenSSL says of it.
        if (this._info.peer.length === 0) return verifyError(this._info, this._ctx);
        if (this._info.verifyCode === null) return null;
        return verifyError(this._info, this._ctx);
      }
      _releaseControl() {
        if (this._controlReleased) return false;
        this._controlReleased = true;
        return true;
      }

      // ---- the stream: plaintext in and out ----

      _write(chunk, encoding, cb) {
        if (!this._secureEstablished) {
          this._pendingWrites.push([chunk, cb]);
          return;
        }
        let out;
        try {
          out = lf.tlsWrite(this._tlsId, chunk);
        } catch (e) {
          cb(tlsFailure(e));
          return;
        }
        this._bytesWritten += chunk.length;
        this._touch();
        this._transportWrite(out, (e) => cb(e || undefined));
      }
      _writev(chunks, cb) {
        if (chunks.length === 1) return this._write(chunks[0].chunk, chunks[0].encoding, cb);
        this._write(Buffer.concat(chunks.map((c) => (typeof c.chunk === 'string' ? Buffer.from(c.chunk, c.encoding) : c.chunk))), 'buffer', cb);
      }
      // end(): close_notify, then the transport's end.
      _final(cb) {
        if (!this._secureEstablished) {
          if (this.connecting || this[kTransport].connecting || !this.destroyed) { this._pendingFinal = cb; return; }
          cb();
          return;
        }
        const t = this[kTransport];
        const notify = this._tlsId ? lf.tlsClose(this._tlsId) : null;
        if (!t.destroyed && !t.writableEnded) t.end(notify && notify.length ? notify : undefined);
        cb();
      }
      _read() {
        const t = this[kTransport];
        if (this._flowing && t.isPaused && t.isPaused() && typeof t.resume === 'function') t.resume();
      }
      _destroy(err, cb) {
        if (this._handshakeTimer) { clearTimeout(this._handshakeTimer); this._handshakeTimer = null; }
        if (this._idle !== null) { this._idle.close(); this._idle = null; }
        if (this._tlsId) { lf.tlsFree(this._tlsId); this._tlsId = 0; }
        const t = this[kTransport];
        t.removeListener('data', this._onTData);
        t.removeListener('end', this._onTEnd);
        t.removeListener('close', this._onTClose);
        t.removeListener('connect', this._onTConnect);
        // An error after this one, from the transport, has nobody to go to.
        t.removeListener('error', this._onTError);
        t.on('error', () => {});
        if (!t.destroyed) t.destroy();
        // The destroy's error first, as net.Socket's: a waiting write failed before it would be the one emitted.
        cb(err);
        for (const [, w] of this._pendingWrites.splice(0)) w(err || uvError(info.errno.EPIPE, 'write'));
        if (this._pendingFinal) { const f = this._pendingFinal; this._pendingFinal = null; f(err); }
        process.nextTick(() => this.emit('close', !!err || this._hadError));
      }

      // ---- the transport's side ----

      connect(...args) {
        const t = this[kTransport];
        let cb;
        if (typeof args[args.length - 1] === 'function') cb = args.pop();
        if (cb) this.once('connect', cb);
        this.connecting = true;
        t.once('connect', this._onTConnect);
        t.connect(...args);
        return this;
      }
      get _handle() { return this._tlsId ? { __proto__: null, lfTLS: this._tlsId } : null; }
      get remoteAddress() { return this[kTransport].remoteAddress; }
      get remotePort() { return this[kTransport].remotePort; }
      get remoteFamily() { return this[kTransport].remoteFamily; }
      get localAddress() { return this[kTransport].localAddress; }
      get localPort() { return this[kTransport].localPort; }
      get localFamily() { return this[kTransport].localFamily; }
      address() { const t = this[kTransport]; return typeof t.address === 'function' ? t.address() : {}; }
      setNoDelay(on) { const t = this[kTransport]; if (typeof t.setNoDelay === 'function') t.setNoDelay(on); return this; }
      setKeepAlive(on, delay) { const t = this[kTransport]; if (typeof t.setKeepAlive === 'function') t.setKeepAlive(on, delay); return this; }
      ref() { const t = this[kTransport]; if (typeof t.ref === 'function') t.ref(); return this; }
      unref() { const t = this[kTransport]; if (typeof t.unref === 'function') t.unref(); return this; }
      get pending() { return this.connecting; }

      // ---- what the handshake settled ----

      // A destroyed socket's: null, as Node's (its handle is gone).
      getPeerCertificate(detailed) {
        if (!this._tlsId) return null;
        if (!this._info || this._info.peer.length === 0) return {};
        const chain = this._info.peer.map((d) => parseCertificate(d));
        if (!detailed) {
          const c = chain[0];
          return c;
        }
        for (let i = 0; i < chain.length; i++) {
          const next = chain[i + 1];
          chain[i].issuerCertificate = next || (chain[i][kSelfIssued] ? chain[i] : undefined);
        }
        if (chain[chain.length - 1].issuerCertificate === undefined) delete chain[chain.length - 1].issuerCertificate;
        return chain[0];
      }
      getCertificate() {
        if (!this._tlsId) return null;
        if (!this._ctx || this._ctx.chain.length === 0) return {};
        return parseCertificate(this._ctx.chain[0]);
      }
      getPeerX509Certificate() {
        const X509 = crypto.X509Certificate;
        if (!X509 || !this._info || this._info.peer.length === 0) return undefined;
        return new X509(Buffer.from(this._info.peer[0]));
      }
      getX509Certificate() {
        const X509 = crypto.X509Certificate;
        if (!X509 || !this._ctx || this._ctx.chain.length === 0) return undefined;
        return new X509(Buffer.from(this._ctx.chain[0]));
      }
      getCipher() {
        if (!this._tlsId || !this._info) return null;
        const c = CIPHERS[this._info.cipher];
        const version = this.getProtocol();
        if (!c) return { name: `0x${this._info.cipher.toString(16).padStart(4, '0').toUpperCase()}`, standardName: 'unknown', version };
        return { name: c[0], standardName: c[1], version };
      }
      getProtocol() {
        if (!this._tlsId || !this._info) return null;
        return VERSION_NAMES[this._info.protocol] || 'unknown';
      }
      getSession() { return undefined; }
      getTLSTicket() { return undefined; }
      isSessionReused() { return false; }
      getFinished() { return undefined; }
      getPeerFinished() { return undefined; }
      getEphemeralKeyInfo() { return this._isServer ? null : {}; }
      getSharedSigalgs() { return []; }
      exportKeyingMaterial() { throw nodeError(Error, 'ERR_LILYFRAME_UNSUPPORTED', "exportKeyingMaterial is not supported by LilyFrame's node runtime"); }
      setServername(name) {
        if (typeof name !== 'string') throw invalidArgType('name', 'of type string', name);
        if (this._isServer) throw nodeError(Error, 'ERR_TLS_SNI_FROM_SERVER', 'Cannot issue SNI from a TLS server-side socket');
        this._servername = name;
      }
      setSession() {}
      setMaxSendFragment() { return true; }
      renegotiate(options, cb) {
        if (cb) process.nextTick(cb, nodeError(Error, 'ERR_TLS_RENEGOTIATION_DISABLED', 'TLS session renegotiation disabled for this socket'));
        return false;
      }
      disableRenegotiation() {}
      enableTrace() {}
      setKeyCert(context) {
        if (context instanceof SecureContext) this._ctx = context;
      }
    }

    // ---- The client ----

    function onConnectSecure() {
      const options = this[kConnectOptions];
      let error = this._verifyError();
      if (!error) {
        const hostname = options.servername || options.host || (options.socket && options.socket._host) || 'localhost';
        const cert = this.getPeerCertificate(true);
        error = options.checkServerIdentity(hostname, cert);
      }
      if (error) {
        this.authorized = false;
        this.authorizationError = error.code || error.message;
        if (options.rejectUnauthorized) {
          this.destroy(error);
          return;
        }
      } else {
        this.authorized = true;
      }
      this.secureConnecting = false;
      this.emit('secureConnect');
      this.removeListener('end', onConnectEnd);
    }
    function onConnectEnd() {
      if (!this._secureEstablished) {
        const error = disconnected();
        error.path = this[kConnectOptions].path;
        error.host = this[kConnectOptions].host;
        error.port = this[kConnectOptions].port;
        error.localAddress = this[kConnectOptions].localAddress;
        this.destroy(error);
      }
    }
    function normalizeConnectArgs(args) {
      let options = {};
      let cb;
      if (typeof args[args.length - 1] === 'function') cb = args[args.length - 1], args = args.slice(0, -1);
      const [a, b, c] = args;
      if (a !== null && typeof a === 'object') options = { ...a };
      else if (typeof a === 'string' && !/^\d+$/.test(a)) { options.path = a; if (b && typeof b === 'object') options = { ...b, path: a }; }
      else {
        options.port = a;
        if (typeof b === 'string') { options.host = b; if (c && typeof c === 'object') options = { ...c, port: a, host: b }; }
        else if (b && typeof b === 'object') options = { ...b, port: a };
      }
      return [options, cb];
    }
    function connect(...args) {
      let [options, cb] = normalizeConnectArgs(args);
      const allowUnauthorized = process.env.NODE_TLS_REJECT_UNAUTHORIZED === '0';
      options = {
        rejectUnauthorized: !allowUnauthorized,
        ciphers: tls.DEFAULT_CIPHERS,
        checkServerIdentity,
        minDHSize: 1024,
        ...options,
      };
      if (!options.keepAlive) options.singleUse = true;
      if (typeof options.checkServerIdentity !== 'function') throw invalidArgType('options.checkServerIdentity', 'of type function', options.checkServerIdentity);
      const context = options.secureContext || createSecureContext(options);
      const tlssock = new TLSSocket(options.socket, {
        allowHalfOpen: options.allowHalfOpen,
        pipe: !!options.path,
        secureContext: context,
        isServer: false,
        requestCert: true,
        rejectUnauthorized: options.rejectUnauthorized !== false,
        session: options.session,
        ALPNProtocols: options.ALPNProtocols,
        highWaterMark: options.highWaterMark,
        signal: options.signal,
      });
      tlssock[kConnectOptions] = options;
      if (cb) tlssock.once('secureConnect', cb);
      // SNI: the name given (the https Agent gives the host's), as Node sends it; none for an IP.
      if (options.servername) tlssock.setServername(options.servername);
      if (!options.socket) {
        if (options.timeout) tlssock.setTimeout(options.timeout);
        const o = { ...options };
        delete o.socket;
        tlssock.connect(o);
      }
      tlssock._releaseControl();
      if (options.socket) {
        const s = options.socket;
        if (s.connecting) {
          tlssock.connecting = true;
          s.once('connect', tlssock._onTConnect);
        } else {
          process.nextTick(() => tlssock._start());
        }
      }
      tlssock.on('secure', onConnectSecure);
      tlssock.prependListener('end', onConnectEnd);
      if (options.signal) {
        const onAbort = () => tlssock.destroy(Object.assign(new Error('The operation was aborted', { cause: options.signal.reason }), { name: 'AbortError', code: 'ABORT_ERR' }));
        if (options.signal.aborted) process.nextTick(onAbort);
        else options.signal.addEventListener('abort', onAbort, { once: true });
      }
      return tlssock;
    }

    // ---- The server ----

    function onServerSocketSecure() {
      if (this._requestCert) {
        const error = this._verifyError();
        if (error) {
          this.authorizationError = error.code;
          if (this._rejectUnauthorized) {
            this.destroy();
            return;
          }
        } else {
          this.authorized = true;
        }
      }
      if (!this.destroyed && this._releaseControl()) {
        this.secureConnecting = false;
        this._tlsOptions.server.emit('secureConnection', this);
      }
    }
    function tlsConnectionListener(rawSocket) {
      const socket = new TLSSocket(rawSocket, {
        secureContext: this._sharedCreds,
        isServer: true,
        server: this,
        requestCert: this.requestCert,
        rejectUnauthorized: this.rejectUnauthorized,
        handshakeTimeout: this[kHandshakeTimeout],
        ALPNProtocols: this.ALPNProtocols,
        allowHalfOpen: this.allowHalfOpen,
        highWaterMark: this.highWaterMark,
      });
      socket.on('secure', onServerSocketSecure);
    }
    const kHandshakeTimeout = Symbol('handshake-timeout');
    class Server extends net.Server {
      constructor(options, listener) {
        if (typeof options === 'function') { listener = options; options = {}; }
        else if (options == null || typeof options !== 'object') options = {};
        // The transports' ends are the TLSSockets' (allowHalfOpen: theirs is the server's option).
        super({ ...options, allowHalfOpen: true });
        this.allowHalfOpen = !!options.allowHalfOpen;
        this._contexts = [];
        this.requestCert = options.requestCert === true;
        this.rejectUnauthorized = options.rejectUnauthorized !== false;
        this.ALPNProtocols = options.ALPNProtocols ? alpnList(options.ALPNProtocols) : undefined;
        this.highWaterMark = options.highWaterMark;
        this[kHandshakeTimeout] = options.handshakeTimeout || 120 * 1000;
        if (options.SNICallback) this._SNICallback = options.SNICallback;
        this.setSecureContext(options);
        this.on('connection', tlsConnectionListener);
        if (listener) this.on('secureConnection', listener);
      }
      setSecureContext(options) {
        this._sharedCreds = options.secureContext || createSecureContext(options);
        this.key = options.key;
        this.cert = options.cert;
        this.ca = options.ca;
      }
      addContext(servername, context) {
        this._contexts.push([servername, context instanceof SecureContext ? context : createSecureContext(context)]);
      }
      setTicketKeys() {}
      getTicketKeys() { return Buffer.alloc(48); }
    }

    const roots = () => systemRootDers().map((d) => toPem(d));
    let rootCertificates = null;
    const DEFAULT_CIPHERS = 'TLS_AES_256_GCM_SHA384:TLS_CHACHA20_POLY1305_SHA256:TLS_AES_128_GCM_SHA256:ECDHE-RSA-AES128-GCM-SHA256:ECDHE-ECDSA-AES128-GCM-SHA256:ECDHE-RSA-AES256-GCM-SHA384:ECDHE-ECDSA-AES256-GCM-SHA384:DHE-RSA-AES128-GCM-SHA256:ECDHE-RSA-AES128-SHA256:DHE-RSA-AES128-SHA256:ECDHE-RSA-AES256-SHA384:DHE-RSA-AES256-SHA384:ECDHE-RSA-AES256-SHA256:DHE-RSA-AES256-SHA256:HIGH:!aNULL:!eNULL:!EXPORT:!DES:!RC4:!MD5:!PSK:!SRP:!CAMELLIA';
    const tls = {
      CLIENT_RENEG_LIMIT: 3,
      CLIENT_RENEG_WINDOW: 600,
      DEFAULT_CIPHERS,
      DEFAULT_ECDH_CURVE: 'auto',
      DEFAULT_MIN_VERSION: 'TLSv1.2',
      DEFAULT_MAX_VERSION: 'TLSv1.3',
      getCiphers: () => [...new Set(Object.values(CIPHERS).map((c) => c[0].toLowerCase()))].sort((a, b) => (a < b ? -1 : a > b ? 1 : 0)),
      get rootCertificates() { return (rootCertificates ??= Object.freeze(roots())); },
      getCACertificates: (type = 'default') => {
        if (!['default', 'system', 'bundled', 'extra'].includes(type)) throw nodeError(TypeError, 'ERR_INVALID_ARG_VALUE', `The argument 'type' must be one of: 'default', 'system', 'bundled', 'extra'. Received '${type}'`);
        if (type === 'extra') {
          const file = process.env.NODE_EXTRA_CA_CERTS;
          if (!file) return [];
          try { return certificatesOf(builtin('fs').readFileSync(file, 'latin1'), 'file').map((d) => toPem(d)); } catch { return []; }
        }
        return roots();
      },
      setDefaultCACertificates: () => {},
      convertALPNProtocols,
      checkServerIdentity,
      createSecureContext,
      SecureContext,
      TLSSocket,
      Server,
      createServer: (options, listener) => new Server(options, listener),
      connect,
      createSecurePair: () => { throw notSupported('tls.createSecurePair'); },
    };
    tlsShared = { tls, parseCertificate };
    return tlsShared;
  }
  defineBuiltin('tls', () => tlsInternals().tls);
  defineBuiltin('_tls_common', () => ({ SecureContext: tlsInternals().tls.SecureContext, createSecureContext: tlsInternals().tls.createSecureContext }));
  defineBuiltin('_tls_wrap', () => ({ TLSSocket: tlsInternals().tls.TLSSocket, Server: tlsInternals().tls.Server, connect: tlsInternals().tls.connect }));
