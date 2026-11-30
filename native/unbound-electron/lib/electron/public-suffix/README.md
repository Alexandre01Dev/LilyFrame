# The public suffix list

`public_suffix_list.dat` is the Public Suffix List, vendored unchanged with its header:

- source: https://publicsuffix.org/list/public_suffix_list.dat
- version: `2026-11-30_18-44-25_UTC`
- commit: `38e0f384d199f2c98b7417f699adfbe1df144e49` (https://github.com/publicsuffix/list)
- size: 346,322 bytes, UTF-8
- sha256: `41cbf56c1dbc23603f798cb92bb9f778f7e3bdf87944458c21e36f82e7d154e5`
- licence: Mozilla Public License 2.0 (https://mozilla.org/MPL/2.0/), as its header says. It is distributed here
  unmodified, in source form.

`../public-suffix.cjs` reads it as Chromium reads the copy built into it
(`net/base/registry_controlled_domains/registry_controlled_domain.cc`, from the rules `net/tools/tld_cleanup` keeps).
It gives a host's registrable domain (its "domain and registry") and `sameDomainOrHost`, the private section included
(`INCLUDE_PRIVATE_REGISTRIES`). `network.cjs` uses it for `Sec-Fetch-Site`, as `services/network/sec_header_helpers.cc`
does, and `cookies.cjs` for a cookie's `Domain`, as `net/cookies/cookie_util.cc`'s `GetCookieDomainWithString` does.

To update it, replace the file with a newer copy from the address above, and change the version, commit, size and
sha256 here. Nothing else depends on its contents.
