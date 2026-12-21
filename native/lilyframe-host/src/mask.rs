//! A mask of several layers (CSS Masking 1): what each of the element's three zones (its border, its padding, its
//! content) shows, from the layers and how each is put with the ones under it (`mask-composite`).
//!
//! As Chromium paints them: the lowest first, each one inside its clip box with its own operator, so that what a layer's
//! clip leaves out keeps what is under it. A layer of one plain colour is wholly there or not at all, which makes most of
//! the masks pages write (a gradient border: a plain layer in the content box taken from a plain one in the border box) a
//! ring, drawn as such; the other ones are drawn picture through picture (`Shown::Through`).

use lilyframe_compiler::node::{MASK_ADD, MASK_EXCLUDE, MASK_INTERSECT, MASK_SUBTRACT};

/// What a zone of the element shows.
#[derive(Debug, Clone, PartialEq)]
pub enum Shown {
    Nothing,
    All,
    /// Through a layer's picture (its place among the layers, the top one first).
    Layer(usize),
    /// Where either is.
    Either(Box<Shown>, Box<Shown>),
    /// Only where both are.
    Through(Box<Shown>, Box<Shown>),
}

/// A mask's layer: its clip box (0 border box, 1 padding box, 2 content box), how it is put with the ones under it
/// (MASK_*), and whether it is one plain colour over all of its clip box (Some(shown)).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Layer {
    pub clip: u8,
    pub composite: u8,
    pub plain: Option<bool>,
}

/// A part of the element, from its box `outer` to its box `inner` (3: nothing left out), and what it shows.
#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    pub outer: u8,
    pub inner: u8,
    pub shown: Shown,
}

fn put(over: Shown, under: Shown, composite: u8) -> Shown {
    use Shown::{All, Either, Nothing, Through};
    match composite {
        MASK_INTERSECT => match (over, under) {
            (Nothing, _) | (_, Nothing) => Nothing,
            (All, other) | (other, All) => other,
            (a, b) => Through(Box::new(a), Box::new(b)),
        },
        // (What a picture leaves is not drawn: as if it left nothing.)
        MASK_SUBTRACT => match (over, under) {
            (a, Nothing) => a,
            (_, All) | (Nothing, _) | (All, _) => Nothing,
            (a, _) => a,
        },
        MASK_EXCLUDE => match (over, under) {
            (a, Nothing) | (Nothing, a) => a,
            (All, _) | (_, All) => Nothing,
            (a, b) => Either(Box::new(a), Box::new(b)),
        },
        _ => match (over, under) {
            (All, _) | (_, All) => All,
            (Nothing, a) | (a, Nothing) => a,
            (a, b) => Either(Box::new(a), Box::new(b)),
        },
    }
}

/// The element's parts, the outer one first: neighbours that show the same joined, and the ones that show nothing left
/// out. `layers` the top one first; `empty` says which zones have no thickness (its border's, its padding's).
pub fn parts(layers: &[Layer], empty: [bool; 2]) -> Vec<Part> {
    let mut parts: Vec<Part> = Vec::with_capacity(3);
    for zone in 0..3u8 {
        if zone < 2 && empty[zone as usize] {
            continue;
        }
        let mut shown = Shown::Nothing;
        for (i, layer) in layers.iter().enumerate().rev() {
            if layer.clip > zone {
                continue;
            }
            let over = match layer.plain {
                Some(true) => Shown::All,
                Some(false) => Shown::Nothing,
                None => Shown::Layer(i),
            };
            // The lowest is only drawn.
            shown = put(over, shown, if i + 1 == layers.len() { MASK_ADD } else { layer.composite });
        }
        let inner = (zone + 1..3).find(|&z| z == 2 || !empty[z as usize]).unwrap_or(3);
        match parts.last_mut() {
            Some(last) if last.inner == zone && last.shown == shown => last.inner = inner,
            _ => parts.push(Part { outer: zone, inner, shown }),
        }
    }
    parts.retain(|p| p.shown != Shown::Nothing);
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    const BORDER: u8 = 0;
    const PADDING: u8 = 1;
    const CONTENT: u8 = 2;

    fn plain(clip: u8, composite: u8, shown: bool) -> Layer {
        Layer { clip, composite, plain: Some(shown) }
    }

    fn picture(clip: u8, composite: u8) -> Layer {
        Layer { clip, composite, plain: None }
    }

    #[test]
    fn a_gradient_borders_mask_is_a_ring() {
        // `mask: linear-gradient(#fff 0 0) content-box, linear-gradient(#fff 0 0); mask-composite: exclude`: YouTube's
        // buttons (a rim of light), with no border and a padding of half a pixel.
        let ring = vec![Part { outer: PADDING, inner: CONTENT, shown: Shown::All }];
        assert_eq!(parts(&[plain(CONTENT, MASK_EXCLUDE, true), plain(BORDER, MASK_ADD, true)], [true, false]), ring);
        // Taken from the one under it, the other way round.
        assert_eq!(parts(&[plain(BORDER, MASK_SUBTRACT, true), plain(CONTENT, MASK_ADD, true)], [true, false]), ring);
        // A transparent layer kept with the one under it, in the padding box: what is out of its box stays.
        assert_eq!(
            parts(&[plain(PADDING, MASK_INTERSECT, false), plain(BORDER, MASK_ADD, true)], [false, true]),
            vec![Part { outer: BORDER, inner: CONTENT, shown: Shown::All }]
        );
    }

    #[test]
    fn a_picture_shows_the_ring_through_it() {
        // A beam that turns round a border: a plain layer in the content box taken from a conic gradient.
        assert_eq!(
            parts(&[plain(CONTENT, MASK_EXCLUDE, true), picture(BORDER, MASK_ADD)], [false, false]),
            vec![Part { outer: BORDER, inner: CONTENT, shown: Shown::Layer(1) }]
        );
    }

    #[test]
    fn two_fades_show_where_both_are() {
        let both = Shown::Through(Box::new(Shown::Layer(0)), Box::new(Shown::Layer(1)));
        assert_eq!(parts(&[picture(BORDER, MASK_INTERSECT), picture(BORDER, MASK_ADD)], [true, true]), vec![Part { outer: CONTENT, inner: 3, shown: both }]);
        let either = Shown::Either(Box::new(Shown::Layer(0)), Box::new(Shown::Layer(1)));
        assert_eq!(parts(&[picture(BORDER, MASK_ADD), picture(BORDER, MASK_ADD)], [true, true]), vec![Part { outer: CONTENT, inner: 3, shown: either }]);
    }

    #[test]
    fn one_layer_is_drawn_whole() {
        assert_eq!(parts(&[picture(BORDER, MASK_EXCLUDE)], [false, false]), vec![Part { outer: BORDER, inner: 3, shown: Shown::Layer(0) }]);
        assert_eq!(parts(&[plain(BORDER, MASK_ADD, false)], [false, false]), vec![]);
    }
}
