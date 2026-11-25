//! What the bridge does to a WebAssembly module before V8 compiles it (the V8 bridge: src/v8world.rs, src/wasm.js):
//! the module's size against the world's bound, and the maximum of every memory the module defines brought within the
//! world's memory limit (a memory declared without a maximum is given one), so that no memory of a module grows past
//! what its world may hold; and the pages its memories start with, which the world must have room for when an
//! instance is made. Nothing else in the module changes. A memory this reader does not understand (limits flags it does
//! not know) makes it refuse the module rather than pass it on unclamped; a module that is malformed before or inside
//! its memory section is passed on as it is, for V8 to refuse it with its own message (V8 reads the same bytes the
//! same way or more strictly: section sizes, LEB128 integers of at most 5 or 10 bytes with no stray bits).
//!
//! Engine-independent: compiled in every bridge, so its tests run without V8.

pub const PAGE: u64 = 65536;

/// The module made ready, and what its instances weigh in the world's memory: the bytes its memories start with
/// (`initial`); what an instance must find room for when it is made (`reserve`: an exported memory's initial size, and a
/// memory it keeps to itself at its maximum, since nothing outside the module sees that one grow); and of that, the
/// memories it keeps to itself (`hidden`), which the world counts for as long as the instance lives.
#[derive(Debug)]
pub struct Prepared {
    pub bytes: Vec<u8>,
    pub initial: u64,
    pub reserve: u64,
    pub hidden: u64,
}

struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl Reader<'_> {
    fn byte(&mut self) -> Option<u8> {
        let b = *self.data.get(self.pos)?;
        self.pos += 1;
        Some(b)
    }

    /// An unsigned LEB128 integer of at most `bits` bits, as the specification bounds it: at most ceil(bits / 7) bytes,
    /// the last byte's unused bits zero.
    /// A LEB128 integer (signed or not) of at most `max_bytes` bytes, skipped.
    fn skip_leb(&mut self, max_bytes: u32) -> Option<()> {
        for _ in 0..max_bytes {
            if self.byte()? & 0x80 == 0 {
                return Some(());
            }
        }
        None
    }

    /// A name (a length and its bytes), skipped.
    fn skip_name(&mut self) -> Option<()> {
        let n = self.leb(32)? as usize;
        self.pos = self.pos.checked_add(n).filter(|&p| p <= self.data.len())?;
        Some(())
    }

    /// Table or memory limits, skipped.
    fn skip_limits(&mut self) -> Option<()> {
        let flags = self.byte()?;
        if flags & !0x07 != 0 {
            return None;
        }
        let bits = if flags & 0x04 != 0 { 64 } else { 32 };
        self.leb(bits)?;
        if flags & 0x01 != 0 {
            self.leb(bits)?;
        }
        Some(())
    }

    /// A value or reference type, skipped (a reference to a heap type carries its index, a signed LEB128).
    fn skip_type(&mut self) -> Option<()> {
        let b = self.byte()?;
        if b == 0x63 || b == 0x64 {
            self.skip_leb(5)?;
        }
        Some(())
    }

    fn leb(&mut self, bits: u32) -> Option<u64> {
        let max_bytes = bits.div_ceil(7);
        let mut value = 0u64;
        for i in 0..max_bytes {
            let b = self.byte()?;
            let shift = 7 * i;
            let payload = (b & 0x7F) as u64;
            if i + 1 == max_bytes {
                // The bits of the last byte past `bits` must be zero (and it must end the number).
                let used = bits - shift;
                if b & 0x80 != 0 || (used < 7 && payload >> used != 0) {
                    return None;
                }
            }
            value |= payload << shift;
            if b & 0x80 == 0 {
                return Some(value);
            }
        }
        None
    }
}

fn put_leb(out: &mut Vec<u8>, mut v: u64) {
    loop {
        let b = (v & 0x7F) as u8;
        v >>= 7;
        if v == 0 {
            out.push(b);
            return;
        }
        out.push(b | 0x80);
    }
}

/// A memory's limits as the module has them.
struct Limits {
    flags: u8,
    min: u64,
    max: Option<u64>,
}

/// The memory section's limits; None when it is malformed (V8 refuses the module then), Err for flags not known here.
fn read_memories(payload: &[u8]) -> Result<Option<Vec<Limits>>, String> {
    let mut r = Reader { data: payload, pos: 0 };
    let Some(count) = r.leb(32) else { return Ok(None) };
    let mut out = Vec::new();
    for _ in 0..count {
        let Some(flags) = r.byte() else { return Ok(None) };
        // Bit 0: a maximum; bit 1: shared; bit 2: 64-bit addresses (memory64). Anything else (custom page sizes, what
        // a later proposal adds) is not read here: the module is refused, not passed on unclamped.
        if flags & !0x07 != 0 {
            return Err(format!("a memory with limits flags 0x{flags:02x}, which this bridge does not read"));
        }
        let bits = if flags & 0x04 != 0 { 64 } else { 32 };
        let Some(min) = r.leb(bits) else { return Ok(None) };
        let max = if flags & 0x01 != 0 {
            match r.leb(bits) {
                Some(m) => Some(m),
                None => return Ok(None),
            }
        } else {
            None
        };
        out.push(Limits { flags, min, max });
    }
    if r.pos != payload.len() {
        return Ok(None);
    }
    Ok(Some(out))
}

/// How many memories a module imports (they come first in its memory index space) and which memory indices it exports;
/// None when its import or export section cannot be read here (every memory it defines is then taken as its own).
fn memory_exports(module: &[u8], sections: &[(u8, usize, usize, usize)]) -> Option<(u64, Vec<u64>)> {
    let mut imported = 0u64;
    let mut exported = Vec::new();
    for &(id, _, start, end) in sections {
        let mut r = Reader { data: &module[start..end], pos: 0 };
        match id {
            2 => {
                for _ in 0..r.leb(32)? {
                    r.skip_name()?;
                    r.skip_name()?;
                    match r.byte()? {
                        0x00 => r.skip_leb(5)?,
                        0x01 => {
                            r.skip_type()?;
                            r.skip_limits()?
                        }
                        0x02 => {
                            r.skip_limits()?;
                            imported += 1;
                        }
                        0x03 => {
                            r.skip_type()?;
                            r.byte()?;
                        }
                        0x04 => {
                            r.byte()?;
                            r.skip_leb(5)?
                        }
                        _ => return None,
                    }
                }
            }
            7 => {
                for _ in 0..r.leb(32)? {
                    r.skip_name()?;
                    let kind = r.byte()?;
                    let index = r.leb(32)?;
                    if kind == 0x02 {
                        exported.push(index);
                    }
                }
            }
            _ => {}
        }
    }
    Some((imported, exported))
}

/// The module made ready for V8 under the world's bounds: at most `max_module` bytes (else an error), and each memory it
/// defines with a maximum of at most `max_memory` bytes (0: no limit, nothing changed).
pub fn prepare(module: &[u8], max_module: usize, max_memory: u64) -> Result<Prepared, String> {
    if module.len() > max_module {
        return Err(format!(
            "the module is {} bytes, over this world's bound of {} bytes (LFJS_WASM_MODULE_MB)",
            module.len(),
            max_module
        ));
    }
    let unchanged = || Ok(Prepared { bytes: module.to_vec(), initial: 0, reserve: 0, hidden: 0 });
    if module.len() < 8 || module[..4] != *b"\0asm" || module[4..8] != [1, 0, 0, 0] {
        return unchanged();
    }
    // The sections, as (id, where the id is, start of the payload, end).
    let mut sections = Vec::new();
    let mut r = Reader { data: module, pos: 8 };
    while r.pos < module.len() {
        let id_at = r.pos;
        let Some(id) = r.byte() else { return unchanged() };
        let Some(size) = r.leb(32) else { return unchanged() };
        let start = r.pos;
        let Some(end) = start.checked_add(size as usize).filter(|&e| e <= module.len()) else { return unchanged() };
        sections.push((id, id_at, start, end));
        r.pos = end;
    }
    let limit_pages = (max_memory / PAGE).max(1);
    let mut initial = 0u64;
    // Each memory the module defines: (initial pages, maximum pages once brought within the limit).
    let mut defined: Vec<(u64, u64)> = Vec::new();
    let mut rewritten: Vec<(usize, Vec<u8>)> = Vec::new();
    for (index, &(id, _, start, end)) in sections.iter().enumerate() {
        if id != 5 {
            continue;
        }
        let Some(memories) = read_memories(&module[start..end])? else { return unchanged() };
        let mut changed = false;
        let mut payload = Vec::with_capacity(end - start + 8);
        put_leb(&mut payload, memories.len() as u64);
        for m in &memories {
            initial = initial.saturating_add(m.min.saturating_mul(PAGE));
            if m.flags & 0x03 == 0x02 {
                // Shared without a maximum is invalid: V8 refuses it, and it is not made valid here.
                return unchanged();
            }
            // The implementation's own ceiling when the module sets none: 65536 pages (4 GB), 2^48 for memory64.
            let declared = m.max.unwrap_or(if m.flags & 0x04 != 0 { 1 << 48 } else { 65536 });
            let max = if max_memory == 0 { declared } else { declared.min(limit_pages).max(m.min) };
            let flags = if max_memory == 0 { m.flags } else { m.flags | 0x01 };
            if Some(max) != m.max || flags != m.flags {
                changed = true;
            }
            defined.push((m.min, max));
            payload.push(flags);
            put_leb(&mut payload, m.min);
            if flags & 0x01 != 0 {
                put_leb(&mut payload, max);
            }
        }
        if changed {
            rewritten.push((index, payload));
        }
    }
    // What its instances weigh: an exported memory at its size (the world sees it grow), one of its own at its maximum.
    let (imported, exported) = memory_exports(module, &sections).unwrap_or((0, Vec::new()));
    let (mut reserve, mut hidden) = (0u64, 0u64);
    for (k, &(min, max)) in defined.iter().enumerate() {
        if exported.contains(&(imported + k as u64)) {
            reserve = reserve.saturating_add(min.saturating_mul(PAGE));
        } else {
            reserve = reserve.saturating_add(max.saturating_mul(PAGE));
            hidden = hidden.saturating_add(max.saturating_mul(PAGE));
        }
    }
    if rewritten.is_empty() {
        return Ok(Prepared { bytes: module.to_vec(), initial, reserve, hidden });
    }
    let mut out = Vec::with_capacity(module.len() + 16);
    out.extend_from_slice(&module[..8]);
    let mut cursor = 8;
    for (index, payload) in rewritten {
        // Everything up to this section's id as it was, then its new size and payload.
        let (_, id_at, _, end) = sections[index];
        out.extend_from_slice(&module[cursor..=id_at]);
        put_leb(&mut out, payload.len() as u64);
        out.extend_from_slice(&payload);
        cursor = end;
    }
    out.extend_from_slice(&module[cursor..]);
    Ok(Prepared { bytes: out, initial, reserve, hidden })
}

/// The memories a module defines as (flags, initial pages, maximum pages), read from its bytes; None when it has no
/// memory section it can read (for the tests and for a module handed to another realm).
pub fn memories(module: &[u8]) -> Option<Vec<(u8, u64, Option<u64>)>> {
    if module.len() < 8 || module[..4] != *b"\0asm" || module[4..8] != [1, 0, 0, 0] {
        return None;
    }
    let mut r = Reader { data: module, pos: 8 };
    let mut out = Vec::new();
    while r.pos < module.len() {
        let id = r.byte()?;
        let size = r.leb(32)? as usize;
        let start = r.pos;
        let end = start.checked_add(size).filter(|&e| e <= module.len())?;
        if id == 5 {
            for m in read_memories(&module[start..end]).ok()?? {
                out.push((m.flags, m.min, m.max));
            }
        }
        r.pos = end;
    }
    Some(out)
}

/// What a compiled module's instances weigh (`Prepared`'s reserve and hidden), from the bytes it was compiled from (their
/// maxima already brought within the limit): for a module handed to another realm.
pub fn weight(module: &[u8]) -> (u64, u64) {
    prepare(module, usize::MAX, 0).map_or((0, 0), |p| (p.reserve, p.hidden))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A module of one memory with these limits bytes (flags and LEB128s as given), and a function section after it.
    fn module(limits: &[u8]) -> Vec<u8> {
        let mut m = b"\0asm\x01\0\0\0".to_vec();
        // type section: one type () -> ()
        m.extend_from_slice(&[1, 4, 1, 0x60, 0, 0]);
        let mut payload = vec![1];
        payload.extend_from_slice(limits);
        m.push(5);
        put_leb(&mut m, payload.len() as u64);
        m.extend_from_slice(&payload);
        // a custom section after it, which must come through unchanged
        m.extend_from_slice(&[0, 5, 4, b'n', b'o', b't', b'e']);
        m
    }

    #[test]
    fn a_memory_without_a_maximum_gets_the_worlds_and_a_larger_one_is_brought_down() {
        let limit = 64 * PAGE * 16; // 1024 pages
        let p = prepare(&module(&[0x00, 2]), 1 << 20, limit).unwrap();
        assert_eq!(memories(&p.bytes).unwrap(), vec![(0x01, 2, Some(1024))]);
        assert_eq!(p.initial, 2 * PAGE);
        let p = prepare(&module(&[0x01, 1, 0x80, 0x80, 0x04]), 1 << 20, limit).unwrap(); // max 65536
        assert_eq!(memories(&p.bytes).unwrap(), vec![(0x01, 1, Some(1024))]);
        // A maximum within the limit, and no limit at all: the module as it was.
        let original = module(&[0x01, 1, 10]);
        assert_eq!(prepare(&original, 1 << 20, limit).unwrap().bytes, original);
        let original = module(&[0x00, 3]);
        assert_eq!(prepare(&original, 1 << 20, 0).unwrap().bytes, original);
        // An initial size over the limit keeps its maximum at its initial size (the instance is refused when made).
        let p = prepare(&module(&[0x01, 0x80, 0x10, 0x80, 0x20]), 1 << 20, limit).unwrap(); // min 2048, max 4096
        assert_eq!(memories(&p.bytes).unwrap(), vec![(0x01, 2048, Some(2048))]);
        // Shared and 64-bit memories too.
        let p = prepare(&module(&[0x03, 1, 0x80, 0x80, 0x04]), 1 << 20, limit).unwrap();
        assert_eq!(memories(&p.bytes).unwrap(), vec![(0x03, 1, Some(1024))]);
        let p = prepare(&module(&[0x04, 1]), 1 << 20, limit).unwrap();
        assert_eq!(memories(&p.bytes).unwrap(), vec![(0x05, 1, Some(1024))]);
        // The sections after it come through.
        assert!(p.bytes.ends_with(&[0, 5, 4, b'n', b'o', b't', b'e']));
    }

    #[test]
    fn an_exported_memory_weighs_its_size_and_one_kept_inside_its_maximum() {
        let limit = 1024 * PAGE;
        // Not exported: reserved at its maximum (the world's, 1024 pages).
        let p = prepare(&module(&[0x00, 2]), 1 << 20, limit).unwrap();
        assert_eq!((p.reserve, p.hidden), (1024 * PAGE, 1024 * PAGE));
        // Exported (export section: "m" memory 0): its initial size only.
        let mut m = module(&[0x01, 2, 10]);
        m.extend_from_slice(&[7, 5, 1, 1, b'm', 2, 0]);
        let p = prepare(&m, 1 << 20, limit).unwrap();
        assert_eq!((p.reserve, p.hidden), (2 * PAGE, 0));
        // Behind an imported memory (import section: "e" "m" memory min 1), the defined one is index 1: export 0 is not it.
        let mut m = b"\0asm\x01\0\0\0".to_vec();
        m.extend_from_slice(&[2, 8, 1, 1, b'e', 1, b'm', 2, 0, 1]);
        m.extend_from_slice(&[5, 4, 1, 0x01, 1, 8]);
        m.extend_from_slice(&[7, 5, 1, 1, b'm', 2, 0]);
        let p = prepare(&m, 1 << 20, limit).unwrap();
        assert_eq!((p.reserve, p.hidden), (8 * PAGE, 8 * PAGE));
        assert_eq!(weight(&p.bytes), (8 * PAGE, 8 * PAGE));
    }

    #[test]
    fn a_module_too_big_or_with_unknown_limits_is_refused_and_a_malformed_one_left_to_v8() {
        assert!(prepare(&module(&[0x00, 1]), 10, 0).unwrap_err().contains("over this world's bound"));
        // custom page sizes (flag 0x08): refused, not passed on unclamped
        assert!(prepare(&module(&[0x08, 1, 16]), 1 << 20, 1 << 30).unwrap_err().contains("limits flags 0x08"));
        // a truncated memory section, a LEB128 with stray bits, shared without a maximum, not a module: unchanged
        for bad in [module(&[0x01, 1]), module(&[0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0x7F]), module(&[0x02, 1]), b"\0asm\x02\0\0\0".to_vec()] {
            assert_eq!(prepare(&bad, 1 << 20, 1 << 30).unwrap().bytes, bad);
        }
    }

    /// A small xorshift generator, so that a failure can be run again from its seed.
    struct Rng(u64);
    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }
    }

    #[test]
    fn forged_modules_never_get_a_memory_past_the_limit_seeded() {
        let mut rng = Rng(0x5EED_0F_0A_57_u64);
        let limit = 256 * PAGE;
        for round in 0..20000 {
            let mut m = match rng.next() % 3 {
                0 => module(&[(rng.next() % 8) as u8, (rng.next() % 128) as u8, (rng.next() % 128) as u8, 0x80, 1]),
                1 => module(&[0x00, 0x80 | (rng.next() % 128) as u8, (rng.next() % 4) as u8]),
                _ => (0..rng.next() % 64).map(|_| rng.next() as u8).collect(),
            };
            // Bytes flipped, cut or added anywhere.
            for _ in 0..rng.next() % 4 {
                if m.is_empty() {
                    break;
                }
                let at = (rng.next() as usize) % m.len();
                match rng.next() % 3 {
                    0 => m[at] = rng.next() as u8,
                    1 => m.truncate(at),
                    _ => m.insert(at, rng.next() as u8),
                }
            }
            let Ok(p) = prepare(&m, 1 << 20, limit) else { continue };
            // Whatever came out, every memory it defines (when it has a readable memory section) is within the limit.
            if p.bytes != m {
                for (flags, min, max) in memories(&p.bytes).unwrap_or_else(|| panic!("round {round}: unreadable output")) {
                    assert!(flags & 1 == 1 && max.unwrap() <= (limit / PAGE).max(min), "round {round}: {flags} {min} {max:?}");
                }
            } else if let Some(ms) = memories(&m) {
                for (flags, min, max) in ms {
                    if flags & 0x03 == 0x02 {
                        continue; // invalid: V8 refuses it
                    }
                    assert!(max.is_some_and(|x| x <= (limit / PAGE).max(min)), "round {round}: unclamped {flags} {min} {max:?}");
                }
            }
        }
    }
}
