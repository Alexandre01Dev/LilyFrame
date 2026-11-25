//! Deflate (RFC 1951) in a zlib stream (RFC 1950), for the PNG encoder: LZ77 over a 32 KB window (hash chains, one
//! step of lazy matching), each block written with whichever of stored, fixed or dynamic Huffman codes is smallest.
//! No crate: the bridge has none.

const WINDOW: usize = 32768;
const MIN_MATCH: usize = 3;
const MAX_MATCH: usize = 258;
const HASH_BITS: u32 = 15;
/// How many earlier places with the same 3-byte hash are tried (zlib's level 6 tries 128; this is between 4 and 6).
const MAX_CHAIN: usize = 48;
/// A match this long is taken at once, without looking one byte further.
const NICE: usize = 128;
/// A longer match does not put the places it covers into the chains (zlib's max_insert_length idea): long runs of a
/// transparent or flat canvas stay fast.
const MAX_INSERT: usize = 32;
/// Symbols per block.
const BLOCK_SYMBOLS: usize = 1 << 15;
const NONE: u32 = u32::MAX;

const LEN_BASE: [u16; 29] = [3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 258];
const LEN_EXTRA: [u8; 29] = [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0];
const DIST_BASE: [u16; 30] =
    [1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537, 2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577];
const DIST_EXTRA: [u8; 30] = [0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13];
/// The order the code length code lengths are sent in.
const CL_ORDER: [usize; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];

/// The length code (0..29, for symbols 257..285) of a match length 3..=258.
fn len_code(length: usize) -> usize {
    if length == 258 {
        return 28;
    }
    let v = (length - 3) as u32;
    if v < 8 {
        return v as usize;
    }
    let bits = 31 - v.leading_zeros();
    (4 * (bits - 1) + ((v >> (bits - 2)) & 3)) as usize
}

/// The distance code (0..30) of a distance 1..=32768.
fn dist_code(distance: usize) -> usize {
    let d = (distance - 1) as u32;
    if d < 4 {
        return d as usize;
    }
    let bits = 31 - d.leading_zeros();
    (2 * bits + ((d >> (bits - 1)) & 1)) as usize
}

/// Bits written least significant first, as deflate packs them.
struct Bits {
    out: Vec<u8>,
    acc: u64,
    n: u32,
}

impl Bits {
    fn put(&mut self, value: u32, count: u32) {
        debug_assert!(count <= 32 && (count == 32 || value >> count == 0));
        self.acc |= (value as u64) << self.n;
        self.n += count;
        while self.n >= 8 {
            self.out.push(self.acc as u8);
            self.acc >>= 8;
            self.n -= 8;
        }
    }

    /// To the next byte, with zero bits.
    fn align(&mut self) {
        if self.n > 0 {
            self.out.push(self.acc as u8);
            self.acc = 0;
            self.n = 0;
        }
    }
}

/// One LZ77 symbol: a literal byte (`distance` 0) or a match.
#[derive(Clone, Copy)]
struct Symbol {
    value: u16,
    distance: u16,
}

/// The lengths of a Huffman code for these frequencies, none longer than `limit` (the counts of the optimal code's
/// lengths brought under the limit as JPEG's Annex K.3 does, then given to the symbols by frequency).
pub(crate) fn huffman_lengths(freq: &[u32], limit: usize) -> Vec<u8> {
    use std::cmp::Reverse;
    use std::collections::BinaryHeap;
    let mut lengths = vec![0u8; freq.len()];
    let mut leaves: Vec<(u32, usize)> = freq.iter().enumerate().filter(|&(_, &f)| f > 0).map(|(s, &f)| (f, s)).collect();
    match leaves.len() {
        0 => return lengths,
        1 => {
            lengths[leaves[0].1] = 1;
            return lengths;
        }
        _ => {}
    }
    let k = leaves.len();
    let mut parent = vec![0usize; 2 * k - 1];
    let mut heap: BinaryHeap<Reverse<(u64, usize)>> = leaves.iter().enumerate().map(|(i, &(f, _))| Reverse((f as u64, i))).collect();
    let mut next = k;
    while heap.len() > 1 {
        let Reverse((w1, a)) = heap.pop().unwrap();
        let Reverse((w2, b)) = heap.pop().unwrap();
        parent[a] = next;
        parent[b] = next;
        heap.push(Reverse((w1 + w2, next)));
        next += 1;
    }
    let root = next - 1;
    // A node's parent is made after it: depths from the root down.
    let mut depth = vec![0usize; 2 * k - 1];
    for node in (0..root).rev() {
        depth[node] = depth[parent[node]] + 1;
    }
    let deepest = depth[..k].iter().copied().max().unwrap_or(1);
    let mut count = vec![0usize; deepest.max(limit) + 1];
    for &d in &depth[..k] {
        count[d] += 1;
    }
    for i in (limit + 1..=deepest).rev() {
        while count[i] > 0 {
            // Two leaves at depth i (siblings) go: one takes their parent's place, the other and a shallower leaf hang
            // below that leaf's place. The Kraft sum stays 1.
            let mut j = i - 2;
            while count[j] == 0 {
                j -= 1;
            }
            count[i] -= 2;
            count[i - 1] += 1;
            count[j + 1] += 2;
            count[j] -= 1;
        }
    }
    leaves.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    let mut it = leaves.iter();
    for (len, &c) in count.iter().enumerate().take(limit + 1).skip(1) {
        for _ in 0..c {
            lengths[it.next().unwrap().1] = len as u8;
        }
    }
    lengths
}

/// The canonical codes of these lengths (RFC 1951 3.2.2), bit-reversed for writing least significant bit first.
fn canonical(lengths: &[u8]) -> Vec<u16> {
    let mut bl_count = [0u16; 16];
    for &l in lengths {
        bl_count[l as usize] += 1;
    }
    bl_count[0] = 0;
    let mut next = [0u16; 16];
    let mut code = 0u16;
    for bits in 1..16 {
        code = (code + bl_count[bits - 1]) << 1;
        next[bits] = code;
    }
    lengths
        .iter()
        .map(|&l| {
            if l == 0 {
                return 0;
            }
            let c = next[l as usize];
            next[l as usize] += 1;
            c.reverse_bits() >> (16 - l)
        })
        .collect()
}

/// At least two symbols with a code (zlib does the same: a code of one symbol, or none, trips some decoders).
fn at_least_two(freq: &mut [u32]) {
    let mut used = freq.iter().filter(|&&f| f > 0).count();
    for f in freq.iter_mut() {
        if used >= 2 {
            break;
        }
        if *f == 0 {
            *f = 1;
            used += 1;
        }
    }
}

/// The code lengths of the literal/length and distance codes as code length symbols (0..18) and their extra bits.
fn run_lengths(lengths: &[u8]) -> Vec<(u8, u8)> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < lengths.len() {
        let v = lengths[i];
        let mut run = 1;
        while i + run < lengths.len() && lengths[i + run] == v {
            run += 1;
        }
        i += run;
        if v == 0 {
            while run >= 11 {
                let n = run.min(138);
                out.push((18, (n - 11) as u8));
                run -= n;
            }
            if run >= 3 {
                out.push((17, (run - 3) as u8));
                run = 0;
            }
            for _ in 0..run {
                out.push((0, 0));
            }
        } else {
            out.push((v, 0));
            run -= 1;
            while run >= 3 {
                let n = run.min(6);
                out.push((16, (n - 3) as u8));
                run -= n;
            }
            for _ in 0..run {
                out.push((v, 0));
            }
        }
    }
    out
}

const CL_EXTRA: [u32; 19] = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 3, 7];

fn fixed_lengths() -> (Vec<u8>, Vec<u8>) {
    let mut lit = vec![8u8; 288];
    for l in lit.iter_mut().take(256).skip(144) {
        *l = 9;
    }
    for l in lit.iter_mut().take(280).skip(256) {
        *l = 7;
    }
    (lit, vec![5u8; 30])
}

/// A block's symbols in codes of these lengths: (bits, written by `write`).
fn symbols_cost(symbols: &[Symbol], lit: &[u8], dist: &[u8]) -> u64 {
    let mut bits = lit[256] as u64;
    for s in symbols {
        if s.distance == 0 {
            bits += lit[s.value as usize] as u64;
        } else {
            let lc = len_code(s.value as usize);
            let dc = dist_code(s.distance as usize);
            bits += (lit[257 + lc] + LEN_EXTRA[lc] + dist[dc] + DIST_EXTRA[dc]) as u64;
        }
    }
    bits
}

fn write_symbols(bits: &mut Bits, symbols: &[Symbol], lit: &[u8], lit_codes: &[u16], dist: &[u8], dist_codes: &[u16]) {
    for s in symbols {
        if s.distance == 0 {
            let v = s.value as usize;
            bits.put(lit_codes[v] as u32, lit[v] as u32);
        } else {
            let length = s.value as usize;
            let lc = len_code(length);
            bits.put(lit_codes[257 + lc] as u32, lit[257 + lc] as u32);
            if LEN_EXTRA[lc] > 0 {
                bits.put((length - LEN_BASE[lc] as usize) as u32, LEN_EXTRA[lc] as u32);
            }
            let distance = s.distance as usize;
            let dc = dist_code(distance);
            bits.put(dist_codes[dc] as u32, dist[dc] as u32);
            if DIST_EXTRA[dc] > 0 {
                bits.put((distance - DIST_BASE[dc] as usize) as u32, DIST_EXTRA[dc] as u32);
            }
        }
    }
    bits.put(lit_codes[256] as u32, lit[256] as u32);
}

/// The block of `symbols`, which stand for `raw`, in its smallest form.
fn write_block(bits: &mut Bits, symbols: &[Symbol], raw: &[u8], last: bool) {
    // Dynamic codes.
    let mut lit_freq = vec![0u32; 286];
    let mut dist_freq = vec![0u32; 30];
    lit_freq[256] = 1;
    for s in symbols {
        if s.distance == 0 {
            lit_freq[s.value as usize] += 1;
        } else {
            lit_freq[257 + len_code(s.value as usize)] += 1;
            dist_freq[dist_code(s.distance as usize)] += 1;
        }
    }
    at_least_two(&mut lit_freq);
    at_least_two(&mut dist_freq);
    let lit = huffman_lengths(&lit_freq, 15);
    let dist = huffman_lengths(&dist_freq, 15);
    let hlit = 257.max(lit.iter().rposition(|&l| l > 0).map_or(0, |i| i + 1));
    let hdist = 1.max(dist.iter().rposition(|&l| l > 0).map_or(0, |i| i + 1));
    let mut all = lit[..hlit].to_vec();
    all.extend_from_slice(&dist[..hdist]);
    let runs = run_lengths(&all);
    let mut cl_freq = vec![0u32; 19];
    for &(s, _) in &runs {
        cl_freq[s as usize] += 1;
    }
    at_least_two(&mut cl_freq);
    let cl = huffman_lengths(&cl_freq, 7);
    let hclen = 4.max(CL_ORDER.iter().rposition(|&s| cl[s] > 0).map_or(0, |i| i + 1));
    let mut dynamic = 3 + 5 + 5 + 4 + 3 * hclen as u64;
    for &(s, _) in &runs {
        dynamic += cl[s as usize] as u64 + CL_EXTRA[s as usize] as u64;
    }
    dynamic += symbols_cost(symbols, &lit, &dist);
    // Fixed codes.
    let (fixed_lit, fixed_dist) = fixed_lengths();
    let fixed = 3 + symbols_cost(symbols, &fixed_lit, &fixed_dist);
    // Stored: each piece of at most 65535 bytes, from a byte boundary.
    let pieces = raw.len().div_ceil(65535).max(1) as u64;
    let stored = pieces * (3 + 7 + 32) + 8 * raw.len() as u64;
    if stored <= dynamic && stored <= fixed {
        let mut chunks: Vec<&[u8]> = raw.chunks(65535).collect();
        if chunks.is_empty() {
            chunks.push(&[]);
        }
        let n = chunks.len();
        for (i, chunk) in chunks.into_iter().enumerate() {
            bits.put((last && i + 1 == n) as u32, 1);
            bits.put(0, 2);
            bits.align();
            let len = chunk.len() as u16;
            bits.put(len as u32, 16);
            bits.put(!len as u32, 16);
            bits.out.extend_from_slice(chunk);
        }
        return;
    }
    if fixed <= dynamic {
        bits.put(last as u32, 1);
        bits.put(1, 2);
        let (lc, dc) = (canonical(&fixed_lit), canonical(&fixed_dist));
        write_symbols(bits, symbols, &fixed_lit, &lc, &fixed_dist, &dc);
        return;
    }
    bits.put(last as u32, 1);
    bits.put(2, 2);
    bits.put((hlit - 257) as u32, 5);
    bits.put((hdist - 1) as u32, 5);
    bits.put((hclen - 4) as u32, 4);
    for &s in &CL_ORDER[..hclen] {
        bits.put(cl[s] as u32, 3);
    }
    let cl_codes = canonical(&cl);
    for &(s, extra) in &runs {
        bits.put(cl_codes[s as usize] as u32, cl[s as usize] as u32);
        if CL_EXTRA[s as usize] > 0 {
            bits.put(extra as u32, CL_EXTRA[s as usize]);
        }
    }
    let (lc, dc) = (canonical(&lit), canonical(&dist));
    write_symbols(bits, symbols, &lit, &lc, &dist, &dc);
}

/// The places seen so far, by the hash of the three bytes at each: the latest in `head`, each one's previous in `prev`.
struct Chains {
    head: Vec<u32>,
    prev: Vec<u32>,
}

impl Chains {
    fn hash(data: &[u8], i: usize) -> usize {
        let v = data[i] as u32 | (data[i + 1] as u32) << 8 | (data[i + 2] as u32) << 16;
        (v.wrapping_mul(0x9E37_79B1) >> (32 - HASH_BITS)) as usize
    }

    fn insert(&mut self, data: &[u8], i: usize) {
        if i + MIN_MATCH > data.len() {
            return;
        }
        let h = Self::hash(data, i);
        self.prev[i & (WINDOW - 1)] = self.head[h];
        self.head[h] = i as u32;
    }

    /// The longest earlier match for the bytes at `i` (length, distance), or a length under MIN_MATCH.
    fn find(&self, data: &[u8], i: usize) -> (usize, usize) {
        if i + MIN_MATCH > data.len() {
            return (0, 0);
        }
        let max = (data.len() - i).min(MAX_MATCH);
        let (mut best, mut best_distance) = (0usize, 0usize);
        let mut candidate = self.head[Self::hash(data, i)];
        let mut tries = MAX_CHAIN;
        while candidate != NONE && tries > 0 {
            let c = candidate as usize;
            if c >= i || i - c > WINDOW {
                break;
            }
            if data[c + best] == data[i + best] || best == 0 {
                let mut n = 0;
                while n < max && data[c + n] == data[i + n] {
                    n += 1;
                }
                if n > best {
                    best = n;
                    best_distance = i - c;
                    if n >= max || n >= NICE {
                        break;
                    }
                }
            }
            let next = self.prev[c & (WINDOW - 1)];
            // (a slot written over by a newer place: the chain ends)
            if next != NONE && next as usize >= c {
                break;
            }
            candidate = next;
            tries -= 1;
        }
        (best, best_distance)
    }
}

/// The places a match covered (from `from` to `end`) put into the chains: all of them for a short match, the last few
/// of a long one (so that the next match is found close by, its distance cheap to write).
fn insert_covered(chains: &mut Chains, data: &[u8], from: usize, end: usize, length: usize) {
    let start = if length <= MAX_INSERT { from } else { from.max(end.saturating_sub(MIN_MATCH)) };
    for j in start..end {
        chains.insert(data, j);
    }
}

/// Raw deflate of `data`.
pub fn deflate(data: &[u8]) -> Vec<u8> {
    let mut bits = Bits { out: Vec::with_capacity(data.len() / 4 + 64), acc: 0, n: 0 };
    let mut chains = Chains { head: vec![NONE; 1 << HASH_BITS], prev: vec![NONE; WINDOW] };
    let mut symbols: Vec<Symbol> = Vec::with_capacity(BLOCK_SYMBOLS + 2);
    let mut block_start = 0usize;
    let n = data.len();
    let mut i = 0usize;
    // A match found at i - 1, not written yet: whether the one at i is longer decides.
    let mut pending: Option<(usize, usize)> = None;
    let literal = |symbols: &mut Vec<Symbol>, b: u8| symbols.push(Symbol { value: b as u16, distance: 0 });
    let matched = |symbols: &mut Vec<Symbol>, length: usize, distance: usize| {
        symbols.push(Symbol { value: length as u16, distance: distance as u16 })
    };
    while i < n {
        if symbols.len() >= BLOCK_SYMBOLS && pending.is_none() {
            write_block(&mut bits, &symbols, &data[block_start..i], false);
            symbols.clear();
            block_start = i;
        }
        let (length, distance) = chains.find(data, i);
        chains.insert(data, i);
        if let Some((plen, pdist)) = pending.take() {
            if length <= plen {
                matched(&mut symbols, plen, pdist);
                let end = i - 1 + plen;
                insert_covered(&mut chains, data, i + 1, end, plen);
                i = end;
                continue;
            }
            literal(&mut symbols, data[i - 1]);
        }
        if length >= MIN_MATCH {
            if length >= NICE {
                matched(&mut symbols, length, distance);
                let end = i + length;
                insert_covered(&mut chains, data, i + 1, end, length);
                i = end;
                continue;
            }
            pending = Some((length, distance));
        } else {
            literal(&mut symbols, data[i]);
        }
        i += 1;
    }
    if let Some((plen, pdist)) = pending {
        // (cannot happen: a match at n - 1 would be shorter than MIN_MATCH)
        matched(&mut symbols, plen, pdist);
    }
    write_block(&mut bits, &symbols, &data[block_start..], true);
    bits.align();
    bits.out
}

pub fn adler32(data: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for chunk in data.chunks(5552) {
        for &x in chunk {
            a += x as u32;
            b += a;
        }
        a %= 65521;
        b %= 65521;
    }
    (b << 16) | a
}

/// A zlib stream (RFC 1950) of `data`: its header, the deflate data, its Adler-32.
pub fn zlib(data: &[u8]) -> Vec<u8> {
    // CMF 0x78: deflate with a 32 KB window; FLG 0x9C: the default level, the check bits making the pair a multiple of 31.
    let mut out = vec![0x78, 0x9C];
    out.extend_from_slice(&deflate(data));
    out.extend_from_slice(&adler32(data).to_be_bytes());
    out
}

/// An inflater (RFC 1951) of its own, for the tests: none of its code is the encoder's.
#[cfg(test)]
pub mod inflate {
    struct In<'a> {
        data: &'a [u8],
        pos: usize,
        acc: u64,
        n: u32,
    }

    impl In<'_> {
        fn bits(&mut self, count: u32) -> Result<u32, String> {
            while self.n < count {
                let b = *self.data.get(self.pos).ok_or("the data ends early")?;
                self.pos += 1;
                self.acc |= (b as u64) << self.n;
                self.n += 8;
            }
            let v = (self.acc & ((1u64 << count) - 1)) as u32;
            self.acc >>= count;
            self.n -= count;
            Ok(v)
        }
    }

    /// A decoding table: (length, symbol) pairs sorted by code, read bit by bit (slow and plain).
    struct Code {
        counts: [u16; 16],
        symbols: Vec<u16>,
    }

    impl Code {
        fn new(lengths: &[u8]) -> Result<Code, String> {
            let mut counts = [0u16; 16];
            for &l in lengths {
                counts[l as usize] += 1;
            }
            counts[0] = 0;
            let mut left = 1i32;
            for &c in &counts[1..] {
                left = (left << 1) - c as i32;
                if left < 0 {
                    return Err("an over-subscribed code".into());
                }
            }
            let mut offs = [0u16; 16];
            for i in 1..15 {
                offs[i + 1] = offs[i] + counts[i];
            }
            let mut symbols = vec![0u16; lengths.len()];
            for (s, &l) in lengths.iter().enumerate() {
                if l != 0 {
                    symbols[offs[l as usize] as usize] = s as u16;
                    offs[l as usize] += 1;
                }
            }
            Ok(Code { counts, symbols })
        }

        fn decode(&self, input: &mut In) -> Result<u16, String> {
            let (mut code, mut first, mut index) = (0i32, 0i32, 0i32);
            for len in 1..16 {
                code |= input.bits(1)? as i32;
                let count = self.counts[len] as i32;
                if code - count < first {
                    return Ok(self.symbols[(index + (code - first)) as usize]);
                }
                index += count;
                first += count;
                first <<= 1;
                code <<= 1;
            }
            Err("a code that is none".into())
        }
    }

    const LBASE: [u16; 29] = [3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 258];
    const LEXT: [u32; 29] = [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0];
    const DBASE: [u16; 30] =
        [1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537, 2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577];
    const DEXT: [u32; 30] = [0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13];

    fn codes(input: &mut In, out: &mut Vec<u8>, lit: &Code, dist: &Code) -> Result<(), String> {
        loop {
            let s = lit.decode(input)?;
            if s < 256 {
                out.push(s as u8);
            } else if s == 256 {
                return Ok(());
            } else {
                let s = (s - 257) as usize;
                if s >= 29 {
                    return Err("a bad length symbol".into());
                }
                let len = LBASE[s] as usize + input.bits(LEXT[s])? as usize;
                let d = dist.decode(input)? as usize;
                if d >= 30 {
                    return Err("a bad distance symbol".into());
                }
                let distance = DBASE[d] as usize + input.bits(DEXT[d])? as usize;
                if distance > out.len() {
                    return Err("a distance before the start".into());
                }
                for _ in 0..len {
                    out.push(out[out.len() - distance]);
                }
            }
        }
    }

    pub fn inflate(data: &[u8]) -> Result<Vec<u8>, String> {
        let mut input = In { data, pos: 0, acc: 0, n: 0 };
        let mut out = Vec::new();
        loop {
            let last = input.bits(1)?;
            match input.bits(2)? {
                0 => {
                    input.acc = 0;
                    input.n = 0;
                    let p = input.pos;
                    if p + 4 > data.len() {
                        return Err("a stored block ends early".into());
                    }
                    let len = u16::from_le_bytes([data[p], data[p + 1]]) as usize;
                    let nlen = u16::from_le_bytes([data[p + 2], data[p + 3]]) as usize;
                    if len != !nlen & 0xFFFF {
                        return Err("a stored block's length and its complement differ".into());
                    }
                    if p + 4 + len > data.len() {
                        return Err("a stored block ends early".into());
                    }
                    out.extend_from_slice(&data[p + 4..p + 4 + len]);
                    input.pos = p + 4 + len;
                }
                1 => {
                    let mut l = vec![8u8; 288];
                    l[144..256].fill(9);
                    l[256..280].fill(7);
                    let (lit, dist) = (Code::new(&l)?, Code::new(&[5u8; 30])?);
                    codes(&mut input, &mut out, &lit, &dist)?;
                }
                2 => {
                    let hlit = input.bits(5)? as usize + 257;
                    let hdist = input.bits(5)? as usize + 1;
                    let hclen = input.bits(4)? as usize + 4;
                    let order = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];
                    let mut cl = [0u8; 19];
                    for &o in &order[..hclen] {
                        cl[o] = input.bits(3)? as u8;
                    }
                    let clc = Code::new(&cl)?;
                    let mut lengths = Vec::new();
                    while lengths.len() < hlit + hdist {
                        let s = clc.decode(&mut input)?;
                        match s {
                            0..=15 => lengths.push(s as u8),
                            16 => {
                                let prev = *lengths.last().ok_or("a repeat with nothing before")?;
                                for _ in 0..3 + input.bits(2)? {
                                    lengths.push(prev);
                                }
                            }
                            17 => lengths.extend(std::iter::repeat_n(0, 3 + input.bits(3)? as usize)),
                            _ => lengths.extend(std::iter::repeat_n(0, 11 + input.bits(7)? as usize)),
                        }
                    }
                    if lengths.len() != hlit + hdist {
                        return Err("the code lengths run past their count".into());
                    }
                    let (lit, dist) = (Code::new(&lengths[..hlit])?, Code::new(&lengths[hlit..])?);
                    codes(&mut input, &mut out, &lit, &dist)?;
                }
                _ => return Err("a block of type 3".into()),
            }
            if last == 1 {
                return Ok(out);
            }
        }
    }

    /// A zlib stream's data, its header and Adler-32 checked.
    pub fn unzlib(data: &[u8]) -> Result<Vec<u8>, String> {
        if data.len() < 6 || data[0] & 0x0F != 8 || (data[0] as u32 * 256 + data[1] as u32) % 31 != 0 {
            return Err("not a zlib stream".into());
        }
        let out = inflate(&data[2..data.len() - 4])?;
        let want = u32::from_be_bytes(data[data.len() - 4..].try_into().unwrap());
        if super::adler32(&out) != want {
            return Err("the Adler-32 differs".into());
        }
        Ok(out)
    }
}
