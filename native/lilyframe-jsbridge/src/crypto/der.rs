//! ASN.1 DER, as far as Web Crypto's key formats need it: SubjectPublicKeyInfo (spki), PrivateKeyInfo (pkcs8), PKCS #1's
//! RSAPublicKey and RSAPrivateKey, SEC 1's ECPrivateKey. An encoding, no cryptography: strict DER is read (definite
//! lengths in their shortest form, positive integers), and written the way Chrome and Node write it.

use super::{Curve, Error, Result, Secret, data_error, not_supported};

pub const TAG_INTEGER: u8 = 0x02;
pub const TAG_BIT_STRING: u8 = 0x03;
pub const TAG_OCTET_STRING: u8 = 0x04;
pub const TAG_NULL: u8 = 0x05;
pub const TAG_OID: u8 = 0x06;
pub const TAG_SEQUENCE: u8 = 0x30;
pub const TAG_CONTEXT_0: u8 = 0xa0;
pub const TAG_CONTEXT_1: u8 = 0xa1;

// The object identifiers' contents (their DER without tag and length).
pub const OID_EC_PUBLIC_KEY: &[u8] = &[0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01]; // 1.2.840.10045.2.1
pub const OID_EC_DH: &[u8] = &[0x2b, 0x81, 0x04, 0x01, 0x0c]; // 1.3.132.1.12 (id-ecDH, RFC 5480)
pub const OID_P256: &[u8] = &[0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07]; // 1.2.840.10045.3.1.7
pub const OID_P384: &[u8] = &[0x2b, 0x81, 0x04, 0x00, 0x22]; // 1.3.132.0.34
pub const OID_P521: &[u8] = &[0x2b, 0x81, 0x04, 0x00, 0x23]; // 1.3.132.0.35
pub const OID_RSA_ENCRYPTION: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x01]; // 1.2.840.113549.1.1.1

fn bad(what: &str) -> Error {
    data_error(format!("The key data is not valid DER ({what})."))
}

/// A cursor over DER values.
pub struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    pub fn new(data: &'a [u8]) -> Reader<'a> {
        Reader { data, pos: 0 }
    }

    pub fn is_empty(&self) -> bool {
        self.pos >= self.data.len()
    }

    pub fn peek(&self) -> Option<u8> {
        self.data.get(self.pos).copied()
    }

    /// The next value's contents, which must have this tag.
    pub fn read(&mut self, tag: u8) -> Result<&'a [u8]> {
        let (t, contents) = self.read_any()?;
        if t != tag {
            return Err(bad("unexpected tag"));
        }
        Ok(contents)
    }

    pub fn read_any(&mut self) -> Result<(u8, &'a [u8])> {
        let data = self.data;
        let mut i = self.pos;
        let tag = *data.get(i).ok_or_else(|| bad("truncated"))?;
        if tag & 0x1f == 0x1f {
            return Err(bad("high tag number"));
        }
        i += 1;
        let first = *data.get(i).ok_or_else(|| bad("truncated"))? as usize;
        i += 1;
        let length = if first < 0x80 {
            first
        } else {
            let count = first & 0x7f;
            if count == 0 || count > 4 {
                return Err(bad("length"));
            }
            let bytes = data.get(i..i + count).ok_or_else(|| bad("truncated"))?;
            i += count;
            if bytes[0] == 0 {
                return Err(bad("length not minimal"));
            }
            let n = bytes.iter().fold(0usize, |n, &b| (n << 8) | b as usize);
            if n < 0x80 {
                return Err(bad("length not minimal"));
            }
            n
        };
        let contents = data.get(i..i.checked_add(length).ok_or_else(|| bad("length"))?).ok_or_else(|| bad("truncated"))?;
        self.pos = i + length;
        Ok((tag, contents))
    }

    /// The end: nothing may follow.
    pub fn finish(&self) -> Result<()> {
        if self.is_empty() { Ok(()) } else { Err(bad("trailing data")) }
    }

    /// A non-negative INTEGER, big-endian without its leading zeros.
    pub fn unsigned(&mut self) -> Result<&'a [u8]> {
        let c = self.read(TAG_INTEGER)?;
        if c.is_empty() || c[0] & 0x80 != 0 {
            return Err(bad("integer"));
        }
        if c.len() > 1 && c[0] == 0 && c[1] & 0x80 == 0 {
            return Err(bad("integer not minimal"));
        }
        let skip = c.iter().take_while(|&&b| b == 0).count();
        Ok(&c[skip..])
    }

    pub fn small(&mut self) -> Result<u32> {
        let c = self.unsigned()?;
        if c.len() > 4 {
            return Err(bad("integer"));
        }
        Ok(c.iter().fold(0, |n, &b| (n << 8) | b as u32))
    }

    /// A BIT STRING without unused bits.
    pub fn bits(&mut self) -> Result<&'a [u8]> {
        let c = self.read(TAG_BIT_STRING)?;
        match c.split_first() {
            Some((0, rest)) => Ok(rest),
            _ => Err(bad("bit string")),
        }
    }
}

pub fn tlv(tag: u8, contents: &[u8]) -> Secret {
    let n = contents.len();
    // (its whole length reserved: no reallocation leaves a copy of a private number behind)
    let mut out = Secret(Vec::with_capacity(n + 6));
    out.0.push(tag);
    if n < 0x80 {
        out.0.push(n as u8);
    } else {
        let bytes = (n as u32).to_be_bytes();
        let skip = bytes.iter().take_while(|&&b| b == 0).count();
        out.0.push(0x80 | (4 - skip) as u8);
        out.0.extend_from_slice(&bytes[skip..]);
    }
    out.0.extend_from_slice(contents);
    out
}

pub fn sequence(parts: &[&[u8]]) -> Secret {
    tlv(TAG_SEQUENCE, &Secret(parts.concat()))
}

/// An INTEGER from big-endian unsigned bytes.
pub fn integer(value: &[u8]) -> Secret {
    let skip = value.iter().take_while(|&&b| b == 0).count();
    let value = &value[skip..];
    let mut c = Secret(Vec::with_capacity(value.len() + 1));
    if value.is_empty() || value[0] & 0x80 != 0 {
        c.0.push(0);
    }
    c.0.extend_from_slice(value);
    tlv(TAG_INTEGER, &c)
}

pub fn bit_string(value: &[u8]) -> Secret {
    let mut c = Secret(Vec::with_capacity(value.len() + 1));
    c.0.push(0);
    c.0.extend_from_slice(value);
    tlv(TAG_BIT_STRING, &c)
}

fn curve_oid(curve: Curve) -> &'static [u8] {
    match curve {
        Curve::P256 => OID_P256,
        Curve::P384 => OID_P384,
        Curve::P521 => OID_P521,
    }
}

fn curve_of_oid(oid: &[u8]) -> Result<Curve> {
    match oid {
        OID_P256 => Ok(Curve::P256),
        OID_P384 => Ok(Curve::P384),
        OID_P521 => Ok(Curve::P521),
        _ => Err(not_supported("The key's named curve is not one Web Crypto knows (P-256, P-384, P-521).")),
    }
}

/// An EC key's AlgorithmIdentifier: id-ecPublicKey (or id-ecDH when `ecdh`) and its named curve, which must be `curve`.
fn read_ec_algorithm(r: &mut Reader, curve: Curve, ecdh: bool) -> Result<()> {
    let mut a = Reader::new(r.read(TAG_SEQUENCE)?);
    let oid = a.read(TAG_OID)?;
    if oid != OID_EC_PUBLIC_KEY && !(ecdh && oid == OID_EC_DH) {
        return Err(data_error("The key is not an elliptic curve key."));
    }
    let named = a.read(TAG_OID).map_err(|_| data_error("The key's curve is not a named curve."))?;
    a.finish()?;
    if curve_of_oid(named)? != curve {
        return Err(data_error("The key's named curve is not the one asked for."));
    }
    Ok(())
}

fn ec_algorithm(curve: Curve) -> Secret {
    sequence(&[&tlv(TAG_OID, OID_EC_PUBLIC_KEY), &tlv(TAG_OID, curve_oid(curve))])
}

/// An EC public key's point (as it is in the key: X9.62, checked by the caller) from its SubjectPublicKeyInfo.
pub fn ec_spki_read(data: &[u8], curve: Curve, ecdh: bool) -> Result<Vec<u8>> {
    let mut outer = Reader::new(data);
    let mut spki = Reader::new(outer.read(TAG_SEQUENCE)?);
    outer.finish()?;
    read_ec_algorithm(&mut spki, curve, ecdh)?;
    let point = spki.bits()?;
    spki.finish()?;
    Ok(point.to_vec())
}

pub fn ec_spki_write(curve: Curve, point: &[u8]) -> Secret {
    sequence(&[&ec_algorithm(curve), &bit_string(point)])
}

/// An EC private key from its PrivateKeyInfo: the private scalar (left-padded to the curve's size) and the public point
/// when the ECPrivateKey carries it.
pub fn ec_pkcs8_read(data: &[u8], curve: Curve, ecdh: bool) -> Result<(Vec<u8>, Option<Vec<u8>>)> {
    let mut outer = Reader::new(data);
    let mut info = Reader::new(outer.read(TAG_SEQUENCE)?);
    outer.finish()?;
    if info.small()? != 0 {
        return Err(data_error("The PrivateKeyInfo's version is not 0."));
    }
    read_ec_algorithm(&mut info, curve, ecdh)?;
    let key = info.read(TAG_OCTET_STRING)?;
    // attributes [0] may follow; nothing else
    while !info.is_empty() {
        let (tag, _) = info.read_any()?;
        if tag != TAG_CONTEXT_0 && tag != 0x81 {
            return Err(bad("PrivateKeyInfo"));
        }
    }
    let mut outer = Reader::new(key);
    let mut ec = Reader::new(outer.read(TAG_SEQUENCE)?);
    outer.finish()?;
    if ec.small()? != 1 {
        return Err(data_error("The ECPrivateKey's version is not 1."));
    }
    let d = ec.read(TAG_OCTET_STRING)?;
    let size = curve.size();
    if d.len() > size || d.is_empty() {
        return Err(data_error("The private key's length is not the curve's."));
    }
    let mut scalar = vec![0u8; size - d.len()];
    scalar.extend_from_slice(d);
    let mut public = None;
    if ec.peek() == Some(TAG_CONTEXT_0) {
        let mut p = Reader::new(ec.read(TAG_CONTEXT_0)?);
        if curve_of_oid(p.read(TAG_OID)?)? != curve {
            return Err(data_error("The key's named curve is not the one asked for."));
        }
        p.finish()?;
    }
    if ec.peek() == Some(TAG_CONTEXT_1) {
        let mut p = Reader::new(ec.read(TAG_CONTEXT_1)?);
        public = Some(p.bits()?.to_vec());
        p.finish()?;
    }
    ec.finish()?;
    Ok((scalar, public))
}

/// As Chrome and Node write it: the curve in the AlgorithmIdentifier only, the public key in [1].
pub fn ec_pkcs8_write(curve: Curve, d: &[u8], point: &[u8]) -> Secret {
    let ec = sequence(&[&integer(&[1]), &tlv(TAG_OCTET_STRING, d), &tlv(TAG_CONTEXT_1, &bit_string(point))]);
    sequence(&[&integer(&[0]), &ec_algorithm(curve), &tlv(TAG_OCTET_STRING, &ec)])
}

/// An RSA key's numbers (big-endian, no leading zeros); the private ones empty for a public key. Wiped when dropped.
#[derive(Clone, Default)]
pub struct Rsa {
    pub n: Vec<u8>,
    pub e: Vec<u8>,
    pub d: Vec<u8>,
    pub p: Vec<u8>,
    pub q: Vec<u8>,
    pub dp: Vec<u8>,
    pub dq: Vec<u8>,
    pub qi: Vec<u8>,
}

impl Drop for Rsa {
    fn drop(&mut self) {
        for v in [&mut self.n, &mut self.e, &mut self.d, &mut self.p, &mut self.q, &mut self.dp, &mut self.dq, &mut self.qi] {
            super::wipe(v);
        }
    }
}

pub fn trim(v: &[u8]) -> Vec<u8> {
    let skip = v.iter().take_while(|&&b| b == 0).count();
    v[skip..].to_vec()
}

impl Rsa {
    /// A public key of these numbers.
    pub fn public(n: Vec<u8>, e: Vec<u8>) -> Rsa {
        let mut k = Rsa::default();
        k.n = n;
        k.e = e;
        k
    }

    pub fn is_private(&self) -> bool {
        !self.d.is_empty()
    }

    pub fn modulus_bits(&self) -> usize {
        match self.n.first() {
            Some(&b) => self.n.len() * 8 - b.leading_zeros() as usize,
            None => 0,
        }
    }

    /// PKCS #1: RSAPrivateKey for a private key, RSAPublicKey for a public one (the key's form inside the bridge).
    pub fn pkcs1(&self) -> Secret {
        if self.is_private() {
            sequence(&[
                &integer(&[0]),
                &integer(&self.n),
                &integer(&self.e),
                &integer(&self.d),
                &integer(&self.p),
                &integer(&self.q),
                &integer(&self.dp),
                &integer(&self.dq),
                &integer(&self.qi),
            ])
        } else {
            sequence(&[&integer(&self.n), &integer(&self.e)])
        }
    }

    pub fn from_pkcs1(data: &[u8], private: bool) -> Result<Rsa> {
        let mut outer = Reader::new(data);
        let mut r = Reader::new(outer.read(TAG_SEQUENCE)?);
        outer.finish()?;
        let mut k = Rsa::default();
        if private {
            match r.small()? {
                0 => {}
                1 => return Err(not_supported("RSA keys of more than two primes are not supported.")),
                _ => return Err(data_error("The RSAPrivateKey's version is not 0.")),
            }
            k.n = r.unsigned()?.to_vec();
            k.e = r.unsigned()?.to_vec();
            k.d = r.unsigned()?.to_vec();
            k.p = r.unsigned()?.to_vec();
            k.q = r.unsigned()?.to_vec();
            k.dp = r.unsigned()?.to_vec();
            k.dq = r.unsigned()?.to_vec();
            k.qi = r.unsigned()?.to_vec();
            if [&k.d, &k.p, &k.q, &k.dp, &k.dq, &k.qi].iter().any(|v| v.is_empty()) {
                return Err(data_error("The RSA private key has a zero number."));
            }
        } else {
            k.n = r.unsigned()?.to_vec();
            k.e = r.unsigned()?.to_vec();
        }
        r.finish()?;
        if k.n.is_empty() || k.e.is_empty() {
            return Err(data_error("The RSA key has a zero modulus or exponent."));
        }
        Ok(k)
    }

    fn algorithm() -> Secret {
        sequence(&[&tlv(TAG_OID, OID_RSA_ENCRYPTION), &tlv(TAG_NULL, &[])])
    }

    fn read_algorithm(r: &mut Reader) -> Result<()> {
        let mut a = Reader::new(r.read(TAG_SEQUENCE)?);
        if a.read(TAG_OID)? != OID_RSA_ENCRYPTION {
            return Err(data_error("The key is not an rsaEncryption key."));
        }
        if !a.is_empty() {
            a.read(TAG_NULL)?;
        }
        a.finish()
    }

    pub fn from_spki(data: &[u8]) -> Result<Rsa> {
        let mut outer = Reader::new(data);
        let mut spki = Reader::new(outer.read(TAG_SEQUENCE)?);
        outer.finish()?;
        Rsa::read_algorithm(&mut spki)?;
        let key = spki.bits()?;
        spki.finish()?;
        Rsa::from_pkcs1(key, false)
    }

    pub fn spki(&self) -> Secret {
        let public = Rsa::public(self.n.clone(), self.e.clone());
        sequence(&[&Rsa::algorithm(), &bit_string(&public.pkcs1())])
    }

    pub fn from_pkcs8(data: &[u8]) -> Result<Rsa> {
        let mut outer = Reader::new(data);
        let mut info = Reader::new(outer.read(TAG_SEQUENCE)?);
        outer.finish()?;
        if info.small()? != 0 {
            return Err(data_error("The PrivateKeyInfo's version is not 0."));
        }
        Rsa::read_algorithm(&mut info)?;
        let key = info.read(TAG_OCTET_STRING)?;
        while !info.is_empty() {
            let (tag, _) = info.read_any()?;
            if tag != TAG_CONTEXT_0 {
                return Err(bad("PrivateKeyInfo"));
            }
        }
        Rsa::from_pkcs1(key, true)
    }

    pub fn pkcs8(&self) -> Secret {
        sequence(&[&integer(&[0]), &Rsa::algorithm(), &tlv(TAG_OCTET_STRING, &self.pkcs1())])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lengths_and_integers_are_written_and_read_back_in_their_shortest_form() {
        for n in [0usize, 1, 127, 128, 255, 256, 70000] {
            let v = tlv(TAG_OCTET_STRING, &vec![7u8; n]);
            let mut r = Reader::new(&v);
            assert_eq!(r.read(TAG_OCTET_STRING).unwrap().len(), n);
            r.finish().unwrap();
        }
        assert_eq!(&integer(&[0x80])[..], [2, 2, 0, 0x80]);
        assert_eq!(&integer(&[0, 0, 1])[..], [2, 1, 1]);
        assert_eq!(&integer(&[])[..], [2, 1, 0]);
        // Not minimal, negative, indefinite: refused.
        assert!(Reader::new(&[2, 2, 0, 1]).unsigned().is_err());
        assert!(Reader::new(&[2, 1, 0x80]).unsigned().is_err());
        assert!(Reader::new(&[0x30, 0x80, 0, 0]).read(TAG_SEQUENCE).is_err());
        assert!(Reader::new(&[0x04, 0x81, 0x05, 1, 2, 3, 4, 5]).read(TAG_OCTET_STRING).is_err());
    }
}
