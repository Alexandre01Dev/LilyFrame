//! DEFLATE (RFC 1951) and zlib (RFC 1950) decoding, standard library only: the bundle's images are zlib-packed RGBA,
//! and the comparison tool reads PNG files. The compiler's decoder (`lilyframe_compiler::zlib`), with no bound on what
//! a stream decodes to: `size_hint` only reserves the output.

pub use lilyframe_compiler::zlib::InflateError;

/// Decodes a raw DEFLATE stream; `size_hint` reserves the output.
pub fn inflate(data: &[u8], size_hint: usize) -> Result<Vec<u8>, InflateError> {
    lilyframe_compiler::zlib::inflate_reserving(data, size_hint, usize::MAX)
}

/// Decodes a zlib stream (a 2-byte header, DEFLATE, an Adler-32 that is checked).
pub fn zlib(data: &[u8], size_hint: usize) -> Result<Vec<u8>, InflateError> {
    lilyframe_compiler::zlib::zlib_reserving(data, size_hint, usize::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stored_and_fixed_blocks() {
        // zlib of "hello hello hello" with fixed Huffman codes (zlib at level 9).
        let packed = [0x78, 0xDA, 0xCB, 0x48, 0xCD, 0xC9, 0xC9, 0x57, 0xC8, 0x40, 0x90, 0x00, 0x3A, 0x2E, 0x06, 0x7D];
        assert_eq!(zlib(&packed, 0).unwrap(), b"hello hello hello");
        // A stored block: the hint reserves, it does not bound.
        let stored = [0x78, 0x01, 0x01, 0x03, 0x00, 0xFC, 0xFF, b'a', b'b', b'c', 0x02, 0x4D, 0x01, 0x27];
        assert_eq!(zlib(&stored, 0).unwrap(), b"abc");
        assert_eq!(inflate(&stored[2..10], 1).unwrap(), b"abc");
    }

    #[test]
    fn rejects_garbage() {
        assert!(zlib(&[1, 2, 3, 4, 5, 6, 7], 0).is_err());
    }
}
