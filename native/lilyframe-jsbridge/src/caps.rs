//! Capabilities: what a host grants a world's scripts beyond the emulated DOM. The network (`net`: fetch,
//! XMLHttpRequest and WebSocket to other origins than the page's site); storage, crypto, the GPU and audio are the next
//! ones. Data, declared by the host once, as it creates the world; enforced by the bridge's native side, so both hosts
//! (FrogLight, the C# host) get the same rules without code of their own.
//!
//! # The trust model's capabilities (security audit of 2026-11-25)
//!
//! What the host's own operations do on the user's machine is a capability too, refused by default and checked natively
//! for each operation (`trust.rs`), whatever the DOM's JavaScript made of it; the host checks them again
//! (lilyframe-host's `grants.rs`). A host grants them only on a decision of the user's (FrogLight's `--grant`, an
//! application's manifest the user approved), never because of where the page came from:
//!
//! | Name | Operations | Without it |
//! |---|---|---|
//! | `fs` | `fs.*` (`lilyframe.fs`) | no `lilyframe.fs`; an operation throws NotAllowedError naming `fs` |
//! | `pty` | `pty.*` (`lilyframe.pty`) | no `lilyframe.pty`; the same, naming `pty` |
//! | `node` | `node.*` (`lilyframe.node`: Node programs on isolates of this process) | no `lilyframe.node`; the same, naming `node` |
//! | `clipboard-read` | `clipboard.read` by a script, during the user's gesture | the user's own paste (Ctrl+V) only |
//! | `clipboard-write` | `clipboard.write` by a script, during the user's gesture | the user's own copy (Ctrl+C) only |
//! | `trusted-bytecode` | `lfjs_load_bytecode`, `lfjs_load_bytecode_file`: the content's bytecode (a bundle's, a site's) | refused (-1): the sources run. The bridge's own sealed code cache is not this |
//! | `open-external` | `open`, a `navigate` to http, https or mailto, without the user's gesture | the user's gesture is needed |
//!
//! None of them, nor `net`, reaches a worker's scope or an iframe's realm (frameScripts) of the world: the engine says
//! which realm asks (lilyjs_calling_realm), and `lily.capabilities` answers `{}` there. `LFJS_CAPABILITIES` (the
//! environment's override) grants `net` only.
//!
//! # Declaring
//!
//! Right after `lfjs_new`, before the page loads: `lfjs_set_capabilities(js, text, length)`. 0: taken; -1: the text is
//! malformed (nothing taken); -2: too late (the host already called into the world, or a script used the bridge; they never change after).
//! `text` is JSON or a project manifest's lines (`froglet.fletproj`: its `capability` lines are read, the rest ignored):
//!
//! ```text
//! {"net": {"allow": ["https://marketplace.visualstudio.com", "https://*.vsassets.io", "http://127.0.0.1:*"],
//!          "connectTimeoutMs": 30000, "idleTimeoutMs": 120000}}
//!   net's members: allow (the origins; left out or empty: none, "*" is written out), and optional localNetwork
//!   (true: the user's machine and network for every allowed origin, not only those named), loopbackPorts (a port, an
//!   array of ports, or "8770,8771": this machine's loopback alone on those ports, whatever the allow list; FrogLight's
//!   --net-local, net/policy.rs), connectTimeoutMs (30 000),
//!   idleTimeoutMs (120 000), maxResponseBytes (64 MB, decompressed), maxMessageBytes (64 MB, a WebSocket message),
//!   maxRequests (256 at once, a refusal beyond), maxBufferedBytes (64 MB waiting for the page in a world, and in a
//!   socket's send queue)
//! {"net": "*"}         every origin but the local network; {"net": ["*"]} too
//! {"net": true}        granted with no origin: reaches nothing (as {"net": {}})
//! {"net": false}       not granted (as absent, or null)
//! {"storage": {"app": "VsCompiled", "quota": 1073741824}}   IndexedDB in the application's data folder (src/idb:
//!                      `storage_from`); {"dir": "<absolute folder>"}; {"memory": true, "app": ...} (the process,
//!                      shared by the application's worlds); {"memory": true} (the world's own); a quota per origin
//!
//! capability net https://marketplace.visualstudio.com https://*.vsassets.io idleTimeoutMs=60000
//! capability net *
//! capability storage   (memory only)
//! capability storage app=VsCompiled quota=1073741824
//! capability scripts memory=384M   the memory of the page's scripts and its workers together (memory.rs): the host's
//!                      limit raised, never lowered, to 512 MB at most; {"scripts": {"memory": 402653184}}
//! ```
//!
//! A manifest line is `capability <name> [<allow>...] [<key>=<value>...]`: its plain words are the `allow` list, its
//! `key=value` words the object's members (a number when the value reads as one); `capability <name> off` takes it away.
//! A later line replaces an earlier one, so a host appends its command line's choice to the manifest's text (FrogLight
//! and LilyFrameDesktop's `--net`: `capability net <origins>`, `capability net *`, `capability net off`). A host that declares nothing grants
//! nothing: a page still reaches its own site through the host (`fetch`), as before. `LFJS_CAPABILITIES` (JSON or
//! manifest lines, read from the environment) may only narrow what the host declared (`Capabilities::restrict`: audit
//! M1): it turns capabilities off, keeps the allow patterns the host's cover, the smaller limits, for each boolean the
//! more restrictive; it never adds one, and a host's `off` stands. For the network it is a second policy, checked with
//! the host's at each request, the local network included (audit M1, R3). The bridge says on its error stream when it
//! applies one.
//!
//! # Values
//!
//! Each capability's value is kept as a JSON object: `true` becomes `{}`, a string or an array becomes `{"allow": …}`.
//! `allow` is a list of origin patterns, the same for every capability that is per origin (`allows_origin`):
//! `*` (any), `https://host`, `https://host:8443`, `https://*.host` (its subdomains, not itself), `http://127.0.0.1:*`
//! (any port), or a host alone (`example.com`: http, https, ws, wss on their default ports). A pattern's `ws`/`wss`
//! is `http`/`https`'s: a WebSocket is allowed where an HTTP request to the same origin is. No `allow` member, or an
//! empty one: no origin (audit M3).
//!
//! # Using one (the next modules: storage, crypto, GPU, audio)
//!
//! - Native side: `crate::world::World::caps()` in a native operation (`world.rs`, a prefix of your own in
//!   `native_op`), `Capabilities::get(name)` for its object, `allows_origin(name, …)` for its origins; refuse with
//!   `refusal(name, what)`, which names the capability.
//! - Script side (src/dom/js/01-core.js): `hasCapability(name)`, `capabilityValue(name)`, `requireCapability(name,
//!   what)`, which throws a `NotAllowedError` DOMException naming the capability; `capabilityError(name, what)` for a
//!   promise to reject with. The grants are read once, on first use (`lily.capabilities`), then sealed.
//! - Document the capability's JSON here, add a test in tests.rs.

use crate::json::Json;

/// What a host granted: each capability by name, its value a JSON object.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Capabilities {
    granted: Vec<(String, Json)>,
    /// The names explicitly taken away (`capability <name> off`, `"<name>": false`): what an override takes away.
    removed: Vec<String>,
    /// Overrides that narrow these (`restrict`): each a second policy that must allow as well.
    narrowers: Vec<Capabilities>,
}

impl Capabilities {
    /// JSON (an object) or a manifest's lines.
    pub fn parse(text: &str) -> Result<Capabilities, String> {
        let trimmed = text.trim_start_matches('\u{feff}').trim();
        if trimmed.is_empty() {
            return Ok(Capabilities::default());
        }
        if trimmed.starts_with('{') {
            let Json::Obj(members) = Json::parse(trimmed)? else { return Err("capabilities: a JSON object".into()) };
            let mut caps = Capabilities::default();
            for (name, value) in members {
                if let Some(v) = normalize(value) {
                    caps.set(&name, v);
                } else {
                    caps.remove(&name);
                    caps.removed.push(name);
                }
            }
            return Ok(caps);
        }
        let mut caps = Capabilities::default();
        for raw in trimmed.split('\n') {
            let line = raw.split('#').next().unwrap_or("").trim().trim_end_matches(';').trim();
            let words: Vec<&str> = line.split([' ', '\t']).filter(|w| !w.is_empty()).collect();
            if words.first() != Some(&"capability") {
                continue;
            }
            let Some(name) = words.get(1) else { return Err(format!("capabilities: '{line}' names no capability")) };
            // `capability <name> off`: not granted (a host's option over its manifest).
            if words.len() == 3 && words[2] == "off" {
                caps.remove(name);
                caps.removed.push(name.to_string());
                continue;
            }
            let mut allow = Vec::new();
            let mut members = Vec::new();
            for w in &words[2..] {
                match w.split_once('=') {
                    Some((k, v)) if !k.is_empty() => {
                        let value = v.parse::<f64>().map(Json::Num).unwrap_or_else(|_| match v {
                            "true" => Json::Bool(true),
                            "false" => Json::Bool(false),
                            _ => Json::Str(v.to_string()),
                        });
                        members.push((k.to_string(), value));
                    }
                    _ => allow.push(Json::Str(w.to_string())),
                }
            }
            if !allow.is_empty() {
                members.insert(0, ("allow".to_string(), Json::Arr(allow)));
            }
            caps.set(name, Json::Obj(members));
        }
        Ok(caps)
    }

    fn set(&mut self, name: &str, value: Json) {
        self.remove(name);
        self.removed.retain(|n| n != name);
        self.granted.push((name.to_string(), value));
    }

    fn remove(&mut self, name: &str) {
        self.granted.retain(|(n, _)| n != name);
    }

    /// A capability taken away by the bridge itself, after the host declared it (sealed or not: it only narrows), as
    /// `capability <name> off` would: whether it was granted. The `storage` of an opaque origin's page (lib.rs's
    /// `__lily_load`).
    pub fn withdraw(&mut self, name: &str) -> bool {
        let was = self.granted(name);
        self.remove(name);
        if !self.removed.iter().any(|n| n == name) {
            self.removed.push(name.to_string());
        }
        was
    }

    /// `other`'s capabilities over these, name by name.
    pub fn merge(&mut self, other: Capabilities) {
        for (name, value) in other.granted {
            self.set(&name, value);
        }
    }

    /// These narrowed by `by` (an override that may only take away: audit M1). A capability `by` turns off goes; one
    /// `by` leaves out stays as it is; one both have keeps only what both grant: the allow patterns of `by` that these
    /// cover (`*`, or the same pattern), the smaller of two numbers (limits, timeouts), true only where both say true.
    /// Nothing `by` has alone is added, but what narrows storage: its "memory": true (true wins there), and its quota
    /// when the host left the default one (the smaller of the two).
    pub fn restrict(&mut self, by: &Capabilities) {
        self.granted.retain(|(n, _)| !by.removed.contains(n));
        for (name, value) in self.granted.iter_mut() {
            // The network is not merged: its object stays as the host declared it, and `by` is kept beside it as a
            // second policy that must allow too, at the moment of each check (`narrowers`, read by `net/policy.rs`: the
            // origins, the local network, the smaller of each limit), since a merged allow list would name, as the
            // host's never did, a local origin the host's `*` covers (audit M1, R3). For each other capability, each
            // boolean is the more restrictive (storage's "memory" is lily/indexeddb's: true wins there), and an
            // override's zero, negative or infinite number narrows nothing.
            if name == "net" {
                continue;
            }
            let Some(narrow) = by.get(name) else { continue };
            let (Json::Obj(mine), Json::Obj(theirs)) = (value.clone(), narrow) else { continue };
            let mut out = Vec::new();
            for (k, v) in mine {
                let kept = match (k.as_str(), &v, theirs.iter().find(|(tk, _)| *tk == k).map(|(_, tv)| tv)) {
                    ("allow", Json::Arr(have), Some(Json::Arr(want))) => {
                        // The override's "*" keeps the host's; its other patterns stay where the host's cover them.
                        let covers = |p: &str| have.iter().filter_map(Json::str).any(|h| h.trim() == "*" || h.trim().eq_ignore_ascii_case(p.trim()));
                        let mut kept: Vec<Json> = Vec::new();
                        for p in want.iter().filter_map(Json::str) {
                            let add: Vec<Json> = if p.trim() == "*" { have.clone() } else if covers(p) { vec![Json::Str(p.to_string())] } else { Vec::new() };
                            for x in add {
                                if !kept.contains(&x) {
                                    kept.push(x);
                                }
                            }
                        }
                        Json::Arr(kept)
                    }
                    // A zero, negative or infinite number would read as a default or no limit: it narrows nothing.
                    (_, Json::Num(_), Some(Json::Num(b))) if !(b.is_finite() && *b > 0.0) => v,
                    (_, Json::Num(a), Some(Json::Num(b))) => Json::Num(a.min(*b)),
                    // storage's "memory" is the narrower when true (nothing on the disk), so either side's true stands
                    ("memory", Json::Bool(a), Some(Json::Bool(b))) if name == "storage" => Json::Bool(*a || *b),
                    (_, Json::Bool(a), Some(Json::Bool(b))) => Json::Bool(*a && *b),
                    _ => v,
                };
                out.push((k, kept));
            }
            // An override's storage "memory": true keeps the databases in the process even when the host gave a place on
            // the disk (with "dir", the two together read as malformed: no storage at all, narrower still).
            if name == "storage" && !out.iter().any(|(k, _)| k == "memory") && theirs.iter().any(|(k, v)| k == "memory" && *v == Json::Bool(true)) {
                out.push(("memory".to_string(), Json::Bool(true)));
            }
            // A host that leaves its storage's quota out grants the default one (idb::DEFAULT_QUOTA): an override may
            // lower that too, never raise it (the smaller of the two; a quota that does not read stays the override's,
            // which makes the storage malformed: none at all).
            if name == "storage" && !out.iter().any(|(k, _)| k == "quota") {
                match theirs.iter().find(|(k, _)| k == "quota").map(|(_, v)| v) {
                    Some(Json::Num(q)) => out.push(("quota".to_string(), Json::Num(q.min(crate::idb::DEFAULT_QUOTA as f64)))),
                    Some(other) => out.push(("quota".to_string(), other.clone())),
                    None => {}
                }
            }
            *value = Json::Obj(out);
        }
        if self.granted("net") && by.get("net").is_some() {
            self.narrowers.push(by.clone());
        }
    }

    /// What the overrides say of a capability the host declared, each a second policy (`restrict`).
    pub fn narrowers(&self, name: &str) -> Vec<&Json> {
        if !self.granted(name) {
            return Vec::new();
        }
        self.narrowers.iter().filter_map(|n| n.get(name)).collect()
    }

    /// A granted capability's object.
    pub fn get(&self, name: &str) -> Option<&Json> {
        self.granted.iter().find(|(n, _)| n == name).map(|(_, v)| v)
    }

    pub fn granted(&self, name: &str) -> bool {
        self.get(name).is_some()
    }

    /// A number member of a capability, when it has it.
    pub fn number(&self, name: &str, member: &str) -> Option<f64> {
        self.get(name)?.get(member)?.num()
    }

    /// Whether capability `name` is granted for an origin (scheme in lower case, host in lower case, port).
    pub fn allows_origin(&self, name: &str, scheme: &str, host: &str, port: u16) -> bool {
        let Some(value) = self.get(name) else { return false };
        // (Audit M3: no allow list, no origin; "*" is written out.)
        let Some(allow) = value.get("allow") else { return false };
        allow.array().iter().filter_map(Json::str).any(|p| pattern_matches(p, scheme, host, port))
    }

    /// The grants as the DOM reads them (`lily.capabilities`): a JSON object.
    pub fn to_json(&self) -> String {
        Json::Obj(self.granted.clone()).to_text()
    }

    /// The names granted, for messages.
    pub fn names(&self) -> Vec<&str> {
        self.granted.iter().map(|(n, _)| n.as_str()).collect()
    }

}

/// A capability's declared value as kept: an object, or None (not granted).
fn normalize(value: Json) -> Option<Json> {
    match value {
        Json::Null | Json::Bool(false) => None,
        Json::Bool(true) => Some(Json::Obj(Vec::new())),
        Json::Str(s) => Some(Json::Obj(vec![("allow".into(), Json::Arr(vec![Json::Str(s)]))])),
        Json::Arr(items) => Some(Json::Obj(vec![("allow".into(), Json::Arr(items))])),
        Json::Obj(members) => Some(Json::Obj(members)),
        Json::Num(n) => (n != 0.0).then(|| Json::Obj(Vec::new())),
    }
}

/// The scheme an origin pattern is compared as: a WebSocket's is its HTTP twin's.
fn http_scheme(scheme: &str) -> &str {
    match scheme {
        "ws" => "http",
        "wss" => "https",
        s => s,
    }
}

pub fn default_port(scheme: &str) -> Option<u16> {
    match scheme {
        "http" | "ws" => Some(80),
        "https" | "wss" => Some(443),
        _ => None,
    }
}

/// One `allow` pattern against an origin (see the module's documentation).
pub fn pattern_matches(pattern: &str, scheme: &str, host: &str, port: u16) -> bool {
    let pattern = pattern.trim().trim_end_matches('/');
    if pattern == "*" {
        return true;
    }
    let (p_scheme, rest) = match pattern.split_once("://") {
        Some((s, r)) => (Some(s.to_ascii_lowercase()), r),
        None => (None, pattern),
    };
    if let Some(s) = &p_scheme
        && http_scheme(s) != http_scheme(scheme)
    {
        return false;
    }
    // host[:port], the host perhaps a bracketed IPv6 address.
    let (p_host, p_port) = if let Some(end) = rest.strip_prefix('[').and_then(|r| r.find(']')) {
        let h = &rest[..end + 2];
        (h, rest[end + 2..].strip_prefix(':'))
    } else {
        match rest.rsplit_once(':') {
            Some((h, p)) => (h, Some(p)),
            None => (rest, None),
        }
    };
    let p_host = p_host.to_ascii_lowercase();
    let host = host.to_ascii_lowercase();
    let host_ok = match p_host.strip_prefix("*.") {
        Some(domain) => host.len() > domain.len() + 1 && host.ends_with(domain) && host.as_bytes()[host.len() - domain.len() - 1] == b'.',
        None => p_host == host || (p_host.starts_with('[') && p_host.trim_matches(['[', ']']) == host.trim_matches(['[', ']'])),
    };
    if !host_ok {
        return false;
    }
    match p_port {
        Some("*") => true,
        Some(p) => p.parse::<u16>().is_ok_and(|p| p == port),
        None => match &p_scheme {
            Some(s) => default_port(s) == Some(port),
            None => default_port(scheme) == Some(port),
        },
    }
}

/// The message of an operation refused for a capability not granted (or not for that origin): it names the
/// capability, what was asked, and how a host grants it.
pub fn refusal(name: &str, what: &str) -> String {
    format!("NotAllowedError: {what}: the host did not grant the '{name}' capability for it (lfjs_set_capabilities, or a 'capability {name} …' line in the project's manifest)")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capabilities_read_from_json_and_from_a_manifest() {
        let c = Capabilities::parse(r#"{"net": {"allow": ["https://*.vsassets.io", "http://127.0.0.1:*", "example.com"], "idleTimeoutMs": 5000}, "storage": true, "gpu": false}"#).unwrap();
        assert!(c.granted("net") && c.granted("storage") && !c.granted("gpu"));
        assert_eq!(c.number("net", "idleTimeoutMs"), Some(5000.0));
        assert!(c.allows_origin("net", "https", "cdn.vsassets.io", 443));
        assert!(c.allows_origin("net", "wss", "a.b.vsassets.io", 443));
        assert!(!c.allows_origin("net", "https", "vsassets.io", 443));
        assert!(!c.allows_origin("net", "http", "cdn.vsassets.io", 80));
        assert!(c.allows_origin("net", "http", "127.0.0.1", 8123));
        assert!(c.allows_origin("net", "ws", "example.com", 80) && c.allows_origin("net", "https", "example.com", 443));
        assert!(!c.allows_origin("net", "https", "example.com", 8443));
        // No allow list: no origin.
        assert!(!c.allows_origin("storage", "https", "anything.test", 443));
        assert!(!Capabilities::parse("capability net").unwrap().allows_origin("net", "https", "a.test", 443));
        assert!(!Capabilities::parse("capability net idleTimeoutMs=5000").unwrap().allows_origin("net", "https", "a.test", 443));
        assert!(!Capabilities::parse(r#"{"net":{}}"#).unwrap().allows_origin("net", "https", "a.test", 443));
        assert!(!Capabilities::parse(r#"{"net":true}"#).unwrap().allows_origin("net", "https", "a.test", 443));
        assert_eq!(c.to_json(), r#"{"net":{"allow":["https://*.vsassets.io","http://127.0.0.1:*","example.com"],"idleTimeoutMs":5000},"storage":{}}"#);

        let m = Capabilities::parse("# app\ndependency lilyframe_jsbridge 1.0\ncapability net https://marketplace.visualstudio.com:443 idleTimeoutMs=60000\ncapability crypto;\n").unwrap();
        assert_eq!(m.to_json(), r#"{"net":{"allow":["https://marketplace.visualstudio.com:443"],"idleTimeoutMs":60000},"crypto":{}}"#);
        assert!(m.allows_origin("net", "https", "marketplace.visualstudio.com", 443));
        assert!(!m.allows_origin("net", "https", "evil.test", 443));
        // A later line wins: an option appended to the manifest.
        let o = Capabilities::parse("capability net *\ncapability crypto\ncapability net off\n").unwrap();
        assert_eq!(o.to_json(), r#"{"crypto":{}}"#);
        let o = Capabilities::parse("capability net https://a.test\ncapability net https://b.test\n").unwrap();
        assert!(o.allows_origin("net", "https", "b.test", 443) && !o.allows_origin("net", "https", "a.test", 443));
        assert_eq!(Capabilities::parse(r#"{"net":"*"}"#).unwrap().allows_origin("net", "ws", "x.test", 9), true);
        assert!(Capabilities::parse("{\"net\":").is_err());
        assert_eq!(Capabilities::parse("").unwrap(), Capabilities::default());
    }

    #[test]
    fn an_override_only_narrows_what_the_host_declared() {
        use crate::net::{Policy, Url};
        let u = |s: &str| Url::parse(s).unwrap();
        let narrowed = |host: &str, by: &str| {
            let mut c = Capabilities::parse(host).unwrap();
            c.restrict(&Capabilities::parse(by).unwrap());
            c
        };
        // It turns a capability off.
        let c = narrowed(r#"{"net":{"allow":["*"]},"storage":{}}"#, "capability net off");
        assert!(!c.granted("net") && c.granted("storage"));
        // Audit M1, R3: an override that names a local origin does not give the local network a host's "*" leaves out.
        for (by, target) in [
            ("capability net http://127.0.0.1:*", "http://127.0.0.1:8080/"),
            ("capability net http://192.168.1.1", "http://192.168.1.1/"),
            ("capability net http://169.254.169.254", "http://169.254.169.254/latest/meta-data/"),
            ("capability net localhost", "http://localhost/"),
            ("capability net * localNetwork=true", "http://10.0.0.1/"),
        ] {
            let p = Policy::of(&narrowed("capability net *", by)).unwrap();
            assert!(p.check(&u(target), false).is_err(), "{by} -> {target}");
        }
        // Nor an origin the host does not grant; it narrows the host's "*" to its own.
        let p = Policy::of(&narrowed("capability net https://a.test", "capability net https://a.test https://evil.test")).unwrap();
        assert!(p.check(&u("https://a.test/"), false).is_ok() && p.check(&u("https://evil.test/"), false).is_err());
        let p = Policy::of(&narrowed("capability net *", "capability net https://a.test")).unwrap();
        assert!(p.check(&u("https://a.test/"), false).is_ok() && p.check(&u("https://b.test/"), false).is_err());
        // A local origin both name: reachable (the host said so first).
        let p = Policy::of(&narrowed("capability net http://127.0.0.1:*", "capability net http://127.0.0.1:*")).unwrap();
        assert!(p.check(&u("http://127.0.0.1:8080/"), false).is_ok());
        // Audit M1, R3: numbers an override gives can only lower the host's limits (0, negative, NaN, infinite: ignored).
        let host = "capability net https://a.test maxResponseBytes=1000 maxRequests=2 idleTimeoutMs=500 maxBufferedBytes=4096 maxMessageBytes=100";
        for by in [
            "capability net * maxResponseBytes=0 maxRequests=-1 idleTimeoutMs=0 maxBufferedBytes=-5 maxMessageBytes=-inf",
            "capability net * maxResponseBytes=NaN maxRequests=inf idleTimeoutMs=999999 maxBufferedBytes=1e12 maxMessageBytes=1e30",
        ] {
            let p = Policy::of(&narrowed(host, by)).unwrap();
            assert_eq!((p.max_response_bytes, p.max_requests, p.idle_timeout_ms, p.max_buffered_bytes, p.max_message_bytes), (1000, 2, 500, 4096, 100), "{by}");
        }
        let p = Policy::of(&narrowed(host, "capability net * maxResponseBytes=10 idleTimeoutMs=50")).unwrap();
        assert_eq!((p.max_response_bytes, p.idle_timeout_ms), (10, 50));
        // The host's defaults are what an override lowers, never raises.
        let p = Policy::of(&narrowed("capability net *", "capability net * maxResponseBytes=1e15")).unwrap();
        assert_eq!(p.max_response_bytes, crate::net::DEFAULT_MAX_RESPONSE_BYTES);
        // Another capability's object is merged: the more restrictive of each boolean (storage's "memory", true the
        // narrower, is lily/indexeddb's, tested there), the smaller positive number; a zero or negative one narrows
        // nothing, nor does a member the host does not have.
        let c = narrowed(r#"{"x":{"on":true,"limit":1000,"persist":true}}"#, r#"{"x":{"on":false,"limit":-1,"persist":false,"dir":"C:/x"}}"#);
        assert_eq!(c.to_json(), r#"{"x":{"on":false,"limit":1000,"persist":false}}"#);
        let c = narrowed(r#"{"x":{"limit":1000}}"#, r#"{"x":{"limit":10}}"#);
        assert_eq!(c.to_json(), r#"{"x":{"limit":10}}"#);
        let c = narrowed(r#"{"x":{"limit":1000}}"#, r#"{"x":{"limit":0}}"#);
        assert_eq!(c.to_json(), r#"{"x":{"limit":1000}}"#);
        // The network's object stays the host's (its narrowing is the second policy above).
        let c = narrowed("capability net *", "capability net http://127.0.0.1:* maxRequests=1");
        assert_eq!((c.to_json().as_str(), c.narrowers("net").len()), (r#"{"net":{"allow":["*"]}}"#, 1));
        // Nothing declared: the override grants nothing.
        let c = narrowed("", "capability net * localNetwork=true");
        assert_eq!(c.to_json(), "{}");
        assert!(Policy::of(&c).is_none());
    }

    /// A world without the DOM keeps `__lily_host` as a global: what the DOM asks, asked directly.
    #[test]
    fn a_host_declares_capabilities_once_the_world_answers_them_and_a_refusal_names_the_one_missing() {
        use crate::*;
        unsafe extern "C" fn host(_: *mut std::ffi::c_void, js: *mut Lfjs, op: *const std::ffi::c_char, n: usize, _: *const std::ffi::c_char, _: usize) -> std::ffi::c_int {
            // The host's own operations still reach it; the bridge's never do.
            let op = unsafe { std::slice::from_raw_parts(op as *const u8, n) };
            assert!(!op.starts_with(b"lily.") && !op.starts_with(b"net."));
            unsafe { lfjs_result(js, c"host".as_ptr(), 4) };
            0
        }
        let eval = |js: *mut Lfjs, code: &str| -> (c_int, String) {
            let code = format!("{code}\0");
            let status = unsafe { lfjs_eval(js, code.as_ptr().cast(), code.len() - 1, c"caps.js".as_ptr(), 0) };
            let mut n = 0usize;
            let p = if status == LFJS_OK { unsafe { lfjs_text(js, &mut n) } } else { unsafe { lfjs_error(js, &mut n) } };
            (status, unsafe { String::from_utf8_lossy(std::slice::from_raw_parts(p as *const u8, n)).into_owned() })
        };
        let declare = |js: *mut Lfjs, text: &str| unsafe { lfjs_set_capabilities(js, text.as_ptr().cast(), text.len()) };
        unsafe {
            let js = lfjs_new(Some(host), std::ptr::null_mut(), 16 << 20, 0, 0);
            assert!(!js.is_null());
            assert_eq!(declare(js, "{\"net\":"), -1);
            assert_eq!(declare(js, "capability net http://127.0.0.1:*\ncapability storage"), 0);
            assert_eq!(eval(js, "__lily_host('console', 'x')"), (LFJS_OK, "host".to_string()));
            assert_eq!(eval(js, "__lily_host('lily.capabilities')"), (LFJS_OK, r#"{"net":{"allow":["http://127.0.0.1:*"]},"storage":{}}"#.to_string()));
            // Read by the page: sealed.
            assert_eq!(declare(js, "{\"net\":true}"), -2);
            lfjs_free(js);

            let js = lfjs_new(Some(host), std::ptr::null_mut(), 16 << 20, 0, 0);
            assert_eq!(eval(js, "__lily_host('lily.capabilities')"), (LFJS_OK, "{}".to_string()));
            let (status, error) = eval(js, "__lily_host('net.fetch', '{}')");
            assert_eq!(status, LFJS_EXCEPTION);
            assert!(error.contains("NotAllowedError") && error.contains("'net' capability"), "{error}");
            lfjs_free(js);
        }
    }
}
