//! The little-endian codec of the bridge's IndexedDB messages and of the journal's operations: u8, u32, f64, byte
//! strings (u32 length) and strings (u32 header: code units << 1, | 1 when two bytes each; then Latin-1 bytes or
//! UTF-16LE). Every read checks its bounds: a message or a file that lies about a length is refused, never trusted.

use super::IdbError;

pub struct Reader<'a> {
    b: &'a [u8],
    pub p: usize,
}

fn short() -> IdbError {
    IdbError::new("DataError", "malformed data")
}

impl<'a> Reader<'a> {
    pub fn new(b: &'a [u8]) -> Reader<'a> {
        Reader { b, p: 0 }
    }
    pub fn done(&self) -> bool {
        self.p >= self.b.len()
    }
    pub fn u8(&mut self) -> Result<u8, IdbError> {
        let v = *self.b.get(self.p).ok_or_else(short)?;
        self.p += 1;
        Ok(v)
    }
    pub fn u32(&mut self) -> Result<u32, IdbError> {
        let v = self.b.get(self.p..self.p + 4).ok_or_else(short)?;
        self.p += 4;
        Ok(u32::from_le_bytes(v.try_into().unwrap()))
    }
    pub fn f64(&mut self) -> Result<f64, IdbError> {
        let v = self.b.get(self.p..self.p + 8).ok_or_else(short)?;
        self.p += 8;
        Ok(f64::from_le_bytes(v.try_into().unwrap()))
    }
    /// An id sent as a number (ids are integers below 2^53).
    pub fn id(&mut self) -> Result<u64, IdbError> {
        let x = self.f64()?;
        if !(0.0..9007199254740992.0).contains(&x) || x.fract() != 0.0 {
            return Err(short());
        }
        Ok(x as u64)
    }
    pub fn bytes(&mut self) -> Result<&'a [u8], IdbError> {
        let n = self.u32()? as usize;
        let end = self.p.checked_add(n).ok_or_else(short)?;
        let v = self.b.get(self.p..end).ok_or_else(short)?;
        self.p = end;
        Ok(v)
    }
    pub fn units(&mut self) -> Result<Vec<u16>, IdbError> {
        let header = self.u32()? as usize;
        let n = header >> 1;
        if header & 1 == 1 {
            let end = self.p.checked_add(n.checked_mul(2).ok_or_else(short)?).ok_or_else(short)?;
            let v = self.b.get(self.p..end).ok_or_else(short)?;
            self.p = end;
            Ok(v.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect())
        } else {
            let end = self.p.checked_add(n).ok_or_else(short)?;
            let v = self.b.get(self.p..end).ok_or_else(short)?;
            self.p = end;
            Ok(v.iter().map(|&b| b as u16).collect())
        }
    }
}

#[derive(Default)]
pub struct Writer {
    pub b: Vec<u8>,
}

impl Writer {
    pub fn u8(&mut self, v: u8) -> &mut Self {
        self.b.push(v);
        self
    }
    pub fn u32(&mut self, v: u32) -> &mut Self {
        self.b.extend_from_slice(&v.to_le_bytes());
        self
    }
    pub fn f64(&mut self, v: f64) -> &mut Self {
        self.b.extend_from_slice(&v.to_le_bytes());
        self
    }
    pub fn id(&mut self, v: u64) -> &mut Self {
        self.f64(v as f64)
    }
    pub fn bytes(&mut self, v: &[u8]) -> &mut Self {
        self.u32(v.len() as u32);
        self.b.extend_from_slice(v);
        self
    }
    pub fn units(&mut self, v: &[u16]) -> &mut Self {
        if v.iter().all(|&u| u < 256) {
            self.u32((v.len() as u32) << 1);
            self.b.extend(v.iter().map(|&u| u as u8));
        } else {
            self.u32((v.len() as u32) << 1 | 1);
            for u in v {
                self.b.extend_from_slice(&u.to_le_bytes());
            }
        }
        self
    }
    pub fn text(&mut self, v: &str) -> &mut Self {
        let units: Vec<u16> = v.encode_utf16().collect();
        self.units(&units)
    }
}
