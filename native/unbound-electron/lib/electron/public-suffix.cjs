'use strict';
// A host's registrable domain, read from the public suffix list (public-suffix/public_suffix_list.dat: its README
// gives the source, version and licence) as Chromium reads the copy built into it:
// - the rules: net/tools/tld_cleanup (tld_cleanup_util.cc). A line's rule ends at its first space; `//` lines are
//   comments. `!` marks an exception and `*.` a wildcard. The domain is canonicalised as a URL's host is (lower case,
//   punycode), and the private section is marked by its BEGIN and END PRIVATE DOMAINS lines;
// - the lookup: net/base/registry_controlled_domains/registry_controlled_domain.cc. The longest rule that is a suffix
//   of the host, at a label's start, decides:
//   - an exception's registry is the rule without its first label;
//   - a wildcard's is the rule and one more label;
//   - any other rule's is the rule itself;
//   - a host that is itself a registry (that whole rule, or a wildcard's base) has none;
//   - with no rule, the last label is the registry (INCLUDE_UNKNOWN_REGISTRIES), and a host of one label has none;
//   - an IP address has none.
//   A host's "domain and registry" is its registry and the one label before it. SameDomainOrHost: two hosts are the
//   same host, or have the same non-empty domain and registry.
// Every rule is used, the private section's too: the callers here are Chromium's INCLUDE_PRIVATE_REGISTRIES ones
// (sec_header_helpers.cc), so `a.github.io` and `b.github.io` are two sites, and `a.example.com` and `b.example.com`
// one.

const fs = require('node:fs');
const net = require('node:net');
const path = require('node:path');
const { domainToASCII } = require('node:url');

const LIST = path.join(__dirname, 'public-suffix', 'public_suffix_list.dat');

/** The rules by their domain (canonical, without `*.` or `!`): 1 a plain rule, 2 a wildcard, 3 an exception. */
let rules = null;
const PLAIN = 1;
const WILDCARD = 2;
const EXCEPTION = 3;

/** The list's rules, read once (tld_cleanup's NormalizeRule over each line). */
function ruleMap() {
  if (rules) return rules;
  const map = new Map();
  for (const raw of fs.readFileSync(LIST, 'utf8').split('\n')) {
    if (raw.startsWith('//') || raw.length === 0) continue;
    // (The rule is the line up to its first space or tab.)
    const end = raw.search(/[\r\n \t]/);
    let domain = end < 0 ? raw : raw.slice(0, end);
    if (!domain) continue;
    let kind = PLAIN;
    if (domain.startsWith('.')) domain = domain.slice(1);
    if (domain.endsWith('.')) domain = domain.slice(0, -1);
    if (domain.startsWith('!')) {
      kind = EXCEPTION;
      domain = domain.slice(1);
    } else if (domain.startsWith('*.')) {
      kind = WILDCARD;
      domain = domain.slice(2);
    }
    if (!domain) continue;
    // (GURL's host canonicalisation; a rule that is not a valid host is skipped, as tld_cleanup skips it.)
    const host = domainToASCII(domain);
    if (!host) continue;
    if (!map.has(host)) map.set(host, kind);
  }
  rules = map;
  return rules;
}

/** Whether `host` (a URL's hostname: IPv6 in brackets) is an IP address (url::HostIsIPAddress). */
function isIPAddress(host) {
  return net.isIP(host.replace(/^\[|\]$/g, '')) !== 0;
}

/**
 * The length of `host`'s registry (its public suffix), its trailing dot included, or 0 when it has none: it is a
 * registry itself, has one label, or is only dots. `host` is canonical (a URL's hostname).
 */
function registryLength(host) {
  let begin = 0;
  while (begin < host.length && host[begin] === '.') begin++;
  if (begin === host.length) return 0;
  const dot = host.endsWith('.') ? 1 : 0;
  const trimmed = host.slice(begin, host.length - dot);
  if (!trimmed) return 0;
  const map = ruleMap();
  // The longest suffix of `trimmed` starting at a label that is a rule.
  let at = 0;
  let kind = 0;
  for (;;) {
    const found = map.get(trimmed.slice(at));
    if (found) {
      kind = found;
      break;
    }
    const next = trimmed.indexOf('.', at);
    if (next < 0) break;
    at = next + 1;
  }
  if (!kind) {
    // No rule: the last label is the registry, unless it is the whole host.
    const last = trimmed.lastIndexOf('.');
    return last < 0 ? 0 : trimmed.length - last - 1 + dot;
  }
  if (kind === EXCEPTION) {
    // The exception's rule without its first label.
    const first = trimmed.indexOf('.', at);
    return first < 0 ? 0 : trimmed.length - first - 1 + dot;
  }
  if (kind === WILDCARD) {
    // The wildcard's base and the label before it; the base alone is a registry.
    if (at === 0) return 0;
    const before = trimmed.lastIndexOf('.', at - 2);
    if (before < 0) return 0;
    return trimmed.length - before - 1 + dot;
  }
  return at === 0 ? 0 : trimmed.length - at + dot;
}

/**
 * `host`'s domain and registry (its registrable domain: `example.co.uk` for `a.b.example.co.uk`), or '' when it has
 * none: an IP address, a registry itself, one label (GetDomainAndRegistry, INCLUDE_PRIVATE_REGISTRIES).
 */
function domainAndRegistry(host) {
  host = String(host || '');
  if (!host || isIPAddress(host)) return '';
  const length = registryLength(host);
  if (length === 0 || length > host.length - 2) return '';
  const dot = host.lastIndexOf('.', host.length - length - 2);
  return dot < 0 ? host : host.slice(dot + 1);
}

/** Whether two hosts are the same host, or have the same domain and registry (SameDomainOrHost). */
function sameDomainOrHost(host1, host2) {
  if (!host1 || !host2) return false;
  if (host1 === host2) return true;
  const domain = domainAndRegistry(host1);
  return domain !== '' && domain === domainAndRegistry(host2);
}

module.exports = { domainAndRegistry, sameDomainOrHost, registryLength };
