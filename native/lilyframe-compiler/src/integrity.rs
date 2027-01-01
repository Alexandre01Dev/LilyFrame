//! What an element says its file is (`integrity`, W3C's Subresource Integrity): the hash of its bytes. Whoever reads a script or a style sheet for an
//! element that says one holds it to that, whatever brought the file (the network, a site's folder, an archive), and the file is none when it is another.
//!
//! Of several hashes the strongest kind alone counts, and one of that kind that is right is enough. What is no hash is as if it were not said: an
//! element that says nothing readable is held to nothing, as in Chromium.

use std::cell::RefCell;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Kind {
    Sha256,
    Sha384,
    Sha512,
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Kind::Sha256 => "SHA-256",
            Kind::Sha384 => "SHA-384",
            Kind::Sha512 => "SHA-512",
        }
    }

    pub fn digest(self, bytes: &[u8]) -> Vec<u8> {
        match self {
            Kind::Sha256 => sha256(bytes),
            _ => sha512(bytes, self == Kind::Sha384),
        }
    }
}

/// The hashes that count of what an element says: its strongest kind, and each of that kind. None: it says none.
pub fn said(metadata: &str) -> Option<(Kind, Vec<Vec<u8>>)> {
    let mut strongest: Option<(Kind, Vec<Vec<u8>>)> = None;
    for word in metadata.split([' ', '\t', '\n', '\r', '\u{c}']).filter(|w| !w.is_empty()) {
        // (What comes after a `?` are options, and there are none yet.)
        let word = word.split('?').next().unwrap_or_default();
        let Some((name, digest)) = word.split_once('-') else { continue };
        // (`SHA256` is none, and a hash too short or too long is one that no file has: Chromium's.)
        let kind = match name {
            "sha256" => Kind::Sha256,
            "sha384" => Kind::Sha384,
            "sha512" => Kind::Sha512,
            _ => continue,
        };
        let Some(digest) = bytes_of(digest).filter(|_| !digest.is_empty()) else { continue };
        match &mut strongest {
            Some((had, all)) if *had == kind => all.push(digest),
            Some((had, _)) if *had > kind => {}
            _ => strongest = Some((kind, vec![digest])),
        }
    }
    strongest
}

/// Base64's bytes, in either alphabet, with or without its `=`; None for anything else.
fn bytes_of(text: &str) -> Option<Vec<u8>> {
    let text = text.strip_suffix("==").or_else(|| text.strip_suffix('=')).unwrap_or(text);
    let (mut out, mut held, mut bits) = (Vec::with_capacity(64), 0u32, 0);
    for b in text.bytes() {
        let six = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => return None,
        };
        held = held << 6 | u32::from(six);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((held >> bits) as u8);
        }
    }
    Some(out)
}

fn base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for three in bytes.chunks(3) {
        let n = u32::from(three[0]) << 16 | u32::from(*three.get(1).unwrap_or(&0)) << 8 | u32::from(*three.get(2).unwrap_or(&0));
        for i in 0..4 {
            out.push(if i <= three.len() { LETTERS[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    out
}

/// Why `bytes`, the file at `address`, are not what an element says by `metadata`, in Chromium's words; None when they are, or when it says no hash.
pub fn refusal(metadata: &str, address: &str, bytes: &[u8]) -> Option<String> {
    let (kind, digests) = said(metadata)?;
    let is = kind.digest(bytes);
    (!digests.contains(&is)).then(|| {
        format!(
            "Failed to find a valid digest in the 'integrity' attribute for resource '{address}' with computed {} integrity '{}'. The resource has been blocked.",
            kind.name(),
            base64(&is)
        )
    })
}

/// Why a file of another origin that was not asked under CORS is not taken, whatever its hash: the page is not to learn by it what the file holds.
fn unreadable(address: &str) -> String {
    format!(
        "Subresource Integrity: The resource '{address}' has an integrity attribute, but the resource requires the request to be CORS enabled to check the integrity, and it is not. The resource has been blocked because the integrity cannot be enforced."
    )
}

thread_local! {
    /// What the element says that files are read for now, and whether it asks for them under CORS.
    static HELD: RefCell<Option<(String, bool)>> = const { RefCell::new(None) };
    /// Why the last file was refused, until somebody asks (`why`).
    static WHY: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// `read`, for an element that says what its file is: what reads it asks `holds`. `cors`: whether it is asked for under CORS (`crossorigin`).
pub fn held_to<R>(metadata: Option<&str>, cors: bool, read: impl FnOnce() -> R) -> R {
    struct Restore(Option<(String, bool)>);
    impl Drop for Restore {
        fn drop(&mut self) {
            HELD.set(self.0.take());
        }
    }
    let _restore = Restore(HELD.replace(metadata.filter(|m| said(m).is_some()).map(|m| (m.to_owned(), cors))));
    read()
}

/// Whether the bytes read at `address` are what the element they are read for says (`held_to`); not, `why` has it. `other`: the file is of another origin
/// than the page.
pub fn holds(address: &str, other: bool, bytes: &[u8]) -> bool {
    let why = HELD.with_borrow(|held| {
        let (metadata, cors) = held.as_ref()?;
        if other && !cors { Some(unreadable(address)) } else { refusal(metadata, address, bytes) }
    });
    let holds = why.is_none();
    if !holds {
        WHY.set(why);
    }
    holds
}

/// Why the last file was refused, in Chromium's words, once.
pub fn why() -> Option<String> {
    WHY.take()
}

/// Whether what is read now is held to a hash (`held_to`).
pub fn asks() -> bool {
    HELD.with_borrow(Option::is_some)
}

/// The message with its end as both hashes have it: a one bit, zeros, then its length in bits on `length` bytes, to a whole number of blocks.
fn padded(bytes: &[u8], block: usize, length: usize) -> Vec<u8> {
    let whole = bytes.len() / block * block;
    let mut end = bytes[whole..].to_vec();
    end.push(0x80);
    while end.len() % block != block - length {
        end.push(0);
    }
    end.extend(&(bytes.len() as u128 * 8).to_be_bytes()[16 - length..]);
    end
}

fn sha256(bytes: &[u8]) -> Vec<u8> {
    let mut h: [u32; 8] = [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19];
    let end = padded(bytes, 64, 8);
    for block in bytes.chunks_exact(64).chain(end.chunks_exact(64)) {
        let mut w = [0u32; 64];
        for (w, four) in w.iter_mut().zip(block.chunks_exact(4)) {
            *w = u32::from_be_bytes(four.try_into().unwrap());
        }
        for i in 16..64 {
            let a = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ w[i - 15] >> 3;
            let b = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ w[i - 2] >> 10;
            w[i] = w[i - 16].wrapping_add(a).wrapping_add(w[i - 7]).wrapping_add(b);
        }
        let mut v = h;
        for i in 0..64 {
            // (Its constants are the first 32 bits of the other's.)
            let a = (v[4].rotate_right(6) ^ v[4].rotate_right(11) ^ v[4].rotate_right(25)).wrapping_add(v[4] & v[5] ^ !v[4] & v[6]);
            let t = v[7].wrapping_add(a).wrapping_add((K[i] >> 32) as u32).wrapping_add(w[i]);
            let b = (v[0].rotate_right(2) ^ v[0].rotate_right(13) ^ v[0].rotate_right(22)).wrapping_add(v[0] & v[1] ^ v[0] & v[2] ^ v[1] & v[2]);
            v = [t.wrapping_add(b), v[0], v[1], v[2], v[3].wrapping_add(t), v[4], v[5], v[6]];
        }
        h.iter_mut().zip(v).for_each(|(h, v)| *h = h.wrapping_add(v));
    }
    h.iter().flat_map(|h| h.to_be_bytes()).collect()
}

fn sha512(bytes: &[u8], short: bool) -> Vec<u8> {
    let mut h: [u64; 8] = if short {
        [0xcbbb9d5dc1059ed8, 0x629a292a367cd507, 0x9159015a3070dd17, 0x152fecd8f70e5939, 0x67332667ffc00b31, 0x8eb44a8768581511, 0xdb0c2e0d64f98fa7, 0x47b5481dbefa4fa4]
    } else {
        [0x6a09e667f3bcc908, 0xbb67ae8584caa73b, 0x3c6ef372fe94f82b, 0xa54ff53a5f1d36f1, 0x510e527fade682d1, 0x9b05688c2b3e6c1f, 0x1f83d9abfb41bd6b, 0x5be0cd19137e2179]
    };
    let end = padded(bytes, 128, 16);
    for block in bytes.chunks_exact(128).chain(end.chunks_exact(128)) {
        let mut w = [0u64; 80];
        for (w, eight) in w.iter_mut().zip(block.chunks_exact(8)) {
            *w = u64::from_be_bytes(eight.try_into().unwrap());
        }
        for i in 16..80 {
            let a = w[i - 15].rotate_right(1) ^ w[i - 15].rotate_right(8) ^ w[i - 15] >> 7;
            let b = w[i - 2].rotate_right(19) ^ w[i - 2].rotate_right(61) ^ w[i - 2] >> 6;
            w[i] = w[i - 16].wrapping_add(a).wrapping_add(w[i - 7]).wrapping_add(b);
        }
        let mut v = h;
        for i in 0..80 {
            let a = (v[4].rotate_right(14) ^ v[4].rotate_right(18) ^ v[4].rotate_right(41)).wrapping_add(v[4] & v[5] ^ !v[4] & v[6]);
            let t = v[7].wrapping_add(a).wrapping_add(K[i]).wrapping_add(w[i]);
            let b = (v[0].rotate_right(28) ^ v[0].rotate_right(34) ^ v[0].rotate_right(39)).wrapping_add(v[0] & v[1] ^ v[0] & v[2] ^ v[1] & v[2]);
            v = [t.wrapping_add(b), v[0], v[1], v[2], v[3].wrapping_add(t), v[4], v[5], v[6]];
        }
        h.iter_mut().zip(v).for_each(|(h, v)| *h = h.wrapping_add(v));
    }
    let mut out: Vec<u8> = h.iter().flat_map(|h| h.to_be_bytes()).collect();
    out.truncate(if short { 48 } else { 64 });
    out
}

/// FIPS 180-4 §4.2.3: the fractional parts of the cube roots of the first eighty primes.
const K: [u64; 80] = [
    0x428a2f98d728ae22, 0x7137449123ef65cd, 0xb5c0fbcfec4d3b2f, 0xe9b5dba58189dbbc,
    0x3956c25bf348b538, 0x59f111f1b605d019, 0x923f82a4af194f9b, 0xab1c5ed5da6d8118,
    0xd807aa98a3030242, 0x12835b0145706fbe, 0x243185be4ee4b28c, 0x550c7dc3d5ffb4e2,
    0x72be5d74f27b896f, 0x80deb1fe3b1696b1, 0x9bdc06a725c71235, 0xc19bf174cf692694,
    0xe49b69c19ef14ad2, 0xefbe4786384f25e3, 0x0fc19dc68b8cd5b5, 0x240ca1cc77ac9c65,
    0x2de92c6f592b0275, 0x4a7484aa6ea6e483, 0x5cb0a9dcbd41fbd4, 0x76f988da831153b5,
    0x983e5152ee66dfab, 0xa831c66d2db43210, 0xb00327c898fb213f, 0xbf597fc7beef0ee4,
    0xc6e00bf33da88fc2, 0xd5a79147930aa725, 0x06ca6351e003826f, 0x142929670a0e6e70,
    0x27b70a8546d22ffc, 0x2e1b21385c26c926, 0x4d2c6dfc5ac42aed, 0x53380d139d95b3df,
    0x650a73548baf63de, 0x766a0abb3c77b2a8, 0x81c2c92e47edaee6, 0x92722c851482353b,
    0xa2bfe8a14cf10364, 0xa81a664bbc423001, 0xc24b8b70d0f89791, 0xc76c51a30654be30,
    0xd192e819d6ef5218, 0xd69906245565a910, 0xf40e35855771202a, 0x106aa07032bbd1b8,
    0x19a4c116b8d2d0c8, 0x1e376c085141ab53, 0x2748774cdf8eeb99, 0x34b0bcb5e19b48a8,
    0x391c0cb3c5c95a63, 0x4ed8aa4ae3418acb, 0x5b9cca4f7763e373, 0x682e6ff3d6b2b8a3,
    0x748f82ee5defb2fc, 0x78a5636f43172f60, 0x84c87814a1f0ab72, 0x8cc702081a6439ec,
    0x90befffa23631e28, 0xa4506cebde82bde9, 0xbef9a3f7b2c67915, 0xc67178f2e372532b,
    0xca273eceea26619c, 0xd186b8c721c0c207, 0xeada7dd6cde0eb1e, 0xf57d4f7fee6ed178,
    0x06f067aa72176fba, 0x0a637dc5a2c898a6, 0x113f9804bef90dae, 0x1b710b35131c471b,
    0x28db77f523047d84, 0x32caab7b40c72493, 0x3c9ebe0a15c9bebc, 0x431d67c49c100d4c,
    0x4cc5d4becb3e42b6, 0x597f299cfc657e2a, 0x5fcb6fab3ad6faec, 0x6c44198c4a475817,
];

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    /// FIPS 180-4's own examples, and lengths around the ends of their blocks.
    #[test]
    fn the_three_hashes_are_the_standards() {
        assert_eq!(hex(&Kind::Sha256.digest(b"abc")), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert_eq!(hex(&Kind::Sha256.digest(b"")), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        assert_eq!(hex(&Kind::Sha384.digest(b"abc")), "cb00753f45a35e8bb5a03d699ac65007272c32ab0eded1631a8b605a43ff5bed8086072ba1e7cc2358baeca134c825a7");
        assert_eq!(hex(&Kind::Sha512.digest(b"abc"))[..32], *"ddaf35a193617abacc417349ae204131");
        for (length, small, middle, large) in [
            (55, "81afe5b788dc2ce1", "a1870e5e4818b0a3", "19910fbb344bf574"),
            (56, "2aba54f0ac632420", "728f7264fde2c46b", "87fffcf68777e021"),
            (63, "733d3d4ee79ee671", "7e874bc2979240a2", "a2df1363c3caa5f2"),
            (64, "79322907b3e9d013", "1c86511a3851b57a", "afba2b1a4441b233"),
            (65, "d85c007c6eb440f0", "8a08300821547268", "2cbdc26833af6d9d"),
            (111, "b41ae5233b9ec35d", "2d39d5e0ed0fd40c", "df79e18538ec8212"),
            (112, "0949563bc78e5ccd", "babc028556f2216d", "d7377bc7047400da"),
            (119, "6c87eedf096b345d", "6d1e1d4b4b09b453", "1efae71e30c3bdc6"),
            (120, "42500cf6a1e3936d", "1ceee1153e653990", "ad2a8e4e76a1d9ee"),
            (127, "68f6ff710276900c", "d93a1b0c55394b85", "82b7fc0e1e5d1bb8"),
            (128, "489d55fea9a73af3", "8d22d1dc71336ac6", "eb5119a4c3e176a3"),
            (129, "4e1556b2e9a50a3c", "97c3840582af9f00", "06e68bf71185b1fd"),
            (1000, "6b0df76627243d09", "12989fa854607a6c", "5c9833a6b6d14cab"),
        ] {
            let bytes: Vec<u8> = (0..length).map(|i| (i * 7 + length) as u8).collect();
            let all = [Kind::Sha256, Kind::Sha384, Kind::Sha512].map(|k| hex(&k.digest(&bytes))[..16].to_owned());
            assert_eq!(all, [small, middle, large], "{length} bytes");
        }
    }

    #[test]
    fn the_strongest_kind_said_alone_counts() {
        let is = |kind: Kind, text: &str| format!("{}-{}", kind.name().replace('-', "").to_lowercase(), base64(&kind.digest(text.as_bytes())));
        let (a, b) = (|k| is(k, "a"), |k| is(k, "b"));
        use Kind::*;
        for right in [
            String::new(), "nonsense".into(), "sha256-!!!".into(), "sha256-".into(), "md5-AAAA".into(), a(Sha256), a(Sha384), a(Sha512), b(Sha256).replace("sha", "SHA"),
            format!("{} {}", b(Sha256), a(Sha384)), format!("{}\n{}", b(Sha384), a(Sha384)), format!("sha512-! {}", a(Sha256)), a(Sha256) + "?an=option", format!("{},{}", a(Sha256), b(Sha256)),
            a(Sha256).replace('+', "-").replace('/', "_"), a(Sha256).trim_end_matches('=').into(),
        ] {
            assert_eq!(refusal(&right, "/f", b"a"), None, "{right}");
        }
        for wrong in [b(Sha256), "sha256-AAAA".into(), format!("sha512-AAAA {}", a(Sha256)), b(Sha256).trim_end_matches('=').into(), format!("{} {}", a(Sha256), b(Sha384)), format!("{} {}", b(Sha512), b(Sha512)), b(Sha256) + "?an=option", format!("sha512-! {}", b(Sha256))] {
            assert!(refusal(&wrong, "/f", b"a").is_some(), "{wrong}");
        }
        let why = refusal(&b(Sha256), "/f", b"a").unwrap();
        assert!(why.contains(&base64(&Sha256.digest(b"a"))) && why.contains("SHA-256"), "{why}");
        held_to(Some(&b(Sha256)), true, || assert!(asks() && !holds("/f", false, b"a") && holds("/f", true, b"b")));
        assert!(super::why().is_some_and(|w| w == why) && super::why().is_none());
        // (Another origin's, asked without CORS, is not looked at: whether it is the one said is not the page's to know.)
        held_to(Some(&b(Sha256)), false, || assert!(!holds("https://b.test/f", true, b"b") && super::why().is_some_and(|w| w.contains("CORS"))));
        assert!(!asks() && holds("/f", true, b"a"));
    }
}
