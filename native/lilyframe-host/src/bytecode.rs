//! The page's scripts as QuickJS bytecode, compiled ahead of time by our own build (the JS bridge's envelopes,
//! `lilyframe_jsbridge.h`) and carried in the bundle's `JSBC` section: a host gives each to `lfjs_load_bytecode`
//! before it runs that script's source, which then runs unparsed. Every envelope is checked here as the bundle writer
//! checks it; still, only bytecode from the bundle is ever given to QuickJS (its reader is not safe against hostile
//! input), never bytecode from the network.

/// One script's envelope.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bytecode {
    /// `lfjs_source_hash` of the script's UTF-8 source (FNV-1a 64): what the bytecode is known by.
    pub source_hash: u64,
    /// LFJS_BYTECODE_MODULE 1, LFJS_BYTECODE_STRIP 2.
    pub flags: u32,
    /// The QuickJS version that wrote it ("0.18.0").
    pub quickjs: String,
    /// The whole envelope, as `lfjs_load_bytecode` takes it.
    pub envelope: Vec<u8>,
}

/// FNV-1a, 64 bits (`lfjs_source_hash`, and an envelope's payload hash).
pub fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xCBF2_9CE4_8422_2325;
    for &b in bytes {
        h = (h ^ b as u64).wrapping_mul(0x0000_0100_0000_01B3);
    }
    h
}

impl Bytecode {
    /// An envelope when it is one: magic `LFJSBC\0`, version 1, its payload's length and FNV-1a 64 hash.
    pub fn parse(envelope: Vec<u8>) -> Option<Bytecode> {
        if envelope.len() < 48 || &envelope[..7] != b"LFJSBC\0" || envelope[7] != 1 {
            return None;
        }
        let u32_at = |at: usize| u32::from_le_bytes(envelope[at..at + 4].try_into().unwrap());
        let u64_at = |at: usize| u64::from_le_bytes(envelope[at..at + 8].try_into().unwrap());
        let flags = u32_at(8);
        let source_hash = u64_at(28);
        if u32_at(44) as usize != envelope.len() - 48 || fnv1a64(&envelope[48..]) != u64_at(36) {
            return None;
        }
        let version = &envelope[12..28];
        let quickjs = String::from_utf8_lossy(&version[..version.iter().position(|&b| b == 0).unwrap_or(16)]).into_owned();
        Some(Bytecode { source_hash, flags, quickjs, envelope })
    }

    /// The envelope for a script's source, if the bundle has one.
    pub fn for_source<'a>(scripts: &'a [Bytecode], source: &str) -> Option<&'a Bytecode> {
        let hash = fnv1a64(source.as_bytes());
        scripts.iter().find(|b| b.source_hash == hash)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub fn envelope(source: &str, payload: &[u8]) -> Vec<u8> {
        let mut e = b"LFJSBC\0\x01".to_vec();
        e.extend_from_slice(&2u32.to_le_bytes());
        let mut version = [0u8; 16];
        version[..6].copy_from_slice(b"0.18.0");
        e.extend_from_slice(&version);
        e.extend_from_slice(&fnv1a64(source.as_bytes()).to_le_bytes());
        e.extend_from_slice(&fnv1a64(payload).to_le_bytes());
        e.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        e.extend_from_slice(payload);
        e
    }

    #[test]
    fn envelopes_are_checked() {
        assert_eq!(fnv1a64(b""), 0xCBF2_9CE4_8422_2325);
        assert_eq!(fnv1a64(b"a"), 0xAF63_DC4C_8601_EC8C);
        let ok = Bytecode::parse(envelope("console.log(1)", b"\x02payload")).unwrap();
        assert_eq!(ok.quickjs, "0.18.0");
        assert_eq!(ok.flags, 2);
        assert!(Bytecode::for_source(std::slice::from_ref(&ok), "console.log(1)").is_some());
        assert!(Bytecode::for_source(std::slice::from_ref(&ok), "console.log(2)").is_none());
        let mut damaged = envelope("x", b"abc");
        *damaged.last_mut().unwrap() ^= 1;
        assert!(Bytecode::parse(damaged).is_none());
        let mut short = envelope("x", b"abc");
        short.pop();
        assert!(Bytecode::parse(short).is_none());
        assert!(Bytecode::parse(b"LFJSBC\0\x02".repeat(8)).is_none());
    }
}
