//! Measured leaves in the retained document: L5's measurer tests (`IntrinsicAndSizingTests.cs`) through the
//! document, the measurer's failures, and a seeded random comparison with the stateless engine. Every commit and
//! rollback is also checked by the commit verifier, which lays the tree out again with `verify_measurer`.

use super::*;
use crate::flex::tests::{Seeded, random_style};
use crate::flex::{Length, MeasureAxis, MeasureMode, MeasureRequest, Size};

/// `IntrinsicMeasurer` of `IntrinsicAndSizingTests.cs` as a pure function of the content key: the key holds
/// the leaf's min-content width (high 32 bits) and max-content width (low 32 bits); text wraps in 20-point lines.
fn intrinsic(content: u64, request: MeasureRequest) -> Size {
    let minimum = (content >> 32) as f64;
    let maximum = (content & 0xffff_ffff) as f64;
    let width = match request.width.mode {
        MeasureMode::MinContent => minimum,
        MeasureMode::Exactly => request.width.size,
        MeasureMode::AtMost => f64::min(maximum, request.width.size),
        MeasureMode::Undefined => maximum,
    };
    let height = if width > 0.0 {
        (maximum / width).ceil() * 20.0
    } else {
        20.0
    };
    Size { width, height }
}

fn text(minimum: u32, maximum: u32) -> Option<u64> {
    Some((u64::from(minimum) << 32) | u64::from(maximum))
}

/// L5's default `Measured()` leaf: min-content 80, max-content 200.
const MEASURED: Option<u64> = Some((80 << 32) | 200);

/// The host: answers with `answer` (by default `intrinsic`) and records every request.
struct Host {
    requests: Vec<(NodeId, u64, MeasureRequest)>,
    answer: fn(u64, MeasureRequest) -> Option<Size>,
}

impl Default for Host {
    fn default() -> Self {
        Host {
            requests: Vec::new(),
            answer: |content, request| Some(intrinsic(content, request)),
        }
    }
}

impl Measurer for Host {
    fn measure(&mut self, node: NodeId, content: u64, request: MeasureRequest) -> Option<Size> {
        self.requests.push((node, content, request));
        (self.answer)(content, request)
    }
}

fn points(value: f64) -> Length {
    Length::Points(value)
}

fn style(layout: flex::Style, content: Option<u64>) -> Style {
    Style {
        layout,
        rgba: 0,
        content,
        ..Style::default()
    }
}

fn width(value: f64) -> flex::Style {
    flex::Style {
        width: points(value),
        ..flex::Style::DEFAULT
    }
}

/// Insert `nodes` (preorder: parent index, layout style, content) in one batch, checked by the verifier.
fn build(
    nodes: &[(Option<usize>, flex::Style, Option<u64>)],
    host: &mut Host,
) -> (UiDocument, Vec<NodeId>) {
    let mut document = UiDocument::new().unwrap();
    document.verify_measurer = Some(intrinsic);
    let operations: Vec<Mutation> = nodes
        .iter()
        .map(|&(parent, layout, content)| Mutation::Insert {
            parent: parent.map(NodeRef::Inserted),
            before: None,
            style: style(layout, content),
        })
        .collect();
    let result = document
        .apply_batch_with(0, &operations, Some(host))
        .unwrap();
    let ids = result.inserted_ids.iter().map(|id| id.unwrap()).collect();
    (document, ids)
}

/// Border boxes relative to the parent's, as L5 reports them, in insertion (pre)order.
fn relative(
    document: &UiDocument,
    nodes: &[(Option<usize>, flex::Style, Option<u64>)],
) -> Vec<[f64; 4]> {
    let rects = document.snapshot().rects;
    assert_eq!(rects.len(), nodes.len());
    nodes
        .iter()
        .enumerate()
        .map(|(index, &(parent, _, _))| {
            let rect = rects[index];
            let (x, y) = parent.map_or((0.0, 0.0), |parent| (rects[parent].x, rects[parent].y));
            [rect.x - x, rect.y - y, rect.width, rect.height]
        })
        .collect()
}

fn lay_out(nodes: &[(Option<usize>, flex::Style, Option<u64>)]) -> (Vec<[f64; 4]>, Host) {
    let mut host = Host::default();
    let (document, _) = build(nodes, &mut host);
    (relative(&document, nodes), host)
}

fn equal(expected: f64, actual: f64) {
    assert!(
        (expected - actual).abs() <= 1e-7,
        "expected {expected}, actual {actual}"
    );
}

// ───────────────────────────── IntrinsicAndSizingTests.cs, through the document ─────────────────────────────

#[test]
fn automatic_minimum_depends_on_computed_overflow() {
    for (overflow, expected) in [
        (flex::Overflow::Visible, 80.0),
        (flex::Overflow::Clip, 80.0),
        (flex::Overflow::Hidden, 50.0),
        (flex::Overflow::Scroll, 50.0),
        (flex::Overflow::Auto, 50.0),
    ] {
        let item = flex::Style {
            overflow,
            ..flex::Style::DEFAULT
        };
        let (boxes, _) = lay_out(&[
            (None, width(100.0), None),
            (Some(0), item, MEASURED),
            (Some(0), item, MEASURED),
        ]);
        equal(expected, boxes[1][2]);
        equal(expected, boxes[2][2]);
    }
}

#[test]
fn explicit_zero_minimum_allows_content_to_shrink() {
    let item = flex::Style {
        min_width: points(0.0),
        ..flex::Style::DEFAULT
    };
    let (boxes, _) = lay_out(&[
        (None, width(100.0), None),
        (Some(0), item, MEASURED),
        (Some(0), item, MEASURED),
    ]);
    equal(50.0, boxes[1][2]);
}

#[test]
fn specified_main_size_caps_automatic_minimum() {
    let (boxes, _) = lay_out(&[
        (None, width(100.0), None),
        (Some(0), width(60.0), MEASURED),
        (Some(0), width(60.0), MEASURED),
    ]);
    equal(60.0, boxes[1][2]);
    equal(60.0, boxes[2][2]);
}

#[test]
fn max_main_size_caps_automatic_minimum() {
    let item = flex::Style {
        max_width: points(30.0),
        ..flex::Style::DEFAULT
    };
    let (boxes, _) = lay_out(&[
        (None, width(40.0), None),
        (Some(0), item, MEASURED),
        (Some(0), item, MEASURED),
    ]);
    equal(30.0, boxes[1][2]);
}

#[test]
fn auto_basis_ignores_max_when_computing_scaled_shrink_weights() {
    let (boxes, _) = lay_out(&[
        (None, width(150.0), None),
        (
            Some(0),
            flex::Style {
                max_width: points(100.0),
                min_width: points(0.0),
                ..flex::Style::DEFAULT
            },
            text(0, 200),
        ),
        (
            Some(0),
            flex::Style {
                min_width: points(0.0),
                ..width(100.0)
            },
            None,
        ),
    ]);
    equal(100.0, boxes[1][2]);
    equal(50.0, boxes[2][2]);
}

#[test]
fn text_is_remeasured_after_flexing_main_axis() {
    let (boxes, host) = lay_out(&[
        (None, width(150.0), None),
        (Some(0), flex::Style::DEFAULT, text(40, 200)),
        (
            Some(0),
            flex::Style {
                shrink: 0.0,
                ..width(50.0)
            },
            None,
        ),
    ]);
    equal(100.0, boxes[1][2]);
    equal(40.0, boxes[1][3]);
    equal(40.0, boxes[0][3]);
    let widths: Vec<MeasureAxis> = host
        .requests
        .iter()
        .map(|request| request.2.width)
        .collect();
    assert!(
        widths
            .iter()
            .any(|axis| axis.mode == MeasureMode::MinContent)
    );
    assert!(widths.contains(&MeasureAxis::new(MeasureMode::Exactly, 100.0)));
}

#[test]
fn column_stretches_width_before_measuring_auto_height() {
    let (boxes, _) = lay_out(&[
        (
            None,
            flex::Style {
                direction: flex::FlexDirection::Column,
                ..width(100.0)
            },
            None,
        ),
        (Some(0), flex::Style::DEFAULT, text(40, 200)),
    ]);
    equal(100.0, boxes[1][2]);
    equal(40.0, boxes[1][3]);
    equal(40.0, boxes[0][3]);
}

#[test]
fn leaf_max_width_remeasures_wrapping_height() {
    let (boxes, _) = lay_out(&[(
        None,
        flex::Style {
            max_width: points(100.0),
            ..flex::Style::DEFAULT
        },
        text(40, 200),
    )]);
    equal(100.0, boxes[0][2]);
    equal(40.0, boxes[0][3]);
}

/// As the flex engine's own test of the same name.
#[test]
fn an_indefinite_percent_basis_leaves_the_row_its_items_preferred_width() {
    let (boxes, _) = lay_out(&[
        (None, flex::Style::DEFAULT, None),
        (
            Some(0),
            flex::Style {
                basis: Length::Percent(50.0),
                ..width(10.0)
            },
            text(0, 100),
        ),
    ]);
    equal(10.0, boxes[0][2]);
    // (Then half of it, its text being able to shrink: Chromium 152.)
    equal(5.0, boxes[1][2]);
}

#[test]
fn indefinite_percent_height_behaves_like_auto() {
    let (boxes, _) = lay_out(&[
        (None, width(200.0), None),
        (
            Some(0),
            flex::Style {
                height: Length::Percent(50.0),
                ..width(100.0)
            },
            text(40, 200),
        ),
    ]);
    equal(40.0, boxes[1][3]);
}

#[test]
fn automatic_minimum_includes_transferred_aspect_suggestion() {
    let (boxes, _) = lay_out(&[
        (
            None,
            flex::Style {
                height: points(30.0),
                ..width(100.0)
            },
            None,
        ),
        (
            Some(0),
            flex::Style {
                height: points(30.0),
                aspect_ratio: Some(4.0),
                ..flex::Style::DEFAULT
            },
            text(20, 200),
        ),
        (Some(0), width(20.0), None),
    ]);
    equal(120.0, boxes[1][2]);
}

#[test]
fn nested_content_minimum_propagates_through_containers() {
    let (boxes, _) = lay_out(&[
        (None, width(100.0), None),
        (Some(0), flex::Style::DEFAULT, None),
        (Some(1), flex::Style::DEFAULT, text(120, 200)),
    ]);
    equal(120.0, boxes[1][2]);
}

#[test]
fn the_measurer_is_told_the_node_the_content_and_the_constraint() {
    // L5's TextAdapterForwardsTextStyleAndConstraint: the host gets what names the content, and the request.
    let mut host = Host {
        answer: |_, _| {
            Some(Size {
                width: 50.0,
                height: 20.0,
            })
        },
        ..Host::default()
    };
    let mut document = UiDocument::new().unwrap();
    document.verify_measurer = Some(|_, _| Size {
        width: 50.0,
        height: 20.0,
    });
    let result = document
        .apply_batch_with(
            0,
            &[Mutation::Insert {
                parent: None,
                before: None,
                style: style(width(100.0), Some(0x00ab_cdef)),
            }],
            Some(&mut host),
        )
        .unwrap();
    let root = result.inserted_ids[0].unwrap();
    let rect = document.snapshot().rects[0];
    equal(100.0, rect.width);
    equal(20.0, rect.height);
    assert!(!host.requests.is_empty());
    for &(node, content, request) in &host.requests {
        assert_eq!((node, content), (root, 0x00ab_cdef));
        assert_eq!(request.width.mode, MeasureMode::Exactly);
    }
}

// ───────────────────────────── the document's own rules ─────────────────────────────

/// A wrapping row of three paragraphs and a fixed box.
fn paragraphs() -> Vec<(Option<usize>, flex::Style, Option<u64>)> {
    let row = flex::Style {
        wrap: flex::FlexWrap::Wrap,
        column_gap: points(4.0),
        ..width(300.0)
    };
    vec![
        (None, row, None),
        (Some(0), flex::Style::DEFAULT, text(40, 200)),
        (Some(0), flex::Style::DEFAULT, text(30, 120)),
        (Some(0), flex::Style::DEFAULT, text(60, 90)),
        (Some(0), width(30.0), None),
    ]
}

fn patch(target: NodeId, fields: u32, style: Style) -> Mutation {
    Mutation::Patch {
        target: NodeRef::Existing(target),
        fields: StylePatch {
            fields,
            semantics: 0,
            extras: 0,
            style,
        },
    }
}

#[test]
fn answers_are_reused_until_the_content_or_the_style_of_the_leaf_changes() {
    let nodes = paragraphs();
    let mut host = Host::default();
    let (mut document, ids) = build(&nodes, &mut host);
    let asked = host.requests.len();
    assert!(asked > 0);
    let revision = |document: &UiDocument| document.document_revision();

    // A color change lays nothing out and asks nothing; no measurer is needed for it.
    let recolor = patch(
        ids[1],
        fields::RGBA,
        Style {
            rgba: 9,
            ..Style::default()
        },
    );
    document
        .apply_batch(revision(&document), &[recolor])
        .unwrap();

    // The fixed box grows: the row is laid out again and the paragraphs are asked only what is new.
    let grow = patch(ids[4], fields::WIDTH, style(width(60.0), None));
    host.requests.clear();
    document
        .apply_batch_with(revision(&document), &[grow], Some(&mut host))
        .unwrap();
    let after_grow = host.requests.clone();
    // Shrinking it back is answered entirely from what the document kept.
    let shrink = patch(ids[4], fields::WIDTH, style(width(30.0), None));
    host.requests.clear();
    document
        .apply_batch_with(revision(&document), &[shrink], Some(&mut host))
        .unwrap();
    assert!(host.requests.is_empty(), "{:?}", host.requests);
    // So it needs no measurer at all.
    document.apply_batch(revision(&document), &[grow]).unwrap();
    let _ = after_grow;

    // New content for one paragraph: only that paragraph is asked, and the others' answers stay.
    let new_text = patch(
        ids[2],
        fields::CONTENT,
        style(flex::Style::DEFAULT, text(30, 240)),
    );
    host.requests.clear();
    document
        .apply_batch_with(revision(&document), &[new_text], Some(&mut host))
        .unwrap();
    assert!(!host.requests.is_empty());
    assert!(
        host.requests
            .iter()
            .all(|request| request.0 == ids[2] || request.0 == ids[3]),
        "only the changed paragraph and the one its new size moves are asked: {:?}",
        host.requests
    );
    assert!(host.requests.iter().any(|request| request.0 == ids[2]));
    assert!(
        host.requests
            .iter()
            .filter(|request| request.0 == ids[2])
            .all(|request| request.1 == text(30, 240).unwrap())
    );

    // Without a measurer, a batch that must measure fails, names the leaf, and commits nothing.
    let before = document.snapshot().rects.to_vec();
    let failure = document
        .stage_batch(
            revision(&document),
            &[patch(
                ids[3],
                fields::CONTENT,
                style(flex::Style::DEFAULT, text(10, 10)),
            )],
            None,
        )
        .unwrap_err();
    assert_eq!(failure.error, RetainedError::MissingMeasurer);
    assert_eq!(failure.node, Some(ids[3]));
    document.discard_staged();
    assert_eq!(document.snapshot().rects, before.as_slice());
}

#[test]
fn a_measured_node_is_a_leaf_in_the_final_tree() {
    let nodes = paragraphs();
    let mut host = Host::default();
    let (mut document, ids) = build(&nodes, &mut host);
    let revision = document.document_revision();
    // A child under a measured leaf.
    let failure = document
        .stage_batch(
            revision,
            &[Mutation::Insert {
                parent: Some(NodeRef::Existing(ids[1])),
                before: None,
                style: style(width(5.0), None),
            }],
            Some(&mut host),
        )
        .unwrap_err();
    assert_eq!(
        (failure.error, failure.node),
        (RetainedError::InvalidStyle, Some(ids[1]))
    );
    // Content on a container.
    let failure = document
        .stage_batch(
            revision,
            &[patch(
                ids[0],
                fields::CONTENT,
                style(flex::Style::DEFAULT, MEASURED),
            )],
            Some(&mut host),
        )
        .unwrap_err();
    assert_eq!(
        (failure.error, failure.node),
        (RetainedError::InvalidStyle, Some(ids[0]))
    );
    document.discard_staged();
    // A leaf that stops being measured can take children; one that gets children in the same batch too.
    document
        .apply_batch_with(
            revision,
            &[
                patch(ids[1], fields::CONTENT, style(flex::Style::DEFAULT, None)),
                Mutation::Insert {
                    parent: Some(NodeRef::Existing(ids[1])),
                    before: None,
                    style: style(width(5.0), None),
                },
            ],
            Some(&mut host),
        )
        .unwrap();
}

#[test]
fn a_measurer_that_fails_or_answers_nonsense_rolls_the_batch_back() {
    let nodes = paragraphs();
    let mut host = Host::default();
    let (mut document, ids) = build(&nodes, &mut host);
    let revision = document.document_revision();
    let before = document.snapshot().rects.to_vec();
    let change = [patch(
        ids[2],
        fields::CONTENT,
        style(flex::Style::DEFAULT, text(35, 150)),
    )];
    type Answer = fn(u64, MeasureRequest) -> Option<Size>;
    let answers: [(Answer, RetainedError); 5] = [
        (|_, _| None, RetainedError::MeasurementFailed),
        (
            |_, _| {
                Some(Size {
                    width: f64::NAN,
                    height: 1.0,
                })
            },
            RetainedError::InvalidMeasurement,
        ),
        (
            |_, _| {
                Some(Size {
                    width: 1.0,
                    height: f64::INFINITY,
                })
            },
            RetainedError::InvalidMeasurement,
        ),
        (
            |_, _| {
                Some(Size {
                    width: -1.0,
                    height: 1.0,
                })
            },
            RetainedError::InvalidMeasurement,
        ),
        (
            |_, _| {
                Some(Size {
                    width: 1.0,
                    height: -0.5,
                })
            },
            RetainedError::InvalidMeasurement,
        ),
    ];
    for (answer, error) in answers {
        let mut bad = Host {
            answer,
            ..Host::default()
        };
        let failure = document
            .stage_batch(revision, &change, Some(&mut bad))
            .unwrap_err();
        assert_eq!((failure.error, failure.node), (error, Some(ids[2])));
        document.discard_staged();
        assert_eq!(document.snapshot().rects, before.as_slice());
        assert_eq!(document.document_revision(), revision);
    }
    // The same batch with a sound measurer then commits, and the verifier finds it exact.
    document
        .apply_batch_with(revision, &change, Some(&mut host))
        .unwrap();
}

#[test]
fn random_batches_with_measured_leaves_match_the_stateless_engine_and_never_ask_twice() {
    let mut random = Seeded(0x7e47_5eed);
    let mut document = UiDocument::new().unwrap();
    document.verify_measurer = Some(intrinsic);
    let mut host = Host::default();
    // What the document has been asked, per node and content. The cache keeps a leaf's 8 most recently used
    // answers and this mirror cannot see the hits, so a leaf is checked only while it has had at most 8.
    let mut seen: Vec<(NodeId, u64, Vec<MeasureRequest>)> = Vec::new();
    let mut checked = 0usize;
    let mut repeats = 0usize;
    let random_text = |random: &mut Seeded| {
        let minimum = random.next(0, 60) as u32;
        text(minimum, minimum + random.next(0, 240) as u32)
    };
    let root = document
        .apply_batch_with(
            0,
            &[Mutation::Insert {
                parent: None,
                before: None,
                style: style(
                    flex::Style {
                        width: points(600.0),
                        display: flex::Display::Flex,
                        ..random_style(&mut random)
                    },
                    None,
                ),
            }],
            Some(&mut host),
        )
        .unwrap()
        .inserted_ids[0]
        .unwrap();
    let (mut accepted, mut rejected, mut measured_layouts) = (0, 0, 0);
    for _ in 0..400 {
        let live: Vec<NodeId> = document
            .snapshot()
            .rects
            .iter()
            .map(|rect| rect.id)
            .collect();
        let pick = |random: &mut Seeded| live[random.next(0, live.len() as u64) as usize];
        let mut operations = Vec::new();
        let mut patched = Vec::new();
        for _ in 0..random.next(1, 4) {
            let target = pick(&mut random);
            match random.next(0, 10) {
                0..=3 => operations.push(Mutation::Insert {
                    parent: Some(NodeRef::Existing(target)),
                    before: None,
                    style: style(
                        random_style(&mut random),
                        if random.next(0, 2) == 0 {
                            random_text(&mut random)
                        } else {
                            None
                        },
                    ),
                }),
                4..=6 => {
                    let content = if random.next(0, 3) == 0 {
                        None
                    } else {
                        random_text(&mut random)
                    };
                    let fields = random.next(1, 1 << 29) as u32 & fields::ALL;
                    patched.push(target);
                    operations.push(patch(
                        target,
                        fields,
                        style(random_style(&mut random), content),
                    ));
                }
                7 if target != root => operations.push(Mutation::Move {
                    target: NodeRef::Existing(target),
                    parent: NodeRef::Existing(pick(&mut random)),
                    before: None,
                }),
                8 if target != root => operations.push(Mutation::RemoveSubtree {
                    target: NodeRef::Existing(target),
                }),
                _ => {}
            }
        }
        host.requests.clear();
        let revision = document.document_revision();
        let outcome = document.apply_batch_with(revision, &operations, Some(&mut host));
        // A changed node forgets its answers; a rolled-back batch forgets those of everything it touched.
        if outcome.is_ok() {
            accepted += 1;
            seen.retain(|entry| !patched.contains(&entry.0));
        } else {
            rejected += 1;
            seen.clear();
        }
        if !host.requests.is_empty() {
            measured_layouts += 1;
        }
        for &(node, content, request) in &host.requests {
            let entry = match seen
                .iter()
                .position(|entry| entry.0 == node && entry.1 == content)
            {
                Some(index) => &mut seen[index],
                None => {
                    seen.push((node, content, Vec::new()));
                    seen.last_mut().unwrap()
                }
            };
            // A leaf past 8 distinct requests may legitimately be asked again: it is no longer checked.
            if entry.2.len() <= 8 {
                if entry.2.contains(&request) {
                    repeats += 1;
                } else {
                    checked += 1;
                }
                entry.2.push(request);
            }
        }
    }
    assert!(
        checked > 500,
        "only {checked} requests were checked for repeats"
    );
    assert!(
        accepted > 200 && rejected > 10,
        "accepted {accepted}, rejected {rejected}"
    );
    assert!(
        measured_layouts > 100,
        "only {measured_layouts} batches measured anything"
    );
    assert_eq!(repeats, 0, "the document asked an answered request again");
    let measured = (0..document.slots.len())
        .filter(|&index| {
            document.slots[index].node.is_some() && document.styles[index].content.is_some()
        })
        .count();
    assert!(measured > 10, "only {measured} measured leaves at the end");
}

// ───────────────────────────── the ABI decision, measured ─────────────────────────────

/// The two ways a host could answer measurements, run on the same documents and batches, in-process (no FFI):
///
/// - callback: the pass asks the host as it goes (what the ABI does);
/// - pending: a round answers what it knows and gives a placeholder (0 × 0) for the rest, so it can collect every
///   request it reaches; the host answers them and the batch is staged again, until a round needs nothing new.
///   Everything a placeholder may have reached is forgotten before the next round: the nodes the round computed,
///   and each asked leaf with its ancestors (a placeholder can reach an ancestor's cached content size without a
///   layout of that ancestor).
///
/// `cargo test --release --lib measurement_strategies -- --ignored --nocapture`
#[test]
#[ignore = "a measurement, not a check; run it by name"]
fn measurement_strategies() {
    use std::collections::HashMap;
    use std::time::Instant;

    type Key = (NodeId, u64, u8, [u64; 2]);
    fn key_of(node: NodeId, content: u64, request: MeasureRequest) -> Key {
        let tag = |mode: MeasureMode| mode as u8;
        (
            node,
            content,
            tag(request.width.mode) | tag(request.height.mode) << 2,
            [request.width.size.to_bits(), request.height.size.to_bits()],
        )
    }
    struct Pending<'a> {
        answered: &'a HashMap<Key, Size>,
        missing: Vec<(NodeId, u64, MeasureRequest)>,
    }
    impl Measurer for Pending<'_> {
        fn measure(&mut self, node: NodeId, content: u64, request: MeasureRequest) -> Option<Size> {
            match self.answered.get(&key_of(node, content, request)) {
                Some(&size) => Some(size),
                None => {
                    self.missing.push((node, content, request));
                    Some(Size::default())
                }
            }
        }
    }
    struct Counting(usize);
    impl Measurer for Counting {
        fn measure(&mut self, _: NodeId, content: u64, request: MeasureRequest) -> Option<Size> {
            self.0 += 1;
            Some(intrinsic(content, request))
        }
    }

    /// A column of `panels` wrapping rows of `paragraphs` texts each.
    fn page(panels: usize, paragraphs: usize, random: &mut Seeded) -> Vec<Mutation> {
        let mut operations = vec![Mutation::Insert {
            parent: None,
            before: None,
            style: style(
                flex::Style {
                    direction: flex::FlexDirection::Column,
                    ..width(800.0)
                },
                None,
            ),
        }];
        for _ in 0..panels {
            let panel = operations.len();
            operations.push(Mutation::Insert {
                parent: Some(NodeRef::Inserted(0)),
                before: None,
                style: style(
                    flex::Style {
                        wrap: flex::FlexWrap::Wrap,
                        column_gap: points(6.0),
                        ..flex::Style::DEFAULT
                    },
                    None,
                ),
            });
            for _ in 0..paragraphs {
                let minimum = 20 + random.next(0, 60) as u32;
                operations.push(Mutation::Insert {
                    parent: Some(NodeRef::Inserted(panel)),
                    before: None,
                    style: style(
                        flex::Style {
                            grow: 1.0,
                            ..flex::Style::DEFAULT
                        },
                        text(minimum, minimum + 40 + random.next(0, 400) as u32),
                    ),
                });
            }
        }
        operations
    }

    for (panels, paragraphs) in [(10, 20), (50, 40)] {
        let mut random = Seeded(0x51de_5eed);
        let build = page(panels, paragraphs, &mut random);
        // The batches after the build: the page narrows (every text gets new widths), and one text changes.
        let mut callback = UiDocument::new().unwrap();
        let mut pending = UiDocument::new().unwrap();
        callback.verify_commits = false;
        pending.verify_commits = false;
        let mut answered: HashMap<Key, Size> = HashMap::new();
        let mut rows = Vec::new();
        let mut ids: Vec<NodeId> = Vec::new();
        for step in 0..12 {
            let operations: Vec<Mutation> = match step {
                0 => build.clone(),
                1..=6 => vec![patch(
                    ids[0],
                    fields::WIDTH,
                    style(width(800.0 - 37.0 * step as f64), None),
                )],
                _ => vec![patch(
                    ids[2 + step],
                    fields::CONTENT,
                    style(flex::Style::DEFAULT, text(30, 500 + step as u32)),
                )],
            };
            // Callback.
            let mut counting = Counting(0);
            let start = Instant::now();
            let result = callback
                .apply_batch_with(
                    callback.document_revision(),
                    &operations,
                    Some(&mut counting),
                )
                .unwrap();
            let callback_time = start.elapsed();
            if step == 0 {
                ids = result.inserted_ids.iter().map(|id| id.unwrap()).collect();
            }
            // Pending requests, on the other document (same slots, its own epoch).
            let operations: Vec<Mutation> = operations
                .iter()
                .map(|operation| match *operation {
                    Mutation::Patch {
                        target: NodeRef::Existing(id),
                        fields,
                    } => Mutation::Patch {
                        target: NodeRef::Existing(NodeId::from_parts(
                            pending.epoch,
                            id.slot,
                            id.generation,
                        )),
                        fields,
                    },
                    other => other,
                })
                .collect();
            let (mut rounds, mut asked) = (0, 0);
            let start = Instant::now();
            loop {
                rounds += 1;
                let mut round = Pending {
                    answered: &answered,
                    missing: Vec::new(),
                };
                let revision = pending.document_revision();
                let staged = pending.stage_batch(revision, &operations, Some(&mut round));
                let missing = round.missing;
                if missing.is_empty() {
                    staged.map_err(|failure| failure.error).unwrap();
                    pending.commit_staged();
                    break;
                }
                let computed: Vec<u32> = pending.engine.computed().to_vec();
                for slot in computed {
                    pending.engine.invalidate(slot);
                }
                for &(node, _, _) in &missing {
                    let mut current = Some(node.slot);
                    while let Some(slot) = current {
                        pending.engine.invalidate(slot);
                        current = pending.slots[slot as usize]
                            .node
                            .and_then(|node| node.parent);
                    }
                }
                pending.discard_staged();
                for (node, content, request) in missing {
                    asked += 1;
                    answered.insert(key_of(node, content, request), intrinsic(content, request));
                }
            }
            let pending_time = start.elapsed();
            let boxes = |document: &UiDocument| -> Vec<_> {
                document
                    .snapshot()
                    .rects
                    .iter()
                    .map(|rect| {
                        (
                            rect.id.slot,
                            rect.id.generation,
                            rect.x,
                            rect.y,
                            rect.width,
                            rect.height,
                        )
                    })
                    .collect()
            };
            let (left, right) = (boxes(&callback), boxes(&pending));
            assert_eq!(left.len(), right.len());
            if let Some(index) = (0..left.len()).find(|&index| left[index] != right[index]) {
                panic!(
                    "step {step}: the strategies differ at {index}: callback {:?}, pending {:?}",
                    left[index], right[index]
                );
            }
            rows.push((step, counting.0, callback_time, rounds, asked, pending_time));
        }
        println!(
            "{} nodes ({panels} rows of {paragraphs} texts); step 0 builds, 1-6 narrow the page, 7-11 change a text",
            build.len()
        );
        for (step, calls, callback_time, rounds, asked, pending_time) in rows {
            println!(
                "  step {step:2}: callback {calls:5} calls {:9.1} us | pending {rounds} rounds, {asked:5} requests {:9.1} us",
                callback_time.as_secs_f64() * 1e6,
                pending_time.as_secs_f64() * 1e6
            );
        }
    }
}
