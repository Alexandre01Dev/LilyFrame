//! What the bridge does to a WebAssembly module before V8 compiles it (the V8 bridge: src/v8world.rs, src/wasm.js):
//! the module's size against the world's bound, and the maximum of every memory the module defines brought within what
//! the world can still reserve (a memory declared without a maximum is given one); and what an instance reserves (its
//! memories at their maximum), which the world must have room for when the instance is made. Nothing else in the module changes. A memory this reader does not understand (limits flags it does
//! not know) makes it refuse the module rather than pass it on unclamped; a module that is malformed before or inside
//! its memory section is passed on as it is, for V8 to refuse it with its own message (V8 reads the same bytes the
//! same way or more strictly: section sizes, LEB128 integers of at most 5 or 10 bytes with no stray bits).
//!
//! Engine-independent: compiled in every bridge, so its tests run without V8.

pub const PAGE: u64 = 65536;

/// The module made ready, and what each of its instances reserves in the world's memory: the memories the module
/// defines, at their maximum (V8 commits pages only as a memory grows, but nothing outside the module sees it grow).
#[derive(Debug)]
pub struct Prepared {
    pub bytes: Vec<u8>,
    pub reserve: u64,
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

/// How far a memory may reserve: `room` bytes at most (0: no limit, nothing changed), and with `growth` its initial size
/// doubled or that many bytes more than it, whichever is more (0: no such bound). A memory's maximum is what it
/// declares, brought within those, and never below its initial size.
#[derive(Clone, Copy, Debug)]
pub struct Clamp {
    pub room: u64,
    pub growth: u64,
}

impl Clamp {
    pub const NONE: Clamp = Clamp { room: 0, growth: 0 };

    /// Within `room` bytes only.
    pub fn room(room: u64) -> Clamp {
        Clamp { room, growth: 0 }
    }

    /// The most pages a memory of `min` pages may reserve.
    pub fn pages(&self, min: u64) -> u64 {
        let room = (self.room / PAGE).max(1);
        let cap = if self.growth > 0 { room.min(min.saturating_mul(2).max(min.saturating_add(self.growth / PAGE))) } else { room };
        cap.max(min)
    }
}

/// The module made ready for V8 under the world's bounds: at most `max_module` bytes (else an error), and each memory it
/// defines with a maximum within `clamp`.
pub fn prepare(module: &[u8], max_module: usize, clamp: Clamp) -> Result<Prepared, String> {
    let max_memory = clamp.room;
    if module.len() > max_module {
        return Err(format!(
            "the module is {} bytes, over this world's bound of {} bytes (LFJS_WASM_MODULE_MB)",
            module.len(),
            max_module
        ));
    }
    let unchanged = || Ok(Prepared { bytes: module.to_vec(), reserve: 0 });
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
    let mut reserve = 0u64;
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
            if m.flags & 0x03 == 0x02 {
                // Shared without a maximum is invalid: V8 refuses it, and it is not made valid here.
                return unchanged();
            }
            // The implementation's own ceiling when the module sets none: 65536 pages (4 GB), 2^48 for memory64.
            let declared = m.max.unwrap_or(if m.flags & 0x04 != 0 { 1 << 48 } else { 65536 });
            let max = if max_memory == 0 { declared } else { declared.min(clamp.pages(m.min)) };
            let flags = if max_memory == 0 { m.flags } else { m.flags | 0x01 };
            if Some(max) != m.max || flags != m.flags {
                changed = true;
            }
            reserve = reserve.saturating_add(max.saturating_mul(PAGE));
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
    if rewritten.is_empty() {
        return Ok(Prepared { bytes: module.to_vec(), reserve });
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
    Ok(Prepared { bytes: out, reserve })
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

/// What an instance of a compiled module reserves (`Prepared::reserve`), from the bytes it was compiled from (their
/// maxima already brought within the limit when it was prepared).
pub fn weight(module: &[u8]) -> u64 {
    prepare(module, usize::MAX, Clamp::NONE).map_or(0, |p| p.reserve)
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
        let p = prepare(&module(&[0x00, 2]), 1 << 20, Clamp::room(limit)).unwrap();
        assert_eq!(memories(&p.bytes).unwrap(), vec![(0x01, 2, Some(1024))]);
        assert_eq!(p.reserve, 1024 * PAGE);
        let p = prepare(&module(&[0x01, 1, 0x80, 0x80, 0x04]), 1 << 20, Clamp::room(limit)).unwrap(); // max 65536
        assert_eq!(memories(&p.bytes).unwrap(), vec![(0x01, 1, Some(1024))]);
        // A maximum within the limit, and no limit at all: the module as it was.
        let original = module(&[0x01, 1, 10]);
        assert_eq!(prepare(&original, 1 << 20, Clamp::room(limit)).unwrap().bytes, original);
        let original = module(&[0x00, 3]);
        assert_eq!(prepare(&original, 1 << 20, Clamp::NONE).unwrap().bytes, original);
        // An initial size over the limit keeps its maximum at its initial size (the instance is refused when made).
        let p = prepare(&module(&[0x01, 0x80, 0x10, 0x80, 0x20]), 1 << 20, Clamp::room(limit)).unwrap(); // min 2048, max 4096
        assert_eq!(memories(&p.bytes).unwrap(), vec![(0x01, 2048, Some(2048))]);
        // Shared and 64-bit memories too.
        let p = prepare(&module(&[0x03, 1, 0x80, 0x80, 0x04]), 1 << 20, Clamp::room(limit)).unwrap();
        assert_eq!(memories(&p.bytes).unwrap(), vec![(0x03, 1, Some(1024))]);
        let p = prepare(&module(&[0x04, 1]), 1 << 20, Clamp::room(limit)).unwrap();
        assert_eq!(memories(&p.bytes).unwrap(), vec![(0x05, 1, Some(1024))]);
        // The sections after it come through.
        assert!(p.bytes.ends_with(&[0, 5, 4, b'n', b'o', b't', b'e']));
    }

    #[test]
    fn a_memory_may_grow_to_twice_its_size_or_by_its_allowance_within_half_the_room() {
        let c = Clamp { room: 1000 * PAGE, growth: 64 * PAGE };
        assert_eq!(c.pages(0), 64);
        assert_eq!(c.pages(10), 74);
        assert_eq!(c.pages(100), 200);
        assert_eq!(c.pages(600), 1000);
        assert_eq!(c.pages(2000), 2000);
        let p = prepare(&module(&[0x00, 10]), 1 << 20, c).unwrap();
        assert_eq!(memories(&p.bytes).unwrap(), vec![(0x01, 10, Some(74))]);
        assert_eq!(p.reserve, 74 * PAGE);
        // A smaller maximum declared stays.
        let p = prepare(&module(&[0x01, 10, 20]), 1 << 20, c).unwrap();
        assert_eq!(p.reserve, 20 * PAGE);
    }

    #[test]
    fn an_instance_reserves_its_memories_at_their_maximum() {
        let limit = 1024 * PAGE;
        let p = prepare(&module(&[0x00, 2]), 1 << 20, Clamp::room(limit)).unwrap();
        assert_eq!(p.reserve, 1024 * PAGE);
        let p = prepare(&module(&[0x01, 2, 10]), 1 << 20, Clamp::room(limit)).unwrap();
        assert_eq!(p.reserve, 10 * PAGE);
        assert_eq!(weight(&p.bytes), 10 * PAGE);
        // An initial size over what may be reserved: reserved at its initial size (the instance is refused then).
        let p = prepare(&module(&[0x00, 0x80, 0x10]), 1 << 20, Clamp::room(limit)).unwrap();
        assert_eq!(p.reserve, 2048 * PAGE);
    }

    #[test]
    fn a_module_too_big_or_with_unknown_limits_is_refused_and_a_malformed_one_left_to_v8() {
        assert!(prepare(&module(&[0x00, 1]), 10, Clamp::NONE).unwrap_err().contains("over this world's bound"));
        // custom page sizes (flag 0x08): refused, not passed on unclamped
        assert!(prepare(&module(&[0x08, 1, 16]), 1 << 20, Clamp::room(1 << 30)).unwrap_err().contains("limits flags 0x08"));
        // a truncated memory section, a LEB128 with stray bits, shared without a maximum, not a module: unchanged
        for bad in [module(&[0x01, 1]), module(&[0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0x7F]), module(&[0x02, 1]), b"\0asm\x02\0\0\0".to_vec()] {
            assert_eq!(prepare(&bad, 1 << 20, Clamp::room(1 << 30)).unwrap().bytes, bad);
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
            let Ok(p) = prepare(&m, 1 << 20, Clamp::room(limit)) else { continue };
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
