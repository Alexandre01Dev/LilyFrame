//! Whether a page is painted where it is laid out (`LILYFRAME_WPT_PAINTED=1`). The references give boxes, not pixels: a
//! line broken again by the painter with other edges than the layout's draws its text beside its box, and no reference
//! says so. Each text is compared with its own box along its lines and across them, and each background with its box.

use lilyframe_host::core::{self, NodeId, PaintCommand};
use lilyframe_host::document::Document;
use std::collections::HashMap;

/// How far a side may be from its box's.
const SLACK: f64 = 0.75;

/// Left, top, right and bottom.
type Sides = [f64; 4];
const NOWHERE: Sides = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];

fn join(a: Sides, b: Sides) -> Sides {
    [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]
}

/// A matrix `[a, b, c, d, e, f]` of the list, None for a plane seen in depth.
fn matrix(c: &PaintCommand) -> Option<[f64; 6]> {
    let r = c.radii.map(f64::from);
    (c.flags & core::PAINT_PLANE == 0).then_some([r[0], r[1], r[2], r[3], f64::from(c.rect.x), f64::from(c.rect.y)])
}

/// `inner` drawn within `outer`.
fn within(outer: [f64; 6], inner: [f64; 6]) -> [f64; 6] {
    let [a, b, c, d, e, f] = outer;
    let at = |x: f64, y: f64| (a * x + c * y, b * x + d * y);
    let ((ia, ib), (ic, id), (ie, jf)) = (at(inner[0], inner[1]), at(inner[2], inner[3]), at(inner[4], inner[5]));
    [ia, ib, ic, id, ie + e, jf + f]
}

fn drawn(map: [f64; 6], (x, y, width, height): (f64, f64, f64, f64)) -> Sides {
    let [a, b, c, d, e, f] = map;
    [(x, y), (x + width, y), (x, y + height), (x + width, y + height)]
        .into_iter()
        .map(|(x, y)| (a * x + c * y + e, b * x + d * y + f))
        .fold(NOWHERE, |sides, (x, y)| join(sides, [x, y, x, y]))
}

/// What a node's text or background covers, and its text's first and last line on the axis across its lines.
struct Found {
    text: bool,
    sides: Sides,
    /// Its lines stand up (a vertical writing mode).
    turned: bool,
}

/// One line for each text or background that is not where its box is: the node, what is painted, its box.
pub fn misplaced(doc: &mut Document) -> Result<Vec<String>, String> {
    doc.set_paint_window(None);
    doc.refresh_paint().map_err(|e| format!("the core gave no painting: {}", e.0))?;
    let mut maps: Vec<Option<[f64; 6]>> = vec![Some([1.0, 0.0, 0.0, 1.0, 0.0, 0.0])];
    let mut found: HashMap<NodeId, Found> = HashMap::new();
    for c in &doc.paint {
        let text = c.kind == core::PAINT_TEXT;
        match c.kind {
            core::PAINT_PUSH_TRANSFORM => {
                let map = maps.last().copied().flatten().zip(matrix(c)).map(|(outer, inner)| within(outer, inner));
                maps.push(map);
            }
            core::PAINT_POP_TRANSFORM => {
                maps.pop();
            }
            core::PAINT_TEXT | core::PAINT_FILL => {
                let Some(Some(map)) = maps.last().copied() else { continue };
                let r = &c.rect;
                let sides = drawn(map, (r.x.into(), r.y.into(), r.width.into(), r.height.into()));
                let one = found.entry(c.node).or_insert(Found { text, sides: NOWHERE, turned: false });
                if one.text == text {
                    one.sides = join(one.sides, sides);
                    one.turned = map[0].abs() < 1e-6;
                }
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    for (id, found) in found {
        let Some(node) = doc.node_of(id) else { continue };
        let Some((b, _)) = doc.read_box(node) else { continue };
        let laid = [b.drawn_x, b.drawn_y, b.drawn_x + b.drawn_width, b.drawn_y + b.drawn_height];
        let s = found.sides;
        // A text's lines are their line boxes, its box their content areas: across the lines, their middles.
        let middle = |sides: &Sides, axis: usize| (sides[axis] + sides[axis + 2]) / 2.0;
        let off = |at: usize| (s[at] - laid[at]).abs() > SLACK;
        let (along, across) = if found.turned { (1, 0) } else { (0, 1) };
        let misses = if found.text {
            off(along) || off(along + 2) || (middle(&s, across) - middle(&laid, across)).abs() > SLACK
        } else {
            (0..4).any(off)
        };
        if misses {
            let show = |sides: &Sides| sides.map(|v| format!("{:.1}", v)).join(" ");
            out.push(format!("{} {node}{}: painted {}, laid out {}", if found.text { "text" } else { "fill" }, if found.turned { " turned" } else { "" }, show(&s), show(&laid)));
        }
    }
    out.sort();
    Ok(out)
}
