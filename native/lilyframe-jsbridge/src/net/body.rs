//! A request's body: pieces of bytes, each kept by what holds them and read where they are. A page that measures its
//! upload sends bodies of tens of megabytes made of one piece said many times over (a Blob's: 07-window.js's
//! `BlobRecord`), several at once: such a body weighs that piece, whoever sends it and as long as it is sent.

use std::sync::Arc;

/// What a piece's bytes belong to: let go with the last body that has the piece, on whichever thread.
pub trait Holder: Send + Sync {}
impl<T: Send + Sync> Holder for T {}

#[derive(Clone)]
struct Piece {
    at: *const u8,
    length: usize,
    holder: Arc<dyn Holder>,
}

/// A body, cheap to clone: its pieces' holders are shared.
#[derive(Clone, Default)]
pub struct Body {
    pieces: Vec<Piece>,
    length: usize,
}

// SAFETY: a piece's bytes are its holder's, which may be read and let go on any thread, and nobody writes them
// (`Body::push`).
unsafe impl Send for Body {}
unsafe impl Sync for Body {}

impl From<Vec<u8>> for Body {
    fn from(bytes: Vec<u8>) -> Body {
        let mut body = Body::default();
        let (at, length) = (bytes.as_ptr(), bytes.len());
        // SAFETY: the vector's own bytes, where they stay while the Arc has it.
        unsafe { body.push(at, length, Arc::new(bytes)) };
        body
    }
}

impl Body {
    /// One more piece at the body's end.
    ///
    /// # Safety
    /// `holder` keeps the `length` bytes at `at` where they are, and nobody writes them, for as long as it lives.
    pub unsafe fn push(&mut self, at: *const u8, length: usize, holder: Arc<dyn Holder>) {
        if length > 0 {
            self.pieces.push(Piece { at, length, holder });
            self.length += length;
        }
    }

    pub fn len(&self) -> usize {
        self.length
    }

    pub fn is_empty(&self) -> bool {
        self.length == 0
    }

    pub fn clear(&mut self) {
        *self = Body::default();
    }

    /// Its pieces in order, none empty, each with what holds it.
    pub fn pieces(&self) -> impl Iterator<Item = (&[u8], &Arc<dyn Holder>)> {
        // SAFETY: `push`'s contract, the holder borrowed with the bytes.
        self.pieces.iter().map(|p| (unsafe { std::slice::from_raw_parts(p.at, p.length) }, &p.holder))
    }

    /// Its bytes in one vector (a transport that takes no pieces).
    pub fn to_vec(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.length);
        self.pieces().for_each(|(bytes, _)| out.extend_from_slice(bytes));
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_body_is_its_pieces_in_order_and_lets_each_go_with_its_last_clone() {
        let one: Arc<Vec<u8>> = Arc::new(vec![1, 2, 3]);
        let mut body = Body::from(vec![0]);
        for _ in 0..3 {
            // SAFETY: the Arc keeps the vector's bytes.
            unsafe { body.push(one.as_ptr(), one.len(), one.clone()) };
        }
        unsafe { body.push(one.as_ptr(), 0, one.clone()) };
        assert_eq!((body.len(), body.pieces().count()), (10, 4));
        assert_eq!(body.to_vec(), [0, 1, 2, 3, 1, 2, 3, 1, 2, 3]);
        let copy = body.clone();
        body.clear();
        assert!(body.is_empty() && body.to_vec().is_empty());
        assert_eq!(Arc::strong_count(&one), 4);
        drop(copy);
        assert_eq!(Arc::strong_count(&one), 1);
        assert!(Body::from(Vec::new()).is_empty());
    }
}
