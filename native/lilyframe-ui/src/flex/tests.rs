//! The flexbox engine against L5: the shared Chromium fixtures (`flex.json`, read from the C# test project so
//! there is one source of truth), then L5's behaviour tests (`FlexBehaviorTests.cs`, `IntrinsicAndSizingTests.cs`)
//! ported one by one, then what only the Rust engine has to prove (limits, errors, determinism).

pub(crate) mod json;

use std::collections::HashMap;

use json::Json;

use super::*;

const FIXTURES: &str = include_str!("../../../../tests/LilyFrame.Layout.Tests/Fixtures/flex.json");

/// The fixture tolerance of `FixtureTests.cs`.
const FIXTURE_TOLERANCE: f64 = 0.00001;

// ───────────────────────────── shared fixtures ─────────────────────────────

#[test]
fn every_shared_fixture_matches_its_expected_boxes() {
    let fixtures = Json::parse(FIXTURES);
    let mut failures = Vec::new();
    let mut checked = 0;
    for fixture in fixtures.items() {
        let name = fixture.get("name").expect("fixture name").text();
        let mut tree = None;
        let mut ids = HashMap::new();
        build_fixture_node(
            fixture.get("tree").expect("fixture tree"),
            None,
            &mut tree,
            &mut ids,
        );
        let tree = tree.expect("fixture root");
        let available = fixture
            .get("available")
            .map_or(Constraints::default(), |available| Constraints {
                width: available
                    .get("width")
                    .filter(|value| **value != Json::Null)
                    .map(Json::number),
                height: available
                    .get("height")
                    .filter(|value| **value != Json::Null)
                    .map(Json::number),
            });
        let layout = compute_layout(&tree, available, None)
            .unwrap_or_else(|error| panic!("{name}: {error:?}"));
        let expected = fixture.get("expected").expect("fixture expected").members();
        if expected.len() != tree.len() {
            failures.push(format!(
                "{name}: {} expected boxes, {} laid out",
                expected.len(),
                tree.len()
            ));
        }
        for (id, rect) in expected {
            let Some(node) = ids.get(id.as_str()) else {
                failures.push(format!("{name}: missing {id}"));
                continue;
            };
            let bounds = layout.node(*node).bounds;
            let actual = [bounds.x, bounds.y, bounds.width, bounds.height];
            for (index, value) in rect.items().iter().map(Json::number).enumerate() {
                if (value - actual[index]).abs() > FIXTURE_TOLERANCE {
                    failures.push(format!(
                        "{name}/{id}[{index}]: expected {value}, actual {}",
                        actual[index]
                    ));
                }
            }
        }
        checked += 1;
    }
    assert!(
        failures.is_empty(),
        "{} fixture mismatches:\n{}",
        failures.len(),
        failures.join("\n")
    );
    assert_eq!(
        checked,
        FIXTURES.matches("\"name\"").count(),
        "every fixture of flex.json is checked"
    );
    assert!(
        checked >= 29,
        "flex.json had 29 fixtures when this test was written"
    );
}

fn build_fixture_node<'a>(
    json: &'a Json,
    parent: Option<NodeId>,
    tree: &mut Option<FlexTree>,
    ids: &mut HashMap<&'a str, NodeId>,
) {
    let mut style = Style::default();
    let mut id = None;
    for (key, value) in json.members() {
        match key.as_str() {
            "id" => id = Some(value.text()),
            "style" => style = fixture_style(value),
            "children" => {}
            other => panic!("unsupported fixture node key {other}"),
        }
    }
    let node = match parent {
        None => {
            *tree = Some(FlexTree::new(style));
            NodeId::ROOT
        }
        Some(parent) => tree
            .as_mut()
            .expect("root first")
            .add(parent, style)
            .expect("valid fixture tree"),
    };
    let id = id.expect("every fixture node has an id");
    assert!(ids.insert(id, node).is_none(), "duplicate fixture id {id}");
    if let Some(children) = json.get("children") {
        for child in children.items() {
            build_fixture_node(child, Some(node), tree, ids);
        }
    }
}

/// `FixtureTests.cs` reads styles with `System.Text.Json`: case-insensitive names, kebab-case enums, lengths as a
/// number, "auto" or "N%", edge lengths as one length or an object whose missing edges are zero.
fn fixture_style(json: &Json) -> Style {
    let mut style = Style::default();
    for (key, value) in json.members() {
        match key.as_str() {
            "display" => {
                style.display = keyword(
                    value,
                    &[
                        ("flex", Display::Flex),
                        ("block", Display::Block),
                        ("none", Display::None),
                    ],
                )
            }
            "direction" => {
                style.direction = keyword(
                    value,
                    &[
                        ("row", FlexDirection::Row),
                        ("row-reverse", FlexDirection::RowReverse),
                        ("column", FlexDirection::Column),
                        ("column-reverse", FlexDirection::ColumnReverse),
                    ],
                )
            }
            "wrap" => {
                style.wrap = keyword(
                    value,
                    &[
                        ("no-wrap", FlexWrap::NoWrap),
                        ("wrap", FlexWrap::Wrap),
                        ("wrap-reverse", FlexWrap::WrapReverse),
                    ],
                )
            }
            "justifyContent" => {
                style.justify_content = keyword(
                    value,
                    &[
                        ("flex-start", JustifyContent::FlexStart),
                        ("flex-end", JustifyContent::FlexEnd),
                        ("center", JustifyContent::Center),
                        ("space-between", JustifyContent::SpaceBetween),
                        ("space-around", JustifyContent::SpaceAround),
                        ("space-evenly", JustifyContent::SpaceEvenly),
                    ],
                )
            }
            "alignItems" => style.align_items = align(value),
            "alignSelf" => style.align_self = align(value),
            "alignContent" => {
                style.align_content = keyword(
                    value,
                    &[
                        ("flex-start", AlignContent::FlexStart),
                        ("flex-end", AlignContent::FlexEnd),
                        ("center", AlignContent::Center),
                        ("stretch", AlignContent::Stretch),
                        ("space-between", AlignContent::SpaceBetween),
                        ("space-around", AlignContent::SpaceAround),
                        ("space-evenly", AlignContent::SpaceEvenly),
                    ],
                )
            }
            "grow" => style.grow = value.number(),
            "shrink" => style.shrink = value.number(),
            "basis" => style.basis = length(value),
            "width" => style.width = length(value),
            "height" => style.height = length(value),
            "minWidth" => style.min_width = length(value),
            "minHeight" => style.min_height = length(value),
            "maxWidth" => style.max_width = length(value),
            "maxHeight" => style.max_height = length(value),
            "padding" => style.padding = edge_lengths(value),
            "border" => style.border = edges(value),
            "margin" => style.margin = edge_lengths(value),
            "rowGap" => style.row_gap = length(value),
            "columnGap" => style.column_gap = length(value),
            "boxSizing" => {
                style.box_sizing = keyword(
                    value,
                    &[
                        ("content-box", BoxSizing::ContentBox),
                        ("border-box", BoxSizing::BorderBox),
                    ],
                )
            }
            "aspectRatio" => style.aspect_ratio = Some(value.number()),
            "position" => {
                style.position = keyword(
                    value,
                    &[
                        ("relative", Position::Relative),
                        ("absolute", Position::Absolute),
                        ("static", Position::Static),
                    ],
                )
            }
            "inset" => style.inset = edge_lengths(value),
            "overflow" => {
                style.overflow = keyword(
                    value,
                    &[
                        ("visible", Overflow::Visible),
                        ("hidden", Overflow::Hidden),
                        ("scroll", Overflow::Scroll),
                        ("auto", Overflow::Auto),
                        ("clip", Overflow::Clip),
                    ],
                )
            }
            "order" => style.order = value.number() as i32,
            other => panic!("unsupported fixture style key {other}"),
        }
    }
    style
}

fn keyword<T: Copy>(json: &Json, values: &[(&str, T)]) -> T {
    let text = json.text();
    values
        .iter()
        .find(|(name, _)| *name == text)
        .map(|(_, value)| *value)
        .unwrap_or_else(|| panic!("unknown keyword {text}"))
}

fn align(json: &Json) -> Align {
    keyword(
        json,
        &[
            ("auto", Align::Auto),
            ("flex-start", Align::FlexStart),
            ("flex-end", Align::FlexEnd),
            ("center", Align::Center),
            ("stretch", Align::Stretch),
            ("baseline", Align::Baseline),
        ],
    )
}

fn length(json: &Json) -> Length {
    match json {
        Json::Number(value) => Length::Points(*value),
        Json::String(text) if text == "auto" => Length::Auto,
        Json::String(text) if text.ends_with('%') => Length::Percent(
            text[..text.len() - 1]
                .parse()
                .unwrap_or_else(|_| panic!("bad percentage {text}")),
        ),
        other => panic!("unsupported length {other:?}"),
    }
}

fn edge_lengths(json: &Json) -> EdgeLengths {
    let Json::Object(_) = json else {
        return EdgeLengths::all(length(json));
    };
    for (key, _) in json.members() {
        assert!(
            matches!(key.as_str(), "left" | "top" | "right" | "bottom"),
            "unknown edge {key}"
        );
    }
    let edge = |name: &str| json.get(name).map_or(Length::ZERO, length);
    EdgeLengths {
        left: edge("left"),
        top: edge("top"),
        right: edge("right"),
        bottom: edge("bottom"),
    }
}

fn edges(json: &Json) -> Edges {
    for (key, _) in json.members() {
        assert!(
            matches!(key.as_str(), "left" | "top" | "right" | "bottom"),
            "unknown edge {key}"
        );
    }
    let edge = |name: &str| json.get(name).map_or(0.0, Json::number);
    Edges {
        left: edge("left"),
        top: edge("top"),
        right: edge("right"),
        bottom: edge("bottom"),
    }
}

// ───────────────────────────── helpers for the ported behaviour tests ─────────────────────────────

fn p(value: f64) -> Length {
    Length::Points(value)
}

fn container(width: f64, height: f64) -> Style {
    Style {
        width: p(width),
        height: p(height),
        ..Style::default()
    }
}

fn leaf(width: f64, height: f64, extra: Style) -> Style {
    Style {
        width: p(width),
        height: p(height),
        ..extra
    }
}

/// `Assert.Equal(expected, actual, 7)`: equal once rounded to seven decimals.
fn equal(expected: f64, actual: f64) {
    assert!(
        (expected - actual).abs() < 5e-8,
        "expected {expected}, actual {actual}"
    );
}

/// A root with leaf children; returns the layout and the children's ids.
fn flex(root: Style, children: &[Style]) -> (FlexLayout, Vec<NodeId>) {
    let mut tree = FlexTree::new(root);
    let ids: Vec<NodeId> = children
        .iter()
        .map(|style| tree.add(NodeId::ROOT, *style).unwrap())
        .collect();
    (
        compute_layout(&tree, Constraints::default(), None).unwrap(),
        ids,
    )
}

fn bounds(layout: &FlexLayout, node: NodeId) -> Rect {
    layout.node(node).bounds
}

/// `IntrinsicMeasurer` of `IntrinsicAndSizingTests.cs`: min- and max-content widths per node, wrapping text of
/// 20-point lines; it records every request.
#[derive(Default)]
struct IntrinsicMeasurer {
    sizes: HashMap<NodeId, (f64, f64)>,
    requests: Vec<(NodeId, MeasureRequest)>,
}

impl ContentMeasurer for IntrinsicMeasurer {
    fn measure(&mut self, node: NodeId, request: MeasureRequest) -> Size {
        self.requests.push((node, request));
        let (minimum, maximum) = self.sizes[&node];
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
}

impl IntrinsicMeasurer {
    fn add(
        &mut self,
        tree: &mut FlexTree,
        parent: NodeId,
        style: Style,
        minimum: f64,
        maximum: f64,
    ) -> NodeId {
        let node = tree.add_measured(parent, style).unwrap();
        self.sizes.insert(node, (minimum, maximum));
        node
    }

    fn lay_out(&mut self, tree: &FlexTree, available: Constraints) -> FlexLayout {
        compute_layout(tree, available, Some(self)).unwrap()
    }
}

// ───────────────────────────── FlexBehaviorTests.cs ─────────────────────────────

#[test]
fn justification_distributes_remaining_space() {
    for (justify, first, second) in [
        (JustifyContent::FlexStart, 0.0, 20.0),
        (JustifyContent::FlexEnd, 160.0, 180.0),
        (JustifyContent::Center, 80.0, 100.0),
        (JustifyContent::SpaceBetween, 0.0, 180.0),
        (JustifyContent::SpaceAround, 40.0, 140.0),
        // 160 / 3 in 1/64 px, truncated (Chromium's layout unit).
        (JustifyContent::SpaceEvenly, 53.328125, 126.65625),
    ] {
        let root = Style {
            justify_content: justify,
            ..container(200.0, 100.0)
        };
        let (layout, ids) = flex(
            root,
            &[
                leaf(20.0, 10.0, Style::default()),
                leaf(20.0, 10.0, Style::default()),
            ],
        );
        equal(first, bounds(&layout, ids[0]).x);
        equal(second, bounds(&layout, ids[1]).x);
    }
}

#[test]
fn overflow_justification_uses_css_fallback() {
    for (justify, x) in [
        (JustifyContent::FlexStart, 0.0),
        (JustifyContent::FlexEnd, -40.0),
        (JustifyContent::Center, -20.0),
        (JustifyContent::SpaceBetween, 0.0),
        // Safe center (CSS Box Alignment, as Chromium does): an overflowing line starts at the start.
        (JustifyContent::SpaceAround, 0.0),
        (JustifyContent::SpaceEvenly, 0.0),
    ] {
        let root = Style {
            justify_content: justify,
            ..container(100.0, 100.0)
        };
        let (layout, ids) = flex(
            root,
            &[leaf(
                140.0,
                10.0,
                Style {
                    shrink: 0.0,
                    ..Style::default()
                },
            )],
        );
        equal(x, bounds(&layout, ids[0]).x);
    }
}

#[test]
fn align_self_overrides_parent() {
    for (align, y) in [
        (Align::FlexStart, 0.0),
        (Align::FlexEnd, 80.0),
        (Align::Center, 40.0),
        (Align::Stretch, 0.0),
        // A lone baseline-aligned item (its baseline synthesized from its border box) starts the line, as in CSS;
        // L5 laid baseline out as flex-end.
        (Align::Baseline, 0.0),
    ] {
        let root = Style {
            align_items: Align::Center,
            ..container(200.0, 100.0)
        };
        let (layout, ids) = flex(
            root,
            &[leaf(
                20.0,
                20.0,
                Style {
                    align_self: align,
                    ..Style::default()
                },
            )],
        );
        equal(y, bounds(&layout, ids[0]).y);
        equal(20.0, bounds(&layout, ids[0]).height); // Explicit sizes are never stretched.
    }
}

#[test]
fn align_content_positions_lines() {
    for (align, first, second) in [
        (AlignContent::FlexStart, 0.0, 20.0),
        (AlignContent::FlexEnd, 60.0, 80.0),
        (AlignContent::Center, 30.0, 50.0),
        (AlignContent::SpaceBetween, 0.0, 80.0),
        (AlignContent::SpaceAround, 15.0, 65.0),
        (AlignContent::SpaceEvenly, 20.0, 60.0),
        (AlignContent::Stretch, 0.0, 50.0),
    ] {
        let root = Style {
            wrap: FlexWrap::Wrap,
            align_content: align,
            ..container(100.0, 100.0)
        };
        let (layout, ids) = flex(
            root,
            &[
                leaf(60.0, 20.0, Style::default()),
                leaf(60.0, 20.0, Style::default()),
            ],
        );
        equal(first, bounds(&layout, ids[0]).y);
        equal(second, bounds(&layout, ids[1]).y);
    }
}

#[test]
fn reverse_uses_physical_margins() {
    for (direction, x, y) in [
        (FlexDirection::Row, 20.0, 0.0),
        (FlexDirection::RowReverse, 160.0, 0.0),
        (FlexDirection::Column, 0.0, 20.0),
        (FlexDirection::ColumnReverse, 0.0, 60.0),
    ] {
        let root = Style {
            direction,
            ..container(200.0, 100.0)
        };
        let child = leaf(
            20.0,
            20.0,
            Style {
                margin: EdgeLengths::all(p(20.0)),
                ..Style::default()
            },
        );
        let (layout, ids) = flex(root, &[child]);
        // Both axes have 20px margins. The main-start margin is on the physical reversed side.
        equal(if x == 0.0 { 20.0 } else { x }, bounds(&layout, ids[0]).x);
        equal(if y == 0.0 { 20.0 } else { y }, bounds(&layout, ids[0]).y);
    }
}

#[test]
fn auto_margins_are_shared_and_returned_as_used_values() {
    let auto = Style {
        margin: EdgeLengths::AUTO,
        ..Style::default()
    };
    let (layout, ids) = flex(
        container(200.0, 100.0),
        &[leaf(20.0, 20.0, auto), leaf(20.0, 20.0, auto)],
    );
    let margins = layout.node(ids[0]).margins;
    equal(40.0, margins.left);
    equal(40.0, margins.right);
    equal(40.0, margins.top);
    equal(40.0, margins.bottom);
    equal(40.0, bounds(&layout, ids[0]).x);
    equal(140.0, bounds(&layout, ids[1]).x);
}

#[test]
fn cross_auto_overflow_starts_at_zero_rather_than_centering() {
    let child = leaf(
        20.0,
        80.0,
        Style {
            margin: EdgeLengths::AUTO,
            ..Style::default()
        },
    );
    let (layout, ids) = flex(container(100.0, 50.0), &[child]);
    equal(0.0, bounds(&layout, ids[0]).y);
    equal(-30.0, layout.node(ids[0]).margins.bottom);
}

#[test]
fn stretch_honors_max_cross_size_and_margins() {
    let child = Style {
        width: p(20.0),
        max_height: p(40.0),
        margin: EdgeLengths::all(p(10.0)),
        ..Style::default()
    };
    let (layout, ids) = flex(container(200.0, 100.0), &[child]);
    equal(40.0, bounds(&layout, ids[0]).height);
    equal(10.0, bounds(&layout, ids[0]).y);
}

#[test]
fn no_wrap_ignores_align_content_even_if_cross_size_is_larger() {
    let root = Style {
        align_content: AlignContent::FlexEnd,
        ..container(200.0, 100.0)
    };
    let (layout, ids) = flex(root, &[leaf(20.0, 10.0, Style::default())]);
    equal(0.0, bounds(&layout, ids[0]).y);
}

#[test]
fn wrap_with_one_line_still_applies_align_content() {
    let root = Style {
        wrap: FlexWrap::Wrap,
        align_content: AlignContent::FlexEnd,
        ..container(200.0, 100.0)
    };
    let (layout, ids) = flex(root, &[leaf(20.0, 10.0, Style::default())]);
    equal(90.0, bounds(&layout, ids[0]).y);
}

#[test]
fn shrink_weights_use_content_base_not_padding() {
    let (layout, ids) = flex(
        container(180.0, 20.0),
        &[
            Style {
                width: p(100.0),
                padding: EdgeLengths::all(p(10.0)),
                min_width: p(0.0),
                ..Style::default()
            },
            Style {
                width: p(100.0),
                min_width: p(0.0),
                ..Style::default()
            },
        ],
    );
    equal(100.0, bounds(&layout, ids[0]).width);
    equal(80.0, bounds(&layout, ids[1]).width);
}

#[test]
fn fractional_shrink_does_not_necessarily_consume_all_negative_free_space() {
    let item = leaf(
        100.0,
        20.0,
        Style {
            shrink: 0.25,
            min_width: p(0.0),
            ..Style::default()
        },
    );
    let (layout, ids) = flex(container(100.0, 20.0), &[item, item]);
    equal(75.0, bounds(&layout, ids[0]).width);
    equal(75.0, bounds(&layout, ids[1]).width);
}

#[test]
fn oversize_first_item_gets_its_own_line_and_still_shrinks() {
    let root = Style {
        wrap: FlexWrap::Wrap,
        align_content: AlignContent::FlexStart,
        ..container(100.0, 100.0)
    };
    let (layout, ids) = flex(
        root,
        &[
            leaf(
                150.0,
                20.0,
                Style {
                    min_width: p(0.0),
                    ..Style::default()
                },
            ),
            leaf(20.0, 20.0, Style::default()),
        ],
    );
    equal(100.0, bounds(&layout, ids[0]).width);
    equal(20.0, bounds(&layout, ids[1]).y);
}

#[test]
fn wrapping_uses_hypothetical_size_not_unclamped_basis() {
    let root = Style {
        wrap: FlexWrap::Wrap,
        align_content: AlignContent::FlexStart,
        ..container(100.0, 100.0)
    };
    let (layout, ids) = flex(
        root,
        &[
            leaf(
                80.0,
                20.0,
                Style {
                    max_width: p(40.0),
                    ..Style::default()
                },
            ),
            leaf(40.0, 20.0, Style::default()),
        ],
    );
    equal(40.0, bounds(&layout, ids[1]).x);
    equal(0.0, bounds(&layout, ids[1]).y);
}

#[test]
fn percentage_gaps_resolve_against_content_box() {
    let root = Style {
        padding: EdgeLengths::all(p(10.0)),
        column_gap: Length::Percent(10.0),
        ..container(200.0, 100.0)
    };
    let (layout, ids) = flex(
        root,
        &[
            leaf(20.0, 20.0, Style::default()),
            leaf(20.0, 20.0, Style::default()),
        ],
    );
    equal(50.0, bounds(&layout, ids[1]).x);
}

#[test]
fn negative_margins_affect_sibling_positions() {
    let margin = EdgeLengths {
        left: p(-10.0),
        top: p(0.0),
        right: p(-5.0),
        bottom: p(0.0),
    };
    let (layout, ids) = flex(
        container(200.0, 100.0),
        &[
            leaf(
                40.0,
                20.0,
                Style {
                    margin,
                    ..Style::default()
                },
            ),
            leaf(20.0, 20.0, Style::default()),
        ],
    );
    equal(-10.0, bounds(&layout, ids[0]).x);
    equal(25.0, bounds(&layout, ids[1]).x);
}

#[test]
fn empty_and_hidden_items_do_not_introduce_gaps() {
    let root = Style {
        column_gap: p(10.0),
        ..container(200.0, 100.0)
    };
    let (layout, ids) = flex(
        root,
        &[
            Style {
                display: Display::None,
                ..Style::default()
            },
            leaf(20.0, 20.0, Style::default()),
        ],
    );
    equal(0.0, bounds(&layout, ids[1]).x);
    equal(0.0, bounds(&layout, ids[0]).width);
}

#[test]
fn zero_sized_items_still_introduce_gaps() {
    let root = Style {
        column_gap: p(10.0),
        ..container(200.0, 100.0)
    };
    let (layout, ids) = flex(
        root,
        &[Style::default(), leaf(20.0, 20.0, Style::default())],
    );
    equal(10.0, bounds(&layout, ids[1]).x);
}

/// xorshift64*: the C# test's `new Random(5721)` sequence is .NET's own; the property is what is ported.
pub(crate) struct Seeded(pub(crate) u64);

impl Seeded {
    pub(crate) fn next(&mut self, low: u64, high: u64) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        low + self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) % (high - low)
    }
}

#[test]
fn seeded_grow_and_shrink_conserve_space_without_clamps() {
    let mut random = Seeded(5721);
    for _ in 0..500 {
        let count = random.next(2, 12);
        let children: Vec<Style> = (0..count)
            .map(|_| Style {
                basis: p(random.next(20, 300) as f64),
                grow: random.next(1, 5) as f64,
                shrink: random.next(1, 5) as f64,
                min_width: p(0.0),
                ..Style::default()
            })
            .collect();
        let available = random.next(20, 2000) as f64;
        let (layout, ids) = flex(container(available, 20.0), &children);
        equal(
            available,
            ids.iter()
                .map(|&id| bounds(&layout, id).width)
                .fold(0.0, |sum, width| sum + width),
        );
        let mut cursor = 0.0;
        for &id in &ids {
            let child = bounds(&layout, id);
            assert!(child.width.is_finite() && child.width >= 0.0);
            equal(cursor, child.x);
            cursor += child.width;
        }
    }
}

// ───────────────────────────── IntrinsicAndSizingTests.cs ─────────────────────────────

fn two_measured(
    root: Style,
    item: Style,
    minimum: f64,
    maximum: f64,
) -> (FlexLayout, NodeId, NodeId) {
    let mut tree = FlexTree::new(root);
    let mut measurer = IntrinsicMeasurer::default();
    let first = measurer.add(&mut tree, NodeId::ROOT, item, minimum, maximum);
    let second = measurer.add(&mut tree, NodeId::ROOT, item, minimum, maximum);
    (
        measurer.lay_out(&tree, Constraints::default()),
        first,
        second,
    )
}

#[test]
fn automatic_minimum_depends_on_computed_overflow() {
    for (overflow, expected) in [
        (Overflow::Visible, 80.0),
        (Overflow::Clip, 80.0),
        (Overflow::Hidden, 50.0),
        (Overflow::Scroll, 50.0),
        (Overflow::Auto, 50.0),
    ] {
        let item = Style {
            overflow,
            ..Style::default()
        };
        let (layout, first, second) = two_measured(
            Style {
                width: p(100.0),
                ..Style::default()
            },
            item,
            80.0,
            200.0,
        );
        equal(expected, bounds(&layout, first).width);
        equal(expected, bounds(&layout, second).width);
    }
}

#[test]
fn explicit_zero_minimum_allows_content_to_shrink() {
    let item = Style {
        min_width: p(0.0),
        ..Style::default()
    };
    let (layout, first, _) = two_measured(
        Style {
            width: p(100.0),
            ..Style::default()
        },
        item,
        80.0,
        200.0,
    );
    equal(50.0, bounds(&layout, first).width);
}

#[test]
fn specified_main_size_caps_automatic_minimum() {
    let item = Style {
        width: p(60.0),
        ..Style::default()
    };
    let (layout, first, second) = two_measured(
        Style {
            width: p(100.0),
            ..Style::default()
        },
        item,
        80.0,
        200.0,
    );
    equal(60.0, bounds(&layout, first).width);
    equal(60.0, bounds(&layout, second).width);
}

#[test]
fn max_main_size_caps_automatic_minimum() {
    let item = Style {
        max_width: p(30.0),
        ..Style::default()
    };
    let (layout, first, _) = two_measured(
        Style {
            width: p(40.0),
            ..Style::default()
        },
        item,
        80.0,
        200.0,
    );
    equal(30.0, bounds(&layout, first).width);
}

#[test]
fn auto_basis_ignores_max_when_computing_scaled_shrink_weights() {
    let mut tree = FlexTree::new(Style {
        width: p(150.0),
        ..Style::default()
    });
    let mut measurer = IntrinsicMeasurer::default();
    let text = measurer.add(
        &mut tree,
        NodeId::ROOT,
        Style {
            max_width: p(100.0),
            min_width: p(0.0),
            ..Style::default()
        },
        0.0,
        200.0,
    );
    let fixed = tree
        .add(
            NodeId::ROOT,
            Style {
                width: p(100.0),
                min_width: p(0.0),
                ..Style::default()
            },
        )
        .unwrap();
    let layout = measurer.lay_out(&tree, Constraints::default());
    equal(100.0, bounds(&layout, text).width);
    equal(50.0, bounds(&layout, fixed).width);
}

#[test]
fn text_is_remeasured_after_flexing_main_axis() {
    let mut tree = FlexTree::new(Style {
        width: p(150.0),
        ..Style::default()
    });
    let mut measurer = IntrinsicMeasurer::default();
    let text = measurer.add(&mut tree, NodeId::ROOT, Style::default(), 40.0, 200.0);
    tree.add(
        NodeId::ROOT,
        Style {
            width: p(50.0),
            shrink: 0.0,
            ..Style::default()
        },
    )
    .unwrap();
    let layout = measurer.lay_out(&tree, Constraints::default());
    equal(100.0, bounds(&layout, text).width);
    equal(40.0, bounds(&layout, text).height);
    equal(40.0, bounds(&layout, NodeId::ROOT).height);
    assert!(
        measurer
            .requests
            .iter()
            .any(|(_, request)| request.width.mode == MeasureMode::MinContent)
    );
    let exact = MeasureAxis::new(MeasureMode::Exactly, 100.0);
    assert!(
        measurer
            .requests
            .iter()
            .any(|(_, request)| request.width == exact)
    );
}

#[test]
fn column_stretches_width_before_measuring_auto_height() {
    let mut tree = FlexTree::new(Style {
        width: p(100.0),
        direction: FlexDirection::Column,
        ..Style::default()
    });
    let mut measurer = IntrinsicMeasurer::default();
    let text = measurer.add(&mut tree, NodeId::ROOT, Style::default(), 40.0, 200.0);
    let layout = measurer.lay_out(&tree, Constraints::default());
    equal(100.0, bounds(&layout, text).width);
    equal(40.0, bounds(&layout, text).height);
    equal(40.0, bounds(&layout, NodeId::ROOT).height);
}

/// A tree whose root is itself a measured leaf (`FlexTree::new` makes plain roots, so it is marked here).
fn measured_root(style: Style, minimum: f64, maximum: f64) -> FlexLayout {
    let tree = FlexTree::new_measured(style);
    let mut measurer = IntrinsicMeasurer::default();
    measurer.sizes.insert(NodeId::ROOT, (minimum, maximum));
    measurer.lay_out(&tree, Constraints::default())
}

#[test]
fn leaf_max_width_remeasures_wrapping_height() {
    let layout = measured_root(
        Style {
            max_width: p(100.0),
            ..Style::default()
        },
        40.0,
        200.0,
    );
    equal(100.0, bounds(&layout, NodeId::ROOT).width);
    equal(40.0, bounds(&layout, NodeId::ROOT).height);
}

/// A percentage basis counts for nothing in the width the content gives a row, which is its item's preferred width (10),
/// not its content's (100); half of it is then less than the item's minimum, that width again (Brave 158).
#[test]
fn an_indefinite_percent_basis_leaves_the_row_its_items_preferred_width() {
    let mut tree = FlexTree::new(Style::default());
    let mut measurer = IntrinsicMeasurer::default();
    let text = measurer.add(
        &mut tree,
        NodeId::ROOT,
        Style {
            width: p(10.0),
            basis: Length::Percent(50.0),
            ..Style::default()
        },
        0.0,
        100.0,
    );
    let layout = measurer.lay_out(&tree, Constraints::default());
    equal(10.0, bounds(&layout, NodeId::ROOT).width);
    // (Then half of it, its text being able to shrink: Chromium 152.)
    equal(5.0, bounds(&layout, text).width);
}

#[test]
fn indefinite_percent_height_behaves_like_auto() {
    let mut tree = FlexTree::new(Style {
        width: p(200.0),
        ..Style::default()
    });
    let mut measurer = IntrinsicMeasurer::default();
    let text = measurer.add(
        &mut tree,
        NodeId::ROOT,
        Style {
            width: p(100.0),
            height: Length::Percent(50.0),
            ..Style::default()
        },
        40.0,
        200.0,
    );
    let layout = measurer.lay_out(&tree, Constraints::default());
    equal(40.0, bounds(&layout, text).height);
}

#[test]
fn available_root_width_fills_but_height_fits_content() {
    let mut tree = FlexTree::new(Style::default());
    let child = tree
        .add(
            NodeId::ROOT,
            Style {
                width: Length::Percent(50.0),
                height: p(20.0),
                ..Style::default()
            },
        )
        .unwrap();
    let layout = compute_layout(
        &tree,
        Constraints {
            width: Some(300.0),
            height: Some(500.0),
        },
        None,
    )
    .unwrap();
    equal(300.0, bounds(&layout, NodeId::ROOT).width);
    equal(20.0, bounds(&layout, NodeId::ROOT).height);
    equal(150.0, bounds(&layout, child).width);
}

#[test]
fn root_percent_sizes_use_available_dimensions() {
    let tree = FlexTree::new(Style {
        width: Length::Percent(50.0),
        height: Length::Percent(25.0),
        ..Style::default()
    });
    let layout = compute_layout(
        &tree,
        Constraints {
            width: Some(300.0),
            height: Some(400.0),
        },
        None,
    )
    .unwrap();
    equal(150.0, bounds(&layout, NodeId::ROOT).width);
    equal(100.0, bounds(&layout, NodeId::ROOT).height);
}

#[test]
fn aspect_ratio_uses_selected_sizing_box() {
    for (box_sizing, width, height) in [
        (BoxSizing::ContentBox, 120.0, 70.0),
        (BoxSizing::BorderBox, 100.0, 50.0),
    ] {
        let tree = FlexTree::new(Style {
            width: p(100.0),
            aspect_ratio: Some(2.0),
            padding: EdgeLengths::all(p(10.0)),
            box_sizing,
            ..Style::default()
        });
        let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
        equal(width, bounds(&layout, NodeId::ROOT).width);
        equal(height, bounds(&layout, NodeId::ROOT).height);
    }
}

#[test]
fn aspect_ratio_transfers_from_height_to_width() {
    let tree = FlexTree::new(Style {
        height: p(30.0),
        aspect_ratio: Some(2.0),
        ..Style::default()
    });
    let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
    equal(60.0, bounds(&layout, NodeId::ROOT).width);
}

#[test]
fn explicit_both_dimensions_override_aspect_ratio() {
    let tree = FlexTree::new(Style {
        width: p(100.0),
        height: p(100.0),
        aspect_ratio: Some(2.0),
        ..Style::default()
    });
    let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
    equal(100.0, bounds(&layout, NodeId::ROOT).height);
}

#[test]
fn automatic_minimum_includes_transferred_aspect_suggestion() {
    let mut tree = FlexTree::new(container(100.0, 30.0));
    let mut measurer = IntrinsicMeasurer::default();
    let text = measurer.add(
        &mut tree,
        NodeId::ROOT,
        Style {
            height: p(30.0),
            aspect_ratio: Some(4.0),
            ..Style::default()
        },
        20.0,
        200.0,
    );
    tree.add(
        NodeId::ROOT,
        Style {
            width: p(20.0),
            ..Style::default()
        },
    )
    .unwrap();
    let layout = measurer.lay_out(&tree, Constraints::default());
    equal(120.0, bounds(&layout, text).width);
}

#[test]
fn border_box_never_becomes_smaller_than_padding_and_border() {
    let tree = FlexTree::new(Style {
        width: p(5.0),
        height: p(5.0),
        box_sizing: BoxSizing::BorderBox,
        padding: EdgeLengths::all(p(10.0)),
        border: Edges::all(2.0),
        ..Style::default()
    });
    let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
    let root = layout.node(NodeId::ROOT);
    equal(24.0, root.bounds.width);
    equal(24.0, root.bounds.height);
    equal(0.0, root.content_bounds().width);
    equal(12.0, root.content_bounds().x);
}

#[test]
fn min_constraint_wins_over_max_and_preferred_size() {
    let tree = FlexTree::new(Style {
        width: p(10.0),
        min_width: p(80.0),
        max_width: p(20.0),
        ..Style::default()
    });
    let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
    equal(80.0, bounds(&layout, NodeId::ROOT).width);
}

#[test]
fn auto_container_max_width_causes_wrapping() {
    let (layout, _) = flex(
        Style {
            max_width: p(100.0),
            wrap: FlexWrap::Wrap,
            row_gap: p(5.0),
            ..Style::default()
        },
        &[
            leaf(60.0, 20.0, Style::default()),
            leaf(60.0, 20.0, Style::default()),
        ],
    );
    // Fit-content, as CSS: max-content (120, both items on one line) within the max width; L5 used the longest
    // line (60).
    equal(100.0, bounds(&layout, NodeId::ROOT).width);
    equal(45.0, bounds(&layout, NodeId::ROOT).height);
}

#[test]
fn nested_content_minimum_propagates_through_containers() {
    let mut tree = FlexTree::new(Style {
        width: p(100.0),
        ..Style::default()
    });
    let nested = tree.add(NodeId::ROOT, Style::default()).unwrap();
    let mut measurer = IntrinsicMeasurer::default();
    measurer.add(&mut tree, nested, Style::default(), 120.0, 200.0);
    let layout = measurer.lay_out(&tree, Constraints::default());
    equal(120.0, bounds(&layout, nested).width);
}

/// `TextAdapterForwardsTextStyleAndConstraint`: there is no text adapter in Rust; the measurer is told which node
/// it measures and gets the definite width as an exact constraint.
#[test]
fn measurer_is_told_the_node_and_an_exact_width() {
    struct Recording(Vec<(NodeId, MeasureRequest)>);
    impl ContentMeasurer for Recording {
        fn measure(&mut self, node: NodeId, request: MeasureRequest) -> Size {
            self.0.push((node, request));
            Size {
                width: 50.0,
                height: 20.0,
            }
        }
    }
    let mut tree = FlexTree::new(Style::default());
    let text = tree
        .add_measured(
            NodeId::ROOT,
            Style {
                width: p(100.0),
                ..Style::default()
            },
        )
        .unwrap();
    let mut recording = Recording(Vec::new());
    let layout = compute_layout(&tree, Constraints::default(), Some(&mut recording)).unwrap();
    equal(100.0, bounds(&layout, text).width);
    assert!(recording.0.iter().all(|(node, _)| *node == text));
    let exact = MeasureAxis::new(MeasureMode::Exactly, 100.0);
    assert!(
        recording
            .0
            .iter()
            .any(|(_, request)| request.width == exact)
    );
}

// ───────────────────────────── limits, errors and determinism ─────────────────────────────

fn chain(levels: usize, style: &Style) -> (FlexTree, NodeId) {
    let mut tree = FlexTree::new(*style);
    let mut last = NodeId::ROOT;
    for _ in 1..levels {
        last = tree.add(last, *style).unwrap();
    }
    (tree, last)
}

#[test]
fn the_deepest_accepted_tree_lays_out_and_one_level_more_is_refused() {
    // Deep trees: on a stack of the size the depth limit is held to, 1 MiB in release (the hosts' bound) and
    // 4 MiB in debug, whose frames went past a test thread's 2 MiB on main 3fdc464.
    let size = if cfg!(debug_assertions) { 4 << 20 } else { 1 << 20 };
    let worker = std::thread::Builder::new().stack_size(size).spawn(deep_the_deepest_accepted_tree_lays_out_and_one_level_more_is_refused).unwrap();
    if let Err(panic) = worker.join() {
        std::panic::resume_unwind(panic);
    }
}

fn deep_the_deepest_accepted_tree_lays_out_and_one_level_more_is_refused() {
    let fixed = Style {
        width: p(10.0),
        height: p(10.0),
        ..Style::default()
    };
    let (tree, deepest) = chain(MAX_FLEX_DEPTH + 1, &fixed);
    let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
    equal(10.0, bounds(&layout, deepest).width);
    let (tree, _) = chain(MAX_FLEX_DEPTH + 2, &fixed);
    assert_eq!(
        compute_layout(&tree, Constraints::default(), None),
        Err(FlexError::DepthLimit)
    );
}

#[test]
fn the_deepest_auto_sized_tree_lays_out_on_a_two_mebibyte_stack() {
    // The engine recurses once per tree level, as L5 does. Measured on Windows x64 (2026-11-21), the deepest
    // auto-sized row tree used about 11 KB per level in a debug build (1.4 MB in all) and 3.8 KB in release
    // (0.5 MB). Auto sizes take every path: base-size variants, intrinsic sizes, stretch. On main 3fdc464 (2026-11-26)
    // a debug build went past two MiB, the default stack of a Rust test thread: the bound held here is the one the
    // hosts depend on, 1 MiB in release; a debug build is given 4 MiB.
    let worker = std::thread::Builder::new()
        .stack_size(if cfg!(debug_assertions) { 4 << 20 } else { 1 << 20 })
        .spawn(|| {
            let padded = Style {
                padding: EdgeLengths::all(p(1.0)),
                ..Style::default()
            };
            let (tree, deepest) = chain(MAX_FLEX_DEPTH + 1, &padded);
            let layout = compute_layout(
                &tree,
                Constraints {
                    width: Some(1000.0),
                    height: None,
                },
                None,
            )
            .unwrap();
            (bounds(&layout, NodeId::ROOT), bounds(&layout, deepest))
        })
        .unwrap();
    let (root, deepest) = worker.join().expect("no stack overflow");
    // Each level adds its 1-point padding on both sides; a row item without grow keeps its max-content width.
    let levels = (MAX_FLEX_DEPTH + 1) as f64;
    equal(1000.0, root.width);
    equal(2.0 * levels, root.height);
    equal(1.0, deepest.x);
    equal(2.0, deepest.width);
    equal(2.0, deepest.height);
}

/// Every kind of box, one in another down to the deepest level, lays out on the stack of a thread that has 2 MiB: what a
/// program that takes LilyFrame in gives it may be that (FrogLight's own has 64). In a release build on an M1 (23 December
/// 2026) the least that did was 1,094 KiB for absolute boxes, 1,020 for inline blocks, 990 for writing modes in turn, 871 for
/// grids, 782 for floats, 707 for blocks, 604 for tables, 545 for flex containers; and 709 for multi-column containers,
/// balanced or filled in turn (measured later that day, absolute boxes taking 1,095 then).
#[test]
fn every_kind_of_box_at_the_deepest_level_lays_out_on_a_thread_s_stack() {
    let block = Style { display: Display::Block, padding: EdgeLengths::all(p(1.0)), ..Style::default() };
    // (Multi-column containers: balanced, and filled in turn in a definite height, which lays those nested in them out
    // in rows, `Band`, down to `MAX_BAND_LEVELS`.)
    let balanced = Multicol { count: 2, ..Multicol::default() };
    let in_turn = Multicol { count: 2, flags: multicol_flags::FILL_AUTO, ..Multicol::default() };
    let kinds: [(&str, Vec<Style>, Option<Multicol>); 11] = [
        ("blocks", vec![block], None),
        ("flex containers", vec![Style { padding: EdgeLengths::all(p(1.0)), ..Style::default() }], None),
        ("floats", vec![Style { float: Float::Left, ..block }], None),
        ("grids", vec![Style { display: Display::Grid, ..block }], None),
        ("inline blocks", vec![Style { display: Display::FlowRoot, inline: true, ..block }], None),
        ("inline flex containers", vec![Style { inline: true, ..Style::default() }], None),
        ("tables", vec![Style { display: Display::Table, ..Style::default() }, Style { display: Display::TableCell, ..Style::default() }], None),
        ("absolute boxes", vec![Style { position: Position::Absolute, ..block }], None),
        ("writing modes in turn", vec![Style { writing_mode: WritingMode::VerticalRl, ..block }, block], None),
        ("multi-column containers", vec![block], Some(balanced)),
        ("multi-column containers filled in turn", vec![Style { height: p(300.0), ..block }], Some(in_turn)),
    ];
    for (name, styles, columns) in kinds {
        let worker = std::thread::Builder::new()
            .name(name.into())
            .stack_size(if cfg!(debug_assertions) { 16 << 20 } else { 2 << 20 })
            .spawn(move || {
                let mut tree = FlexTree::new(block);
                let mut last = NodeId::ROOT;
                for level in 0..MAX_FLEX_DEPTH {
                    last = tree.add(last, styles[level % styles.len()]).unwrap();
                    if let Some(columns) = columns {
                        tree.set_multicol(last, columns).unwrap();
                    }
                }
                compute_layout(&tree, Constraints { width: Some(1000.0), height: None }, None).unwrap();
            })
            .unwrap();
        worker.join().expect(name);
    }
}

#[test]
fn invalid_styles_name_their_node() {
    let invalid = [
        Style {
            width: p(-1.0),
            ..Style::default()
        },
        Style {
            width: p(f64::NAN),
            ..Style::default()
        },
        Style {
            padding: EdgeLengths::all(Length::Percent(-5.0)),
            ..Style::default()
        },
        Style {
            margin: EdgeLengths::all(p(f64::INFINITY)),
            ..Style::default()
        },
        Style {
            inset: EdgeLengths::all(p(f64::NAN)),
            ..Style::default()
        },
        Style {
            grow: -1.0,
            ..Style::default()
        },
        Style {
            shrink: f64::NAN,
            ..Style::default()
        },
        Style {
            border: Edges::all(-1.0),
            ..Style::default()
        },
        Style {
            aspect_ratio: Some(0.0),
            ..Style::default()
        },
        Style {
            aspect_ratio: Some(f64::INFINITY),
            ..Style::default()
        },
        Style {
            align_items: Align::Auto,
            ..Style::default()
        },
    ];
    for style in invalid {
        let mut tree = FlexTree::new(Style::default());
        let node = tree.add(NodeId::ROOT, style).unwrap();
        assert_eq!(
            compute_layout(&tree, Constraints::default(), None),
            Err(FlexError::InvalidStyle(node)),
            "{style:?}"
        );
    }
    // Negative margins and insets are valid CSS.
    let mut tree = FlexTree::new(Style::default());
    let negative = Style {
        margin: EdgeLengths::all(p(-3.0)),
        inset: EdgeLengths::all(p(-2.0)),
        ..Style::default()
    };
    tree.add(NodeId::ROOT, negative).unwrap();
    assert!(compute_layout(&tree, Constraints::default(), None).is_ok());
}

#[test]
fn invalid_constraints_and_trees_are_refused() {
    let tree = FlexTree::new(Style::default());
    for available in [
        Constraints {
            width: Some(-1.0),
            height: None,
        },
        Constraints {
            width: None,
            height: Some(f64::INFINITY),
        },
        Constraints {
            width: Some(f64::NAN),
            height: None,
        },
    ] {
        assert_eq!(
            compute_layout(&tree, available, None),
            Err(FlexError::InvalidConstraint)
        );
    }
    let mut tree = FlexTree::new(Style::default());
    assert_eq!(
        tree.add(NodeId(7), Style::default()),
        Err(FlexError::InvalidTree)
    );
    let text = tree.add_measured(NodeId::ROOT, Style::default()).unwrap();
    assert_eq!(
        tree.add(text, Style::default()),
        Err(FlexError::InvalidTree)
    );
    assert_eq!(tree.len(), 2);
}

#[test]
fn measured_leaves_need_a_measurer_that_returns_finite_nonnegative_sizes() {
    let mut tree = FlexTree::new(Style::default());
    let text = tree.add_measured(NodeId::ROOT, Style::default()).unwrap();
    assert_eq!(
        compute_layout(&tree, Constraints::default(), None),
        Err(FlexError::MissingMeasurer)
    );

    struct Constant(Size);
    impl ContentMeasurer for Constant {
        fn measure(&mut self, _: NodeId, _: MeasureRequest) -> Size {
            self.0
        }
    }
    for size in [
        Size {
            width: -1.0,
            height: 0.0,
        },
        Size {
            width: 0.0,
            height: f64::NAN,
        },
        Size {
            width: f64::INFINITY,
            height: 1.0,
        },
    ] {
        let result = compute_layout(&tree, Constraints::default(), Some(&mut Constant(size)));
        assert_eq!(result, Err(FlexError::InvalidMeasurement(text)), "{size:?}");
    }
}

#[test]
fn arithmetic_that_leaves_the_finite_range_is_refused() {
    let tree = FlexTree::new(Style {
        padding: EdgeLengths::all(p(f64::MAX)),
        ..Style::default()
    });
    assert_eq!(
        compute_layout(&tree, Constraints::default(), None),
        Err(FlexError::NotFinite)
    );
}

#[test]
fn display_none_hides_a_whole_subtree() {
    let mut tree = FlexTree::new(container(100.0, 100.0));
    let hidden = tree
        .add(
            NodeId::ROOT,
            Style {
                display: Display::None,
                ..container(50.0, 50.0)
            },
        )
        .unwrap();
    let inner = tree.add(hidden, container(20.0, 20.0)).unwrap();
    let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
    assert_eq!(*layout.node(hidden), NodeLayout::default());
    assert_eq!(layout.node(inner).bounds, Rect::default());
}

#[test]
fn the_same_tree_gives_the_same_layout_every_time() {
    let fixtures = Json::parse(FIXTURES);
    let bits = |layout: &FlexLayout| -> Vec<u64> {
        layout
            .nodes()
            .iter()
            .flat_map(|node| {
                [
                    node.bounds.x,
                    node.bounds.y,
                    node.bounds.width,
                    node.bounds.height,
                ]
            })
            .map(f64::to_bits)
            .collect()
    };
    for fixture in fixtures.items() {
        let mut tree = None;
        let mut ids = HashMap::new();
        build_fixture_node(fixture.get("tree").unwrap(), None, &mut tree, &mut ids);
        let tree = tree.unwrap();
        let first = compute_layout(&tree, Constraints::default(), None).unwrap();
        let second = compute_layout(&tree, Constraints::default(), None).unwrap();
        assert_eq!(bits(&first), bits(&second));
    }
}

// ───────────────────────────── the reusable workspace ─────────────────────────────

/// Every field of every node, bit for bit.
fn layout_bits(layout: &FlexLayout) -> Vec<u64> {
    let edges = |edges: Edges| [edges.left, edges.top, edges.right, edges.bottom];
    layout
        .nodes()
        .iter()
        .flat_map(|node| {
            [
                node.bounds.x,
                node.bounds.y,
                node.bounds.width,
                node.bounds.height,
            ]
            .into_iter()
            .chain(edges(node.padding))
            .chain(edges(node.border))
            .chain(edges(node.margins))
        })
        .map(f64::to_bits)
        .collect()
}

/// A random style drawn from every feature the engine has, with plausible values.
pub(crate) fn random_style(random: &mut Seeded) -> Style {
    let mut pick = |count: u64| random.next(0, count);
    let length = |choice: u64, value: f64| match choice {
        0 | 1 => Length::Auto,
        2 => Length::Percent(value / 4.0),
        _ => Length::Points(value),
    };
    let width = length(pick(5), pick(120) as f64);
    let height = length(pick(5), pick(80) as f64);
    let direction = [
        FlexDirection::Row,
        FlexDirection::Column,
        FlexDirection::RowReverse,
        FlexDirection::ColumnReverse,
    ][pick(4) as usize];
    let wrap = [
        FlexWrap::NoWrap,
        FlexWrap::NoWrap,
        FlexWrap::Wrap,
        FlexWrap::WrapReverse,
    ][pick(4) as usize];
    let justify_content = [
        JustifyContent::FlexStart,
        JustifyContent::Center,
        JustifyContent::SpaceBetween,
        JustifyContent::SpaceEvenly,
    ][pick(4) as usize];
    let align_items = [
        Align::Stretch,
        Align::FlexStart,
        Align::Center,
        Align::FlexEnd,
    ][pick(4) as usize];
    let align_content = [
        AlignContent::Stretch,
        AlignContent::Center,
        AlignContent::SpaceAround,
    ][pick(3) as usize];
    let grow = [0.0, 0.0, 1.0, 2.0, 0.5][pick(5) as usize];
    let shrink = [1.0, 1.0, 0.0, 2.0][pick(4) as usize];
    let basis = length(pick(6), pick(60) as f64);
    let padding = EdgeLengths::all(length(2 + pick(3), pick(6) as f64));
    let left_margin = if pick(8) == 0 {
        Length::Auto
    } else {
        p(pick(5) as f64)
    };
    let margin = EdgeLengths {
        left: left_margin,
        ..EdgeLengths::all(p(pick(4) as f64))
    };
    let column_gap = p(pick(5) as f64);
    let row_gap = p(pick(5) as f64);
    let box_sizing = if pick(2) == 0 {
        BoxSizing::ContentBox
    } else {
        BoxSizing::BorderBox
    };
    let order = pick(3) as i32 - 1;
    let mut style = Style {
        width,
        height,
        direction,
        wrap,
        justify_content,
        align_items,
        align_content,
        grow,
        shrink,
        basis,
        padding,
        margin,
        column_gap,
        row_gap,
        box_sizing,
        order,
        ..Style::default()
    };
    match pick(12) {
        0 => style.display = Display::None,
        1 => style.display = Display::Block,
        2 => {
            style.position = Position::Absolute;
            style.inset = EdgeLengths {
                left: p(pick(20) as f64),
                ..EdgeLengths::AUTO
            };
        }
        3 => style.aspect_ratio = Some(1.0 + pick(3) as f64),
        4 => style.min_width = p(pick(40) as f64),
        5 => style.max_width = p(20.0 + pick(80) as f64),
        6 => style.overflow = Overflow::Hidden,
        7 => style.position = Position::Static,
        8 => {
            style.display = Display::Block;
            style.position = Position::Static;
        }
        _ => {}
    }
    style
}

fn random_tree(random: &mut Seeded, nodes: usize) -> FlexTree {
    let mut tree = FlexTree::new(Style {
        width: p(400.0),
        ..random_style(random)
    });
    for index in 1..nodes {
        let parent = NodeId(random.next(0, index as u64) as u32);
        tree.add(parent, random_style(random)).unwrap();
    }
    tree
}

fn invalidate_ancestry(workspace: &mut pass::Workspace, parents: &[Option<u32>], node: u32) {
    let mut current = Some(node);
    while let Some(index) = current {
        workspace.invalidate(index);
        current = parents[index as usize];
    }
}

#[test]
fn a_reused_workspace_lays_out_bit_for_bit_like_a_fresh_one() {
    let mut random = Seeded(911);
    for _ in 0..40 {
        let count = 1 + random.next(1, 60) as usize;
        let tree = random_tree(&mut random, count);
        let available = Constraints {
            width: Some(500.0),
            height: Some(300.0),
        };
        let fresh = compute_layout(&tree, available, None).unwrap();
        let mut workspace = pass::Workspace::default();
        for _ in 0..3 {
            let reused = compute_layout_in(&mut workspace, &tree, available, None).unwrap();
            assert_eq!(layout_bits(&reused), layout_bits(&fresh));
        }
    }
}

#[test]
fn invalidating_a_changed_node_and_its_ancestors_is_exact() {
    let mut random = Seeded(4242);
    let mut checked = 0;
    for _ in 0..30 {
        let count = 2 + random.next(1, 80) as usize;
        let mut tree = random_tree(&mut random, count);
        let parents = tree.parents();
        let available = Constraints {
            width: Some(600.0),
            height: None,
        };
        let mut workspace = pass::Workspace::default();
        compute_layout_in(&mut workspace, &tree, available, None).unwrap();
        for _ in 0..25 {
            let changed = random.next(0, tree.len() as u64) as u32;
            tree.set_style(NodeId(changed), random_style(&mut random))
                .unwrap();
            invalidate_ancestry(&mut workspace, &parents, changed);
            let incremental = compute_layout_in(&mut workspace, &tree, available, None).unwrap();
            let fresh = compute_layout(&tree, available, None).unwrap();
            assert_eq!(layout_bits(&incremental), layout_bits(&fresh));
            checked += 1;
        }
    }
    assert_eq!(checked, 750);
}

#[test]
fn an_unchanged_tree_is_not_laid_out_again_and_a_change_recomputes_only_its_ancestry() {
    // Panels of fixed size, each a column of fixed leaves.
    let mut tree = FlexTree::new(container(400.0, 100.0));
    let mut leaves = Vec::new();
    for _ in 0..4 {
        let panel_style = Style {
            direction: FlexDirection::Column,
            ..container(100.0, 100.0)
        };
        let panel = tree.add(NodeId::ROOT, panel_style).unwrap();
        let column: Vec<NodeId> = (0..10)
            .map(|_| tree.add(panel, container(10.0, 5.0)).unwrap())
            .collect();
        leaves.push(column);
    }
    let parents = tree.parents();
    let mut workspace = pass::Workspace::default();
    compute_layout_in(&mut workspace, &tree, Constraints::default(), None).unwrap();
    assert_eq!(workspace.computed().len(), tree.len());

    compute_layout_in(&mut workspace, &tree, Constraints::default(), None).unwrap();
    assert!(
        workspace.computed().is_empty(),
        "nothing changed, nothing is computed"
    );

    let leaf = leaves[2][3];
    tree.set_style(leaf, container(10.0, 9.0)).unwrap();
    invalidate_ancestry(&mut workspace, &parents, leaf.0);
    let incremental =
        compute_layout_in(&mut workspace, &tree, Constraints::default(), None).unwrap();
    let panel = parents[leaf.0 as usize].unwrap();
    let mut computed = workspace.computed().to_vec();
    computed.sort_unstable();
    assert_eq!(computed, [0, panel, leaf.0]);
    // The root asks every panel for its automatic minimum, a content size. Only the changed panel walks its
    // leaves again: the others answer from the cache (they all did when content sizes were not cached, which
    // made every incremental layout proportional to the whole tree).
    assert_eq!(workspace.content_walks(), 1);
    let fresh = compute_layout(&tree, Constraints::default(), None).unwrap();
    assert_eq!(layout_bits(&incremental), layout_bits(&fresh));
    equal(5.0 * 3.0 + 9.0, bounds(&incremental, leaves[2][4]).y);
}

#[test]
fn eras_end_and_layouts_stay_exact() {
    let mut random = Seeded(77);
    let mut tree = random_tree(&mut random, 40);
    let available = Constraints {
        width: Some(500.0),
        height: None,
    };
    let mut workspace = pass::Workspace::default();
    compute_layout_in(&mut workspace, &tree, available, None).unwrap();
    let first_era = workspace.era();
    let mut eras = 0;
    for _ in 0..2000 {
        // A new root style makes every node be computed again, which fills the pools quickly.
        let root = Style {
            width: p(300.0 + random.next(0, 200) as f64),
            ..Style::default()
        };
        tree.set_style(NodeId::ROOT, root).unwrap();
        workspace.invalidate(0);
        let before = workspace.era();
        let incremental = compute_layout_in(&mut workspace, &tree, available, None).unwrap();
        if workspace.era() != before {
            eras += 1;
            let fresh = compute_layout(&tree, available, None).unwrap();
            assert_eq!(layout_bits(&incremental), layout_bits(&fresh));
        }
    }
    assert!(eras > 3, "only {eras} eras ended");
    assert_ne!(workspace.era(), first_era);
}

#[test]
fn a_warm_workspace_lays_out_without_allocating() {
    let mut random = Seeded(31337);
    let mut tree = random_tree(&mut random, 300);
    let parents = tree.parents();
    let available = Constraints {
        width: Some(800.0),
        height: None,
    };
    let mut workspace = pass::Workspace::default();
    let styles: Vec<(u32, Style)> = (0..64)
        .map(|_| {
            let node = random.next(1, tree.len() as u64) as u32;
            (node, random_style(&mut random))
        })
        .collect();
    let run = |tree: &mut FlexTree, workspace: &mut pass::Workspace| {
        for (node, style) in &styles {
            tree.set_style(NodeId(*node), *style).unwrap();
            invalidate_ancestry(workspace, &parents, *node);
            workspace.layout(tree, 0, available, None).unwrap();
        }
    };
    // Warm up through several eras so every pool reached its working size.
    for _ in 0..20 {
        run(&mut tree, &mut workspace);
    }
    let before = crate::test_alloc::allocations();
    for _ in 0..20 {
        run(&mut tree, &mut workspace);
    }
    let allocated = crate::test_alloc::allocations() - before;
    assert_eq!(
        allocated, 0,
        "steady-state layouts allocated {allocated} times"
    );
}

/// A deterministic text-like measurer: each leaf has min- and max-content widths derived from its id and wraps
/// into 20-point lines. It allocates nothing unless `seen` is on; then it counts the requests asked twice.
#[derive(Default)]
struct Text {
    calls: usize,
    seen: Option<Vec<(NodeId, MeasureRequest)>>,
    repeats: usize,
}

impl ContentMeasurer for Text {
    fn measure(&mut self, node: NodeId, request: MeasureRequest) -> Size {
        self.calls += 1;
        if let Some(seen) = self.seen.as_mut() {
            if seen.contains(&(node, request)) {
                self.repeats += 1;
            } else {
                seen.push((node, request));
            }
        }
        let minimum = 20.0 + f64::from(node.0 % 5) * 10.0;
        let maximum = 100.0 + f64::from(node.0 % 7) * 30.0;
        let width = match request.width.mode {
            MeasureMode::MinContent => minimum,
            MeasureMode::Exactly => request.width.size,
            MeasureMode::AtMost => f64::min(maximum, request.width.size),
            MeasureMode::Undefined => maximum,
        };
        let lines = if width > 0.0 {
            (maximum / width).ceil()
        } else {
            1.0
        };
        Size {
            width,
            height: lines * 20.0,
        }
    }
}

/// A wrapping row of panels, each a wrapping row of measured leaves and a fixed box.
fn text_tree(root_width: f64) -> FlexTree {
    let mut tree = FlexTree::new(Style {
        width: p(root_width),
        wrap: FlexWrap::Wrap,
        ..Style::default()
    });
    for _ in 0..3 {
        let panel = tree
            .add(
                NodeId::ROOT,
                Style {
                    wrap: FlexWrap::Wrap,
                    column_gap: p(4.0),
                    ..Style::default()
                },
            )
            .unwrap();
        for _ in 0..6 {
            tree.add_measured(panel, Style::default()).unwrap();
        }
        tree.add(panel, container(30.0, 10.0)).unwrap();
    }
    tree
}

#[test]
fn a_workspace_asks_the_measurer_each_request_once_even_across_eras() {
    let mut tree = text_tree(300.0);
    let parents = tree.parents();
    let mut workspace = pass::Workspace::default();
    let mut text = Text {
        seen: Some(Vec::new()),
        ..Text::default()
    };
    let fresh = |tree: &FlexTree| {
        layout_bits(
            &compute_layout(tree, Constraints::default(), Some(&mut Text::default())).unwrap(),
        )
    };
    let first = compute_layout_in(
        &mut workspace,
        &tree,
        Constraints::default(),
        Some(&mut text),
    )
    .unwrap();
    assert_eq!(layout_bits(&first), fresh(&tree));
    let asked = text.calls;
    assert!(asked > 0);
    assert_eq!(text.repeats, 0, "one layout asks each request once");

    // The root is laid out again, so every panel and leaf is asked for its contributions: all from the cache.
    invalidate_ancestry(&mut workspace, &parents, 0);
    let again = compute_layout_in(
        &mut workspace,
        &tree,
        Constraints::default(),
        Some(&mut text),
    )
    .unwrap();
    assert_eq!(layout_bits(&again), fresh(&tree));
    assert_eq!(text.calls, asked, "no request is asked twice");

    // A new era lays out everything again, still without asking anything already answered.
    workspace.clear();
    let after_era = compute_layout_in(
        &mut workspace,
        &tree,
        Constraints::default(),
        Some(&mut text),
    )
    .unwrap();
    assert_eq!(layout_bits(&after_era), fresh(&tree));
    assert_eq!(text.calls, asked, "answers outlive eras");

    // A changed leaf forgets its answers and is asked again; its siblings are asked only what is new to them
    // (the padding moves them to other lines, with other constraints).
    let leaf = NodeId(2);
    assert!(tree.nodes[2].measured);
    tree.set_style(
        leaf,
        Style {
            padding: EdgeLengths::all(p(3.0)),
            ..Style::default()
        },
    )
    .unwrap();
    invalidate_ancestry(&mut workspace, &parents, leaf.0);
    if let Some(seen) = text.seen.as_mut() {
        seen.retain(|&(node, _)| node != leaf);
    }
    let before = text.calls;
    let changed = compute_layout_in(
        &mut workspace,
        &tree,
        Constraints::default(),
        Some(&mut text),
    )
    .unwrap();
    assert_eq!(layout_bits(&changed), fresh(&tree));
    assert!(text.calls > before);
    assert_eq!(
        text.repeats, 0,
        "no unchanged leaf is asked a request it answered"
    );

    // New constraints are new requests; the results stay those of a fresh layout.
    tree.set_style(
        NodeId::ROOT,
        Style {
            width: p(170.0),
            wrap: FlexWrap::Wrap,
            ..Style::default()
        },
    )
    .unwrap();
    invalidate_ancestry(&mut workspace, &parents, 0);
    let narrower = compute_layout_in(
        &mut workspace,
        &tree,
        Constraints::default(),
        Some(&mut text),
    )
    .unwrap();
    assert_eq!(layout_bits(&narrower), fresh(&tree));
    assert_eq!(text.repeats, 0);
}

#[test]
fn a_warm_workspace_with_measured_leaves_lays_out_without_allocating() {
    let mut tree = text_tree(300.0);
    let parents = tree.parents();
    let mut workspace = pass::Workspace::default();
    let mut text = Text::default();
    let widths = [300.0, 220.0, 260.0];
    let run = |tree: &mut FlexTree, workspace: &mut pass::Workspace, text: &mut Text| {
        for width in widths {
            let root = Style {
                width: p(width),
                wrap: FlexWrap::Wrap,
                ..Style::default()
            };
            tree.set_style(NodeId::ROOT, root).unwrap();
            invalidate_ancestry(workspace, &parents, 0);
            workspace
                .layout(tree, 0, Constraints::default(), Some(text))
                .unwrap();
        }
    };
    // Warm up through several eras, so every pool and every leaf's answers reached their working size.
    for _ in 0..200 {
        run(&mut tree, &mut workspace, &mut text);
    }
    let first_era = workspace.era();
    let calls = text.calls;
    let before = crate::test_alloc::allocations();
    for _ in 0..200 {
        run(&mut tree, &mut workspace, &mut text);
    }
    let allocated = crate::test_alloc::allocations() - before;
    assert_eq!(
        allocated, 0,
        "steady-state layouts allocated {allocated} times"
    );
    assert_eq!(
        text.calls, calls,
        "every request was answered from the cache"
    );
    assert!(
        workspace.era() > first_era,
        "eras ended during the measured run"
    );
}

/// A `flex.json` fixture, flattened for other test suites (the retained document and its C ABI).
pub(crate) struct FixtureCase {
    pub name: String,
    /// Nodes in preorder: parent index (none for the root), fixture id, style.
    pub nodes: Vec<(Option<usize>, String, Style)>,
    /// Expected border boxes by id, relative to the parent's border box, as in the fixture.
    pub expected: Vec<(String, [f64; 4])>,
}

impl FixtureCase {
    /// The expected box of every node in preorder, made absolute, and the fixture tolerance.
    pub(crate) fn absolute_expected(&self) -> (Vec<[f64; 4]>, f64) {
        let mut absolute: Vec<[f64; 4]> = Vec::with_capacity(self.nodes.len());
        for (parent, id, _) in &self.nodes {
            let relative = self
                .expected
                .iter()
                .find(|(expected, _)| expected == id)
                .unwrap_or_else(|| panic!("{}: no expected box for {id}", self.name))
                .1;
            let origin = parent.map_or([0.0; 4], |parent| absolute[parent]);
            absolute.push([
                origin[0] + relative[0],
                origin[1] + relative[1],
                relative[2],
                relative[3],
            ]);
        }
        (absolute, FIXTURE_TOLERANCE)
    }
}

pub(crate) fn fixture_cases() -> Vec<FixtureCase> {
    fn flatten(
        json: &Json,
        parent: Option<usize>,
        nodes: &mut Vec<(Option<usize>, String, Style)>,
    ) {
        let index = nodes.len();
        let id = json.get("id").expect("fixture node id").text().to_string();
        let style = json.get("style").map_or(Style::default(), fixture_style);
        nodes.push((parent, id, style));
        if let Some(children) = json.get("children") {
            for child in children.items() {
                flatten(child, Some(index), nodes);
            }
        }
    }
    let fixtures = Json::parse(FIXTURES);
    let cases: Vec<FixtureCase> = fixtures
        .items()
        .iter()
        .map(|fixture| {
            assert!(
                fixture.get("available").is_none(),
                "the retained document has no available size yet"
            );
            let mut nodes = Vec::new();
            flatten(fixture.get("tree").expect("fixture tree"), None, &mut nodes);
            let expected = fixture
                .get("expected")
                .expect("fixture expected")
                .members()
                .iter()
                .map(|(id, rect)| {
                    let values: Vec<f64> = rect.items().iter().map(Json::number).collect();
                    (id.clone(), [values[0], values[1], values[2], values[3]])
                })
                .collect();
            FixtureCase {
                name: fixture
                    .get("name")
                    .expect("fixture name")
                    .text()
                    .to_string(),
                nodes,
                expected,
            }
        })
        .collect();
    assert_eq!(cases.len(), FIXTURES.matches("\"name\"").count());
    cases
}

/// Chromium (Taffy fixture `flex_column_intrinsic_height_measures_child_at_max_width`): a column's intrinsic height
/// lays the text of an auto-width item out at the inline space it has, here its `max-width`, not at max-content.
#[test]
fn a_columns_intrinsic_height_measures_text_at_the_inline_space_it_has() {
    let mut tree = FlexTree::new(Style {
        width: p(300.0),
        direction: FlexDirection::Column,
        ..Style::default()
    });
    let item = tree
        .add(
            NodeId::ROOT,
            Style {
                grow: 1.0,
                shrink: 1.0,
                basis: p(0.0),
                width: Length::Percent(100.0),
                max_width: p(200.0),
                ..Style::default()
            },
        )
        .unwrap();
    let mut measurer = IntrinsicMeasurer::default();
    // 360 wide on one line: two 20-point lines at 200.
    let text = measurer.add(&mut tree, item, Style::default(), 120.0, 360.0);
    let layout = measurer.lay_out(&tree, Constraints::default());
    equal(40.0, layout.node(NodeId::ROOT).bounds.height);
    equal(200.0, layout.node(text).bounds.width);
    equal(40.0, layout.node(text).bounds.height);
}

/// Chromium (Taffy `wrapped_row_within_align_items_center`): a wrapping row centred in a column is fit-content wide,
/// its max-content width (230) within the column (200), not its longest line (150).
#[test]
fn a_wrapping_row_is_fit_content_wide() {
    let mut tree = FlexTree::new(Style {
        width: p(200.0),
        height: p(200.0),
        align_items: Align::Center,
        direction: FlexDirection::Column,
        ..Style::default()
    });
    let wrap = tree
        .add(
            NodeId::ROOT,
            Style {
                wrap: FlexWrap::Wrap,
                ..Style::default()
            },
        )
        .unwrap();
    for width in [150.0, 80.0] {
        tree.add(
            wrap,
            Style {
                width: p(width),
                height: p(80.0),
                ..Style::default()
            },
        )
        .unwrap();
    }
    let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
    let bounds = layout.node(wrap).bounds;
    assert_eq!((bounds.x, bounds.width, bounds.height), (0.0, 200.0, 160.0));
}

/// A row sized by its content is so wide as its items are with their percentages left out, which are then of that width
/// (Brave 158, dreamnetwork.cloud's footer: a 2712 wide image, `width: 33%; max-width: 100%`, in a row centred in a
/// column of 300, is 100 wide, not 2712). A wrapping one puts on a line what fits once they are.
#[test]
fn a_rows_items_share_the_width_its_content_gave_it() {
    let laid = |wrap: FlexWrap, items: &[(Style, f64)]| {
        let mut tree = FlexTree::new(Style { width: p(300.0), align_items: Align::Center, direction: FlexDirection::Column, ..Style::default() });
        let row = tree.add(NodeId::ROOT, Style { wrap, ..Style::default() }).unwrap();
        let ids: Vec<_> = items
            .iter()
            .map(|(style, content)| {
                let item = tree.add(row, Style { min_width: p(0.0), ..*style }).unwrap();
                tree.add(item, Style { width: p(*content), height: p(10.0), shrink: 0.0, ..Style::default() }).unwrap();
                item
            })
            .collect();
        let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
        let bounds = |id| layout.node(id).bounds;
        (bounds(row).width, ids.into_iter().map(|id| (bounds(id).x, bounds(id).y, bounds(id).width)).collect::<Vec<_>>())
    };
    let half = Style { width: Length::Percent(50.0), ..Style::default() };
    assert_eq!(laid(FlexWrap::NoWrap, &[(half, 92.0)]), (92.0, vec![(0.0, 0.0, 46.0)]));
    // (Compressible, as an image is: no wider than the room it has.)
    let picture = Style { compressible: true, ..half };
    assert_eq!(laid(FlexWrap::NoWrap, &[(picture, 2712.0)]), (300.0, vec![(0.0, 0.0, 150.0)]));
    let most = Style { max_width: Length::Percent(50.0), ..Style::default() };
    assert_eq!(laid(FlexWrap::NoWrap, &[(most, 100.0)]), (100.0, vec![(0.0, 0.0, 50.0)]));
    let least = Style { basis: Length::Percent(25.0), shrink: 0.0, ..Style::default() };
    assert_eq!(laid(FlexWrap::NoWrap, &[(least, 80.0)]), (80.0, vec![(0.0, 0.0, 20.0)]));
    let apart = Style { margin: EdgeLengths { left: Length::Percent(10.0), ..Style::default().margin }, ..Style::default() };
    assert_eq!(laid(FlexWrap::NoWrap, &[(apart, 100.0)]), (100.0, vec![(10.0, 0.0, 90.0)]));
    let pictures = [(picture, 400.0), (picture, 400.0), (picture, 92.0)];
    assert_eq!(laid(FlexWrap::Wrap, &pictures), (300.0, vec![(0.0, 0.0, 150.0), (150.0, 0.0, 150.0), (0.0, 10.0, 150.0)]));
}

/// A text-like leaf: 10 × 10 with its baseline 8 below its content top (Ahem at 10 px).
struct Baselined;

impl ContentMeasurer for Baselined {
    fn measure(&mut self, _node: NodeId, _request: MeasureRequest) -> Size {
        Size {
            width: 10.0,
            height: 10.0,
        }
    }

    fn baseline(&mut self, _node: NodeId) -> Option<f64> {
        Some(8.0)
    }
}

fn baseline_root(extra: Style) -> FlexTree {
    FlexTree::new(Style {
        align_items: Align::Baseline,
        ..extra
    })
}

/// Chromium (Taffy `align_baseline`, `align_baseline_child_margin`, `align_baseline_nested_child`): boxes without a
/// baseline get one at their border box's bottom; a container's is its first item's.
#[test]
fn baseline_alignment_synthesizes_baselines_and_takes_a_containers_first_items() {
    let mut tree = baseline_root(container(100.0, 100.0));
    let tall = tree
        .add(
            NodeId::ROOT,
            Style {
                margin: EdgeLengths {
                    top: p(5.0),
                    ..EdgeLengths::ZERO
                },
                ..leaf(50.0, 50.0, Style::default())
            },
        )
        .unwrap();
    let short = tree
        .add(NodeId::ROOT, leaf(50.0, 20.0, Style::default()))
        .unwrap();
    let nested = tree
        .add(
            NodeId::ROOT,
            leaf(
                50.0,
                40.0,
                Style {
                    direction: FlexDirection::Column,
                    ..Style::default()
                },
            ),
        )
        .unwrap();
    let inner = tree
        .add(nested, leaf(50.0, 10.0, Style::default()))
        .unwrap();
    let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
    // Distances to the baseline: 55, 20 and 10 (the nested container's first item): the line's is 55.
    equal(5.0, bounds(&layout, tall).y);
    equal(35.0, bounds(&layout, short).y);
    equal(45.0, bounds(&layout, nested).y);
    equal(0.0, bounds(&layout, inner).y);
}

/// Chromium (Taffy `flex_align_items_baseline_text`): text baselines set the line's height.
#[test]
fn text_baselines_align_and_size_the_line() {
    let mut tree = baseline_root(Style {
        width: p(100.0),
        ..Style::default()
    });
    let above = tree
        .add(
            NodeId::ROOT,
            Style {
                padding: EdgeLengths {
                    top: p(25.0),
                    ..EdgeLengths::ZERO
                },
                ..Style::default()
            },
        )
        .unwrap();
    tree.add_measured(above, Style::default()).unwrap();
    let below = tree
        .add(
            NodeId::ROOT,
            Style {
                padding: EdgeLengths {
                    bottom: p(25.0),
                    ..EdgeLengths::ZERO
                },
                ..Style::default()
            },
        )
        .unwrap();
    tree.add_measured(below, Style::default()).unwrap();
    let layout = compute_layout(&tree, Constraints::default(), Some(&mut Baselined)).unwrap();
    // Baselines 33 and 8 below the items' tops: the second moves down 25; the line is 33 + 27 tall.
    equal(0.0, bounds(&layout, above).y);
    equal(25.0, bounds(&layout, below).y);
    equal(60.0, bounds(&layout, NodeId::ROOT).height);
}

/// Chromium (Taffy `align_baseline_wrap_reverse`, `blockflex_baseline_overflow_hidden_clamp`): with wrap-reverse the
/// baseline is measured from the bottom; a scroll container's baseline stays in its box.
#[test]
fn wrap_reverse_baselines_and_scroll_containers() {
    let mut tree = baseline_root(Style {
        wrap: FlexWrap::WrapReverse,
        ..container(100.0, 100.0)
    });
    let first = tree
        .add(NodeId::ROOT, leaf(60.0, 20.0, Style::default()))
        .unwrap();
    let second = tree
        .add(NodeId::ROOT, leaf(40.0, 40.0, Style::default()))
        .unwrap();
    let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
    // Bottoms aligned on the first (bottom) line.
    equal(80.0, bounds(&layout, first).y);
    equal(60.0, bounds(&layout, second).y);

    let mut tree = baseline_root(container(200.0, 120.0));
    let clipped = tree
        .add(
            NodeId::ROOT,
            leaf(
                30.0,
                30.0,
                Style {
                    overflow: Overflow::Hidden,
                    ..Style::default()
                },
            ),
        )
        .unwrap();
    // Its content's baseline (40) is clamped to its bottom (30).
    tree.add(clipped, leaf(10.0, 40.0, Style::default()))
        .unwrap();
    let tall = tree
        .add(NodeId::ROOT, leaf(40.0, 80.0, Style::default()))
        .unwrap();
    let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
    equal(50.0, bounds(&layout, clipped).y);
    equal(0.0, bounds(&layout, tall).y);
}

/// Chromium 152 (probed; WPT css-flexbox `baseline-outside-flex-item`): an item's baseline may be outside its margin box,
/// and how far past it is taken from the line's cross size: an item 100 high whose baseline is 208 down makes a line
/// 100 high, not 208; beside an item 30 high whose baseline is 8 down, the line is the 208 above the baseline plus
/// that item's 22 below it, the item 200 down.
#[test]
fn a_baseline_outside_its_item_does_not_grow_its_line() {
    let laid = |beside: bool| {
        let mut tree = baseline_root(Style { height: Length::Auto, ..container(300.0, 0.0) });
        let block = |height: f64| Style { display: Display::Block, shrink: 0.0, ..leaf(50.0, height, Style::default()) };
        let far = tree.add(NodeId::ROOT, block(100.0)).unwrap();
        let margin = EdgeLengths { top: p(200.0), ..EdgeLengths::ZERO };
        tree.add_measured(far, Style { margin, ..Style::default() }).unwrap();
        let near = if beside {
            let near = tree.add(NodeId::ROOT, block(30.0)).unwrap();
            tree.add_measured(near, Style::default()).unwrap();
            Some(near)
        } else {
            None
        };
        let layout = compute_layout(&tree, Constraints::default(), Some(&mut Baselined)).unwrap();
        (bounds(&layout, NodeId::ROOT).height, near.map(|near| bounds(&layout, near).y))
    };
    assert_eq!(laid(false), (100.0, None));
    assert_eq!(laid(true), (230.0, Some(200.0)));
}

/// Chromium 152 (WPT css-flexbox `alignment/flex-align-baseline-flex-001`): a column container's first baseline is its
/// first line's, its last line's with `wrap-reverse` (the line at the inline start, on the left), and its last baseline
/// its last line's, its first line's with `wrap-reverse`. Beside a box 20 high in a row 100 high, a column 50 high of
/// two lines wrapped in reverse (items 20 and 30 high, the first with its baseline 18 down, then 10 and 35, baselines
/// 8 below their tops) sits by its left line's top item's baseline, 8 down, and by its right line's bottom item's, 28.
#[test]
fn a_wrapped_column_s_baselines_come_from_its_lines_at_the_inline_start_and_end() {
    let laid = |align: Align| {
        let mut tree = FlexTree::new(Style { align_items: align, ..container(200.0, 100.0) });
        let beside = tree.add(NodeId::ROOT, leaf(10.0, 20.0, Style { shrink: 0.0, ..Style::default() })).unwrap();
        let column = tree
            .add(
                NodeId::ROOT,
                Style { direction: FlexDirection::Column, wrap: FlexWrap::WrapReverse, height: p(50.0), shrink: 0.0, ..Style::default() },
            )
            .unwrap();
        for (height, above) in [(10.0, 10.0), (30.0, 0.0), (10.0, 0.0), (35.0, 0.0)] {
            let padding = EdgeLengths { top: p(above), ..EdgeLengths::ZERO };
            let item = tree.add(column, Style { display: Display::Block, padding, shrink: 0.0, ..leaf(10.0, height, Style::default()) }).unwrap();
            tree.add_measured(item, Style::default()).unwrap();
        }
        let layout = compute_layout(&tree, Constraints::default(), Some(&mut Baselined)).unwrap();
        (bounds(&layout, beside).y, bounds(&layout, column).y)
    };
    let (beside, column) = laid(Align::Baseline);
    equal(0.0, beside);
    equal(12.0, column);
    // The group at the end of the row: the baseline 22 above it, the column's bottom item's 28 below its top.
    let (beside, column) = laid(Align::LastBaseline);
    equal(58.0, beside);
    equal(50.0, column);
}

/// Chromium 152 (probed): the items of a column share a baseline across it by the side their lines start at. A first
/// baseline holds to that side of the container, a last one to the other; `wrap-reverse` turns both; the container's
/// own direction says nothing of a vertical item, and is what an item without lines goes by.
#[test]
fn the_items_of_a_column_share_baselines_from_the_side_their_lines_start_at() {
    let laid = |align: Align, wrap: FlexWrap, text_direction: Direction, mode: WritingMode| {
        let mut tree = FlexTree::new(Style { direction: FlexDirection::Column, align_items: align, wrap, text_direction, ..container(200.0, 200.0) });
        let mut item = |around: f64| {
            let padding = EdgeLengths { left: p(around), right: p(around), ..EdgeLengths::ZERO };
            let id = tree.add(NodeId::ROOT, Style { display: Display::Block, writing_mode: mode, padding, shrink: 0.0, ..Style::default() }).unwrap();
            tree.add_measured(id, Style { writing_mode: mode, ..Style::default() }).unwrap();
            id
        };
        let (narrow, wide) = (item(3.0), item(7.0));
        let layout = compute_layout(&tree, Constraints::default(), Some(&mut Baselined)).unwrap();
        let (narrow, wide) = (bounds(&layout, narrow), bounds(&layout, wide));
        // Which side of the container the wider item is at, and how far from it the other is.
        if wide.x == 0.0 { ("left", narrow.x) } else { ("right", 200.0 - narrow.x - narrow.width - (200.0 - wide.x - wide.width)) }
    };
    use WritingMode::{VerticalLr, VerticalRl};
    for (align, wrap, mode, side) in [
        (Align::Baseline, FlexWrap::NoWrap, VerticalRl, "right"),
        (Align::Baseline, FlexWrap::NoWrap, VerticalLr, "left"),
        (Align::LastBaseline, FlexWrap::NoWrap, VerticalRl, "left"),
        (Align::LastBaseline, FlexWrap::NoWrap, VerticalLr, "right"),
        (Align::Baseline, FlexWrap::WrapReverse, VerticalRl, "left"),
        (Align::Baseline, FlexWrap::WrapReverse, VerticalLr, "right"),
        (Align::LastBaseline, FlexWrap::WrapReverse, VerticalRl, "right"),
        (Align::LastBaseline, FlexWrap::WrapReverse, VerticalLr, "left"),
    ] {
        for direction in [Direction::Ltr, Direction::Rtl] {
            assert_eq!(laid(align, wrap, direction, mode), (side, 4.0), "{align:?} {wrap:?} {direction:?} {mode:?}");
        }
    }
}

/// A 50-wide block root (a formatting context of its own) whose children are block boxes.
fn block_root() -> FlexTree {
    FlexTree::new(Style {
        display: Display::Block,
        width: p(50.0),
        ..Style::default()
    })
}

fn block(extra: Style) -> Style {
    Style {
        display: Display::Block,
        ..extra
    }
}

fn vertical(top: f64, bottom: f64) -> EdgeLengths {
    EdgeLengths {
        top: p(top),
        bottom: p(bottom),
        ..EdgeLengths::ZERO
    }
}

/// An `overflow: auto` box whose content overflows its definite height has a vertical scrollbar, which its inline
/// size contribution holds (Edge 158, WPT css-overflow `inline-block-with-scrollable-descendant`): a 10 wide, 80 high
/// content with 15 px bars, 79 high, contributes 25; 81 high, or of an automatic height, 10.
#[test]
fn an_auto_scrollbar_counts_in_the_inline_size_contribution() {
    let lay_out = |height: Length| {
        let mut tree = FlexTree::new(container(200.0, 200.0));
        let scroller = tree
            .add(
                NodeId::ROOT,
                block(Style {
                    overflow: Overflow::Auto,
                    scrollbar_width: 15.0,
                    height,
                    shrink: 0.0,
                    ..Style::default()
                }),
            )
            .unwrap();
        tree.add(
            scroller,
            block(Style {
                width: p(10.0),
                height: p(80.0),
                ..Style::default()
            }),
        )
        .unwrap();
        let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
        bounds(&layout, scroller).width
    };
    assert_eq!(lay_out(p(79.0)), 25.0);
    assert_eq!(lay_out(p(81.0)), 10.0);
    assert_eq!(lay_out(Length::Auto), 10.0);
}

/// A box fixed to the window adds nothing to the root's scrollable overflow: no scrollbar appears for it (Edge 158,
/// WPT CSS2 `positioning/position-fixed-005` and css-position `position-fixed-overflow-print`: the body keeps the
/// window's 1000 where a scrollbar would leave 985). An absolute box does scroll with the root's content.
#[test]
fn a_fixed_box_does_not_give_the_root_a_scrollbar() {
    let lay_out = |position: Position| {
        let mut tree = FlexTree::new(Style {
            display: Display::Block,
            width: p(100.0),
            height: p(100.0),
            overflow: Overflow::Auto,
            scrollbar_width: 15.0,
            ..Style::default()
        });
        let in_flow = tree
            .add(
                NodeId::ROOT,
                block(Style {
                    height: p(10.0),
                    ..Style::default()
                }),
            )
            .unwrap();
        let wrapper = tree.add(NodeId::ROOT, block(Style::default())).unwrap();
        tree.add(
            wrapper,
            Style {
                position,
                width: p(300.0),
                height: p(300.0),
                ..Style::default()
            },
        )
        .unwrap();
        let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
        bounds(&layout, in_flow).width
    };
    assert_eq!(lay_out(Position::Fixed), 100.0);
    assert_eq!(lay_out(Position::Absolute), 85.0);
}

/// An absolute box with no width (or no height) is an empty rectangle: it adds nothing to its scroll container's
/// scrollable overflow, however far it reaches in the other axis (Chromium `ScrollableOverflowCalculator::AddOverflow`
/// leaves an empty child rectangle out; Edge 158, WPT CSS2 `positioning/abspos-zero-width-001`). With a child that
/// has a size it counts again.
#[test]
fn an_empty_absolute_box_adds_no_scrollable_overflow() {
    let lay_out = |width: f64, child: Option<f64>| {
        let mut tree = FlexTree::new(Style {
            display: Display::Block,
            width: p(100.0),
            height: p(100.0),
            overflow: Overflow::Auto,
            scrollbar_width: 15.0,
            ..Style::default()
        });
        let in_flow = tree
            .add(
                NodeId::ROOT,
                block(Style {
                    height: p(10.0),
                    ..Style::default()
                }),
            )
            .unwrap();
        let absolute = tree
            .add(
                NodeId::ROOT,
                block(Style {
                    position: Position::Absolute,
                    width: p(width),
                    height: p(300.0),
                    ..Style::default()
                }),
            )
            .unwrap();
        if let Some(child) = child {
            tree.add(
                absolute,
                block(Style {
                    width: p(child),
                    height: p(300.0),
                    ..Style::default()
                }),
            )
            .unwrap();
        }
        let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
        bounds(&layout, in_flow).width
    };
    assert_eq!(lay_out(0.0, None), 100.0);
    assert_eq!(lay_out(5.0, None), 85.0);
    assert_eq!(lay_out(0.0, Some(5.0)), 85.0);
}

/// A content keyword limits an absolute box's height between its insets too (Edge 158, WPT css-position
/// `position-absolute-fit-content`): `top: 0; bottom: 0` in a 200 high block around a 100 high child, `max-height:
/// fit-content` makes it 100 high; in a 50 high block, `min-height: max-content` makes it 100.
#[test]
fn content_keyword_limits_hold_between_an_absolute_box_s_insets() {
    let lay_out = |height: f64, min: Length, max: Length| {
        let mut tree = FlexTree::new(Style {
            display: Display::Block,
            position: Position::Relative,
            width: p(100.0),
            height: p(height),
            ..Style::default()
        });
        let absolute = tree
            .add(
                NodeId::ROOT,
                block(Style {
                    position: Position::Absolute,
                    inset: EdgeLengths::all(p(0.0)),
                    min_height: min,
                    max_height: max,
                    ..Style::default()
                }),
            )
            .unwrap();
        tree.add(
            absolute,
            block(Style {
                height: p(100.0),
                ..Style::default()
            }),
        )
        .unwrap();
        let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
        bounds(&layout, absolute).height
    };
    assert_eq!(lay_out(200.0, Length::Auto, Length::FitContent), 100.0);
    assert_eq!(lay_out(200.0, Length::Auto, Length::Auto), 200.0);
    assert_eq!(lay_out(50.0, Length::MaxContent, Length::Auto), 100.0);
}

/// An anchor record naming a box (`Anchoring::add_name`).
fn anchor_named(names: &[u32]) -> Anchoring {
    let mut anchoring = Anchoring::default();
    for &name in names {
        assert!(anchoring.add_name(name));
    }
    anchoring
}

/// An anchor record placing a box: its rules (property, anchor's name, fraction, offset) and its fallbacks' flips.
fn anchor_placed(rules: &[(u8, u32, f64, f64)], fallbacks: &[u8]) -> Anchoring {
    let mut anchoring = Anchoring::default();
    for &(property, name, along, offset) in rules {
        assert!(anchoring.add_rule(AnchorRule { property, name, along, offset }));
    }
    for &flips in fallbacks {
        assert!(anchoring.add_fallback(flips));
    }
    anchoring
}

/// A relative block root 200 × `height` holding a spacer `above` high, then a box 40 × 10 at 20 from the left named
/// 1, as an anchor.
fn anchor_root(height: f64, above: f64) -> (FlexTree, NodeId) {
    let mut tree = FlexTree::new(Style {
        display: Display::Block,
        position: Position::Relative,
        width: p(200.0),
        height: p(height),
        ..Style::default()
    });
    tree.add(NodeId::ROOT, block(Style { height: p(above), ..Style::default() })).unwrap();
    let mut margin = EdgeLengths::all(p(0.0));
    margin.left = p(20.0);
    let anchor = tree.add(NodeId::ROOT, block(Style { width: p(40.0), height: p(10.0), margin, ..Style::default() })).unwrap();
    tree.set_anchoring(anchor, anchor_named(&[1])).unwrap();
    (tree, anchor)
}

/// An absolute box 30 × `height` with `top: 5px`, its insets otherwise automatic.
fn anchored_box(height: f64) -> Style {
    let mut inset = EdgeLengths::all(Length::Auto);
    inset.top = p(5.0);
    block(Style { position: Position::Absolute, width: p(30.0), height: p(height), inset, ..Style::default() })
}

/// CSS Anchor Positioning 1 in layout (`pass/anchor.rs`): an absolute box's insets and sizes read from its anchor's box
/// where its containing block lays it out. `left: anchor(--a left); top: anchor(--a bottom)` for an anchor 40 × 10 at
/// 20, 30 put a box at 20, 40; `width: anchor-size(--a width)` makes it 40 wide; `right: anchor(--a right)` puts its
/// right edge at the anchor's (200 - 60 from the right: at 30). An anchor that is not found leaves the declaration's
/// fallback (the style's `top: 5px`).
#[test]
fn an_absolute_box_is_placed_and_sized_by_its_anchor() {
    let lay_out = |rules: &[(u8, u32, f64, f64)]| {
        let (mut tree, _) = anchor_root(200.0, 30.0);
        let positioned = tree.add(NodeId::ROOT, anchored_box(30.0)).unwrap();
        tree.set_anchoring(positioned, anchor_placed(rules, &[])).unwrap();
        let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
        let rect = bounds(&layout, positioned);
        (rect.x, rect.y, rect.width, rect.height)
    };
    assert_eq!(lay_out(&[(0, 1, 0.0, 0.0), (1, 1, 1.0, 0.0)]), (20.0, 40.0, 30.0, 30.0));
    assert_eq!(lay_out(&[(0, 1, 0.0, 0.0), (1, 1, 1.0, 4.0), (4, 1, 0.0, 0.0)]), (20.0, 44.0, 40.0, 30.0));
    assert_eq!(lay_out(&[(2, 1, 1.0, 0.0), (1, 1, 0.0, 0.0)]), (30.0, 30.0, 30.0, 30.0));
    assert_eq!(lay_out(&[(0, 1, 0.0, 0.0), (1, 9, 1.0, 0.0)]), (20.0, 5.0, 30.0, 30.0));
    // Its default anchor (`position-anchor`) for a rule that names none.
    let (mut tree, _) = anchor_root(200.0, 30.0);
    let positioned = tree.add(NodeId::ROOT, anchored_box(30.0)).unwrap();
    let mut anchoring = anchor_placed(&[(1, 0, 1.0, 0.0)], &[]);
    anchoring.set_target(1);
    tree.set_anchoring(positioned, anchoring).unwrap();
    let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
    assert_eq!(bounds(&layout, positioned).y, 40.0);
}

/// Of two boxes by an anchor's name, the last in tree order is the anchor (CSS Anchor Positioning 1 §2.4, as
/// Chromium); one outside the box's containing block is none (the style's `top: 5px` stands); an absolute box placed
/// before is one, for a chain of anchors in one layout; and a box left to its containing block by a static parent
/// reads the anchors laid out in that block, those after it in tree order too.
#[test]
fn an_anchor_is_the_last_acceptable_box_by_its_name() {
    let top_of = |tree: &FlexTree, node: NodeId| compute_layout(tree, Constraints::default(), None).unwrap().node(node).bounds.y;
    // A second box by its name, 20 lower.
    let (mut tree, _) = anchor_root(200.0, 30.0);
    tree.add(NodeId::ROOT, block(Style { height: p(10.0), ..Style::default() })).unwrap();
    let second = tree.add(NodeId::ROOT, block(Style { width: p(40.0), height: p(10.0), ..Style::default() })).unwrap();
    tree.set_anchoring(second, anchor_named(&[2, 1])).unwrap();
    let positioned = tree.add(NodeId::ROOT, anchored_box(30.0)).unwrap();
    tree.set_anchoring(positioned, anchor_placed(&[(1, 1, 1.0, 0.0)], &[])).unwrap();
    assert_eq!(top_of(&tree, positioned), 60.0);
    // Outside its containing block (a relative block 100 × 50 after the anchor).
    let (mut tree, _) = anchor_root(200.0, 30.0);
    let holder = tree.add(NodeId::ROOT, block(Style { position: Position::Relative, width: p(100.0), height: p(50.0), ..Style::default() })).unwrap();
    let positioned = tree.add(holder, anchored_box(30.0)).unwrap();
    tree.set_anchoring(positioned, anchor_placed(&[(1, 1, 1.0, 0.0)], &[])).unwrap();
    assert_eq!(top_of(&tree, positioned), 5.0);
    // A chain: the first absolute box below the anchor (40), named 2; the second below the first (70).
    let (mut tree, _) = anchor_root(200.0, 30.0);
    let first = tree.add(NodeId::ROOT, anchored_box(30.0)).unwrap();
    let mut anchoring = anchor_placed(&[(1, 1, 1.0, 0.0)], &[]);
    assert!(anchoring.add_name(2));
    tree.set_anchoring(first, anchoring).unwrap();
    let second = tree.add(NodeId::ROOT, anchored_box(30.0)).unwrap();
    tree.set_anchoring(second, anchor_placed(&[(1, 2, 1.0, 0.0)], &[])).unwrap();
    assert_eq!((top_of(&tree, first), top_of(&tree, second)), (40.0, 70.0));
    // Below a static block first in the root, before the anchor in tree order (the block 0 high at the top).
    let mut tree = FlexTree::new(Style {
        display: Display::Block,
        position: Position::Relative,
        width: p(200.0),
        height: p(200.0),
        ..Style::default()
    });
    let holder = tree.add(NodeId::ROOT, block(Style { position: Position::Static, ..Style::default() })).unwrap();
    let positioned = tree.add(holder, anchored_box(30.0)).unwrap();
    tree.set_anchoring(positioned, anchor_placed(&[(1, 1, 1.0, 0.0)], &[])).unwrap();
    tree.add(NodeId::ROOT, block(Style { height: p(30.0), ..Style::default() })).unwrap();
    let anchor = tree.add(NodeId::ROOT, block(Style { width: p(40.0), height: p(10.0), ..Style::default() })).unwrap();
    tree.set_anchoring(anchor, anchor_named(&[1])).unwrap();
    assert_eq!(top_of(&tree, positioned), 40.0);
}

/// `position-try-fallbacks` (CSS Anchor Positioning 1 §5.2): the box is laid out in its own rules, then in each flip
/// of them, until its margin box stays in its inset-modified containing block. Below an anchor at 80 to 90 in a block
/// 100 high, a box 25 high overflows (90 to 115); flipped (`flip-block`, `bottom: anchor(top)`) it is at 55. Without
/// an option that fits (a box 85 high), it keeps its own rules (at 90).
#[test]
fn an_anchored_box_takes_the_first_option_that_fits() {
    let lay_out = |height: f64, fallbacks: &[u8]| {
        let (mut tree, _) = anchor_root(100.0, 80.0);
        let positioned = tree.add(NodeId::ROOT, anchored_box(height)).unwrap();
        tree.set_anchoring(positioned, anchor_placed(&[(1, 1, 1.0, 0.0)], fallbacks)).unwrap();
        let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
        bounds(&layout, positioned).y
    };
    assert_eq!(lay_out(25.0, &[]), 90.0);
    assert_eq!(lay_out(25.0, &[FLIP_BLOCK]), 55.0);
    assert_eq!(lay_out(25.0, &[FLIP_INLINE, FLIP_BLOCK]), 55.0);
    assert_eq!(lay_out(85.0, &[FLIP_BLOCK]), 90.0);
    // Above its anchor, centered on it by two rules at its center (`position-area: top` for a box of a definite size,
    // `compiler::finish::position_area`: its containing block's whole width its room there), aligned toward it: an
    // anchor at the top of a block 200 high leaves no room above, the box flips below it, its alignment with it (at
    // 10, not 175: WPT css-anchor-position `container-queries/anchored-fallback-color-change`); an anchor 80 down
    // leaves 80 above it, at 55.
    let area = |above: f64| {
        let (mut tree, _) = anchor_root(200.0, above);
        let mut style = anchored_box(25.0);
        style.inset.top = p(0.0);
        style.justify_self = JustifyAlign { value: Justify::Center, safe: false };
        style.align_self = Align::FlexEnd;
        let positioned = tree.add(NodeId::ROOT, style).unwrap();
        let rules = [(0, 1, 0.5, 0.0), (2, 1, 0.5, 0.0), (3, 1, 0.0, 0.0)];
        tree.set_anchoring(positioned, anchor_placed(&rules, &[FLIP_BLOCK])).unwrap();
        let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
        let rect = bounds(&layout, positioned);
        (rect.x, rect.y)
    };
    assert_eq!(area(0.0), (25.0, 10.0));
    assert_eq!(area(80.0), (25.0, 55.0));
}

/// The scrollable containing block (CSS Anchor Positioning 1 §3.1) as Chromium 152 has it, probed: a box whose default
/// anchor is found in a scroll container, or in the window, is laid out in all its in-flow content, with that content's end
/// margins and the end padding, before `position: relative` moves it; not what overflows a child, nor the absolute boxes.
/// Without a default anchor, with one that is not found, or in a box that does not scroll: the padding box.
#[test]
fn a_box_with_a_default_anchor_has_the_scrollable_area_as_its_containing_block() {
    let lay_out = |scroller: Style, child: Style, inside: f64, target: u32| {
        let mut tree = FlexTree::new(Style { display: Display::Block, width: p(1000.0), height: p(1000.0), ..Style::default() });
        let scroller = tree
            .add(NodeId::ROOT, Style { position: Position::Relative, width: p(100.0), height: p(100.0), shrink: 0.0, ..scroller })
            .unwrap();
        let anchor = tree.add(scroller, block(Style { width: p(20.0), height: p(20.0), shrink: 0.0, ..Style::default() })).unwrap();
        tree.set_anchoring(anchor, anchor_named(&[1])).unwrap();
        let child = tree.add(scroller, block(Style { width: p(300.0), height: p(200.0), shrink: 0.0, ..child })).unwrap();
        tree.add(child, block(Style { width: p(inside), height: p(inside), ..Style::default() })).unwrap();
        let far = EdgeLengths { left: p(700.0), top: p(700.0), right: Length::Auto, bottom: Length::Auto };
        tree.add(scroller, block(Style { position: Position::Absolute, width: p(9.0), height: p(9.0), inset: far, ..Style::default() })).unwrap();
        let inset = EdgeLengths::all(p(0.0));
        let positioned = tree.add(scroller, block(Style { position: Position::Absolute, inset, ..Style::default() })).unwrap();
        let mut anchoring = Anchoring::default();
        if target != 0 {
            anchoring.set_target(target);
        }
        tree.set_anchoring(positioned, anchoring).unwrap();
        let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
        let rect = bounds(&layout, positioned);
        (rect.x, rect.y, rect.width, rect.height)
    };
    let scrolling = || block(Style { overflow: Overflow::Hidden, ..Style::default() });
    assert_eq!(lay_out(scrolling(), Style::default(), 0.0, 1), (0.0, 0.0, 300.0, 220.0));
    assert_eq!(lay_out(scrolling(), Style::default(), 0.0, 0), (0.0, 0.0, 100.0, 100.0));
    assert_eq!(lay_out(scrolling(), Style::default(), 0.0, 9), (0.0, 0.0, 100.0, 100.0));
    assert_eq!(lay_out(block(Style::default()), Style::default(), 0.0, 1), (0.0, 0.0, 100.0, 100.0));
    // A grandchild past its parent adds nothing; margins and padding do; a relative offset does not.
    assert_eq!(lay_out(scrolling(), Style::default(), 500.0, 1), (0.0, 0.0, 300.0, 220.0));
    let margin = EdgeLengths { left: p(7.0), top: p(5.0), right: p(7.0), bottom: p(9.0) };
    let padded = Style { padding: EdgeLengths::all(p(10.0)), box_sizing: BoxSizing::ContentBox, ..scrolling() };
    assert_eq!(lay_out(padded, Style { margin, ..Style::default() }, 0.0, 1), (0.0, 0.0, 334.0, 254.0));
    let inset = EdgeLengths { left: p(30.0), top: p(20.0), right: Length::Auto, bottom: Length::Auto };
    let moved = Style { position: Position::Relative, inset, ..Style::default() };
    assert_eq!(lay_out(scrolling(), moved, 0.0, 1), (0.0, 0.0, 300.0, 220.0));
    // From the right: what overflows to the left.
    let reversed = Style { display: Display::Flex, direction: FlexDirection::RowReverse, overflow: Overflow::Hidden, ..Style::default() };
    assert_eq!(lay_out(reversed, Style::default(), 0.0, 1), (-220.0, 0.0, 320.0, 200.0));
}

/// `position-area` (CSS Anchor Positioning 1 §3.1) is the box's containing block, as Chromium 152 has it, probed with 70
/// boxes: here in a block 400 × 300, an anchor 60 × 40 at `at`. Its percentages are of the area; `normal` puts it toward
/// the anchor, or centered on it over the three tracks; an automatic inset is 0, but beside one that is not when it is
/// aligned `normal`; an automatic margin is 0; larger than its area, it is moved back inside the block; an anchor outside
/// the block takes the grid's edge out with it; without its anchor, it is laid out as if no area was written.
#[test]
fn a_position_area_is_the_box_s_containing_block() {
    const NORMAL: u8 = 3;
    let lay_out = |at: (f64, f64), tracks: [u8; 2], ways: u8, change: &dyn Fn(&mut Style)| {
        let root = Style { display: Display::Block, position: Position::Relative, width: p(400.0), height: p(300.0), ..Style::default() };
        // (Not the page's root, which is the window: it scrolls.)
        let mut tree = FlexTree::new(Style { display: Display::Block, width: p(400.0), height: p(300.0), ..Style::default() });
        let root = tree.add(NodeId::ROOT, block(root)).unwrap();
        let inset = EdgeLengths { left: p(at.0), top: p(at.1), right: Length::Auto, bottom: Length::Auto };
        let anchor = Style { position: Position::Absolute, inset, width: p(60.0), height: p(40.0), ..Style::default() };
        let anchor = tree.add(root, block(anchor)).unwrap();
        tree.set_anchoring(anchor, anchor_named(&[1])).unwrap();
        let mut style = block(Style { position: Position::Absolute, width: p(20.0), height: p(20.0), inset: EdgeLengths::all(Length::Auto), ..Style::default() });
        change(&mut style);
        let insets = [style.inset.left, style.inset.top, style.inset.right, style.inset.bottom];
        let autos = (0..4).map(|slot| u8::from(insets[slot].is_auto()) << slot).sum();
        let positioned = tree.add(root, style).unwrap();
        let mut anchoring = Anchoring::default();
        anchoring.set_target(if ways > NORMAL { 2 } else { 1 });
        assert!(anchoring.set_zone(AnchorZone { tracks, autos, ways: ways & NORMAL }));
        tree.set_anchoring(positioned, anchoring).unwrap();
        let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
        let rect = bounds(&layout, positioned);
        [rect.x, rect.y, rect.width, rect.height]
    };
    let inside = (150.0, 100.0);
    let size = |width: Length, height: Length| move |s: &mut Style| (s.width, s.height) = (width, height);
    let (half, whole) = (Length::Percent(50.0), Length::Percent(100.0));
    // `bottom right; width: 100%; height: 50%`, `top left`, `center`, `top`, `span-all`.
    assert_eq!(lay_out(inside, [4, 4], NORMAL, &size(whole, half)), [210.0, 140.0, 190.0, 80.0]);
    assert_eq!(lay_out(inside, [1, 1], NORMAL, &|_| {}), [130.0, 80.0, 20.0, 20.0]);
    assert_eq!(lay_out(inside, [2, 2], NORMAL, &size(Length::Percent(200.0), whole)), [120.0, 100.0, 120.0, 40.0]);
    assert_eq!(lay_out(inside, [7, 1], NORMAL, &size(p(200.0), p(20.0))), [80.0, 80.0, 200.0, 20.0]);
    assert_eq!(lay_out(inside, [7, 7], NORMAL, &size(half, half)), [80.0, 45.0, 200.0, 150.0]);
    // Larger than its area: back inside the block; than the block: from its start.
    assert_eq!(lay_out(inside, [4, 4], NORMAL, &size(p(350.0), p(250.0))), [50.0, 50.0, 350.0, 250.0]);
    assert_eq!(lay_out(inside, [1, 1], NORMAL, &size(p(600.0), p(20.0))), [0.0, 80.0, 600.0, 20.0]);
    // An inset given: the box is at it, or aligned in what it leaves when an alignment is written (`justify-self: center`).
    let left = |value: Length| move |s: &mut Style| s.inset.left = value;
    assert_eq!(lay_out(inside, [1, 1], NORMAL, &left(p(10.0))), [10.0, 80.0, 20.0, 20.0]);
    assert_eq!(lay_out(inside, [1, 1], NORMAL, &left(Length::Percent(10.0))), [15.0, 80.0, 20.0, 20.0]);
    let centered = |s: &mut Style| {
        s.inset.left = p(10.0);
        s.justify_self.value = Justify::Center;
    };
    assert_eq!(lay_out(inside, [1, 1], 2, &centered), [70.0, 80.0, 20.0, 20.0]);
    assert_eq!(lay_out(inside, [4, 4], NORMAL, &|s| s.margin = EdgeLengths::all(Length::Auto)), [210.0, 140.0, 20.0, 20.0]);
    // An anchor past the block's edges.
    let gone = (-100.0, 350.0);
    assert_eq!(lay_out(gone, [4, 1], NORMAL, &|_| {}), [-40.0, 330.0, 20.0, 20.0]);
    assert_eq!(lay_out(gone, [1, 4], NORMAL, &|_| {}), [-100.0, 370.0, 20.0, 20.0]);
    assert_eq!(lay_out(gone, [7, 7], NORMAL, &|_| {}), [-80.0, 360.0, 20.0, 20.0]);
    // Its anchor not found (the last way, here, names another): `left: 3px; width: 50%` of the block.
    let lost = |s: &mut Style| (s.inset.left, s.width) = (p(3.0), half);
    assert_eq!(lay_out(inside, [4, 4], 4 | NORMAL, &lost), [3.0, 0.0, 200.0, 20.0]);
}

/// A fixed box is laid out as if the window had not scrolled, then follows its default anchor (`Anchoring::set_scroll`), but
/// one that is fixed too; what is left around the anchor as it is seen says which option fits (Chromium 152, probed). No
/// margin of an axis centered on an anchor is automatic.
#[test]
fn a_fixed_box_is_placed_in_the_scrolled_window() {
    let lay_out = |name: u32, scroll: [f64; 2], change: &dyn Fn(&mut Style, &mut Anchoring)| {
        let mut tree = FlexTree::new(Style { display: Display::Block, width: p(200.0), height: p(300.0), ..Style::default() });
        for (name, position) in [(1, Position::Absolute), (2, Position::Fixed)] {
            let inset = EdgeLengths { left: p(20.0), top: p(100.0), right: Length::Auto, bottom: Length::Auto };
            let anchor = tree.add(NodeId::ROOT, block(Style { position, inset, width: p(40.0), height: p(20.0), ..Style::default() })).unwrap();
            tree.set_anchoring(anchor, anchor_named(&[name])).unwrap();
        }
        let mut style = Style { position: Position::Fixed, inset: EdgeLengths::all(Length::Auto), ..anchored_box(20.0) };
        let mut anchoring = Anchoring::default();
        anchoring.set_target(name);
        assert!(anchoring.set_scroll(scroll));
        change(&mut style, &mut anchoring);
        let positioned = tree.add(NodeId::ROOT, style).unwrap();
        tree.set_anchoring(positioned, anchoring).unwrap();
        let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
        let rect = bounds(&layout, positioned);
        (rect.y, rect.height)
    };
    let half = Length::Percent(50.0);
    let below = |_: &mut Style, anchoring: &mut Anchoring| assert!(anchoring.add_rule(AnchorRule { property: 1, name: 0, along: 1.0, offset: 0.0 }));
    let area = |rows: u8| move |style: &mut Style, anchoring: &mut Anchoring| {
        style.height = half;
        assert!(anchoring.set_zone(AnchorZone { tracks: [7, rows], autos: 15, ways: 3 }));
        assert!(anchoring.add_fallback(FLIP_BLOCK));
    };
    let centered = |style: &mut Style, anchoring: &mut Anchoring| {
        style.margin = EdgeLengths::all(Length::Auto);
        assert!(anchoring.add_rule(AnchorRule { property: 7, name: 0, along: 0.5, offset: 0.0 }));
    };
    let (still, scrolled) = ([0.0; 2], [0.0, 60.0]);
    assert_eq!([lay_out(1, still, &below), lay_out(1, scrolled, &below), lay_out(2, scrolled, &below)], [(120.0, 20.0), (60.0, 20.0), (120.0, 20.0)]);
    // Half of what is below the anchor before it scrolled; above it, no room once it has: below.
    assert_eq!([lay_out(1, still, &area(4)), lay_out(1, scrolled, &area(4))], [(120.0, 90.0), (60.0, 90.0)]);
    assert_eq!([lay_out(1, still, &area(1)), lay_out(1, scrolled, &area(1))], [(50.0, 50.0), (60.0, 90.0)]);
    assert_eq!([lay_out(1, still, &centered), lay_out(1, [0.0, 105.0], &centered)], [(100.0, 20.0), (-5.0, 20.0)]);
}

/// Anchored boxes in every direction (`Anchoring::framed`): a rule and an area are physical, what overflows goes past the end
/// of the containing block's flow when that scrolls, and centering moves back from its start. In the page, whose flow is
/// its root element's, and in a block of it (Chromium 152, probed, in a window 1000 square).
#[test]
fn anchored_boxes_are_placed_in_their_block_s_flow() {
    type Change<'a> = &'a dyn Fn(&mut Style, &mut Anchoring);
    let lay_out = |mode: WritingMode, text_direction: Direction, in_page: bool, change: Change| {
        let (width, height) = (p(1000.0), p(1000.0));
        let flow = Style { display: Display::Block, writing_mode: mode, text_direction, width, height, ..Style::default() };
        let mut tree = FlexTree::new(Style { display: Display::Block, overflow: Overflow::Hidden, width, height, ..Style::default() });
        let position = if in_page { Position::Static } else { Position::Relative };
        let overflow = if in_page { Overflow::Visible } else { Overflow::Hidden };
        let around = tree.add(NodeId::ROOT, block(Style { position, overflow, ..flow })).unwrap();
        let inset = EdgeLengths { left: p(480.0), top: p(480.0), right: Length::Auto, bottom: Length::Auto };
        let anchor = Style { position: Position::Absolute, inset, width: p(40.0), height: p(40.0), ..flow };
        let anchor = tree.add(around, block(anchor)).unwrap();
        tree.set_anchoring(anchor, anchor_named(&[1])).unwrap();
        let mut style = block(Style { position: Position::Absolute, inset: EdgeLengths::all(Length::Auto), width: p(600.0), height: p(10.0), ..flow });
        let mut anchoring = Anchoring::default();
        anchoring.set_target(1);
        change(&mut style, &mut anchoring);
        let positioned = tree.add(around, style).unwrap();
        tree.set_anchoring(positioned, anchoring).unwrap();
        let rect = bounds(&compute_layout(&tree, Constraints::default(), None).unwrap(), positioned);
        (rect.x, rect.y)
    };
    let area = |tracks: [u8; 2]| move |style: &mut Style, anchoring: &mut Anchoring| {
        if tracks[0] == 2 {
            (style.width, style.height) = (p(10.0), p(600.0));
        }
        assert!(anchoring.set_zone(AnchorZone { tracks, autos: 15, ways: 3 }));
    };
    let beside = |style: &mut Style, anchoring: &mut Anchoring| {
        (style.width, style.height) = (p(20.0), p(20.0));
        for property in [0, 1] {
            assert!(anchoring.add_rule(AnchorRule { property, name: 0, along: 1.0, offset: 5.0 }));
        }
    };
    let centered = |style: &mut Style, anchoring: &mut Anchoring| {
        (style.width, style.height) = (p(1200.0), p(1200.0));
        for property in [6, 7] {
            assert!(anchoring.add_rule(AnchorRule { property, name: 0, along: 0.5, offset: 0.0 }));
        }
    };
    let changes: [Change; 6] = [&area([1, 2]), &area([4, 2]), &area([2, 1]), &area([2, 4]), &beside, &centered];
    for in_page in [true, false] {
        let places = |mode, direction| changes.map(|change| lay_out(mode, direction, in_page, change));
        let (tb, rl, lr) = (WritingMode::HorizontalTb, WritingMode::VerticalRl, WritingMode::VerticalLr);
        let beside = (525.0, 525.0);
        assert_eq!(places(tb, Direction::Ltr), [(0.0, 495.0), (520.0, 495.0), (495.0, 0.0), (495.0, 520.0), beside, (0.0, 0.0)]);
        assert_eq!(places(tb, Direction::Rtl), [(-120.0, 495.0), (400.0, 495.0), (495.0, 0.0), (495.0, 520.0), beside, (-200.0, 0.0)]);
        assert_eq!(places(rl, Direction::Ltr), [(-120.0, 495.0), (400.0, 495.0), (495.0, 0.0), (495.0, 520.0), beside, (-200.0, 0.0)]);
        assert_eq!(places(lr, Direction::Rtl), [(0.0, 495.0), (520.0, 495.0), (495.0, -120.0), (495.0, 400.0), beside, (0.0, -200.0)]);
    }
}

/// A box larger than what is left beside its anchor is moved back inside its containing block, but on the side a scroll
/// container scrolls to (Chromium 152, probed).
#[test]
fn a_position_area_overflows_where_its_block_scrolls() {
    let lay_out = |overflow: Overflow, reverse: bool, at: f64, rows: u8, height: f64| {
        let root = Style { display: Display::Block, width: p(400.0), height: p(400.0), ..Style::default() };
        let mut tree = FlexTree::new(root);
        let (display, direction) = if reverse { (Display::Flex, FlexDirection::ColumnReverse) } else { (Display::Block, FlexDirection::Row) };
        let around = Style { display, direction, position: Position::Relative, overflow, width: p(300.0), height: p(300.0), ..Style::default() };
        let around = tree.add(NodeId::ROOT, around).unwrap();
        let inset = EdgeLengths { left: p(140.0), top: p(at), right: Length::Auto, bottom: Length::Auto };
        let anchor = tree.add(around, block(Style { position: Position::Absolute, inset, width: p(20.0), height: p(20.0), ..Style::default() })).unwrap();
        tree.set_anchoring(anchor, anchor_named(&[1])).unwrap();
        let style = Style { position: Position::Absolute, inset: EdgeLengths::all(Length::Auto), width: p(10.0), height: p(height), ..Style::default() };
        let positioned = tree.add(around, block(style)).unwrap();
        let mut anchoring = Anchoring::default();
        anchoring.set_target(1);
        assert!(anchoring.set_zone(AnchorZone { tracks: [2, rows], autos: 15, ways: 3 }));
        tree.set_anchoring(positioned, anchoring).unwrap();
        bounds(&compute_layout(&tree, Constraints::default(), None).unwrap(), positioned).y
    };
    let (visible, hidden) = (Overflow::Visible, Overflow::Hidden);
    assert_eq!([lay_out(visible, false, 140.0, 4, 180.0), lay_out(hidden, false, 140.0, 4, 180.0)], [120.0, 160.0]);
    assert_eq!([lay_out(visible, false, 140.0, 1, 180.0), lay_out(hidden, false, 140.0, 1, 180.0)], [0.0, 0.0]);
    assert_eq!([lay_out(hidden, true, 260.0, 4, 120.0), lay_out(hidden, true, 10.0, 1, 290.0)], [180.0, -280.0]);
}

/// An @position-try rule among the options (CSS Anchor Positioning 1 §5.3): what it gives stands in place of the box's own
/// insets, sizes, margins, alignment and rules, a percentage of the containing block; the flips after it. The box, below
/// an anchor at 80 to 90 in a block 200 × 100, overflows by its own rules.
#[test]
fn an_anchored_box_takes_the_lengths_of_a_try() {
    let lay_out = |tried: &[AnchorTry]| {
        let (mut tree, _) = anchor_root(100.0, 80.0);
        let positioned = tree.add(NodeId::ROOT, anchored_box(25.0)).unwrap();
        let mut anchoring = anchor_placed(&[(1, 1, 1.0, 0.0)], &[]);
        for tried in tried {
            assert!(anchoring.add_try(tried.clone()));
        }
        tree.set_anchoring(positioned, anchoring).unwrap();
        let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
        let rect = bounds(&layout, positioned);
        (rect.x, rect.y, rect.width, rect.height)
    };
    let of = |lengths: &[(usize, Option<(f64, f64)>)]| {
        let mut tried = AnchorTry::default();
        for &(at, length) in lengths {
            tried.lengths[at] = Some(length);
        }
        tried
    };
    // left: 7px; top: 20%; width: 50%; margin-top: 3px.
    let placed = of(&[(0, Some((7.0, 0.0))), (1, Some((0.0, 20.0))), (4, Some((0.0, 50.0))), (7, Some((3.0, 0.0)))]);
    assert_eq!(lay_out(std::slice::from_ref(&placed)), (7.0, 23.0, 100.0, 25.0));
    // One that does not fit (left: 190px) is passed over; when none does, the box's own rules.
    let out = of(&[(0, Some((190.0, 0.0))), (1, Some((0.0, 0.0)))]);
    assert_eq!(lay_out(&[out.clone(), placed]), (7.0, 23.0, 100.0, 25.0));
    assert_eq!(lay_out(&[out]), (0.0, 90.0, 30.0, 25.0));
    // Its flips swap what it gives: top: 10px becomes bottom: 10px.
    let mut flipped = of(&[(1, Some((10.0, 0.0)))]);
    flipped.flips = FLIP_BLOCK;
    assert_eq!(lay_out(&[flipped]).1, 65.0);
    // Its own rule and default anchor: top: auto; bottom: anchor(top).
    let mut above = of(&[(1, None)]);
    above.target = 1;
    assert!(above.add_rule(AnchorRule { property: 3, name: 0, along: 0.0, offset: 0.0 }));
    assert_eq!(lay_out(&[above]).1, 55.0);
    // Its alignment, between the insets it gives.
    let mut ended = of(&[(0, Some((0.0, 0.0))), (2, Some((0.0, 0.0))), (1, Some((0.0, 0.0)))]);
    ended.alignment = [2, 0];
    assert_eq!(lay_out(&[ended]).0, 170.0);
}

/// `anchor-center` (CSS Anchor Positioning 1 §4.1; rules 6 and 7, `Pass::anchor_centered`) as Chromium 152 places it,
/// probed with 31 boxes in three pages: in a relative block 100 square, an anchor 50 square at 40, 40
/// (its center at 65), a box below it (`top: anchor(bottom)`) with `justify-self: anchor-center`. The 5 in
/// right-to-left blocks are the view's (a pass with writing modes leaves anchors to the host): lilyframe-host's
/// `the_view_centers_boxes_in_a_right_to_left_block_on_their_anchors`. An `auto` inset is 0; the box is sized in its
/// inset-modified containing block (an automatic width as wide as that, its content wider); its margin box is
/// centered on the anchor's center, then kept inside that block when it fits there, else inside the containing block
/// when it fits there, else at its start; `unsafe` is not moved back, `safe` only off the block's start. Without its
/// anchor it is `center` between zero insets. Each row: the box's own style, then its x and width (Chromium's).
#[test]
fn anchor_center_places_a_box_as_chromium_does() {
    struct Row {
        width: Option<f64>,
        max_width: Option<f64>,
        insets: [Option<f64>; 2],
        margins: [f64; 2],
        // (safe, unsafe)
        overflow: (bool, bool),
        // `left: anchor(left)`
        anchored_left: bool,
        found: bool,
        expected: (f64, f64),
    }
    let row = |width: Option<f64>, expected: (f64, f64)| Row {
        width,
        max_width: None,
        insets: [None, None],
        margins: [0.0, 0.0],
        overflow: (false, false),
        anchored_left: false,
        found: true,
        expected,
    };
    let rows = [
        // The first page probed.
        row(None, (0.0, 100.0)),
        Row { max_width: Some(60.0), ..row(None, (35.0, 60.0)) },
        row(Some(30.0), (50.0, 30.0)),
        row(Some(140.0), (0.0, 140.0)),
        row(Some(80.0), (20.0, 80.0)),
        Row { margins: [10.0, 0.0], ..row(Some(30.0), (55.0, 30.0)) },
        Row { insets: [Some(0.0), Some(0.0)], ..row(Some(30.0), (50.0, 30.0)) },
        Row { insets: [Some(10.0), Some(10.0)], ..row(Some(140.0), (0.0, 140.0)) },
        Row { overflow: (false, true), ..row(Some(30.0), (50.0, 30.0)) },
        Row { overflow: (true, false), ..row(Some(80.0), (25.0, 80.0)) },
        // The second.
        Row { insets: [Some(10.0), Some(60.0)], ..row(Some(50.0), (40.0, 50.0)) },
        Row { insets: [Some(30.0), Some(0.0)], ..row(Some(50.0), (40.0, 50.0)) },
        Row { insets: [Some(60.0), Some(0.0)], ..row(Some(50.0), (40.0, 50.0)) },
        Row { insets: [None, Some(60.0)], ..row(Some(30.0), (10.0, 30.0)) },
        Row { insets: [Some(60.0), None], ..row(Some(50.0), (40.0, 50.0)) },
        Row { insets: [None, Some(-50.0)], ..row(Some(200.0), (0.0, 200.0)) },
        Row { insets: [Some(10.0), Some(60.0)], ..row(None, (10.0, 30.0)) },
        Row { margins: [0.0, 20.0], ..row(Some(30.0), (40.0, 30.0)) },
        Row { insets: [Some(60.0), None], ..row(None, (60.0, 40.0)) },
        Row { found: false, ..row(Some(30.0), (35.0, 30.0)) },
        // The third.
        Row { overflow: (false, true), ..row(Some(80.0), (25.0, 80.0)) },
        Row { overflow: (false, true), ..row(Some(140.0), (-5.0, 140.0)) },
        Row { overflow: (true, false), ..row(Some(140.0), (0.0, 140.0)) },
        Row { anchored_left: true, ..row(Some(30.0), (50.0, 30.0)) },
        Row { insets: [Some(10.0), Some(60.0)], overflow: (true, false), ..row(Some(50.0), (40.0, 50.0)) },
    ];
    let lay_out = |row: &Row, vertical: bool| {
        let mut tree = FlexTree::new(Style {
            display: Display::Block,
            position: Position::Relative,
            width: p(100.0),
            height: p(100.0),
            ..Style::default()
        });
        let mut margin = EdgeLengths::all(p(0.0));
        (margin.top, margin.left) = (p(40.0), p(40.0));
        let anchor = Style { width: p(50.0), height: p(50.0), margin, ..Style::default() };
        let anchor = tree.add(NodeId::ROOT, block(anchor)).unwrap();
        tree.set_anchoring(anchor, anchor_named(&[1])).unwrap();
        let mut inset = EdgeLengths::all(Length::Auto);
        let mut margin = EdgeLengths::all(p(0.0));
        (margin.left, margin.right) = (p(row.margins[0]), p(row.margins[1]));
        let mut style = Style {
            display: Display::Block,
            position: Position::Absolute,
            justify_self: JustifyAlign { value: Justify::Center, safe: row.overflow.0 },
            justify_self_unsafe: row.overflow.1,
            ..Style::default()
        };
        // `align-self: anchor-center` on a box 20 × 60 at `left: anchor(right)` (Chromium's is `vertical-rl` text
        // with `max-height: 60px`: as high).
        let rules: Vec<(u8, u32, f64, f64)> = if vertical {
            (style.width, style.height, style.align_self) = (p(20.0), p(60.0), Align::Center);
            vec![(0, 0, 1.0, 0.0), (7, 0, 0.5, 0.0)]
        } else {
            (inset.left, inset.right) = (row.insets[0].map_or(Length::Auto, p), row.insets[1].map_or(Length::Auto, p));
            style.width = row.width.map_or(Length::Auto, p);
            style.max_width = row.max_width.map_or(Length::Auto, p);
            style.height = p(20.0);
            if row.width.is_none() {
                // Content wider than any room (Chromium's is a line of 18 words): fit-content, as wide as the room.
                (style.display, style.wrap) = (Display::Flex, FlexWrap::Wrap);
            }
            let mut rules = vec![(1, 0, 1.0, 0.0), (6, 0, 0.5, 0.0)];
            if row.anchored_left {
                rules.insert(0, (0, 0, 0.0, 0.0));
            }
            rules
        };
        style.inset = inset;
        style.margin = margin;
        let positioned = tree.add(NodeId::ROOT, style).unwrap();
        if !vertical && row.width.is_none() {
            for _ in 0..18 {
                tree.add(positioned, block(Style { width: p(10.0), height: p(10.0), ..Style::default() })).unwrap();
            }
        }
        let mut anchoring = anchor_placed(&rules, &[]);
        anchoring.set_target(if row.found { 1 } else { 9 });
        tree.set_anchoring(positioned, anchoring).unwrap();
        let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
        bounds(&layout, positioned)
    };
    for (index, row) in rows.iter().enumerate() {
        let rect = lay_out(row, false);
        assert_eq!((rect.x, rect.width), row.expected, "row {index}");
        if row.found && !row.anchored_left {
            assert_eq!(rect.y, 90.0, "row {index}");
        }
    }
    // The first page's eleventh: in y, from 65 less half its 60, inside its block (0 to 100).
    let rect = lay_out(&row(None, (0.0, 0.0)), true);
    assert_eq!((rect.x, rect.y, rect.width, rect.height), (90.0, 35.0, 20.0, 60.0));
}

/// Anchored boxes with fallbacks inside one another, none of whose options fits (each 200 × 100 in a box as big, below
/// or above an anchor inside it), with sixteen fallbacks each (three flips, the others again): each option tried once,
/// and only the base rules inside two boxes trying theirs (`anchor::MAX_TRIED_NESTING`), so the layouts grow with the
/// depth, not four (or seventeen) to its power: at most four of the outer box and four of the next for each of those
/// (fewer when an inner box is laid out once its containing block is placed), one for each below them.
#[test]
fn anchored_boxes_with_fallbacks_inside_one_another_are_laid_out_a_bounded_number_of_times() {
    let layouts = |depth: usize| {
        let (mut tree, _) = anchor_root(100.0, 0.0);
        let mut fallbacks = vec![FLIP_BLOCK, FLIP_INLINE, FLIP_BLOCK | FLIP_INLINE];
        fallbacks.resize(16, FLIP_BLOCK);
        let mut parent = NodeId::ROOT;
        for _ in 0..depth {
            let mut style = anchored_box(100.0);
            style.width = p(200.0);
            let positioned = tree.add(parent, style).unwrap();
            tree.set_anchoring(positioned, anchor_placed(&[(1, 1, 1.0, 0.0)], &fallbacks)).unwrap();
            let anchor = tree.add(positioned, block(Style { width: p(40.0), height: p(10.0), ..Style::default() })).unwrap();
            tree.set_anchoring(anchor, anchor_named(&[1])).unwrap();
            parent = positioned;
        }
        let mut workspace = pass::Workspace::default();
        compute_layout_in(&mut workspace, &tree, Constraints::default(), None).unwrap();
        workspace.anchor_layouts
    };
    // Four options at the first two depths (16 layouts of the second at most), the base alone below them.
    assert_eq!(layouts(1), 4);
    for depth in [2, 4, 8, 12, 16, 20] {
        let layouts = layouts(depth);
        assert!(layouts <= 4 + 16 * (depth - 1), "{layouts} layouts at depth {depth}");
    }
}

/// Values no rule says (`AnchorFormula`): several anchors, `min()` and its like, a percentage, a fallback read when an anchor is
/// not found, the property's initial value without one; margins, minimums and maximums. A flip turns an edge into the opposite
/// one. As Chromium 152 places them (probed: two anchors at 20, 30 and 100, 60, both 40 × 10, in a block 200 square).
#[test]
fn a_formula_reads_anchors_where_no_rule_can() {
    use AnchorTerm::{Add, Anchor, Length as Of, Max, Min, Multiply};
    let lay_out = |style: Style, inner: (f64, f64), formulas: &[(u8, &[AnchorTerm])], fallbacks: &[u8], tried: Option<AnchorTry>| {
        let (mut tree, _) = anchor_root(200.0, 30.0);
        let inset = EdgeLengths { left: p(100.0), top: p(60.0), right: Length::Auto, bottom: Length::Auto };
        let second = tree.add(NodeId::ROOT, block(Style { position: Position::Absolute, inset, width: p(40.0), height: p(10.0), ..Style::default() })).unwrap();
        tree.set_anchoring(second, anchor_named(&[2])).unwrap();
        let positioned = tree.add(NodeId::ROOT, style).unwrap();
        let child = tree.add(positioned, block(Style { width: p(inner.0), height: p(inner.1), ..Style::default() })).unwrap();
        let mut anchoring = anchor_placed(&[], fallbacks);
        for &(property, terms) in formulas {
            assert!(anchoring.add_formula(AnchorFormula { property, terms: terms.to_vec() }));
        }
        assert!(tried.is_none_or(|tried| anchoring.add_try(tried)));
        assert_eq!(Anchoring::from_record(&anchoring.to_record()).as_ref(), Ok(&anchoring));
        tree.set_anchoring(positioned, anchoring).unwrap();
        let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
        assert_eq!(bounds(&layout, child).width, inner.0);
        let rect = bounds(&layout, positioned);
        (rect.x, rect.y, rect.width, rect.height)
    };
    let edge = |name: u32, along: f64, fallback: u8| Anchor { size: false, name, along, fallback };
    let size = |name: u32, along: f64| Anchor { size: true, name, along, fallback: 0 };
    let fixed = anchored_box(25.0);
    // left: min(anchor(--a right), anchor(--b left)); top: calc(max(anchor(--a top), anchor(--b top)) * 2 + 5%).
    let (left, top) = ([edge(1, 1.0, 0), edge(2, 0.0, 0), Min], [edge(1, 0.0, 0), edge(2, 0.0, 0), Max, Multiply(2.0), Of(0.0, 5.0), Add]);
    assert_eq!(lay_out(fixed, (0.0, 0.0), &[(0, &left), (1, &top)], &[], None), (60.0, 130.0, 30.0, 25.0));
    // An anchor that is not found: its fallback, 10%, or anchor(--b left); without one, auto, though the style has `top: 5px`.
    assert_eq!(lay_out(fixed, (0.0, 0.0), &[(0, &[edge(9, 0.0, 1), Of(0.0, 10.0)])], &[], None).0, 20.0);
    assert_eq!(lay_out(fixed, (0.0, 0.0), &[(0, &[edge(9, 0.0, 1), edge(2, 0.0, 0)])], &[], None).0, 100.0);
    assert_eq!(lay_out(fixed, (0.0, 0.0), &[(1, &[edge(9, 0.0, 0), Of(3.0, 0.0), Add])], &[], None).1, 40.0);
    // margin-left: anchor-size(--a width); margin-top: anchor-size(--none).
    assert_eq!(lay_out(fixed, (0.0, 0.0), &[(6, &[size(1, 0.0)]), (7, &[size(9, 0.0)])], &[], None), (40.0, 5.0, 30.0, 25.0));
    // Minimums and maximums, of a given size and of the content's.
    assert_eq!(lay_out(fixed, (0.0, 0.0), &[(10, &[size(1, 0.0)]), (13, &[size(1, 1.0)])], &[], None), (0.0, 5.0, 40.0, 10.0));
    let auto = Style { width: Length::Auto, height: Length::Auto, ..fixed };
    assert_eq!(lay_out(auto, (90.0, 70.0), &[(12, &[size(1, 0.0)]), (13, &[size(9, 0.0)])], &[], None), (0.0, 5.0, 40.0, 70.0));
    // bottom: calc(anchor(--a top) + 1px), 40 high in the 30 above: flipped, top: calc(anchor(--a bottom) + 1px).
    let mut above = fixed;
    (above.inset.top, above.height) = (Length::Auto, p(40.0));
    assert_eq!(lay_out(above, (0.0, 0.0), &[(3, &[edge(1, 0.0, 0), Of(1.0, 0.0), Add])], &[FLIP_BLOCK], None).1, 41.0);
    // A try's: min-height: 150px does not fit below 100, the try's anchor-size(--b width) does; its own minimum is not kept.
    let mut tall = Style { min_height: p(150.0), ..auto };
    tall.inset.top = p(100.0);
    let mut tried = AnchorTry::default();
    assert!(tried.add_formula(AnchorFormula { property: 11, terms: vec![size(2, 0.0)] }));
    assert_eq!(lay_out(tall, (10.0, 0.0), &[], &[], Some(tried)), (0.0, 100.0, 10.0, 40.0));
}

/// A flex row in balanced columns whose pieces, broken side by side, end in an earlier column than the first starts
/// (the 351st tree of `random_trees_of_columns_are_laid_out_within_the_fill_s_bound`'s first generator): laid out, the
/// row in the columns from the first any of its pieces is in to the last (it ran its fragments' count below zero).
#[test]
fn a_flex_row_whose_pieces_end_in_an_earlier_column_than_they_start_is_laid_out() {
    let mut tree = FlexTree::new(Style { display: Display::Block, width: p(200.0), ..Style::default() });
    let container = tree.add(NodeId::ROOT, block(Style { column_gap: p(0.0), ..Style::default() })).unwrap();
    tree.set_multicol(container, Multicol { count: 3, ..Multicol::default() }).unwrap();
    let flags = |own: u32| Multicol { flags: own, ..Multicol::default() };
    let first = tree.add(container, block(Style { height: p(54.0), ..Style::default() })).unwrap();
    tree.set_multicol(first, Multicol { count: 2, ..flags(multicol_flags::BREAK_BEFORE) }).unwrap();
    let row = tree.add(container, Style { display: Display::Flex, height: p(4.0), ..Style::default() }).unwrap();
    tree.set_multicol(row, flags(multicol_flags::BREAK_AFTER)).unwrap();
    let mut margin = EdgeLengths::all(p(0.0));
    margin.bottom = p(3.0);
    let third = tree.add(container, block(Style { margin, ..Style::default() })).unwrap();
    tree.set_multicol(third, flags(multicol_flags::AVOID_BREAK_BEFORE | multicol_flags::AVOID_BREAK_INSIDE)).unwrap();
    margin.bottom = p(13.0);
    tree.add(row, Style { display: Display::Flex, width: p(58.0), margin, ..Style::default() }).unwrap();
    tree.add(third, Style { display: Display::Flex, ..Style::default() }).unwrap();
    let nested = tree.add(row, block(Style { width: p(16.0), height: p(2.0), ..Style::default() })).unwrap();
    tree.set_multicol(nested, Multicol { count: 2, ..flags(multicol_flags::AVOID_BREAK_AFTER) }).unwrap();
    compute_layout(&tree, Constraints::default(), None).unwrap();
}

/// Some thousand small trees of columns, random: heights, margins, forced and avoided breaks, boxes kept whole, floats,
/// flex rows, columns in columns, filled in turn or balanced. Each is laid out, every fill within its bound (a test
/// build fails a fill past the steps it is proved to take or past its budget: `multicol::fill_flows`), as the review
/// of breaks-land asked after a fill that went round for ever. Each tree is made from its own seed, and one that fails
/// is named with what it holds.
#[test]
fn random_trees_of_columns_are_laid_out_within_the_fill_s_bound() {
    let flags = [
        multicol_flags::BREAK_BEFORE,
        multicol_flags::BREAK_AFTER,
        multicol_flags::AVOID_BREAK_BEFORE,
        multicol_flags::AVOID_BREAK_AFTER,
        multicol_flags::AVOID_BREAK_INSIDE,
    ];
    for index in 0..1500u64 {
        let mut seed = (0x9e37_79b9_7f4a_7c15u64 ^ index.wrapping_mul(0x2545_f491_4f6c_dd1d)) | 1;
        let mut next = move |below: u64| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed % below
        };
        let mut held = String::new();
        let mut tree = FlexTree::new(Style { display: Display::Block, width: p(200.0), ..Style::default() });
        let height = if next(3) == 0 { Length::Auto } else { p((20 + next(120)) as f64) };
        let container = tree.add(NodeId::ROOT, block(Style { height, column_gap: p(0.0), ..Style::default() })).unwrap();
        let fill = if next(2) == 0 { multicol_flags::FILL_AUTO } else { 0 };
        let count = 2 + next(2) as u32;
        tree.set_multicol(container, Multicol { count, flags: fill, ..Multicol::default() }).unwrap();
        held += &format!("columns {count} fill {fill} height {height:?}\n");
        let mut parents = vec![(container, 0u32, false, 0)];
        for number in 1..2 + next(9) {
            let (parent, depth, flex, at) = parents[next(parents.len() as u64) as usize];
            let kind = next(10);
            let mut style = block(Style::default());
            if kind == 0 {
                style.display = Display::Flex;
            }
            if next(3) != 0 {
                style.height = p(next(90) as f64);
            }
            if next(3) == 0 {
                style.margin.top = p(next(30) as f64);
            }
            if next(4) == 0 {
                style.margin.bottom = p(next(30) as f64);
            }
            if kind == 1 || flex {
                style.width = p((10 + next(60)) as f64);
                style.float = if kind == 1 && !flex { Float::Left } else { Float::None };
            }
            let own = flags.iter().filter(|_| next(6) == 0).fold(0, |own, flag| own | flag);
            let nested = kind == 2 && depth < 2;
            held += &format!(
                "{number} in {at}: {:?} {:?} height {:?} margins {:?} {:?} width {:?} breaks {own:#x}{}\n",
                style.display,
                style.float,
                style.height,
                style.margin.top,
                style.margin.bottom,
                style.width,
                if nested { " columns 2" } else { "" }
            );
            let node = tree.add(parent, style).unwrap();
            if own != 0 || nested {
                let count = if nested { 2 } else { 0 };
                tree.set_multicol(node, Multicol { count, flags: own | fill * u32::from(nested), ..Multicol::default() }).unwrap();
            }
            if depth < 3 {
                parents.push((node, depth + 1, kind == 0, number));
            }
        }
        let laid = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| compute_layout(&tree, Constraints::default(), None)));
        assert!(matches!(laid, Ok(Ok(_))), "tree {index}:\n{held}");
    }
}

/// A chain of absolute boxes each an anchor and anchored to the one before it, in one containing block: each placed
/// below the last (the boxes placed before it are its anchors), and their anchor boxes sorted a number of times that
/// grows as their number to the power 1.5, not 2 (review of breaks-land, item 3: 40,000 such boxes took 2.76 s, one
/// sort of them all for each).
#[test]
fn a_chain_of_anchored_anchors_sorts_its_anchors_a_bounded_number_of_times() {
    let count = 3_000u32;
    let (mut tree, _) = anchor_root(100.0, 0.0);
    let mut last = NodeId::ROOT;
    for name in 2..=count + 1 {
        let style = block(Style { position: Position::Absolute, width: p(10.0), height: p(10.0), ..Style::default() });
        last = tree.add(NodeId::ROOT, style).unwrap();
        let mut anchoring = anchor_placed(&[(1, name - 1, 1.0, 0.0)], &[]);
        assert!(anchoring.add_name(name));
        tree.set_anchoring(last, anchoring).unwrap();
    }
    let mut workspace = pass::Workspace::default();
    let layout = compute_layout_in(&mut workspace, &tree, Constraints::default(), None).unwrap();
    assert_eq!(bounds(&layout, last).y, 10.0 * f64::from(count));
    let bound = 4.0 * f64::from(count).powf(1.5);
    assert!((workspace.anchor_sorted as f64) < bound, "{} sorted, at most {bound}", workspace.anchor_sorted);
}

/// Between both its insets, an absolute box fills the room they leave only when aligned `normal` (its `auto`) or
/// `stretch` in that axis; otherwise it fits its content there and its alignment places it (Chromium 158
/// `auto_size_behavior` and `ComputeInsets`; Edge 158, WPT css-grid `alignment/grid-baseline-align-001`). A 40 × 30
/// child, `inset: 24px 0 0 0` in a 100 × 200 block: `auto` fills 100 × 176 at 24; `baseline` keeps 30 at 24, `center`
/// puts it at 97, `flex-end` at 170; `justify-self: center` keeps 40 at 30. Too tall (150 in a 100 high block), `end`
/// is moved back inside the block (at 0), `safe end` stays at the top inset (24).
#[test]
fn an_absolute_box_aligned_between_its_insets_fits_its_content() {
    let lay_out = |height: f64, child_height: f64, align: Align, safe: bool, justify: Justify| {
        let mut tree = FlexTree::new(Style {
            display: Display::Block,
            position: Position::Relative,
            width: p(100.0),
            height: p(height),
            ..Style::default()
        });
        let absolute = tree
            .add(
                NodeId::ROOT,
                block(Style {
                    position: Position::Absolute,
                    inset: EdgeLengths { top: p(24.0), ..EdgeLengths::all(p(0.0)) },
                    align_self: align,
                    align_self_safe: safe,
                    justify_self: JustifyAlign { value: justify, safe: false },
                    ..Style::default()
                }),
            )
            .unwrap();
        tree.add(
            absolute,
            block(Style {
                width: p(40.0),
                height: p(child_height),
                ..Style::default()
            }),
        )
        .unwrap();
        let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
        let b = bounds(&layout, absolute);
        (b.x, b.y, b.width, b.height)
    };
    assert_eq!(lay_out(200.0, 30.0, Align::Auto, false, Justify::Auto), (0.0, 24.0, 100.0, 176.0));
    assert_eq!(lay_out(200.0, 30.0, Align::Baseline, false, Justify::Auto), (0.0, 24.0, 100.0, 30.0));
    assert_eq!(lay_out(200.0, 30.0, Align::Center, false, Justify::Auto), (0.0, 97.0, 100.0, 30.0));
    assert_eq!(lay_out(200.0, 30.0, Align::FlexEnd, false, Justify::Auto), (0.0, 170.0, 100.0, 30.0));
    assert_eq!(lay_out(200.0, 30.0, Align::Stretch, false, Justify::Center), (30.0, 24.0, 40.0, 176.0));
    assert_eq!(lay_out(100.0, 150.0, Align::FlexEnd, false, Justify::Auto).1, 0.0);
    assert_eq!(lay_out(100.0, 150.0, Align::FlexEnd, true, Justify::Auto).1, 24.0);
}

/// A minimum or maximum height that changes a box's height drops its last child's bottom margin: it is not inside the
/// box, nor after it (Edge 158, a 49 high child with a 10 bottom margin: `min-height` 50, 55 and 59 make the box that
/// high with the next box right after it, `max-height: 30px` too; `min-height: 40px` changes nothing, the margin
/// collapses through, the next box at 59; the box's own 3 margin is kept, the next box at 53).
#[test]
fn a_height_limit_that_changes_the_height_drops_the_last_bottom_margin() {
    let lay_out = |limits: Style| {
        let mut tree = block_root();
        let parent = tree.add(NodeId::ROOT, block(limits)).unwrap();
        tree.add(
            parent,
            block(Style {
                height: p(49.0),
                margin: vertical(0.0, 10.0),
                ..Style::default()
            }),
        )
        .unwrap();
        let next = tree
            .add(
                NodeId::ROOT,
                block(Style {
                    height: p(5.0),
                    ..Style::default()
                }),
            )
            .unwrap();
        let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
        (bounds(&layout, parent).height, bounds(&layout, next).y)
    };
    let min = |height: f64| Style {
        min_height: p(height),
        ..Style::default()
    };
    assert_eq!(lay_out(Style::default()), (49.0, 59.0));
    assert_eq!(lay_out(min(50.0)), (50.0, 50.0));
    assert_eq!(lay_out(min(55.0)), (55.0, 55.0));
    assert_eq!(lay_out(min(59.0)), (59.0, 59.0));
    assert_eq!(lay_out(min(40.0)), (49.0, 59.0));
    let max = Style {
        max_height: p(30.0),
        ..Style::default()
    };
    assert_eq!(lay_out(max), (30.0, 30.0));
    let own = Style {
        margin: vertical(0.0, 3.0),
        ..min(50.0)
    };
    assert_eq!(lay_out(own), (50.0, 53.0));
}

/// Chromium's boxes for Taffy's `block_margin_y_*` fixtures (Edge 158): a minimum height that makes a box taller
/// than its content and its last child's bottom margin drops that margin, and margins that collapsed through every
/// child into a box's top margin are not counted again at its bottom.
#[test]
fn block_margins_collapse_around_minimum_heights_and_borders() {
    // last_child_collapse_blocked_by_min_height
    let mut tree = block_root();
    let parent = tree
        .add(
            NodeId::ROOT,
            block(Style {
                min_height: p(40.0),
                margin: vertical(0.0, 10.0),
                ..Style::default()
            }),
        )
        .unwrap();
    let child = tree
        .add(
            parent,
            block(Style {
                height: p(10.0),
                margin: vertical(0.0, 20.0),
                ..Style::default()
            }),
        )
        .unwrap();
    let next = tree
        .add(
            NodeId::ROOT,
            block(Style {
                height: p(10.0),
                ..Style::default()
            }),
        )
        .unwrap();
    let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
    assert_eq!(bounds(&layout, parent).y, 0.0);
    assert_eq!(bounds(&layout, parent).height, 40.0);
    assert_eq!(bounds(&layout, child).y, 0.0);
    assert_eq!(bounds(&layout, next).y, 50.0);
    assert_eq!(bounds(&layout, NodeId::ROOT).height, 60.0);

    // collapse_through_child_blocked_by_parent_min_height
    let mut tree = block_root();
    let parent = tree
        .add(
            NodeId::ROOT,
            block(Style {
                min_height: p(30.0),
                ..Style::default()
            }),
        )
        .unwrap();
    let empty = tree
        .add(
            parent,
            block(Style {
                margin: vertical(0.0, 20.0),
                ..Style::default()
            }),
        )
        .unwrap();
    let next = tree
        .add(
            NodeId::ROOT,
            block(Style {
                height: p(10.0),
                ..Style::default()
            }),
        )
        .unwrap();
    let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
    assert_eq!(bounds(&layout, parent).y, 20.0);
    assert_eq!(bounds(&layout, parent).height, 30.0);
    assert_eq!(bounds(&layout, empty).y, 0.0);
    assert_eq!(bounds(&layout, next).y, 50.0);
    assert_eq!(bounds(&layout, NodeId::ROOT).height, 60.0);

    // first_child_collapse_through_with_border_bottom
    let mut tree = block_root();
    let parent = tree
        .add(
            NodeId::ROOT,
            block(Style {
                border: Edges {
                    bottom: 10.0,
                    ..Edges::all(0.0)
                },
                ..Style::default()
            }),
        )
        .unwrap();
    tree.add(
        parent,
        block(Style {
            margin: vertical(10.0, 10.0),
            ..Style::default()
        }),
    )
    .unwrap();
    let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
    assert_eq!(bounds(&layout, parent).y, 10.0);
    assert_eq!(bounds(&layout, parent).height, 10.0);
    assert_eq!(bounds(&layout, NodeId::ROOT).height, 20.0);
}

/// An absolute box without insets in a block container sits where it would have been in the flow: after the
/// in-flow boxes before it and the margins they leave pending, plus its own margin.
#[test]
fn an_absolute_box_in_a_block_takes_its_static_position_from_the_flow() {
    let mut tree = block_root();
    let first = tree
        .add(
            NodeId::ROOT,
            block(Style {
                height: p(10.0),
                margin: vertical(0.0, 10.0),
                ..Style::default()
            }),
        )
        .unwrap();
    let absolute = tree
        .add(
            NodeId::ROOT,
            Style {
                position: Position::Absolute,
                width: p(10.0),
                height: p(10.0),
                margin: vertical(5.0, 0.0),
                ..Style::default()
            },
        )
        .unwrap();
    let second = tree
        .add(
            NodeId::ROOT,
            block(Style {
                height: p(10.0),
                margin: vertical(4.0, 0.0),
                ..Style::default()
            }),
        )
        .unwrap();
    let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
    assert_eq!(bounds(&layout, first).y, 0.0);
    assert_eq!(bounds(&layout, absolute).y, 25.0);
    assert_eq!(bounds(&layout, second).y, 20.0);
    assert_eq!(bounds(&layout, NodeId::ROOT).height, 30.0);
}

/// In a block container an absolute box without insets is aligned on its static position rectangle, a line with no
/// thickness across the content box (CSS Position 3 §4.1; Chromium `BlockLayoutAlgorithm::HandleOutOfFlowPositioned`,
/// `BlockStaticPositionEdge`; Edge 158, WPT css-grid `grid-lanes/alignment/column-grid-lanes-alignment-positioned-
/// items-001`, `-003` and `-004`, a `grid-lanes` container being a block there): `align-self: end` ends its margin box
/// at the static position, `center` centers it on it; `justify-self: end` ends it at the content box's end, `center`
/// centers it in the content box. The parent's `align-items` does not apply; its `justify-items` does.
#[test]
fn an_absolute_box_in_a_block_is_aligned_on_its_static_position() {
    let aligned = |align_self: Align, justify_self: Justify, justify_items: Justify| {
        let mut tree = FlexTree::new(Style {
            display: Display::Block,
            width: p(50.0),
            align_items: Align::FlexEnd,
            justify_items: JustifyAlign {
                value: justify_items,
                safe: false,
            },
            ..Style::default()
        });
        tree.add(
            NodeId::ROOT,
            block(Style {
                height: p(10.0),
                ..Style::default()
            }),
        )
        .unwrap();
        let absolute = tree
            .add(
                NodeId::ROOT,
                Style {
                    position: Position::Absolute,
                    width: p(20.0),
                    height: p(6.0),
                    margin: EdgeLengths {
                        top: p(1.0),
                        bottom: p(3.0),
                        left: p(2.0),
                        right: p(4.0),
                    },
                    align_self,
                    justify_self: JustifyAlign {
                        value: justify_self,
                        safe: false,
                    },
                    ..Style::default()
                },
            )
            .unwrap();
        let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
        (bounds(&layout, absolute).x, bounds(&layout, absolute).y)
    };
    // The static position: 10 down (after the first box), at the content box's start.
    assert_eq!(aligned(Align::Auto, Justify::Auto, Justify::Auto), (2.0, 11.0));
    assert_eq!(aligned(Align::FlexStart, Justify::Start, Justify::Auto), (2.0, 11.0));
    // Its margin box (26 × 10) ends at the static position, or is centered on it.
    assert_eq!(aligned(Align::FlexEnd, Justify::Auto, Justify::Auto).1, 1.0);
    assert_eq!(aligned(Align::LastBaseline, Justify::Auto, Justify::Auto).1, 1.0);
    assert_eq!(aligned(Align::Center, Justify::Auto, Justify::Auto).1, 6.0);
    // Across, at the end of the 50 wide content box, or centered in it.
    assert_eq!(aligned(Align::Auto, Justify::End, Justify::Auto).0, 26.0);
    assert_eq!(aligned(Align::Auto, Justify::Center, Justify::Auto).0, 14.0);
    assert_eq!(aligned(Align::Auto, Justify::Auto, Justify::End).0, 26.0);
    assert_eq!(aligned(Align::Auto, Justify::Start, Justify::End).0, 2.0);
}

/// An absolute box shares no baseline: at its static position in a flex row, `align-self: baseline` falls back to its
/// own start and `last baseline` to its own end, which `wrap-reverse` does not flip (CSS Box Alignment 3 §9.3, as Edge
/// 158 places WPT css-flexbox `abspos/flex-abspos-staticpos-align-self-001` and `-002`: 6 tall in a 10 tall row, at 0
/// and 4; `flex-end` at 4, at 0 in wrap-reverse).
#[test]
fn an_absolute_box_s_baseline_static_position_falls_back_to_its_own_start() {
    for (wrap, flex_end) in [(FlexWrap::NoWrap, 4.0), (FlexWrap::WrapReverse, 0.0)] {
        let mut tree = FlexTree::new(Style {
            position: Position::Relative,
            align_items: Align::Center,
            wrap,
            ..container(16.0, 10.0)
        });
        let mut child = |align_self| {
            tree.add(
                NodeId::ROOT,
                Style {
                    position: Position::Absolute,
                    align_self,
                    width: p(8.0),
                    height: p(6.0),
                    ..Style::default()
                },
            )
            .unwrap()
        };
        let first = child(Align::Baseline);
        let last = child(Align::LastBaseline);
        let end = child(Align::FlexEnd);
        let auto = child(Align::Auto);
        let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
        let ys = [first, last, end, auto].map(|node| bounds(&layout, node).y);
        assert_eq!(ys, [0.0, 4.0, flex_end, 2.0]);
    }
}

/// An absolute box escapes its static ancestors to the nearest positioned one: its insets and percentages refer to
/// that box's padding box, its bounds stay relative to its parent, and without insets it keeps the static position
/// its static parent gives it (here a flex container's `justify-content: flex-end`).
#[test]
fn absolute_boxes_escape_static_ancestors_to_the_nearest_positioned_one() {
    let mut tree = FlexTree::new(container(300.0, 300.0));
    let positioned = tree
        .add(
            NodeId::ROOT,
            block(Style {
                width: p(200.0),
                height: p(200.0),
                padding: EdgeLengths::all(p(5.0)),
                margin: EdgeLengths {
                    left: p(10.0),
                    ..EdgeLengths::ZERO
                },
                ..Style::default()
            }),
        )
        .unwrap();
    let outer = tree
        .add(
            positioned,
            block(Style {
                position: Position::Static,
                width: p(100.0),
                height: p(100.0),
                margin: EdgeLengths {
                    left: p(20.0),
                    ..EdgeLengths::ZERO
                },
                ..Style::default()
            }),
        )
        .unwrap();
    let inner = tree
        .add(
            outer,
            Style {
                position: Position::Static,
                width: p(50.0),
                height: p(50.0),
                justify_content: JustifyContent::FlexEnd,
                align_items: Align::FlexStart,
                ..Style::default()
            },
        )
        .unwrap();
    let pinned = tree
        .add(
            inner,
            Style {
                position: Position::Absolute,
                inset: EdgeLengths {
                    right: p(0.0),
                    top: p(0.0),
                    ..EdgeLengths::AUTO
                },
                width: Length::Percent(10.0),
                height: p(10.0),
                ..Style::default()
            },
        )
        .unwrap();
    let static_box = tree
        .add(
            inner,
            Style {
                position: Position::Absolute,
                width: p(10.0),
                height: p(10.0),
                ..Style::default()
            },
        )
        .unwrap();
    let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
    // The positioned box's padding box is 210 × 210 at its border box's origin; `inner` is at (25, 5) in it.
    let pinned_box = bounds(&layout, pinned);
    assert_eq!(pinned_box.width, 21.0);
    assert_eq!((pinned_box.x, pinned_box.y), (210.0 - 21.0 - 25.0, -5.0));
    let static_bounds = bounds(&layout, static_box);
    assert_eq!((static_bounds.x, static_bounds.y), (40.0, 0.0));

    // The containing block's size drives the escaped box; the static boxes between them do not change.
    tree.set_style(
        positioned,
        block(Style {
            width: p(150.0),
            height: p(200.0),
            padding: EdgeLengths::all(p(5.0)),
            margin: EdgeLengths {
                left: p(10.0),
                ..EdgeLengths::ZERO
            },
            ..Style::default()
        }),
    )
    .unwrap();
    let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
    let pinned_box = bounds(&layout, pinned);
    assert_eq!(pinned_box.width, 16.0);
    assert_eq!(pinned_box.x, 160.0 - 16.0 - 25.0);
    assert_eq!(bounds(&layout, inner).x, 0.0);
}

fn scrolling(overflow: Overflow, extra: Style) -> Style {
    Style {
        overflow,
        scrollbar_width: 15.0,
        ..extra
    }
}

fn boxes(layout: &FlexLayout, nodes: &[NodeId]) -> Vec<[f64; 4]> {
    nodes
        .iter()
        .map(|&node| {
            let rect = bounds(layout, node);
            [rect.x, rect.y, rect.width, rect.height]
        })
        .collect()
}

/// Edge's boxes for Taffy's `*_overflow_scrollbars_*` fixtures (15 px scrollbars): `overflow: scroll` takes the
/// scrollbars from the content box of a box whose size is given, and adds them to a size the box finds itself; the
/// padding box less the scrollbars contains absolute boxes. `overflow: auto` reserves a scrollbar only when the
/// content overflows.
#[test]
fn scrollbars_take_room_as_chromium_lays_them_out() {
    // overflow_scrollbars_take_up_space_both_axis
    let (layout, ids) = flex(
        scrolling(Overflow::Scroll, container(50.0, 50.0)),
        &[Style {
            grow: 1.0,
            ..Style::default()
        }],
    );
    assert_eq!(
        boxes(&layout, &[NodeId::ROOT, ids[0]]),
        [[0.0, 0.0, 50.0, 50.0], [0.0, 0.0, 35.0, 35.0]]
    );
    // overflow_scrollbars_overridden_by_size
    let (layout, ids) = flex(
        scrolling(Overflow::Scroll, container(2.0, 4.0)),
        &[Style {
            grow: 1.0,
            ..Style::default()
        }],
    );
    assert_eq!(
        boxes(&layout, &[NodeId::ROOT, ids[0]]),
        [[0.0, 0.0, 2.0, 4.0], [0.0; 4]]
    );
    // overflow_scrollbars_overridden_by_max_size
    let (layout, ids) = flex(
        scrolling(
            Overflow::Scroll,
            Style {
                max_width: p(2.0),
                max_height: p(4.0),
                ..Style::default()
            },
        ),
        &[Style {
            grow: 1.0,
            ..Style::default()
        }],
    );
    assert_eq!(
        boxes(&layout, &[NodeId::ROOT, ids[0]]),
        [[0.0, 0.0, 2.0, 4.0], [0.0; 4]]
    );
    // overflow_scrollbars_overridden_by_available_space
    let mut tree = FlexTree::new(container(2.0, 4.0));
    let scroller = tree
        .add(
            NodeId::ROOT,
            scrolling(
                Overflow::Scroll,
                Style {
                    grow: 1.0,
                    ..Style::default()
                },
            ),
        )
        .unwrap();
    let inner = tree
        .add(
            scroller,
            Style {
                grow: 1.0,
                ..Style::default()
            },
        )
        .unwrap();
    let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
    assert_eq!(
        boxes(&layout, &[scroller, inner]),
        [[0.0, 0.0, 2.0, 4.0], [0.0; 4]]
    );

    // block_overflow_scrollbars_take_up_space_both_axis: an absolute box with zero insets.
    let absolute = Style {
        position: Position::Absolute,
        inset: EdgeLengths::ZERO,
        ..Style::default()
    };
    let mut tree = FlexTree::new(scrolling(Overflow::Scroll, block(container(50.0, 50.0))));
    let filled = tree.add(NodeId::ROOT, absolute).unwrap();
    let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
    assert_eq!(boxes(&layout, &[filled]), [[0.0, 0.0, 35.0, 35.0]]);
    // block_overflow_scrollbars_overridden_by_available_space: the auto height holds the horizontal scrollbar.
    let mut tree = FlexTree::new(block(container(2.0, 4.0)));
    let scroller = tree
        .add(
            NodeId::ROOT,
            scrolling(Overflow::Scroll, block(Style::default())),
        )
        .unwrap();
    let filled = tree.add(scroller, absolute).unwrap();
    let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
    assert_eq!(
        boxes(&layout, &[scroller, filled]),
        [[0.0, 0.0, 2.0, 15.0], [0.0; 4]]
    );

    // leaf_overflow_scrollbars_take_up_space_both_axis: a measured leaf (10 x 10 here) grows by both bars.
    let tree = {
        let mut tree = FlexTree::new(Style::default());
        let leaf = tree
            .add_measured(NodeId::ROOT, scrolling(Overflow::Scroll, Style::default()))
            .unwrap();
        (tree, leaf)
    };
    let layout = compute_layout(&tree.0, Constraints::default(), Some(&mut Baselined)).unwrap();
    assert_eq!(boxes(&layout, &[tree.1]), [[0.0, 0.0, 25.0, 25.0]]);

    // overflow: auto (WPT negative-overflow): a vertical bar when the content goes past the bottom; what an item
    // aligned to the end overflows above cannot be scrolled to, and adds none.
    for (align, tall, expected) in [
        (Align::FlexStart, 100.0, 35.0),
        (Align::Center, 100.0, 35.0),
        (Align::FlexEnd, 100.0, 50.0),
        (Align::FlexStart, 20.0, 50.0),
    ] {
        let mut tree = FlexTree::new(scrolling(
            Overflow::Auto,
            Style {
                align_items: align,
                ..container(50.0, 50.0)
            },
        ));
        let item = tree
            .add(
                NodeId::ROOT,
                Style {
                    width: Length::Percent(100.0),
                    height: p(tall),
                    ..Style::default()
                },
            )
            .unwrap();
        let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
        assert_eq!(
            bounds(&layout, item).width,
            expected,
            "{align:?}, content {tall}"
        );
    }
}

/// What decides an `overflow: auto` box's scrollbars is its scrollable overflow (WPT percentage-heights-001,
/// negative-overflow): its descendants count through children that do not clip them, and a flex container with a
/// reversed axis also scrolls to what overflows that axis's start.
#[test]
fn auto_scrollbars_follow_the_scrollable_overflow() {
    // A child as tall as the box, whose own child is taller: the grandchild's overflow counts.
    let mut tree = FlexTree::new(scrolling(
        Overflow::Auto,
        Style {
            direction: FlexDirection::Column,
            ..container(50.0, 50.0)
        },
    ));
    let child = tree
        .add(
            NodeId::ROOT,
            Style {
                height: p(50.0),
                shrink: 0.0,
                ..Style::default()
            },
        )
        .unwrap();
    tree.add(child, leaf(10.0, 120.0, Style::default()))
        .unwrap();
    let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
    assert_eq!(bounds(&layout, child).width, 35.0);
    // The same grandchild under a child that clips it adds no scrollbar.
    let mut tree = FlexTree::new(scrolling(
        Overflow::Auto,
        Style {
            direction: FlexDirection::Column,
            ..container(50.0, 50.0)
        },
    ));
    let child = tree
        .add(
            NodeId::ROOT,
            Style {
                height: p(50.0),
                shrink: 0.0,
                overflow: Overflow::Hidden,
                ..Style::default()
            },
        )
        .unwrap();
    tree.add(child, leaf(10.0, 120.0, Style::default()))
        .unwrap();
    let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
    assert_eq!(bounds(&layout, child).width, 50.0);
    // wrap-reverse: the line starts at the bottom, and what overflows above can be scrolled to.
    let mut tree = FlexTree::new(scrolling(
        Overflow::Auto,
        Style {
            wrap: FlexWrap::WrapReverse,
            ..container(50.0, 50.0)
        },
    ));
    let item = tree
        .add(
            NodeId::ROOT,
            Style {
                width: Length::Percent(100.0),
                height: p(100.0),
                ..Style::default()
            },
        )
        .unwrap();
    let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
    assert_eq!(bounds(&layout, item).width, 35.0);
}

fn justified(value: Justify, safe: bool, extra: Style) -> Style {
    Style {
        justify_self: JustifyAlign { value, safe },
        ..block(extra)
    }
}

/// Edge's boxes for Taffy's `block_justify_*` and `block_flow_root_margin_non_collapse` fixtures.
#[test]
fn block_boxes_are_justified_and_flow_roots_keep_their_margins() {
    // block_justify_self_with_margins and block_justify_items_end: the margin area is aligned, justify-items
    // gives auto.
    let mut tree = FlexTree::new(Style {
        justify_items: JustifyAlign {
            value: Justify::End,
            safe: false,
        },
        ..block(container(200.0, 100.0))
    });
    let centered = tree
        .add(
            NodeId::ROOT,
            justified(
                Justify::Center,
                false,
                Style {
                    margin: EdgeLengths {
                        left: p(10.0),
                        right: p(30.0),
                        ..EdgeLengths::ZERO
                    },
                    ..container(50.0, 20.0)
                },
            ),
        )
        .unwrap();
    let inherited = tree
        .add(NodeId::ROOT, block(container(50.0, 20.0)))
        .unwrap();
    let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
    assert_eq!(bounds(&layout, centered).x, 65.0);
    assert_eq!(bounds(&layout, inherited).x, 150.0);

    // block_justify_self_fit_content_width: an auto width takes its content's.
    let mut tree = FlexTree::new(block(container(200.0, 100.0)));
    let fitted = tree
        .add(
            NodeId::ROOT,
            justified(
                Justify::End,
                false,
                Style {
                    height: p(20.0),
                    padding: EdgeLengths::all(p(5.0)),
                    ..Style::default()
                },
            ),
        )
        .unwrap();
    tree.add(fitted, block(container(60.0, 10.0))).unwrap();
    let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
    let rect = bounds(&layout, fitted);
    assert_eq!((rect.x, rect.width), (130.0, 70.0));

    // block_justify_self_safe_center_overflow: unsafe overflows left, safe stays at the start.
    for (value, safe, expected) in [
        (Justify::Center, true, 0.0),
        (Justify::Center, false, -25.0),
        (Justify::End, true, 0.0),
        (Justify::End, false, -50.0),
    ] {
        let mut tree = FlexTree::new(block(container(100.0, 100.0)));
        let wide = tree
            .add(NodeId::ROOT, justified(value, safe, container(150.0, 20.0)))
            .unwrap();
        let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
        assert_eq!(bounds(&layout, wide).x, expected, "{value:?} safe {safe}");
    }

    // block_flow_root_margin_non_collapse: a flow root keeps its child's margins inside.
    let mut tree = FlexTree::new(block(Style {
        width: p(200.0),
        ..Style::default()
    }));
    let root_box = tree
        .add(
            NodeId::ROOT,
            Style {
                display: Display::FlowRoot,
                width: p(100.0),
                ..Style::default()
            },
        )
        .unwrap();
    let inner = tree
        .add(
            root_box,
            block(Style {
                margin: vertical(20.0, 30.0),
                ..container(40.0, 10.0)
            }),
        )
        .unwrap();
    let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
    assert_eq!(
        boxes(&layout, &[root_box, inner]),
        [[0.0, 0.0, 100.0, 60.0], [0.0, 20.0, 40.0, 10.0]]
    );
}

/// WPT `flex-basis-014`: a stretched flex item of a single-line container with a definite height has a definite
/// height too, so a child with a percentage height and a ratio transfers it to the item's max-content width, whether
/// the item is a flex container or a block one.
#[test]
fn a_stretched_item_gives_its_height_to_a_ratio_child_of_its_content_width() {
    for display in [Display::Flex, Display::Block] {
        let mut tree = FlexTree::new(container(984.0, 50.0));
        let item = tree
            .add(
                NodeId::ROOT,
                Style {
                    display,
                    direction: FlexDirection::Column,
                    min_width: p(0.0),
                    ..Style::default()
                },
            )
            .unwrap();
        let ratio = tree
            .add(
                item,
                Style {
                    height: Length::Percent(100.0),
                    aspect_ratio: Some(2.0),
                    ..Style::default()
                },
            )
            .unwrap();
        let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
        assert_eq!(
            boxes(&layout, &[item, ratio]),
            [[0.0, 0.0, 100.0, 50.0], [0.0, 0.0, 100.0, 50.0]],
            "{display:?}"
        );
    }
}

/// WPT `position-relative-with-scrollable-with-abspos-crash`: a word longer than its box (176 px of text in a block
/// 80 px wide) is in its scroll container's scrollable overflow, so `overflow: auto` takes a horizontal scrollbar and
/// grows by it, as Chromium; text that fits takes none.
#[test]
fn text_wider_than_its_box_gives_an_auto_scroll_container_a_scrollbar() {
    /// One unbreakable word: as wide as asked when told the width, its own width otherwise.
    struct Word(f64);
    impl ContentMeasurer for Word {
        fn measure(&mut self, _: NodeId, request: MeasureRequest) -> Size {
            let width = match request.width.mode {
                MeasureMode::Exactly => request.width.size,
                _ => self.0,
            };
            Size {
                width,
                height: 18.0,
            }
        }
        fn overflow_width(&mut self, _: NodeId, width: f64) -> Option<f64> {
            (self.0 > width).then_some(self.0)
        }
    }
    for (word, height) in [(176.0, 33.0), (60.0, 18.0)] {
        let mut tree = FlexTree::new(Style {
            display: Display::Block,
            width: p(80.0),
            ..Style::default()
        });
        let scroller = tree
            .add(
                NodeId::ROOT,
                scrolling(
                    Overflow::Auto,
                    Style {
                        display: Display::Block,
                        ..Style::default()
                    },
                ),
            )
            .unwrap();
        let text = tree
            .add_measured(
                scroller,
                Style {
                    display: Display::Block,
                    ..Style::default()
                },
            )
            .unwrap();
        let layout = compute_layout(&tree, Constraints::default(), Some(&mut Word(word))).unwrap();
        assert_eq!(
            boxes(&layout, &[scroller, text]),
            [[0.0, 0.0, 80.0, height], [0.0, 0.0, 80.0, 18.0]],
            "a word of {word}"
        );
    }
}

/// Growing items take their shares as Chromium's `LineFlexer` does, from the last to the first, each its fraction of
/// the free space still left rounded to 1/64 px, the first what is left (Edge 158): six items growing in 200 are 2133,
/// 2134, 2133, 2134, 2133 and 2133 64ths wide, seven 1828, 1829, 1828, 1829, 1828, 1829 and 1829; the free space is
/// shared out exactly.
#[test]
fn growing_items_share_the_free_space_in_64ths_as_chromium() {
    for (count, widths) in [
        (6, vec![2133, 2134, 2133, 2134, 2133, 2133]),
        (7, vec![1828, 1829, 1828, 1829, 1828, 1829, 1829]),
    ] {
        let item = leaf(0.0, 10.0, Style { grow: 1.0, ..Style::default() });
        let (layout, ids) = flex(container(200.0, 10.0), &vec![item; count]);
        let actual: Vec<i64> = ids
            .iter()
            .map(|&id| (bounds(&layout, id).width * 64.0).round() as i64)
            .collect();
        assert_eq!(actual, widths);
        equal(200.0, ids.iter().map(|&id| bounds(&layout, id).width).sum());
    }
}

/// The spaces between items are diffused in 64ths of a pixel, as Chromium's `LayoutUnitDiffuser` shares them (Edge
/// 158): three 20 wide items with `space-around` in 200 start at 1493, 5760 and 10026 64ths (the start a 64th short
/// of a sixth of the free space, the spaces 2987 and 2986 64ths); seven with `space-between` in 201 at 0, 1931, 3861,
/// 5792, 7723, 9653 and 11584.
#[test]
fn the_spaces_between_items_are_diffused_in_64ths_as_chromium() {
    for (justify, width, count, starts) in [
        (JustifyContent::SpaceAround, 200.0, 3, vec![1493, 5760, 10026]),
        (
            JustifyContent::SpaceBetween,
            201.0,
            7,
            vec![0, 1931, 3861, 5792, 7723, 9653, 11584],
        ),
    ] {
        let root = Style {
            justify_content: justify,
            ..container(width, 10.0)
        };
        let item = leaf(20.0, 10.0, Style::default());
        let (layout, ids) = flex(root, &vec![item; count]);
        let actual: Vec<i64> = ids
            .iter()
            .map(|&id| (bounds(&layout, id).x * 64.0).round() as i64)
            .collect();
        assert_eq!(actual, starts);
    }
}

/// A reversed axis is walked from its other end, as Chromium lays it out (Edge 158): its start, its centering and the
/// rounding of its spaces fall from there. With `row-reverse`, 10, 50 and 100 wide items with `space-around` in 200
/// start at 11733, 7679 and 426 64ths (427 from the right, 426 from the left); 10, 50 and 100.515625 centered in 201 at
/// 10928, 7728 and 1295; six of 10 to 50 and 9 with `space-between` in 201 at 12224, 10406, 7949, 4851, 1114 and 0.
/// With `wrap-reverse`, three 10 high lines with `align-content: space-around` in 200 start at 10346, 6080 and 1813,
/// seven with `space-between` at 12160 down to 0.
#[test]
fn a_reversed_axis_is_distributed_from_its_other_end_as_chromium() {
    let starts = |root: Style, items: &[Style], row: bool| {
        let (layout, ids) = flex(root, items);
        ids.iter()
            .map(|&id| {
                let rect = bounds(&layout, id);
                ((if row { rect.x } else { rect.y }) * 64.0).round() as i64
            })
            .collect::<Vec<i64>>()
    };
    let row = |justify, width, sizes: &[f64]| {
        let root = Style {
            direction: FlexDirection::RowReverse,
            justify_content: justify,
            ..container(width, 200.0)
        };
        let items: Vec<Style> = sizes.iter().map(|&size| leaf(size, size, Style::default())).collect();
        starts(root, &items, true)
    };
    assert_eq!(row(JustifyContent::SpaceAround, 200.0, &[10.0, 50.0, 100.0]), [11733, 7679, 426]);
    assert_eq!(row(JustifyContent::Center, 201.0, &[10.0, 50.0, 100.515625]), [10928, 7728, 1295]);
    assert_eq!(
        row(JustifyContent::SpaceBetween, 201.0, &[10.0, 20.0, 30.0, 40.0, 50.0, 9.0]),
        [12224, 10406, 7949, 4851, 1114, 0]
    );
    assert_eq!(row(JustifyContent::FlexStart, 200.0, &[10.0, 50.0]), [12160, 8960]);
    let lines = |content, count| {
        let root = Style {
            wrap: FlexWrap::WrapReverse,
            align_content: content,
            ..container(20.0, 200.0)
        };
        starts(root, &vec![leaf(20.0, 10.0, Style::default()); count], false)
    };
    assert_eq!(lines(AlignContent::SpaceAround, 3), [10346, 6080, 1813]);
    assert_eq!(lines(AlignContent::SpaceBetween, 7), [12160, 10133, 8107, 6080, 4053, 2027, 0]);
}

/// Flex factors are floats, as Chromium keeps them (Edge 158, WPT css-flexbox `flex-shrink-008`): a 550 wide item with
/// `flex-shrink: 0.9` in 50 shrinks by the free space times 0.9f, -449.99998 truncated to -449.984375, so it is
/// 100.015625 wide, not 100.
#[test]
fn flex_factors_are_floats_as_chromium_keeps_them() {
    let root = container(50.0, 10.0);
    let item = Style {
        shrink: 0.9,
        ..leaf(550.0, 10.0, Style::default())
    };
    let (layout, ids) = flex(root, &[item]);
    assert_eq!(bounds(&layout, ids[0]).width, 100.015625);
}

/// An item that does not shrink contributes at least its definite flex basis to its container's intrinsic main size
/// (Edge 158, WPT css-flexbox `gap-019`): two empty `flex: 0 0 10px` items 80 apart make a max-content row 100 wide,
/// `flex: 0 1 10px` ones only the gap, 80.
#[test]
fn an_item_that_does_not_shrink_contributes_its_flex_basis() {
    for (shrink, width) in [(0.0, 100.0), (1.0, 80.0)] {
        let root = Style {
            width: Length::MaxContent,
            height: p(10.0),
            column_gap: p(80.0),
            wrap: FlexWrap::Wrap,
            ..Style::default()
        };
        let item = Style {
            basis: p(10.0),
            grow: 0.0,
            shrink,
            ..Style::default()
        };
        let (layout, _) = flex(root, &[item, item]);
        assert_eq!(bounds(&layout, NodeId::ROOT).width, width, "shrink {shrink}");
    }
}

/// An item that does not grow contributes at most its hypothetical main size, its definite basis within its minimum
/// (automatic or not) and maximum; one that does not shrink at least that; a multi-line container's min-content size
/// takes the items' own contributions, and its max-content size is never below it (Edge 158: `flex: 0 1 10px` with
/// 30 of content and `min-width: 0` makes a max-content row 10 wide, 30 with `flex-grow: 1` or an automatic
/// minimum; `flex: 0 0 50px` within `max-width: 20px` 20; three wrapping items of 30, 30 and 50 so capped, 50;
/// two of 30, a min-content width of 30).
#[test]
fn an_item_that_does_not_grow_contributes_at_most_its_hypothetical_main_size() {
    let item = |basis: f64, grow: f64, shrink: f64, min_width: Length, max_width: Length| Style {
        basis: p(basis),
        grow,
        shrink,
        min_width,
        max_width,
        ..Style::default()
    };
    let cases: [(Length, FlexWrap, Vec<(Style, f64)>, f64); 7] = [
        (Length::MaxContent, FlexWrap::NoWrap, vec![(item(10.0, 0.0, 1.0, p(0.0), Length::Auto), 30.0)], 10.0),
        (Length::MaxContent, FlexWrap::NoWrap, vec![(item(10.0, 1.0, 1.0, p(0.0), Length::Auto), 30.0)], 30.0),
        (Length::MaxContent, FlexWrap::NoWrap, vec![(item(0.0, 0.0, 1.0, Length::Auto, Length::Auto), 30.0)], 30.0),
        (Length::MaxContent, FlexWrap::NoWrap, vec![(item(50.0, 0.0, 0.0, Length::Auto, p(20.0)), 0.0)], 20.0),
        (Length::MinContent, FlexWrap::NoWrap, vec![(item(10.0, 0.0, 1.0, p(0.0), Length::Auto), 30.0)], 10.0),
        (
            Length::MaxContent,
            FlexWrap::Wrap,
            [30.0, 30.0, 50.0].map(|content| (item(10.0, 0.0, 1.0, p(0.0), Length::Auto), content)).to_vec(),
            50.0,
        ),
        (
            Length::MinContent,
            FlexWrap::Wrap,
            [30.0, 30.0].map(|content| (item(10.0, 0.0, 1.0, p(0.0), Length::Auto), content)).to_vec(),
            30.0,
        ),
    ];
    for (index, (width, wrap, items, expected)) in cases.into_iter().enumerate() {
        let mut tree = FlexTree::new(Style {
            width,
            height: p(10.0),
            wrap,
            ..Style::default()
        });
        for (style, content) in items {
            let item = tree.add(NodeId::ROOT, style).unwrap();
            tree.add(item, leaf(content, 5.0, Style::default())).unwrap();
        }
        let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
        assert_eq!(bounds(&layout, NodeId::ROOT).width, expected, "case {index}");
    }
}

/// An item with a ratio that a single-line row's definite height stretches contributes the width its ratio gives that
/// height, and has it as its automatic minimum (Edge 158: `aspect-ratio: 2` in a max-content row 100 high is 200
/// wide, 180 with a top margin of 10, 200 with `flex-basis: 30px`; nothing when the row wraps or centers its items).
#[test]
fn a_stretched_item_s_ratio_gives_its_contribution_from_its_stretched_height() {
    let item = Style {
        aspect_ratio: Some(2.0),
        ..Style::default()
    };
    let cases = [
        (FlexWrap::NoWrap, Align::Stretch, item, 200.0),
        (
            FlexWrap::NoWrap,
            Align::Stretch,
            Style {
                margin: EdgeLengths {
                    top: p(10.0),
                    ..EdgeLengths::all(p(0.0))
                },
                ..item
            },
            180.0,
        ),
        (FlexWrap::NoWrap, Align::Stretch, Style { basis: p(30.0), ..item }, 200.0),
        (FlexWrap::Wrap, Align::Stretch, item, 0.0),
        (FlexWrap::NoWrap, Align::Center, item, 0.0),
    ];
    for (index, (wrap, align_items, item, expected)) in cases.into_iter().enumerate() {
        let root = Style {
            width: Length::MaxContent,
            height: p(100.0),
            wrap,
            align_items,
            ..Style::default()
        };
        let (layout, ids) = flex(root, &[item]);
        assert_eq!(bounds(&layout, NodeId::ROOT).width, expected, "case {index}");
        assert_eq!(bounds(&layout, ids[0]).width, expected, "case {index}");
    }
}

/// A column's item that is not stretched fits in the column's width less its own margins (Chromium, Taffy
/// `flex_column_align_start_shrink_to_fit_excludes_margin`: a wrapping row of ten 20-wide boxes with a left margin of
/// 20 in a 100-wide column is 80 wide, on three lines).
#[test]
fn a_column_item_not_stretched_fits_in_the_width_its_margins_leave() {
    let mut tree = FlexTree::new(Style {
        direction: FlexDirection::Column,
        width: p(100.0),
        height: Length::Auto,
        ..Style::default()
    });
    let item = tree
        .add(
            NodeId::ROOT,
            Style {
                wrap: FlexWrap::Wrap,
                align_self: Align::FlexStart,
                margin: EdgeLengths {
                    left: p(20.0),
                    ..EdgeLengths::all(p(0.0))
                },
                ..Style::default()
            },
        )
        .unwrap();
    for _ in 0..10 {
        tree.add(item, leaf(20.0, 10.0, Style { shrink: 0.0, ..Style::default() })).unwrap();
    }
    let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
    let bounds = bounds(&layout, item);
    assert_eq!((bounds.x, bounds.width, bounds.height), (20.0, 80.0, 30.0));
}

/// A column item's automatic minimum height measures its content with its own height indefinite for its children's
/// percentages (Chromium): a `height: 100%` child of an item `height: 200px; flex-basis: 100px` makes no minimum of
/// 200 (Taffy `blockflex_min_content_ignores_own_height_as_percentage_basis`: the column is 100 high), and an item
/// `height: 100%; flex: 0.9` around such a child in a 100 high column leaves its `flex: 0.1` sibling 10 (WPT
/// css-flexbox `flex-minimum-height-flex-items-012`).
#[test]
fn a_column_item_s_minimum_ignores_its_own_height_for_its_children_s_percentages() {
    let full = Style {
        display: Display::Block,
        height: Length::Percent(100.0),
        ..Style::default()
    };
    let mut tree = FlexTree::new(Style {
        direction: FlexDirection::Column,
        width: p(100.0),
        height: Length::Auto,
        ..Style::default()
    });
    let item = tree
        .add(
            NodeId::ROOT,
            Style {
                display: Display::Block,
                basis: p(100.0),
                height: p(200.0),
                ..Style::default()
            },
        )
        .unwrap();
    let child = tree.add(item, full).unwrap();
    let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
    assert_eq!(
        [NodeId::ROOT, item, child].map(|node| bounds(&layout, node).height),
        [100.0, 100.0, 100.0]
    );

    let mut tree = FlexTree::new(Style {
        direction: FlexDirection::Column,
        width: p(100.0),
        height: p(100.0),
        ..Style::default()
    });
    let small = tree
        .add(
            NodeId::ROOT,
            Style {
                height: p(10.0),
                grow: 0.1,
                basis: p(0.0),
                ..Style::default()
            },
        )
        .unwrap();
    let large = tree
        .add(
            NodeId::ROOT,
            Style {
                height: Length::Percent(100.0),
                grow: 0.9,
                basis: p(0.0),
                ..Style::default()
            },
        )
        .unwrap();
    tree.add(large, Style { display: Display::Flex, ..full }).unwrap();
    let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
    let heights = [small, large].map(|node| bounds(&layout, node).height);
    assert!((heights[0] - 10.0).abs() < 0.02 && (heights[1] - 90.0).abs() < 0.02, "{heights:?}");
}

/// A flex container whose height its ratio gives is at least as high as its content, within its maximum height: its
/// lines in a row, its items before they flex in a column (Edge 158, WPT css-sizing `aspect-ratio/flex-aspect-ratio-040`
/// to `-044`: a 100 wide `aspect-ratio: 2 / 1` container around a 100 high item is 100 high; with `max-height:
/// 100px` around 200, 100; around 30, the ratio's 50).
#[test]
fn a_flex_container_s_ratio_height_is_at_least_its_content_s() {
    let cases = [
        (FlexDirection::Row, Length::Auto, Style { height: p(100.0), ..Style::default() }, 100.0),
        (
            FlexDirection::Column,
            Length::Auto,
            Style { height: p(100.0), shrink: 0.0, ..Style::default() },
            100.0,
        ),
        (FlexDirection::Row, p(100.0), Style { grow: 1.0, height: p(200.0), ..Style::default() }, 100.0),
        (
            FlexDirection::Column,
            p(100.0),
            Style { basis: p(200.0), shrink: 0.0, ..Style::default() },
            100.0,
        ),
        (FlexDirection::Row, Length::Auto, Style { height: p(30.0), ..Style::default() }, 50.0),
    ];
    for (index, (direction, max_height, item, expected)) in cases.into_iter().enumerate() {
        let root = Style {
            direction,
            width: p(100.0),
            height: Length::Auto,
            max_height,
            aspect_ratio: Some(2.0),
            ..Style::default()
        };
        let (layout, _) = flex(root, &[Style { width: Length::Percent(100.0), ..item }]);
        assert_eq!(bounds(&layout, NodeId::ROOT).height, expected, "case {index}");
    }
}

/// Automatic margins share their room in 64ths as Chromium does: on a flex line's main axis each in the line's
/// order gets the next step of a `LayoutUnitDiffuser`, elsewhere (across a line, in a block) the room divided in its
/// layout unit, which truncates (Edge 158; WPT css-flexbox `auto-margins-003`, `align-self-015`,
/// `flexbox-margin-auto-horiz-001`): an item 136.984375 wide with `margin: auto` in 300 starts at 81.515625 in a
/// row, at 81.5 in a block or across a column; two 20 wide items in a 200 wide row, the first `margin-left: auto`,
/// the second `margin: auto`, start at 53.328125 and 126.671875, and in `row-reverse` at 180 and 53.328125.
#[test]
fn automatic_margins_share_their_room_in_64ths() {
    for (display, direction, expected) in [
        (Display::Flex, FlexDirection::Row, 81.515625),
        (Display::Flex, FlexDirection::Column, 81.5),
        (Display::Block, FlexDirection::Row, 81.5),
    ] {
        let root = Style {
            display,
            direction,
            width: p(300.0),
            height: p(50.0),
            ..Style::default()
        };
        let item = Style {
            width: p(136.984375),
            height: p(10.0),
            margin: EdgeLengths {
                left: Length::Auto,
                right: Length::Auto,
                ..EdgeLengths::all(p(0.0))
            },
            ..Style::default()
        };
        let (layout, ids) = flex(root, &[item]);
        assert_eq!(bounds(&layout, ids[0]).x, expected, "{display:?} {direction:?}");
    }
    for (direction, expected) in [(FlexDirection::Row, [53.328125, 126.671875]), (FlexDirection::RowReverse, [180.0, 53.328125])] {
        let root = Style {
            direction,
            width: p(200.0),
            height: p(20.0),
            ..Style::default()
        };
        let margin = |left: Length, right: Length| EdgeLengths {
            left,
            right,
            ..EdgeLengths::all(p(0.0))
        };
        let first = Style {
            width: p(20.0),
            height: p(10.0),
            margin: margin(Length::Auto, p(0.0)),
            ..Style::default()
        };
        let second = Style {
            margin: margin(Length::Auto, Length::Auto),
            ..first
        };
        let (layout, ids) = flex(root, &[first, second]);
        let xs: Vec<f64> = ids.iter().map(|&id| bounds(&layout, id).x).collect();
        assert_eq!(xs, expected.to_vec(), "{direction:?}");
    }
}

/// Stretched lines share the free cross space in 64ths as Chromium's `LayoutUnitDiffuser` does (Edge 158, WPT
/// css-flexbox `flex-lines/multi-line-wrap-with-column-reverse`): three column lines in 1000 are 333.328125,
/// 333.34375 and 333.328125 wide.
#[test]
fn stretched_lines_share_the_free_space_in_64ths() {
    let root = Style {
        direction: FlexDirection::Column,
        wrap: FlexWrap::Wrap,
        width: p(1000.0),
        height: p(100.0),
        ..Style::default()
    };
    let item = Style {
        width: Length::Auto,
        height: p(100.0),
        ..Style::default()
    };
    let (layout, ids) = flex(root, &[item, item, item]);
    let widths: Vec<f64> = ids.iter().map(|&id| bounds(&layout, id).width).collect();
    assert_eq!(widths, [333.328125, 333.34375, 333.328125]);
}

/// A replaced leaf of one natural size, as a compiler's measurer answers for an image or a canvas: an axis given
/// exactly as asked, the other through its ratio.
struct Picture(f64, f64);

impl ContentMeasurer for Picture {
    fn measure(&mut self, _node: NodeId, request: MeasureRequest) -> Size {
        let Picture(width, height) = *self;
        let exact = |axis: MeasureAxis| (axis.mode == MeasureMode::Exactly).then_some(axis.size);
        match (exact(request.width), exact(request.height)) {
            (Some(across), Some(down)) => Size { width: across, height: down },
            (Some(across), None) => Size { width: across, height: across * height / width },
            (None, Some(down)) => Size { width: down * width / height, height: down },
            (None, None) => Size { width, height },
        }
    }
}

/// A flex container around one replaced leaf (`Picture`); the leaf's bounds.
fn picture_in(root: Style, item: Style, natural: (f64, f64)) -> Rect {
    let mut tree = FlexTree::new(root);
    let picture = tree.add_measured(NodeId::ROOT, item).unwrap();
    tree.set_replaced(picture).unwrap();
    let mut measurer = Picture(natural.0, natural.1);
    let layout = compute_layout(&tree, Constraints::default(), Some(&mut measurer)).unwrap();
    bounds(&layout, picture)
}

/// The automatic minimum of a replaced item its container stretches is the size its ratio gives the stretched cross
/// size, not its natural size (Edge 158, WPT css-flexbox `flex-aspect-ratio-img-row-013`: a 200 x 200 image in a row
/// 0 wide and 100 high is 100 x 100, and with `min-height: 100px` in a row 50 high too;
/// `relayout-intrinsic-block-size`: so is a canvas in a wide row; `flex-minimum-width-flex-items-013`: a 300 x 150
/// image `width: 999px` in a row 50 high is 100 wide).
#[test]
fn a_stretched_replaced_item_has_its_ratio_s_size_as_its_content_minimum() {
    let square = Style {
        aspect_ratio: Some(1.0),
        ..Style::default()
    };
    for (width, height, item) in [
        (0.0, 100.0, square),
        (984.0, 100.0, square),
        (0.0, 50.0, Style { min_height: p(100.0), ..square }),
    ] {
        let laid = picture_in(container(width, height), item, (200.0, 200.0));
        assert_eq!((laid.width, laid.height), (100.0, 100.0), "{width} x {height}");
    }
    let wide = Style {
        width: p(999.0),
        aspect_ratio: Some(2.0),
        ..Style::default()
    };
    assert_eq!(picture_in(container(0.0, 50.0), wide, (300.0, 150.0)).width, 100.0);
}

/// In a column too, and for a `min-height` content keyword (Edge 158, WPT css-flexbox
/// `flex-minimum-height-flex-items-023`: a 300 x 150 image `height: 100px; min-height: min-content` in a column 100
/// wide and 0 high is 50 high, the stretched width through its ratio).
#[test]
fn a_stretched_replaced_item_s_keyword_minimum_is_its_ratio_s_size() {
    let root = Style {
        direction: FlexDirection::Column,
        ..container(100.0, 0.0)
    };
    let item = Style {
        height: p(100.0),
        min_height: Length::MinContent,
        aspect_ratio: Some(2.0),
        ..Style::default()
    };
    let laid = picture_in(root, item, (300.0, 150.0));
    assert_eq!((laid.width, laid.height), (100.0, 50.0));
}

/// `flex-basis: content` on a stretched replaced item is the width its ratio gives the stretched height (Edge 158,
/// WPT css-flexbox `flexbox-flex-basis-content-001a`: a 20 x 150 canvas stretched to 46 is 6.125 wide).
#[test]
fn a_content_flex_basis_of_a_stretched_replaced_item_is_its_ratio_s_width() {
    let item = Style {
        basis: Length::MaxContent,
        shrink: 0.0,
        min_width: p(0.0),
        aspect_ratio: Some(20.0 / 150.0),
        ..Style::default()
    };
    let laid = picture_in(container(200.0, 46.0), item, (20.0, 150.0));
    assert_eq!((laid.width, laid.height), (6.125, 46.0));
}

/// An item's automatic minimum is measured with the height its row stretches it to as its children's percentage
/// basis (Edge 158, WPT css-flexbox `flex-item-percentage-height-img-001`: an item `flex-basis: 0` around a 400 x 400
/// canvas `height: 100%`, in a row 200 high, is 200 wide; `percentage-max-height-002`: around a 200 x 200 image
/// `max-height: 100%`, in a row 100 high, 100 wide).
#[test]
fn an_item_s_content_minimum_reads_its_stretched_height() {
    for (basis, child, natural, expected) in [
        (p(0.0), Style { height: Length::Percent(100.0), ..Style::default() }, 400.0, 200.0),
        (Length::Auto, Style { max_height: Length::Percent(100.0), ..Style::default() }, 200.0, 100.0),
    ] {
        let mut tree = FlexTree::new(container(984.0, expected));
        let item = tree
            .add(NodeId::ROOT, Style { display: Display::Block, basis, ..Style::default() })
            .unwrap();
        let picture = tree
            .add_measured(item, Style { aspect_ratio: Some(1.0), ..child })
            .unwrap();
        tree.set_replaced(picture).unwrap();
        let mut measurer = Picture(natural, natural);
        let layout = compute_layout(&tree, Constraints::default(), Some(&mut measurer)).unwrap();
        assert_eq!(bounds(&layout, item).width, expected, "{natural}");
        assert_eq!(bounds(&layout, picture).height, expected, "{natural}");
    }
}

/// An absolute flex container whose insets give its height is as wide as its content at that height (Edge 158, WPT
/// css-flexbox `flex-abspos-inset-cross-size-001`: `top: 0; bottom: 0` in a 200 high block, around a 1 x 1 image, is
/// 200 x 200, as the image is).
#[test]
fn an_absolute_flex_container_s_inset_height_sizes_its_width() {
    let mut tree = FlexTree::new(block(container(300.0, 200.0)));
    let flex = tree
        .add(
            NodeId::ROOT,
            Style {
                position: Position::Absolute,
                inset: EdgeLengths {
                    top: p(0.0),
                    bottom: p(0.0),
                    ..EdgeLengths::AUTO
                },
                ..Style::default()
            },
        )
        .unwrap();
    let picture = tree
        .add_measured(flex, Style { aspect_ratio: Some(1.0), ..Style::default() })
        .unwrap();
    tree.set_replaced(picture).unwrap();
    let mut measurer = Picture(1.0, 1.0);
    let layout = compute_layout(&tree, Constraints::default(), Some(&mut measurer)).unwrap();
    for node in [flex, picture] {
        let laid = bounds(&layout, node);
        assert_eq!((laid.width, laid.height), (200.0, 200.0));
    }
}

/// A keyword minimum wins over a maximum on a flex item, in both axes (Edge 158, WPT css-flexbox
/// `flex-item-min-width-min-content-max-width`: `min-width: min-content; max-width: 50px` around a 100 wide child
/// is 100 wide; `flex-item-min-block-size-intrinsic-max-block-size`: `max-height: 10px` around 20 of content, with
/// `min-height: min-content`, `max-content` or `fit-content`, is 20 high in a column).
#[test]
fn a_flex_item_s_keyword_minimum_wins_over_its_maximum() {
    let mut tree = FlexTree::new(container(200.0, 100.0));
    let item = tree
        .add(
            NodeId::ROOT,
            block(Style {
                min_width: Length::MinContent,
                max_width: p(50.0),
                ..Style::default()
            }),
        )
        .unwrap();
    tree.add(item, block(Style { width: p(100.0), ..Style::default() })).unwrap();
    let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
    assert_eq!(bounds(&layout, item).width, 100.0);

    for min_height in [Length::MinContent, Length::MaxContent, Length::FitContent] {
        let mut tree = FlexTree::new(Style {
            direction: FlexDirection::Column,
            width: p(100.0),
            ..Style::default()
        });
        let item = tree
            .add(
                NodeId::ROOT,
                block(Style {
                    min_height,
                    max_height: p(10.0),
                    ..Style::default()
                }),
            )
            .unwrap();
        tree.add(item, block(Style { height: p(20.0), ..Style::default() })).unwrap();
        let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
        assert_eq!(bounds(&layout, item).height, 20.0, "{min_height:?}");
    }
}

/// `calc-size()` (CSS Values 5 §10.4, document ABI 52) sizes a box by what it makes of its keyword's size (Chromium 152,
/// WPT css-values `calc-size/*`): in a block 200 wide, a box around one of 60 by 30.
#[test]
fn a_calc_size_is_made_of_its_keyword_s_size() {
    let of = |basis, times: f32, px: f32| Length::CalcSize { basis, bound: SizeBound::None, times, px, percent: 0.0 };
    let laid = |style: Style| {
        let mut tree = FlexTree::new(block(Style { width: p(200.0), ..Style::default() }));
        let boxed = tree.add(NodeId::ROOT, block(style)).unwrap();
        tree.add(boxed, block(Style { width: p(60.0), height: p(30.0), ..Style::default() })).unwrap();
        let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
        (bounds(&layout, boxed).width, bounds(&layout, boxed).height)
    };
    let style = Style::default;
    assert_eq!(laid(Style { width: of(SizeBasis::Auto, 1.0, -50.0), ..style() }), (150.0, 30.0));
    assert_eq!(laid(Style { width: of(SizeBasis::FitContent, 2.0, 5.0), ..style() }), (125.0, 30.0));
    assert_eq!(laid(Style { height: of(SizeBasis::Auto, 0.5, 0.0), ..style() }), (200.0, 15.0));
    assert_eq!(laid(Style { height: of(SizeBasis::MaxContent, -1.0, 10.0), ..style() }), (200.0, 0.0));
    let at_most = Length::CalcSize { basis: SizeBasis::Auto, bound: SizeBound::Min, times: 1.0, px: 0.0, percent: 20.0 };
    assert_eq!(laid(Style { height: at_most, ..style() }), (200.0, 20.0));
    // A limit: `auto` is 0 without a ratio, the content's size with one.
    assert_eq!(laid(Style { width: p(10.0), min_width: of(SizeBasis::MinContent, 1.0, 1.0), ..style() }), (61.0, 30.0));
    assert_eq!(laid(Style { height: p(10.0), min_height: of(SizeBasis::Auto, 1.0, 12.0), ..style() }), (200.0, 12.0));
    assert_eq!(laid(Style { min_height: of(SizeBasis::MaxContent, 1.0, 12.0), ..style() }), (200.0, 42.0));
    assert_eq!(laid(Style { max_height: of(SizeBasis::MaxContent, 0.5, 0.0), ..style() }), (200.0, 15.0));
    let ratio = Style { aspect_ratio: Some(4.0), width: p(40.0), ..style() };
    assert_eq!(laid(Style { min_height: of(SizeBasis::Auto, 1.0, -5.0), ..ratio }), (40.0, 25.0));
    assert_eq!(laid(Style { height: of(SizeBasis::Auto, 1.0, 50.0), min_height: p(0.0), ..ratio }), (40.0, 60.0));
    // `size` is the content box's, or the border box's.
    let padded = Style { padding: EdgeLengths { top: p(10.0), ..EdgeLengths::ZERO }, height: of(SizeBasis::Auto, 2.0, 0.0), ..style() };
    assert_eq!(laid(padded), (200.0, 70.0));
    assert_eq!(laid(Style { box_sizing: BoxSizing::BorderBox, ..padded }), (200.0, 80.0));

    // A flex item's automatic minimum, and the size its line stretches it to.
    let mut tree = FlexTree::new(container(0.0, 100.0));
    let item = tree.add(NodeId::ROOT, block(Style { min_width: of(SizeBasis::Auto, 1.0, 20.0), ..style() })).unwrap();
    tree.add(item, block(Style { width: p(80.0), ..style() })).unwrap();
    let stretched = tree.add(NodeId::ROOT, block(Style { height: of(SizeBasis::Auto, 0.5, 0.0), ..style() })).unwrap();
    let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
    assert_eq!((bounds(&layout, item).width, bounds(&layout, stretched).height), (100.0, 50.0));
}

/// A table: `style` around one cell that holds a block `width` x `height`; the table's id.
fn table_item(tree: &mut FlexTree, style: Style, (width, height): (Length, Length)) -> NodeId {
    let table = tree
        .add(NodeId::ROOT, Style { display: Display::Table, ..style })
        .unwrap();
    let cell = tree
        .add(table, Style { display: Display::TableCell, ..Style::default() })
        .unwrap();
    tree.add(cell, block(Style { width, height, ..Style::default() })).unwrap();
    table
}

/// A table of the fixed layout whose width is given takes no width from what its cells hold, only from the widths given
/// to its columns; with a percentage in it, its max-content is as wide as a table may be (WPT css-flexbox
/// `fixed-table-layout-with-percentage-width-in-flex-item`, `intrinsic-size/row-compat-001`; Chromium 152).
#[test]
fn a_fixed_table_of_a_given_width_does_not_grow_with_its_cells() {
    let fixed = || TableStyle { fixed: true, ..TableStyle::default() };
    for (width, cell, min, max) in [
        (p(20.0), Length::Auto, 20.0, 20.0),
        (Length::Percent(100.0), Length::Auto, 0.0, 400.0),
        (Length::Percent(100.0), p(50.0), 50.0, 400.0),
        (Length::MaxContent, Length::Auto, 30.0, 30.0),
    ] {
        for (outer, expected) in [(Length::MinContent, min), (Length::MaxContent, max)] {
            let mut tree = FlexTree::new(block(Style { width: p(400.0), ..Style::default() }));
            let outer = tree.add(NodeId::ROOT, block(Style { width: outer, max_width: p(400.0), ..Style::default() })).unwrap();
            let table = tree.add(outer, Style { display: Display::Table, width, table: fixed(), ..Style::default() }).unwrap();
            let cell = tree.add(table, Style { display: Display::TableCell, width: cell, ..Style::default() }).unwrap();
            tree.add(cell, block(Style { width: p(30.0), height: p(10.0), ..Style::default() })).unwrap();
            let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
            assert_eq!(bounds(&layout, outer).width, expected, "{width:?} {cell:?}");
        }
    }
}

/// An absolute box straight in a row group is laid out, in the group when it is positioned, else in the box around the
/// table (WPT css-contain `contain-layout-009`: 20 above the group), and without insets at the group's start.
#[test]
fn an_absolute_box_in_a_row_group_is_laid_out() {
    for (position, inset, at) in [
        (Position::Static, p(5.0), (5.0, -15.0)),
        (Position::Relative, p(5.0), (5.0, 5.0)),
        (Position::Static, Length::Auto, (0.0, 0.0)),
    ] {
        let mut tree = FlexTree::new(block(Style { width: p(100.0), ..Style::default() }));
        let table = table_item(&mut tree, Style { width: p(100.0), ..Style::default() }, (Length::Auto, p(20.0)));
        let group = tree.add(table, Style { display: Display::TableRowGroup, position, ..Style::default() }).unwrap();
        let boxed = Style {
            position: Position::Absolute,
            width: p(30.0),
            height: p(10.0),
            inset: EdgeLengths { left: inset, top: inset, right: Length::Auto, bottom: Length::Auto },
            ..Style::default()
        };
        let absolute = tree.add(group, block(boxed)).unwrap();
        let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
        let rect = bounds(&layout, absolute);
        assert_eq!((rect.x, rect.y, rect.width, rect.height), (at.0, at.1, 30.0, 10.0), "{position:?} {inset:?}");
    }
}

/// A table item never shrinks below its min-content size, whatever its minimum (Edge 158, WPT css-flexbox
/// `table-as-item-fixed-min-width-3`: in a row of 100, a table `min-width: 50px` around 100 of content stays 100
/// wide and the item `flex-basis: 100px; min-width: 0` after it is 0 wide;
/// `table-as-item-min-content-height-1.tentative` and `-2`: in a column 0 high, a table `min-height: 0` or
/// `height: 0` around 50 of content stays 50 high, the item after it at 50).
#[test]
fn a_table_item_keeps_its_min_content_size() {
    let mut tree = FlexTree::new(Style { width: p(100.0), ..Style::default() });
    let table = table_item(
        &mut tree,
        Style { min_width: p(50.0), ..Style::default() },
        (p(100.0), p(100.0)),
    );
    let next = tree
        .add(
            NodeId::ROOT,
            Style { height: p(100.0), basis: p(100.0), min_width: p(0.0), ..Style::default() },
        )
        .unwrap();
    let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
    assert_eq!(bounds(&layout, table).width, 100.0);
    assert_eq!((bounds(&layout, next).x, bounds(&layout, next).width), (100.0, 0.0));

    for own in [
        Style { min_height: p(0.0), ..Style::default() },
        Style { height: p(0.0), ..Style::default() },
    ] {
        let mut tree = FlexTree::new(Style {
            direction: FlexDirection::Column,
            ..container(100.0, 0.0)
        });
        let table = table_item(&mut tree, Style { width: p(100.0), ..own }, (Length::Auto, p(50.0)));
        let next = tree
            .add(NodeId::ROOT, Style { basis: p(50.0), grow: 0.0, shrink: 0.0, ..Style::default() })
            .unwrap();
        let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
        assert_eq!(bounds(&layout, table).height, 50.0);
        assert_eq!(bounds(&layout, next).y, 50.0);
    }
}

/// A table's definite flex base size in a column is its grid box's, its captions on top of it (Edge 158, WPT
/// css-flexbox `table-as-item-stretch-cross-size-3`: `height: 90px` with a 10 high caption is 100 high;
/// `table-as-item-inflexible-in-column-2`: `flex: 0 0 50px` with a 30 high caption is 80 high, plus its borders).
#[test]
fn a_table_item_s_definite_base_size_in_a_column_adds_its_captions() {
    for (own, caption, expected) in [
        (Style { height: p(90.0), ..Style::default() }, 10.0, 100.0),
        (Style { basis: p(50.0), grow: 0.0, shrink: 0.0, ..Style::default() }, 30.0, 80.0),
    ] {
        let mut tree = FlexTree::new(Style {
            direction: FlexDirection::Column,
            width: p(100.0),
            ..Style::default()
        });
        let table = tree
            .add(NodeId::ROOT, Style { display: Display::Table, ..own })
            .unwrap();
        tree.add(
            table,
            Style { display: Display::TableCaption, height: p(caption), ..Style::default() },
        )
        .unwrap();
        tree.add(table, Style { display: Display::TableCell, ..Style::default() }).unwrap();
        let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
        assert_eq!(bounds(&layout, table).height, expected, "{caption}");
    }
}

/// The content-based minimum of a column item that is not stretched is its fit-content layout's height (Edge 158,
/// WPT css-flexbox `fit-content-item-001`: `align-self: start` around a block 100 x 50 and one with
/// `padding-bottom: 50%`, in a column 984 wide, is 100 x 100).
#[test]
fn an_unstretched_column_item_s_content_minimum_is_its_fit_content_height() {
    let mut tree = FlexTree::new(Style {
        direction: FlexDirection::Column,
        width: p(984.0),
        ..Style::default()
    });
    let item = tree
        .add(NodeId::ROOT, block(Style { align_self: Align::FlexStart, ..Style::default() }))
        .unwrap();
    tree.add(item, block(Style { width: p(100.0), height: p(50.0), ..Style::default() })).unwrap();
    tree.add(
        item,
        block(Style {
            padding: EdgeLengths { bottom: Length::Percent(50.0), ..EdgeLengths::ZERO },
            ..Style::default()
        }),
    )
    .unwrap();
    let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
    let laid = bounds(&layout, item);
    assert_eq!((laid.width, laid.height), (100.0, 100.0));
}

/// The content-based minimum of a wrapping column is its items' heights together: with an indefinite height it is one
/// line (Edge 158, WPT css-flexbox `flex-minimum-height-flex-items-029`: `flex: 1 0 0px; height: 500px` around two
/// items 50 high, in a column of automatic height, is 100 high).
#[test]
fn a_wrapping_column_item_s_content_minimum_is_one_line() {
    let mut tree = FlexTree::new(Style {
        direction: FlexDirection::Column,
        width: p(984.0),
        ..Style::default()
    });
    let item = tree
        .add(
            NodeId::ROOT,
            Style {
                direction: FlexDirection::Column,
                wrap: FlexWrap::Wrap,
                grow: 1.0,
                shrink: 0.0,
                basis: p(0.0),
                height: p(500.0),
                ..Style::default()
            },
        )
        .unwrap();
    for _ in 0..2 {
        tree.add(item, Style { height: p(50.0), ..Style::default() }).unwrap();
    }
    let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
    assert_eq!(bounds(&layout, item).height, 100.0);
}

/// A column item's base size from its ratio is not raised to its content's height (Edge 158, WPT css-flexbox
/// `intrinsic-size/col-wrap-019`: `width: 10%` of 100, `aspect-ratio: 1 / 5`, `min-height: 0; flex: 0 0 auto`
/// around 400 of content is 10 x 50).
#[test]
fn a_column_item_s_ratio_base_size_has_no_content_minimum() {
    let mut tree = FlexTree::new(Style {
        direction: FlexDirection::Column,
        ..container(100.0, 100.0)
    });
    let item = tree
        .add(
            NodeId::ROOT,
            block(Style {
                width: Length::Percent(10.0),
                aspect_ratio: Some(0.2),
                min_height: p(0.0),
                grow: 0.0,
                shrink: 0.0,
                ..Style::default()
            }),
        )
        .unwrap();
    tree.add(item, block(Style { height: p(400.0), ..Style::default() })).unwrap();
    let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
    let laid = bounds(&layout, item);
    assert_eq!((laid.width, laid.height), (10.0, 50.0));
}

/// A percentage gap along a row its content sizes counts 0 in that size and is then resolved against it (Edge 158,
/// WPT css-flexbox `flexbox-column-row-gap-004`: a wrapping row around two items of 50 with `column-gap: 10%` is 100
/// long, and its second item is on a second line).
#[test]
fn a_percentage_gap_of_a_content_sized_row_resolves_against_its_size() {
    let mut tree = FlexTree::new(Style {
        direction: FlexDirection::Column,
        width: p(500.0),
        ..Style::default()
    });
    let row = tree
        .add(
            NodeId::ROOT,
            Style {
                wrap: FlexWrap::Wrap,
                align_self: Align::FlexStart,
                column_gap: Length::Percent(10.0),
                ..Style::default()
            },
        )
        .unwrap();
    let items: Vec<NodeId> = (0..2)
        .map(|_| tree.add(row, leaf(50.0, 50.0, Style::default())).unwrap())
        .collect();
    let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
    let laid = bounds(&layout, row);
    assert_eq!((laid.width, laid.height), (100.0, 100.0));
    let second = bounds(&layout, items[1]);
    assert_eq!((second.x, second.y), (0.0, 50.0));
}

/// A flex item's `stretch` cross size fills its line, not its container (Chromium
/// `FlexLayoutAlgorithm::BuildSpaceForLayout`; Edge 158, WPT css-sizing `stretch/flex-line-005`: in a row of automatic
/// height, a `height: stretch` item beside a 156 high one is 156 high; `stretch/flex-line-003`: in a 100 wide wrapping
/// column, a `width: stretch` item on the line of a 156 wide one is 156 wide, and alone on its line 100 wide).
#[test]
fn a_stretch_cross_size_fills_the_flex_line() {
    let root = Style {
        width: p(100.0),
        align_items: Align::FlexStart,
        ..Style::default()
    };
    let stretched = Style {
        width: p(40.0),
        height: Length::Stretch,
        margin: vertical(2.0, 3.0),
        ..Style::default()
    };
    let (layout, ids) = flex(root, &[stretched, leaf(20.0, 150.0, Style::default())]);
    assert_eq!(bounds(&layout, ids[0]).height, 145.0);

    let root = Style {
        direction: FlexDirection::Column,
        wrap: FlexWrap::Wrap,
        align_content: AlignContent::FlexStart,
        align_items: Align::FlexStart,
        ..container(100.0, 100.0)
    };
    let stretched = Style {
        width: Length::Stretch,
        height: p(75.0),
        ..Style::default()
    };
    let (layout, ids) = flex(root, &[stretched, leaf(156.0, 6.0, Style::default()), stretched]);
    let widths: Vec<f64> = ids.iter().map(|&id| bounds(&layout, id).width).collect();
    assert_eq!(widths, [156.0, 156.0, 100.0]);
}

/// A flex item's `stretch` minimum and maximum cross sizes are its line's room too (Edge 158, WPT css-sizing
/// `stretch/stretch-max-inline-size-001` and `-min-`: in a 50 wide wrapping column whose line a 60 wide item widens,
/// an item with 5 of margins and `max-inline-size: stretch`, or `min-inline-size: stretch`, is 55 wide).
#[test]
fn stretch_cross_limits_fill_the_flex_line() {
    let root = Style {
        direction: FlexDirection::Column,
        wrap: FlexWrap::Wrap,
        align_items: Align::FlexStart,
        ..container(50.0, 40.0)
    };
    let margin = EdgeLengths {
        left: p(2.0),
        right: p(3.0),
        ..EdgeLengths::ZERO
    };
    let capped = Style {
        max_width: Length::Stretch,
        margin,
        ..leaf(500.0, 20.0, Style::default())
    };
    let raised = Style {
        min_width: Length::Stretch,
        margin,
        ..leaf(1.0, 20.0, Style::default())
    };
    for item in [capped, raised] {
        let (layout, ids) = flex(root, &[item, leaf(60.0, 1.0, Style::default())]);
        assert_eq!(bounds(&layout, ids[0]).width, 55.0);
    }
}

/// A `stretch` maximum or minimum height ignores, as a `stretch` height does, the margin that collapses through an
/// edge of its parent with no border or padding (Chromium `BlockLayoutAlgorithm::CreateConstraintSpaceForChild`; Edge
/// 158, WPT css-sizing `stretch/block-height-010`: `height: 500px; max-height: stretch; margin-bottom: 50px` in a 100
/// high block is 100 high).
#[test]
fn stretch_height_limits_ignore_the_margins_that_collapse_through() {
    let mut tree = block_root();
    let parent = tree.add(NodeId::ROOT, block(leaf(100.0, 100.0, Style::default()))).unwrap();
    let capped = tree
        .add(
            parent,
            block(Style {
                height: p(500.0),
                max_height: Length::Stretch,
                margin: vertical(0.0, 50.0),
                ..Style::default()
            }),
        )
        .unwrap();
    let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
    assert_eq!(bounds(&layout, capped).height, 100.0);

    // An empty block with a `stretch` minimum is not collapsed through: its bottom margin stays below it
    // (`stretch/block-height-009`: the 100 high parent stays where it is, its child 100 high).
    let mut tree = block_root();
    tree.add(NodeId::ROOT, block(leaf(10.0, 10.0, Style::default()))).unwrap();
    let parent = tree.add(NodeId::ROOT, block(leaf(100.0, 100.0, Style::default()))).unwrap();
    let raised = tree
        .add(
            parent,
            block(Style {
                min_height: Length::Stretch,
                margin: vertical(0.0, 50.0),
                ..Style::default()
            }),
        )
        .unwrap();
    let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
    assert_eq!(bounds(&layout, parent).y, 10.0);
    assert_eq!(bounds(&layout, raised).height, 100.0);
}
/// An absolute box's `stretch` minimum and maximum, in an axis whose two insets are automatic, fill its containing
/// block from its static position (Chromium `absolute_utils.cc`, `ComputeInsetModifiedContainingBlock`; Edge 158, WPT
/// css-sizing `stretch/stretch-max-block-size-001`: `block-size: 55px; max-block-size: stretch`, 5 below the top of a
/// 60 high padding box with 5 of margins, is 50 high; `stretch-min-block-size-001`: so is `min-block-size: stretch`).
#[test]
fn an_absolute_box_s_stretch_limits_start_at_its_static_position() {
    for (height, min_height, max_height) in [
        (p(55.0), Length::Auto, Length::Stretch),
        (p(1.0), Length::Stretch, Length::Auto),
    ] {
        let mut tree = FlexTree::new(Style {
            display: Display::Block,
            position: Position::Relative,
            ..container(60.0, 60.0)
        });
        tree.add(NodeId::ROOT, block(leaf(10.0, 5.0, Style::default()))).unwrap();
        let absolute = tree
            .add(
                NodeId::ROOT,
                Style {
                    position: Position::Absolute,
                    width: p(10.0),
                    height,
                    min_height,
                    max_height,
                    margin: vertical(2.0, 3.0),
                    ..Style::default()
                },
            )
            .unwrap();
        let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
        assert_eq!(bounds(&layout, absolute).y, 7.0);
        assert_eq!(bounds(&layout, absolute).height, 50.0);
    }
}

/// An absolute box with both side insets automatic fits its content in the room from its static position to the edge
/// its text grows to (CSS Position 3 §4.1; Chromium 152, probed: ten 10 wide words in a 100 wide relative block, 50
/// from the side their line starts on, wrap at 50), twice the way to the nearer edge where it is centered there. A
/// negative room between two insets is none before the margins, which may give some back.
#[test]
fn an_absolute_box_fits_the_room_from_its_static_position() {
    use crate::flex::{Direction, JustifyAlign};
    let start = |value| Style { justify_self: JustifyAlign { value, safe: false }, ..Style::default() };
    let sides = |left: f64, right: f64| EdgeLengths { left: p(left), right: p(right), ..EdgeLengths::ZERO };
    let auto = EdgeLengths { top: Length::Auto, right: Length::Auto, bottom: Length::Auto, left: Length::Auto };
    for (direction, style, padding, expected) in [
        (Direction::Ltr, Style::default(), 50.0, (50.0, 50.0)),
        (Direction::Rtl, Style::default(), 50.0, (0.0, 50.0)),
        (Direction::Ltr, Style { width: Length::FitContent, ..Style::default() }, 50.0, (50.0, 50.0)),
        (Direction::Ltr, start(Justify::End), 50.0, (0.0, 100.0)),
        (Direction::Ltr, start(Justify::Center), 50.0, (50.0, 50.0)),
        (Direction::Ltr, Style::default(), 130.0, (130.0, 10.0)),
        (Direction::Ltr, Style { inset: EdgeLengths { left: p(98.0), right: p(98.0), ..auto }, margin: sides(-10.0, -10.0), ..Style::default() }, 0.0, (88.0, 20.0)),
    ] {
        let mut tree = FlexTree::new(Style {
            display: Display::Block,
            position: Position::Relative,
            text_direction: direction,
            ..container(100.0, 60.0)
        });
        let edge = if direction == Direction::Rtl { sides(0.0, padding) } else { sides(padding, 0.0) };
        let inner = tree
            .add(NodeId::ROOT, block(Style { padding: edge, text_direction: direction, ..Style::default() }))
            .unwrap();
        let absolute = tree
            .add(inner, Style { display: Display::Flex, position: Position::Absolute, wrap: FlexWrap::Wrap, text_direction: direction, ..style })
            .unwrap();
        for _ in 0..10 {
            tree.add(absolute, leaf(10.0, 10.0, Style { shrink: 0.0, ..Style::default() })).unwrap();
        }
        let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
        let placed = bounds(&layout, absolute);
        assert_eq!((placed.x, placed.width), expected, "{direction:?} {style:?} {padding}");
    }
}

/// In a parent of another direction than its containing block's, that room is on the side the parent's own direction
/// gives (Chromium 152, WPT css-align `abspos/justify-self-static-position-auto-width`): from a right-to-left parent's
/// right edge, 60 into a 100 wide block, a box is at most 60 wide.
#[test]
fn an_absolute_box_fits_the_room_on_its_parent_s_side() {
    for (value, expected) in [(Justify::Start, (0.0, 60.0)), (Justify::Center, (0.0, 100.0)), (Justify::End, (40.0, 60.0)), (Justify::Auto, (0.0, 60.0))] {
        let mut tree = FlexTree::new(Style { display: Display::Block, position: Position::Relative, ..container(100.0, 60.0) });
        let inner = tree
            .add(
                NodeId::ROOT,
                block(Style {
                    position: Position::Static,
                    width: p(20.0),
                    margin: EdgeLengths { left: p(40.0), ..EdgeLengths::ZERO },
                    text_direction: Direction::Rtl,
                    ..Style::default()
                }),
            )
            .unwrap();
        let absolute = tree
            .add(
                inner,
                Style {
                    display: Display::Flex,
                    position: Position::Absolute,
                    wrap: FlexWrap::Wrap,
                    text_direction: Direction::Rtl,
                    justify_self: JustifyAlign { value, safe: false },
                    ..Style::default()
                },
            )
            .unwrap();
        for _ in 0..10 {
            tree.add(absolute, leaf(10.0, 10.0, Style { shrink: 0.0, ..Style::default() })).unwrap();
        }
        let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
        let (own, placed) = (bounds(&layout, inner).x, bounds(&layout, absolute));
        assert_eq!((own + placed.x, placed.width), expected, "{value:?}");
    }
}

/// Between two pairs of insets, a written `stretch` goes before a ratio: the other axis is the ratio's, none when both
/// are written (Chromium 152, WPT css-align `abspos/stretch-intrinsic-size-htb-htb`).
#[test]
fn a_written_stretch_goes_before_an_absolute_box_s_ratio() {
    use Justify::{Auto, Start, Stretch};
    for (inline, block_axis, expected) in [
        (Auto, Align::Auto, (40.0, 40.0)),
        (Stretch, Align::Auto, (40.0, 40.0)),
        (Auto, Align::Stretch, (50.0, 50.0)),
        (Stretch, Align::Stretch, (40.0, 50.0)),
        (Start, Align::Stretch, (50.0, 50.0)),
        (Stretch, Align::FlexStart, (40.0, 40.0)),
    ] {
        let mut tree = FlexTree::new(Style { display: Display::Block, position: Position::Relative, ..container(60.0, 60.0) });
        let absolute = tree
            .add(
                NodeId::ROOT,
                block(Style {
                    position: Position::Absolute,
                    inset: EdgeLengths { left: p(10.0), right: p(10.0), top: p(5.0), bottom: p(5.0) },
                    aspect_ratio: Some(1.0),
                    justify_self: JustifyAlign { value: inline, safe: false },
                    align_self: block_axis,
                    ..Style::default()
                }),
            )
            .unwrap();
        let placed = bounds(&compute_layout(&tree, Constraints::default(), None).unwrap(), absolute);
        assert_eq!((placed.width, placed.height), expected, "{inline:?} {block_axis:?}");
    }
}

/// The content of a cell centered in its row moves with its static positions; an absolute box that a block inset places
/// in the cell stays there, below a box in the flow too (Chromium 152, WPT css-position
/// `position-absolute-dynamic-static-position-table-cell`).
#[test]
fn an_absolute_box_with_a_block_inset_does_not_move_with_its_cell_s_content() {
    let mut tree = FlexTree::new(Style { display: Display::Block, ..container(200.0, 200.0) });
    let table = tree.add(NodeId::ROOT, Style { display: Display::Table, ..Style::default() }).unwrap();
    let cell = tree
        .add(
            table,
            Style {
                display: Display::TableCell,
                position: Position::Relative,
                vertical_align: VerticalAlign::Middle,
                height: p(50.0),
                ..Style::default()
            },
        )
        .unwrap();
    let absolute = |top: Length, bottom: Length| Style {
        display: Display::Block,
        position: Position::Absolute,
        width: p(10.0),
        height: p(10.0),
        inset: EdgeLengths { top, bottom, left: Length::Auto, right: Length::Auto },
        ..Style::default()
    };
    let top = tree.add(cell, absolute(p(0.0), Length::Auto)).unwrap();
    let still = tree.add(cell, absolute(Length::Auto, Length::Auto)).unwrap();
    let content = tree.add(cell, block(leaf(10.0, 10.0, Style { position: Position::Static, ..Style::default() }))).unwrap();
    let below = tree.add(content, absolute(Length::Auto, p(0.0))).unwrap();
    let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
    let y = |node| bounds(&layout, node).y;
    assert_eq!((y(top), y(still), y(content), y(below)), (0.0, 20.0, 20.0, 20.0), "the last one from its parent, 20 down");
}

/// Insets that give an absolute box its height give what it holds a definite one: a box half as high with a ratio makes it
/// as wide as that (Chromium 152, probed; WPT css-align `abspos/stretch-intrinsic-size-htb-htb`). A box whose lines run the
/// other way shrinks to fit along them, in the room its insets leave, and is as wide as its content makes it
/// (`stretch-intrinsic-size-htb-vrl`).
#[test]
fn an_absolute_box_s_width_follows_the_height_its_insets_give() {
    let inset = EdgeLengths { top: p(5.0), bottom: p(5.0), left: p(10.0), right: Length::Auto };
    let absolute = |extra: Style| block(Style { position: Position::Absolute, inset, ..extra });
    let still = |extra: Style| block(Style { position: Position::Static, ..extra });
    let mut tree = FlexTree::new(Style { display: Display::Block, position: Position::Relative, ..container(60.0, 60.0) });
    let outer = tree.add(NodeId::ROOT, absolute(Style::default())).unwrap();
    tree.add(outer, still(Style { height: Length::Percent(50.0), aspect_ratio: Some(2.0), ..Style::default() })).unwrap();
    let mode = crate::flex::WritingMode::VerticalRl;
    let across = tree
        .add(NodeId::ROOT, absolute(Style { writing_mode: mode, align_self: Align::FlexStart, ..Style::default() }))
        .unwrap();
    tree.add(across, still(leaf(20.0, 15.0, Style { writing_mode: mode, ..Style::default() }))).unwrap();
    let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
    let placed = |node| { let b = bounds(&layout, node); (b.x, b.y, b.width, b.height) };
    assert_eq!((placed(outer), placed(across)), ((10.0, 5.0, 50.0, 50.0), (10.0, 5.0, 20.0, 15.0)));
}

/// The height of a cell of an old page counts its padding and borders, whatever its `box-sizing` (Quirks Mode §3.8;
/// Chromium 152, probed).
#[test]
fn a_cell_of_an_old_page_counts_its_padding_in_its_height() {
    for (margin_trim, expected) in [(0, 56.0), (margin_trim::WHOLE_HEIGHT, 40.0)] {
        let mut tree = FlexTree::new(Style { display: Display::Block, ..container(200.0, 200.0) });
        let table = tree.add(NodeId::ROOT, Style { display: Display::Table, ..Style::default() }).unwrap();
        let cell = Style {
            display: Display::TableCell,
            height: p(40.0),
            padding: vertical(5.0, 5.0),
            border: Edges { top: 3.0, bottom: 3.0, ..Edges::default() },
            margin_trim,
            ..Style::default()
        };
        let cell = tree.add(table, cell).unwrap();
        tree.add(cell, block(leaf(10.0, 10.0, Style { position: Position::Static, ..Style::default() }))).unwrap();
        let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
        assert_eq!(bounds(&layout, cell).height, expected);
    }
}

/// A `stretch` height in a definite one is definite: a ratio gives the width from it (CSS Sizing 4 §5.1; Edge 158,
/// WPT css-sizing `stretch/aspect-ratio-1`: `height: stretch; aspect-ratio: 2 / 1` in a 100 high block is 200 wide,
/// not the 984 of its line), and its intrinsic widths are that width (`stretch/aspect-ratio-2`: with `width: 1px;
/// min-width: fit-content`, a 30 x 60 canvas with `height: stretch` in a 20 high block is 10 wide).
#[test]
fn a_stretch_height_goes_through_the_ratio() {
    for (width, min_width) in [(Length::Auto, Length::Auto), (p(1.0), Length::FitContent)] {
        let mut tree = FlexTree::new(Style {
            display: Display::Block,
            ..container(500.0, 100.0)
        });
        let child = tree
            .add(
                NodeId::ROOT,
                block(Style {
                    width,
                    min_width,
                    height: Length::Stretch,
                    aspect_ratio: Some(2.0),
                    ..Style::default()
                }),
            )
            .unwrap();
        let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
        let laid = bounds(&layout, child);
        assert_eq!((laid.width, laid.height), (200.0, 100.0));
    }
}

/// A flex item's `stretch` cross size in a definite container is definite for its automatic minimum: its ratio makes
/// a main size of it (Chromium `FlexLayoutAlgorithm::ConstructAndAppendFlexItems`; Edge 158, WPT css-sizing
/// `stretch/flexbox-auto-minimum-001`: a 100 x 100 canvas with `width: stretch; align-self: start; flex-basis: 0` in
/// a 200 x 200 column is 200 x 200; `-002`: the same in a row with `height: stretch`).
#[test]
fn a_stretch_cross_size_gives_the_automatic_minimum_through_the_ratio() {
    for direction in [FlexDirection::Column, FlexDirection::Row] {
        let column = direction == FlexDirection::Column;
        let root = Style {
            direction,
            ..container(200.0, 200.0)
        };
        let item = Style {
            width: if column { Length::Stretch } else { Length::Auto },
            height: if column { Length::Auto } else { Length::Stretch },
            align_self: Align::FlexStart,
            basis: p(0.0),
            aspect_ratio: Some(1.0),
            ..Style::default()
        };
        let (layout, ids) = flex(root, &[item]);
        let laid = bounds(&layout, ids[0]);
        assert_eq!((laid.width, laid.height), (200.0, 200.0), "{direction:?}");
    }
}

/// Beside a float, the `stretch` width, minimum and maximum of a box that avoids floats fill the room the float
/// leaves (Chromium `BlockLayoutAlgorithm::LayoutNewFormattingContext`; Edge 158, WPT css-sizing
/// `stretch/bfc-next-to-float-2`: beside a 100 x 75 float in 200, `width: 0; min-width: stretch` and `width: 1000px;
/// max-width: stretch` flow roots are 100 wide, beside the float).
#[test]
fn stretch_width_limits_fill_the_room_beside_a_float() {
    let mut tree = FlexTree::new(Style {
        display: Display::Block,
        width: p(200.0),
        ..Style::default()
    });
    tree.add(
        NodeId::ROOT,
        block(Style {
            float: Float::Left,
            ..leaf(100.0, 75.0, Style::default())
        }),
    )
    .unwrap();
    let mut flow_root = |width: f64, min_width: Length, max_width: Length| {
        tree.add(
            NodeId::ROOT,
            Style {
                display: Display::FlowRoot,
                min_width,
                max_width,
                ..leaf(width, 25.0, Style::default())
            },
        )
        .unwrap()
    };
    let raised = flow_root(0.0, Length::Stretch, Length::Auto);
    let capped = flow_root(1000.0, Length::Auto, Length::Stretch);
    let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
    for (node, y) in [(raised, 0.0), (capped, 25.0)] {
        let laid = bounds(&layout, node);
        assert_eq!((laid.x, laid.y, laid.width), (100.0, y, 100.0));
    }
}

/// A column's item is as high as its blocks laid out, their margins meeting, and no higher by its automatic minimum
/// (Chromium 143: a list of two 20 high items `margin: 12px 0` is 76 high, not 88; Google's cookie dialog had its buttons
/// 106 px too low, out of the window).
#[test]
fn a_columns_item_is_as_high_as_its_margins_leave_it() {
    let mut tree = FlexTree::new(Style { display: Display::Flex, direction: FlexDirection::Column, width: p(300.0), ..Style::default() });
    let item = tree.add(NodeId::ROOT, block(Style::default())).unwrap();
    let list = tree.add(item, block(Style::default())).unwrap();
    let margins = EdgeLengths { top: p(12.0), bottom: p(12.0), ..EdgeLengths::all(Length::ZERO) };
    for _ in 0..2 {
        tree.add(list, block(Style { margin: margins, ..leaf(100.0, 20.0, Style::default()) })).unwrap();
    }
    let after = tree.add(NodeId::ROOT, block(leaf(300.0, 4.0, Style::default()))).unwrap();
    let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
    assert_eq!((bounds(&layout, item).height, bounds(&layout, after).y), (76.0, 76.0));
}

/// A block between two floats has the next one counted from nothing in the width its container shrinks to: 200 around a
/// 120 float, a 50 block and a 200 float, 320 without the block (Chromium 143, `BlockLayoutAlgorithm::ComputeMinMaxSizes`).
#[test]
fn a_block_forgets_the_floats_before_it_in_a_width_shrunk_to_fit() {
    for (with_block, expected) in [(true, 200.0), (false, 320.0)] {
        let mut tree = FlexTree::new(Style { display: Display::Block, width: p(600.0), ..Style::default() });
        let shrunk = tree
            .add(NodeId::ROOT, Style { display: Display::Block, float: Float::Left, ..Style::default() })
            .unwrap();
        let float = |side: Float, width: f64| block(Style { float: side, ..leaf(width, 30.0, Style::default()) });
        tree.add(shrunk, float(Float::Left, 120.0)).unwrap();
        if with_block {
            tree.add(shrunk, block(leaf(50.0, 10.0, Style::default()))).unwrap();
        }
        tree.add(shrunk, float(Float::Right, 200.0)).unwrap();
        let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
        assert_eq!(bounds(&layout, shrunk).width, expected);
    }
}

// ───────────────────────────── flex-line-count, safe alignment (document ABI 48) ─────────────────────────────

fn rects(layout: &FlexLayout, ids: &[NodeId]) -> Vec<(f64, f64, f64, f64)> {
    ids.iter()
        .map(|&id| {
            let rect = bounds(layout, id);
            (rect.x, rect.y, rect.width, rect.height)
        })
        .collect()
}

/// A `flex-wrap: balance` row `width` wide with `flex-line-count: count`, its items `size` square and `gap` apart;
/// returns the items' positions and the row's height.
fn balanced_row(width: f64, count: u16, gap: f64, size: f64, items: usize) -> (Vec<(f64, f64)>, f64) {
    let root = Style {
        wrap: FlexWrap::Balance,
        flex_line_count: count,
        row_gap: p(gap),
        column_gap: p(gap),
        width: p(width),
        height: Length::Auto,
        ..Style::default()
    };
    let (layout, ids) = flex(root, &vec![leaf(size, size, Style::default()); items]);
    let places = ids
        .iter()
        .map(|&id| (bounds(&layout, id).x, bounds(&layout, id).y))
        .collect();
    (places, bounds(&layout, NodeId::ROOT).height)
}

/// `flex-line-count` (CSS Flexbox 2) gives a `flex-wrap: balance` container more lines than its room makes, as Edge
/// 158 lays out WPT css-flexbox `balance/balance-min-line-count-001`, `-003`, `-005` and `balance-start-bias-003`
/// (the boxes of the bench's report, from the container's content box): nine 20 px items 20 apart in 984 with a count
/// of 4 make lines of 3, 2, 2 and 2 (140 high); with 6, lines of 2, 2, 2, 1, 1 and 1 (no room makes six: the items
/// that end a line exactly move down from the last); seven 25 px items 10 apart in 100 with 5 make 2, 2, 1, 1 and 1;
/// four 100 x 25 items in 200 with 4 make four lines.
#[test]
fn flex_line_count_makes_a_balanced_container_s_fewest_lines() {
    let lines = |counts: &[usize], step: f64| {
        let mut out = Vec::new();
        for (line, &count) in counts.iter().enumerate() {
            for at in 0..count {
                out.push((at as f64 * step, line as f64 * step));
            }
        }
        out
    };
    let (places, height) = balanced_row(984.0, 4, 20.0, 20.0, 9);
    assert_eq!(places, lines(&[3, 2, 2, 2], 40.0));
    assert_eq!(height, 140.0);
    let (places, height) = balanced_row(984.0, 6, 20.0, 20.0, 9);
    assert_eq!(places, lines(&[2, 2, 2, 1, 1, 1], 40.0));
    assert_eq!(height, 220.0);
    let (places, height) = balanced_row(100.0, 5, 10.0, 25.0, 7);
    assert_eq!(places, lines(&[2, 2, 1, 1, 1], 35.0));
    assert_eq!(height, 165.0);
    // The count means nothing past the items there are, nor under another `flex-wrap`.
    let (places, _) = balanced_row(984.0, 600, 20.0, 20.0, 3);
    assert_eq!(places, lines(&[1, 1, 1], 40.0));
    let root = Style {
        wrap: FlexWrap::Balance,
        flex_line_count: 4,
        width: p(200.0),
        height: Length::Auto,
        ..Style::default()
    };
    let (layout, ids) = flex(root, &[leaf(100.0, 25.0, Style::default()); 4]);
    let ys: Vec<f64> = ids.iter().map(|&id| bounds(&layout, id).y).collect();
    assert_eq!(ys, [0.0, 25.0, 50.0, 75.0]);
    assert_eq!(bounds(&layout, NodeId::ROOT).height, 100.0);
    let wrapping = Style {
        wrap: FlexWrap::Wrap,
        ..root
    };
    let (layout, ids) = flex(wrapping, &[leaf(100.0, 25.0, Style::default()); 4]);
    let ys: Vec<f64> = ids.iter().map(|&id| bounds(&layout, id).y).collect();
    assert_eq!(ys, [0.0, 0.0, 25.0, 25.0]);
}

/// The max-content size of a balanced container under `flex-line-count` is its longest line's, the lines broken in
/// no room at all, as Edge 158 sizes WPT css-flexbox `balance/balance-line-count-intrinsic-001`, `-003`, `-005` and
/// `-006` (`inline-flex`, here an item of a row that does not stretch it, and a child of a column sized by its
/// content): three 40 wide items 20 apart in two lines make a row 100 wide (not 160), its lines stretched to 40 in
/// 100; 100, 30 and 30 make 100 (100, then 30 + 20 + 30); a column of three 40 x 40 items is 100 x 100, the third
/// item in the second column; one of items 100, 30 and 30 high is 100 x 100.
#[test]
fn a_balanced_container_s_max_content_size_is_its_longest_line_s() {
    let outer = Style {
        align_items: Align::FlexStart,
        ..container(984.0, 300.0)
    };
    let balanced = Style {
        wrap: FlexWrap::Balance,
        flex_line_count: 2,
        row_gap: p(20.0),
        column_gap: p(20.0),
        width: Length::Auto,
        ..Style::default()
    };
    for (widths, expected) in [
        (
            [40.0, 40.0, 40.0],
            [(0.0, 0.0, 40.0, 40.0), (60.0, 0.0, 40.0, 40.0), (0.0, 60.0, 40.0, 40.0)],
        ),
        (
            [100.0, 30.0, 30.0],
            [(0.0, 0.0, 100.0, 40.0), (0.0, 60.0, 30.0, 40.0), (50.0, 60.0, 30.0, 40.0)],
        ),
    ] {
        let tall = Style {
            height: p(100.0),
            ..balanced
        };
        let item = |width: f64| Style {
            width: p(width),
            ..Style::default()
        };
        // As a flex item.
        let mut tree = FlexTree::new(outer);
        let row = tree.add(NodeId::ROOT, tall).unwrap();
        let ids: Vec<NodeId> = widths
            .iter()
            .map(|&width| tree.add(row, item(width)).unwrap())
            .collect();
        let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
        assert_eq!(rects(&layout, &[row]), [(0.0, 0.0, 100.0, 100.0)], "{widths:?}");
        assert_eq!(rects(&layout, &ids), expected, "{widths:?}");
        // Inside a column sized by its content, which asks the row its max-content width.
        let mut tree = FlexTree::new(outer);
        let column = Style {
            direction: FlexDirection::Column,
            width: Length::Auto,
            ..Style::default()
        };
        let column = tree.add(NodeId::ROOT, column).unwrap();
        let row = tree.add(column, tall).unwrap();
        let ids: Vec<NodeId> = widths
            .iter()
            .map(|&width| tree.add(row, item(width)).unwrap())
            .collect();
        let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
        assert_eq!(
            rects(&layout, &[column, row]),
            [(0.0, 0.0, 100.0, 100.0); 2],
            "{widths:?}"
        );
        assert_eq!(rects(&layout, &ids), expected, "{widths:?}");
    }
    for (heights, expected) in [
        (
            [40.0, 40.0, 40.0],
            [(0.0, 0.0, 40.0, 40.0), (0.0, 60.0, 40.0, 40.0), (60.0, 0.0, 40.0, 40.0)],
        ),
        (
            [100.0, 30.0, 30.0],
            [(0.0, 0.0, 40.0, 100.0), (60.0, 0.0, 40.0, 30.0), (60.0, 50.0, 40.0, 30.0)],
        ),
    ] {
        let mut tree = FlexTree::new(outer);
        let column = Style {
            direction: FlexDirection::Column,
            height: Length::Auto,
            ..balanced
        };
        let column = tree.add(NodeId::ROOT, column).unwrap();
        let ids: Vec<NodeId> = heights
            .iter()
            .map(|&height| tree.add(column, leaf(40.0, height, Style::default())).unwrap())
            .collect();
        let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
        assert_eq!(rects(&layout, &[column]), [(0.0, 0.0, 100.0, 100.0)], "{heights:?}");
        assert_eq!(rects(&layout, &ids), expected, "{heights:?}");
    }
}

/// Under `flex-line-count: n`, the items are measured in the cross-axis room n lines and their gaps leave each,
/// their percentages still referring to the container (Chromium 158, `FlexLayoutAlgorithm::BuildSpaceForLayout`).
/// Edge 158, WPT css-flexbox `balance/balance-available-size-001`: in a 220 wide column with two lines 20 apart, items
/// whose content is two 100 wide boxes fit in 100 and wrap, the third item in the second column at 120 (here the
/// content is measured text of 100 at least and 200 at most in 20 px lines, where the page has 50 px boxes: 40 high
/// items, a column of 40 + 20 + 40). `balance/balance-percentage-size-001` and `-002`: `width: 60%` items with
/// `aspect-ratio: 1` in a 100 wide column are 60 wide (not 60% of 40), two a column, the second column at 80; in a
/// 220 x 100 row, `height: 60%` ones are 60 high, the third on the second line at 80.
#[test]
fn a_balanced_container_s_items_are_measured_in_a_line_s_share_of_the_cross_size() {
    let balanced = Style {
        wrap: FlexWrap::Balance,
        flex_line_count: 2,
        row_gap: p(20.0),
        column_gap: p(20.0),
        ..Style::default()
    };
    let mut measurer = IntrinsicMeasurer::default();
    let mut tree = FlexTree::new(Style {
        direction: FlexDirection::Column,
        width: p(220.0),
        height: Length::Auto,
        ..balanced
    });
    let ids: Vec<NodeId> = (0..3)
        .map(|_| measurer.add(&mut tree, NodeId::ROOT, Style::default(), 100.0, 200.0))
        .collect();
    let layout = measurer.lay_out(&tree, Constraints::default());
    assert_eq!(
        rects(&layout, &ids),
        [(0.0, 0.0, 100.0, 40.0), (0.0, 60.0, 100.0, 40.0), (120.0, 0.0, 100.0, 40.0)]
    );
    assert_eq!(bounds(&layout, NodeId::ROOT).height, 100.0);

    let square = Style {
        aspect_ratio: Some(1.0),
        shrink: 0.0,
        ..Style::default()
    };
    let root = Style {
        direction: FlexDirection::Column,
        width: p(100.0),
        height: Length::Auto,
        ..balanced
    };
    let item = Style {
        width: Length::Percent(60.0),
        height: Length::Auto,
        ..square
    };
    let (layout, ids) = flex(root, &[item; 4]);
    assert_eq!(
        rects(&layout, &ids),
        [
            (0.0, 0.0, 60.0, 60.0),
            (0.0, 80.0, 60.0, 60.0),
            (80.0, 0.0, 60.0, 60.0),
            (80.0, 80.0, 60.0, 60.0)
        ]
    );
    assert_eq!(bounds(&layout, NodeId::ROOT).height, 140.0);
    let root = Style {
        width: p(220.0),
        height: p(100.0),
        ..balanced
    };
    let item = Style {
        width: Length::Auto,
        height: Length::Percent(60.0),
        ..square
    };
    let (layout, ids) = flex(root, &[item; 3]);
    assert_eq!(
        rects(&layout, &ids),
        [(0.0, 0.0, 60.0, 60.0), (80.0, 0.0, 60.0, 60.0), (0.0, 80.0, 60.0, 60.0)]
    );
}

/// `flex-line-count` on hostile trees: 4,096 items of no size, of a NaN, an infinite or a huge one, with the
/// largest count, are laid out or refused (a size that is not finite), without a panic or an endless loop.
#[test]
fn the_fewest_lines_are_found_in_bounded_steps() {
    for size in [0.0, 10.0, f64::NAN, f64::INFINITY, 1e300] {
        let root = Style {
            wrap: FlexWrap::Balance,
            flex_line_count: u16::MAX,
            width: p(100.0),
            height: Length::Auto,
            ..Style::default()
        };
        let item = Style {
            basis: p(size),
            shrink: 0.0,
            height: p(1.0),
            ..Style::default()
        };
        let mut tree = FlexTree::new(root);
        let ids: Vec<NodeId> = (0..4096).map(|_| tree.add(NodeId::ROOT, item).unwrap()).collect();
        let layout = compute_layout(&tree, Constraints::default(), None);
        if size == 10.0 {
            // As many lines as items.
            let layout = layout.unwrap();
            assert_eq!(bounds(&layout, ids[4095]).y, 4095.0);
            assert_eq!(bounds(&layout, ids[4095]).x, 0.0);
        }
    }
}

/// `safe` on `justify-content`, `align-content` and `align-items` / `align-self` (CSS Box Alignment 3 §4.4): what
/// overflows is aligned to the start, the top or left end of the axis even when it runs backward. WPT css-flexbox
/// `flexbox-safe-overflow-position-001` to `-004` (not compiled by the bench: the expected boxes are those of the
/// pages' references, `-001-ref` with `start` in place of the three alignments, and the 100 px square of `-002` to
/// `-004` at its container's corner): six 30 px items in an 85 x 65 row with `justify-content: safe center` start at
/// 0 (not -47.5), the 92 high one at the top with `align-items: safe center` (not -13.5), the others centered; six
/// in a 65 high wrapping column with `align-content: safe flex-end` make columns from 0 (not -5); a 100 px item in a
/// 90 px `wrap-reverse`, `row-reverse` or `column-reverse` container with `safe flex-start` is at its corner (not
/// -10 up or left).
#[test]
fn safe_alignment_starts_what_overflows_at_the_start() {
    let places = |layout: &FlexLayout, ids: &[NodeId]| -> Vec<(f64, f64)> {
        ids.iter()
            .map(|&id| (bounds(layout, id).x, bounds(layout, id).y))
            .collect()
    };
    for safe in [false, true] {
        let root = Style {
            justify_content: JustifyContent::Center,
            align_items: Align::Center,
            align_content: AlignContent::FlexEnd,
            justify_content_safe: safe,
            align_items_safe: safe,
            align_content_safe: safe,
            ..container(85.0, 65.0)
        };
        let small = leaf(
            30.0,
            30.0,
            Style {
                shrink: 0.0,
                ..Style::default()
            },
        );
        let big = Style {
            height: p(92.0),
            ..small
        };
        let (layout, ids) = flex(root, &[small, small, big, small, small, small]);
        let (left, top) = if safe { (0.0, 0.0) } else { (-47.5, -13.5) };
        let expected: Vec<(f64, f64)> = (0..6)
            .map(|at| (left + 30.0 * at as f64, if at == 2 { top } else { 17.5 }))
            .collect();
        assert_eq!(places(&layout, &ids), expected, "safe: {safe}");

        let root = Style {
            direction: FlexDirection::Column,
            wrap: FlexWrap::Wrap,
            ..root
        };
        let (layout, ids) = flex(root, &[small; 6]);
        let left = if safe { 0.0 } else { -5.0 };
        let expected: Vec<(f64, f64)> = (0..6)
            .map(|at| (left + 30.0 * (at / 2) as f64, 2.5 + 30.0 * (at % 2) as f64))
            .collect();
        assert_eq!(places(&layout, &ids), expected, "safe: {safe}");

        for (direction, wrap, unsafe_place) in [
            (FlexDirection::Row, FlexWrap::WrapReverse, (0.0, -10.0)),
            (FlexDirection::RowReverse, FlexWrap::NoWrap, (-10.0, 0.0)),
            // `-004`.
            (FlexDirection::ColumnReverse, FlexWrap::NoWrap, (0.0, -10.0)),
        ] {
            let root = Style {
                direction,
                wrap,
                align_content: AlignContent::FlexStart,
                justify_content_safe: safe,
                align_content_safe: safe,
                ..container(90.0, 90.0)
            };
            let item = Style {
                basis: p(100.0),
                shrink: 0.0,
                ..leaf(100.0, 100.0, Style::default())
            };
            let (layout, ids) = flex(root, &[item]);
            let expected = if safe { (0.0, 0.0) } else { unsafe_place };
            assert_eq!(
                places(&layout, &ids),
                [expected],
                "{direction:?} {wrap:?} safe: {safe}"
            );
        }
    }
    // An item that fits is aligned as asked, `safe` or not; one that does not is at its line's top (not 20 above).
    for (wrap, height, expected) in [
        (FlexWrap::NoWrap, 20.0, 80.0),
        (FlexWrap::WrapReverse, 20.0, 0.0),
        (FlexWrap::NoWrap, 120.0, 0.0),
    ] {
        let root = Style {
            wrap,
            ..container(100.0, 100.0)
        };
        let item = Style {
            align_self: Align::FlexEnd,
            align_self_safe: true,
            ..leaf(20.0, height, Style::default())
        };
        let (layout, ids) = flex(root, &[item]);
        assert_eq!(bounds(&layout, ids[0]).y, expected, "{wrap:?} {height}");
    }
}

/// `align-self: safe center` on an absolute child of a flex container, at its static position: larger than the
/// container, it starts at the container's edge across it, as with `start` (WPT css-flexbox
/// `abspos/flex-abspos-staticpos-align-self-safe-001`, not compiled by the bench: its reference is the page with
/// `align-self: start`; a 69 px box in a 50 px container with a 3 px border). `safe end` on a box that fits stays at
/// the end (`-safe-003`: a 29 px box at 21 in the padding box). Chromium 158, `ComputeInsets`
/// (layout/absolute_utils.cc).
#[test]
fn a_safely_aligned_absolute_box_starts_at_its_container_s_edge() {
    for (direction, size, align, safe, expected) in [
        (FlexDirection::Row, 69.0, Align::Center, true, (3.0, 3.0)),
        (FlexDirection::Column, 69.0, Align::Center, true, (3.0, 3.0)),
        (FlexDirection::Row, 69.0, Align::Center, false, (3.0, -6.5)),
        (FlexDirection::Column, 69.0, Align::Center, false, (-6.5, 3.0)),
        (FlexDirection::Row, 69.0, Align::FlexEnd, true, (3.0, 3.0)),
        (FlexDirection::Row, 29.0, Align::FlexEnd, true, (3.0, 24.0)),
        (FlexDirection::Column, 29.0, Align::FlexEnd, true, (24.0, 3.0)),
        (FlexDirection::Row, 29.0, Align::Center, true, (3.0, 13.5)),
    ] {
        let root = Style {
            direction,
            border: Edges::all(3.0),
            ..container(50.0, 50.0)
        };
        let child = Style {
            position: Position::Absolute,
            align_self: align,
            align_self_safe: safe,
            ..leaf(size, size, Style::default())
        };
        let (layout, ids) = flex(root, &[child]);
        let rect = bounds(&layout, ids[0]);
        assert_eq!(
            (rect.x, rect.y),
            expected,
            "{direction:?} {size} {align:?} safe: {safe}"
        );
    }
}

/// `align-content: baseline` and `last baseline` in a flex container both pack the lines at the flex start: Chromium
/// 158's `InitialContentPositionOffset` (flex_layout_algorithm.cc) has `kBaseline` and `kLastBaseline` with
/// `kFlowStart` (read in its source; no page of the bench shows it). And no `align-content` moves an absolute child's
/// static position (WPT css-flexbox `abspos/flex-abspos-staticpos-align-content-001`, its `data-offset-x` and
/// `data-offset-y`, from the padding box: an 8 x 6 box with `align-self: center` in a 16 x 10 wrapping container
/// with `padding: 1px 2px` is at 2, 3; in a 4 x 2 one at 2, -1).
#[test]
fn content_baselines_pack_a_flex_container_s_lines_at_the_start() {
    for align in [AlignContent::Baseline, AlignContent::LastBaseline] {
        for (wrap, expected) in [
            (FlexWrap::Wrap, [0.0, 20.0]),
            (FlexWrap::WrapReverse, [80.0, 60.0]),
        ] {
            let root = Style {
                wrap,
                align_content: align,
                ..container(100.0, 100.0)
            };
            let (layout, ids) = flex(root, &[leaf(60.0, 20.0, Style::default()); 2]);
            let ys: Vec<f64> = ids.iter().map(|&id| bounds(&layout, id).y).collect();
            assert_eq!(ys, expected, "{align:?} {wrap:?}");
        }
    }
    for align in [
        AlignContent::Stretch,
        AlignContent::Baseline,
        AlignContent::LastBaseline,
        AlignContent::SpaceBetween,
        AlignContent::SpaceAround,
        AlignContent::SpaceEvenly,
        AlignContent::Center,
        AlignContent::FlexStart,
        AlignContent::FlexEnd,
    ] {
        for (width, height, y) in [(16.0, 10.0, 3.0), (4.0, 2.0, -1.0)] {
            let root = Style {
                wrap: FlexWrap::Wrap,
                align_content: align,
                padding: EdgeLengths {
                    left: p(2.0),
                    right: p(2.0),
                    ..EdgeLengths::all(p(1.0))
                },
                border: Edges::all(1.0),
                ..container(width, height)
            };
            let child = Style {
                position: Position::Absolute,
                align_self: Align::Center,
                ..leaf(8.0, 6.0, Style::default())
            };
            let (layout, ids) = flex(root, &[child]);
            let rect = bounds(&layout, ids[0]);
            // From the border box: the padding box's 2, 3 (or 2, -1) past the 1 px border.
            assert_eq!((rect.x, rect.y), (3.0, y + 1.0), "{align:?} {width}");
        }
    }
}

// ───────────────────────────── compressible form controls (document ABI 49) ─────────────────────────────

/// A text field as the compiler sends one: inline-size containment of its intrinsic width (300 here, whatever its
/// placeholder), compressible, 1 px of border and 3 px of padding on each side (8 across), 20 high.
fn field(width: Length, compressible: bool) -> Style {
    Style {
        width,
        height: p(20.0),
        border: Edges::all(1.0),
        padding: EdgeLengths { left: p(3.0), right: p(3.0), ..EdgeLengths::all(p(0.0)) },
        contain: contain::INLINE_SIZE,
        contain_intrinsic_width: p(300.0),
        compressible,
        ..Style::default()
    }
}

/// `flex: 1` (a basis of 0%).
fn flex_one(extra: Style) -> Style {
    Style { grow: 1.0, shrink: 1.0, basis: Length::Percent(0.0), ..extra }
}

/// A 100 wide row around a `flex: 1` block item holding `child`; the item's and the child's widths.
fn in_flex_one_item(child: Style) -> (f64, f64) {
    let mut tree = FlexTree::new(container(100.0, 50.0));
    let item = tree.add(NodeId::ROOT, flex_one(Style { display: Display::Block, ..Style::default() })).unwrap();
    let child = tree.add(item, child).unwrap();
    let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
    (bounds(&layout, item).width, bounds(&layout, child).width)
}

/// VS Code's Problems filter: an `<input style="width: 100%">` in a `flex: 1` box of a row too narrow for its
/// intrinsic width. Its min-content contribution is its border and padding, so the item's automatic minimum leaves
/// it the row's 100 (Chromium 158: 100, the input 100 border-box and 108 content-box). A box contained alike but no
/// form control keeps its `contain-intrinsic-width` as its minimum (Chromium: 150 for a 150 one), and so did the field
/// before (its placeholder's width before the compiler contained it).
#[test]
fn a_compressible_field_s_percentage_width_resolves_against_zero_in_a_min_content_width() {
    let border_box = |compressible| Style { box_sizing: BoxSizing::BorderBox, ..field(Length::Percent(100.0), compressible) };
    assert_eq!(in_flex_one_item(border_box(true)), (100.0, 100.0));
    assert_eq!(in_flex_one_item(field(Length::Percent(100.0), true)), (100.0, 108.0));
    // Not a control: its contained width is its minimum.
    assert_eq!(in_flex_one_item(border_box(false)), (308.0, 308.0));
    assert_eq!(in_flex_one_item(field(Length::Percent(100.0), false)), (308.0, 316.0));
    // Half: 50 of the 100, and its border and padding.
    assert_eq!(in_flex_one_item(field(Length::Percent(50.0), true)), (100.0, 58.0));
}

/// react.dev's search field: a `flex: 1 1 0%; width: 100%` item around a `width: 100%` box, beside two others. Its
/// automatic minimum is its content's, whose percentage is of no width known yet: it takes the room left, not the row
/// (Chromium 158: 160 of 200, the last item at 180; it was 200, the last item past the row's end).
#[test]
fn an_item_as_wide_as_its_row_around_a_box_as_wide_shrinks_to_the_room_left() {
    for display in [Display::Block, Display::Flex] {
        let mut tree = FlexTree::new(container(200.0, 40.0));
        let fixed = Style { width: p(20.0), shrink: 0.0, ..Style::default() };
        tree.add(NodeId::ROOT, fixed).unwrap();
        let whole = Style { width: Length::Percent(100.0), ..Style::default() };
        let item = tree.add(NodeId::ROOT, Style { display, basis: Length::Percent(0.0), grow: 1.0, ..whole }).unwrap();
        let field = tree.add(item, Style { display: Display::Flex, height: p(20.0), ..whole }).unwrap();
        tree.add(field, fixed).unwrap();
        let last = tree.add(NodeId::ROOT, fixed).unwrap();
        let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
        assert_eq!((bounds(&layout, item).width, bounds(&layout, field).width, bounds(&layout, last).x), (160.0, 160.0, 180.0), "{display:?}");
    }
}

/// Its minimum width still counts (Chromium 158: `width: 100%; min-width: 120px` in the row's `flex: 1` item: the item
/// 128, the input 136), and a fixed width is not compressed (the item keeps it).
#[test]
fn a_compressible_field_keeps_its_minimum_and_its_fixed_width() {
    let minimum = Style { min_width: p(120.0), ..field(Length::Percent(100.0), true) };
    assert_eq!(in_flex_one_item(minimum), (128.0, 136.0));
    assert_eq!(in_flex_one_item(field(p(300.0), true)), (308.0, 308.0));
}

/// A percentage maximum width alone does not compress a control, unlike an image's (Chromium 158: a `<select
/// style="max-width: 100%">` keeps its widest option's width in a 100 px row's `flex: 1` item; `max-width: 100%` on a
/// 300 wide canvas there is 100).
#[test]
fn a_percentage_maximum_width_alone_does_not_compress_a_field() {
    let capped = Style { max_width: Length::Percent(100.0), ..field(p(300.0), true) };
    assert_eq!(in_flex_one_item(capped), (308.0, 308.0));
}

/// Its max-content contribution is its intrinsic width: a shrink-to-fit box around a `width: 50%` field is 308 wide
/// and the field 50% of it (Chromium 158: a float around an `<input style="width: 100%">` is the input's intrinsic
/// width, whatever its value).
#[test]
fn a_compressible_field_s_max_content_width_is_its_intrinsic_width() {
    let mut tree = FlexTree::new(Style {
        direction: FlexDirection::Column,
        align_items: Align::FlexStart,
        ..container(800.0, 100.0)
    });
    let shrink = tree.add(NodeId::ROOT, Style { display: Display::Block, ..Style::default() }).unwrap();
    let child = tree.add(shrink, field(Length::Percent(50.0), true)).unwrap();
    let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
    assert_eq!((bounds(&layout, shrink).width, bounds(&layout, child).width), (308.0, 162.0));
}

/// The field as the flex item itself: its content size suggestion is nothing, so `width: 100%` in a 100 wide row
/// shrinks to the row (the 108 its percentage gives, less 8); a field that is no control keeps its contained 300 and
/// overflows at 108.
#[test]
fn a_compressible_flex_item_s_content_size_suggestion_is_nothing() {
    for (compressible, width) in [(true, 100.0), (false, 108.0)] {
        let (layout, ids) = flex(container(100.0, 50.0), &[field(Length::Percent(100.0), compressible)]);
        assert_eq!(bounds(&layout, ids[0]).width, width, "compressible: {compressible}");
    }
}

/// The end padding of a scroll container goes after its in-flow children's bounds (Chromium 158
/// `box_fragment_builder.cc`, `BoxFragmentBuilder::AddChild`): a block child's bottom margin there is the margin it
/// collapses into with its last descendants', and its box is where `position: relative` found it. Edge 158, WPT
/// css-overflow `overflow-negative-margin-dynamic`: a 100 high `overflow: auto` box with 10 of bottom padding, around
/// a child with a bottom margin of 10 around a 100 high block with a bottom margin of -20, has no scrollbar;
/// `scrollable-overflow-padding`: a 200 wide child with a right margin of 50 moved 1000 to the left overflows a 100
/// wide box (a horizontal scrollbar), and one moved 1000 up with a bottom margin overflows it down.
#[test]
fn a_scroll_container_s_end_padding_follows_its_in_flow_children_s_bounds() {
    let scroller = |extra: Style| {
        block(scrolling(
            Overflow::Auto,
            Style {
                width: p(100.0),
                height: p(100.0),
                box_sizing: BoxSizing::BorderBox,
                ..extra
            },
        ))
    };
    let mut tree = FlexTree::new(block(container(400.0, 400.0)));
    let outer = tree
        .add(
            NodeId::ROOT,
            scroller(Style {
                padding: vertical(0.0, 10.0),
                ..Style::default()
            }),
        )
        .unwrap();
    let child = tree
        .add(
            outer,
            block(Style {
                margin: vertical(0.0, 10.0),
                ..Style::default()
            }),
        )
        .unwrap();
    tree.add(
        child,
        block(Style {
            height: p(100.0),
            margin: vertical(0.0, -20.0),
            ..Style::default()
        }),
    )
    .unwrap();
    let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
    assert_eq!(bounds(&layout, child).width, 100.0);
    // Moved away by `position: relative`, with an end margin: the bounds stay where the box was.
    let moved = |width: Length, height: f64, margin: EdgeLengths, inset: EdgeLengths| {
        let mut tree = FlexTree::new(block(container(400.0, 400.0)));
        let outer = tree.add(NodeId::ROOT, scroller(Style::default())).unwrap();
        tree.add(
            outer,
            block(Style {
                width,
                height: p(height),
                margin,
                position: Position::Relative,
                inset,
                ..Style::default()
            }),
        )
        .unwrap();
        let probe = tree
            .add(
                outer,
                block(Style {
                    position: Position::Absolute,
                    inset: EdgeLengths {
                        left: p(0.0),
                        top: p(0.0),
                        right: p(0.0),
                        bottom: p(0.0),
                    },
                    ..Style::default()
                }),
            )
            .unwrap();
        let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
        let rect = bounds(&layout, probe);
        (rect.width, rect.height)
    };
    let auto = EdgeLengths {
        left: Length::Auto,
        top: Length::Auto,
        right: Length::Auto,
        bottom: Length::Auto,
    };
    // 60 wide with a right margin of 50: 110 of bounds in 100, a horizontal scrollbar takes 15 of the height.
    let right = EdgeLengths {
        right: p(50.0),
        ..EdgeLengths::ZERO
    };
    let left = EdgeLengths {
        left: p(-1000.0),
        ..auto
    };
    assert_eq!(moved(p(60.0), 0.0, right, left), (100.0, 85.0));
    assert_eq!(moved(p(50.0), 0.0, right, left), (100.0, 100.0));
    // 60 high with a bottom margin of 50, moved 1000 up: a vertical scrollbar.
    let up = EdgeLengths {
        top: p(-1000.0),
        ..auto
    };
    assert_eq!(moved(p(0.0), 60.0, vertical(0.0, 50.0), up), (85.0, 100.0));
    assert_eq!(moved(p(0.0), 50.0, vertical(0.0, 50.0), up), (100.0, 100.0));
}

/// An `overflow: auto` box whose content does not show takes no scrollbar: no horizontal one while its padding box
/// has no height (Chromium 158 `paint_layer_scrollable_area.cc`, `ComputeScrollbarExistence`). Edge 158, WPT
/// css-overflow `scrollbar-empty-002`: an automatic height around an empty relative block holding a 300 x 300
/// absolute box, in 300 of width, has the vertical scrollbar (its content is 285 wide) and stays 0 high.
#[test]
fn an_auto_scrollbar_needs_a_box_that_shows_its_content() {
    let mut tree = FlexTree::new(block(Style {
        width: p(300.0),
        ..Style::default()
    }));
    let scroller = tree
        .add(NodeId::ROOT, block(scrolling(Overflow::Auto, Style::default())))
        .unwrap();
    let relative = tree
        .add(
            scroller,
            block(Style {
                height: p(0.0),
                position: Position::Relative,
                ..Style::default()
            }),
        )
        .unwrap();
    tree.add(
        relative,
        block(Style {
            position: Position::Absolute,
            ..container(300.0, 300.0)
        }),
    )
    .unwrap();
    let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
    assert_eq!(
        boxes(&layout, &[scroller, relative]),
        [[0.0, 0.0, 300.0, 0.0], [0.0, 0.0, 285.0, 0.0]]
    );
}

/// A block keeps the block formatting context its parent hands it while its size is measured: a `width:
/// max-content` block around a float is not as high as the float, even when measuring its width lays a box out (an
/// `overflow: auto` descendant, for its scrollbar). Edge 158, WPT css-overflow
/// `max-content-with-float-scrollable-descendant`: the block is 25 wide (10 of content and the 15 px scrollbar of
/// the 79 high scroller around 80 of content) and 0 high.
#[test]
fn a_block_measured_for_its_width_stays_in_its_parent_s_formatting_context() {
    let mut tree = FlexTree::new(block(Style {
        width: p(300.0),
        ..Style::default()
    }));
    let outer = tree
        .add(
            NodeId::ROOT,
            block(Style {
                width: Length::MaxContent,
                ..Style::default()
            }),
        )
        .unwrap();
    let float = tree
        .add(
            outer,
            block(Style {
                float: Float::Left,
                ..Style::default()
            }),
        )
        .unwrap();
    let scroller = tree
        .add(
            float,
            block(scrolling(
                Overflow::Auto,
                Style {
                    height: p(79.0),
                    ..Style::default()
                },
            )),
        )
        .unwrap();
    tree.add(scroller, block(container(10.0, 80.0))).unwrap();
    let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
    assert_eq!(
        boxes(&layout, &[outer, float]),
        [[0.0, 0.0, 25.0, 0.0], [0.0, 0.0, 25.0, 79.0]]
    );
}

/// Insets that leave an absolute box's inset-modified containing block a negative size give way at the end until it
/// is zero, and the margin box is then aligned in it by `justify-self` / `align-self` (Edge 158, WPT css-position
/// `position-absolute-with-negative-sized-imcb`, in a 20 square: `inset: 18px; margin: -10px` is 20 square at 8;
/// `inset: 25px`, 10 square, `place-self: unsafe center` is at 20, `safe center` at 25, and `normal` at 25).
#[test]
fn a_negative_inset_modified_containing_block_gives_way_at_the_end() {
    let lay_out = |inset: f64, size: Length, margin: f64, center: bool, safe: bool, stays: bool| {
        let mut tree = FlexTree::new(Style {
            display: Display::Block,
            position: Position::Relative,
            width: p(20.0),
            height: p(20.0),
            ..Style::default()
        });
        let absolute = tree
            .add(
                NodeId::ROOT,
                block(Style {
                    position: Position::Absolute,
                    inset: EdgeLengths::all(p(inset)),
                    margin: EdgeLengths::all(p(margin)),
                    width: size,
                    height: size,
                    justify_self: JustifyAlign {
                        value: if center { Justify::Center } else { Justify::Normal },
                        safe,
                    },
                    align_self: if center { Align::Center } else { Align::Normal },
                    align_self_safe: safe,
                    justify_self_unsafe: stays,
                    align_self_unsafe: stays,
                    ..Style::default()
                }),
            )
            .unwrap();
        let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
        let rect = bounds(&layout, absolute);
        (rect.x, rect.y, rect.width, rect.height)
    };
    assert_eq!(lay_out(18.0, Length::Auto, -10.0, false, false, false), (8.0, 8.0, 20.0, 20.0));
    // `place-self: center` overflowing its zero-sized room is moved back inside its containing block
    // (`abspos_aligned_start`); `unsafe center` stays centred on the room.
    assert_eq!(lay_out(25.0, p(10.0), 0.0, true, false, false), (15.0, 15.0, 10.0, 10.0));
    assert_eq!(lay_out(25.0, p(10.0), 0.0, true, false, true), (20.0, 20.0, 10.0, 10.0));
    assert_eq!(lay_out(25.0, p(10.0), 0.0, true, true, false), (25.0, 25.0, 10.0, 10.0));
    assert_eq!(lay_out(25.0, p(10.0), 0.0, false, false, false), (25.0, 25.0, 10.0, 10.0));
}

/// `COLUMN_X` and `STATIC_END` are one bit of a record's flags: a pending record placed in a column is never one its
/// line placed (`STATIC_X`), and `column_x` tells them apart, whichever end of its line a box is placed by.
#[test]
fn a_record_placed_in_a_column_is_never_one_placed_on_a_line() {
    use super::pass::{COLUMN_X, LinePlace, PENDING, STATIC_END, column_x};
    assert_eq!(COLUMN_X, STATIC_END);
    let on_line = [LinePlace::start(4.0), LinePlace { end: true, ..LinePlace::start(4.0) }];
    for place in on_line {
        assert!(!column_x(PENDING | place.flags()));
    }
    assert!(column_x(PENDING | COLUMN_X));
    assert!(!column_x(PENDING));
}

/// `stretch`, written, on an absolute box that does not fill its insets is `start`, the box moved back inside its
/// containing block when it overflows them, where `normal` stays at its start insets (Chromium 152, probed; WPT
/// css-align `abspos/table-justify-self-stretch`): in a 40 square with `inset: 5px`, a 50 by 60 box is at 0, 0 with
/// `place-self: stretch`, at 5, 5 with `normal`; a 10 square with `stretch` is at 5, 5.
#[test]
fn a_written_stretch_that_cannot_fill_is_start() {
    let lay_out = |size: (f64, f64), stretch: bool| {
        let mut tree = FlexTree::new(block(Style {
            position: Position::Relative,
            width: p(40.0),
            height: p(40.0),
            ..Style::default()
        }));
        let absolute = tree
            .add(
                NodeId::ROOT,
                block(Style {
                    position: Position::Absolute,
                    inset: EdgeLengths::all(p(5.0)),
                    width: p(size.0),
                    height: p(size.1),
                    justify_self: JustifyAlign {
                        value: if stretch { Justify::Stretch } else { Justify::Normal },
                        safe: false,
                    },
                    align_self: if stretch { Align::Stretch } else { Align::Normal },
                    ..Style::default()
                }),
            )
            .unwrap();
        let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
        let rect = bounds(&layout, absolute);
        (rect.x, rect.y)
    };
    assert_eq!(lay_out((50.0, 60.0), true), (0.0, 0.0));
    assert_eq!(lay_out((50.0, 60.0), false), (5.0, 5.0));
    assert_eq!(lay_out((10.0, 10.0), true), (5.0, 5.0));
}

/// An absolute box without inline insets fits its content in its containing block from its static position toward
/// the side its alignment grows it, as Chromium 152 lays it out (probed; WPT css-align
/// `abspos/justify-self-static-position-auto-width`): in a block 400 wide, a wrapping row of five 50 wide items whose
/// parent's content is 100 wide at 100 is 250 wide at the start, 200 wide at 0 (two lines) at the end, 180 with a
/// right margin of 20, 250 centered; seven at the start are 300 wide; a `stretch` width at the end is 200; at the
/// end of the containing block's own content, after 30 of padding, nine are 400 wide.
#[test]
fn an_absolute_box_fits_in_its_containing_block_from_its_static_position() {
    let lay_out = |justify: Justify, items: usize, margin: f64, stretch: bool, own: bool| {
        let mut tree = FlexTree::new(block(Style {
            position: Position::Relative,
            width: p(if own { 370.0 } else { 400.0 }),
            height: p(30.0),
            padding: EdgeLengths { left: p(if own { 30.0 } else { 0.0 }), ..EdgeLengths::all(p(0.0)) },
            ..Style::default()
        }));
        let parent = if own {
            NodeId::ROOT
        } else {
            tree.add(
                NodeId::ROOT,
                block(Style {
                    position: Position::Static,
                    width: p(100.0),
                    margin: EdgeLengths { left: p(100.0), ..EdgeLengths::all(p(0.0)) },
                    ..Style::default()
                }),
            )
            .unwrap()
        };
        let absolute = tree
            .add(
                parent,
                Style {
                    position: Position::Absolute,
                    wrap: FlexWrap::Wrap,
                    justify_self: JustifyAlign { value: justify, safe: false },
                    margin: EdgeLengths { right: p(margin), ..EdgeLengths::all(p(0.0)) },
                    width: if stretch { Length::Stretch } else { Length::Auto },
                    height: if stretch { p(10.0) } else { Length::Auto },
                    ..Style::default()
                },
            )
            .unwrap();
        for _ in 0..items {
            tree.add(absolute, Style { width: p(50.0), height: p(10.0), shrink: 0.0, ..Style::default() })
                .unwrap();
        }
        let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
        // (From the containing block's border box: a box's bounds are from its parent's.)
        let parent = bounds(&layout, parent);
        let rect = bounds(&layout, absolute);
        (rect.x + parent.x, rect.y + parent.y, rect.width, rect.height)
    };
    assert_eq!(lay_out(Justify::Normal, 5, 0.0, false, false), (100.0, 0.0, 250.0, 10.0));
    assert_eq!(lay_out(Justify::End, 5, 0.0, false, false), (0.0, 0.0, 200.0, 20.0));
    assert_eq!(lay_out(Justify::End, 5, 20.0, false, false), (0.0, 0.0, 180.0, 20.0));
    assert_eq!(lay_out(Justify::Center, 5, 0.0, false, false), (25.0, 0.0, 250.0, 10.0));
    assert_eq!(lay_out(Justify::Normal, 7, 0.0, false, false), (100.0, 0.0, 300.0, 20.0));
    assert_eq!(lay_out(Justify::End, 0, 0.0, true, false), (0.0, 0.0, 200.0, 10.0));
    assert_eq!(lay_out(Justify::End, 9, 0.0, false, true), (0.0, 0.0, 400.0, 20.0));
}

/// Kassina's "Ce qui bloque" cards (natif-repro 11): a row card whose text wraps, in a column that overflows. Its
/// automatic minimum height is its content's at its own width (the text on two lines), so it shrinks no further than
/// that, as in Edge (67 px there, not the 52 of a single line).
#[test]
fn a_wrapping_row_card_in_an_overflowing_column_keeps_its_content_height() {
    let mut tree = FlexTree::new(Style {
        direction: FlexDirection::Column,
        width: p(300.0),
        height: p(100.0),
        ..Style::default()
    });
    tree.add(
        NodeId::ROOT,
        Style {
            height: p(150.0),
            shrink: 0.0,
            ..Style::default()
        },
    )
    .unwrap();
    // In a section that is a column too, as Kassina's.
    let section = tree
        .add(
            NodeId::ROOT,
            Style {
                direction: FlexDirection::Column,
                ..Style::default()
            },
        )
        .unwrap();
    let card = tree
        .add(
            section,
            Style {
                padding: EdgeLengths::all(p(10.0)),
                align_items: Align::FlexStart,
                ..Style::default()
            },
        )
        .unwrap();
    let mut measurer = IntrinsicMeasurer::default();
    // 270 wide on one line: in the card's 280 it would fit, in the 240 the button leaves it, two lines, 40 high.
    let text = measurer.add(
        &mut tree,
        card,
        Style {
            grow: 1.0,
            min_width: p(0.0),
            ..Style::default()
        },
        40.0,
        270.0,
    );
    tree.add(
        card,
        Style {
            width: p(30.0),
            height: p(20.0),
            shrink: 0.0,
            ..Style::default()
        },
    )
    .unwrap();
    let layout = measurer.lay_out(&tree, Constraints::default());
    equal(40.0, bounds(&layout, text).height);
    equal(60.0, bounds(&layout, card).height);
}

/// `justify-self` between two inline insets is on the containing block's inline axis: its start is on the right in a
/// right-to-left one (Chromium 152, WPT css-align `abspos/justify-self-htb-rtl-htb`).
#[test]
fn an_absolute_box_is_justified_from_the_right_in_a_right_to_left_block() {
    let left = |direction: Direction, value: Justify| {
        let mut tree = FlexTree::new(Style {
            display: Display::Block,
            position: Position::Relative,
            text_direction: direction,
            width: p(100.0),
            height: p(20.0),
            ..Style::default()
        });
        let absolute = tree
            .add(
                NodeId::ROOT,
                block(Style {
                    position: Position::Absolute,
                    inset: EdgeLengths::all(p(0.0)),
                    width: p(20.0),
                    height: p(20.0),
                    justify_self: JustifyAlign { value, safe: false },
                    ..Style::default()
                }),
            )
            .unwrap();
        bounds(&compute_layout(&tree, Constraints::default(), None).unwrap(), absolute).x
    };
    assert_eq!([Justify::Start, Justify::Center, Justify::End].map(|value| left(Direction::Ltr, value)), [0.0, 40.0, 80.0]);
    assert_eq!([Justify::Start, Justify::Center, Justify::End].map(|value| left(Direction::Rtl, value)), [80.0, 40.0, 0.0]);
}

/// A box's content in an anonymous block (a `<button>`'s): a percentage height in it is of the box's height, given or
/// stretched, and `auto` when the box has none (Chromium 158: svelte.dev's `<button><span style="height: 100%">`; the
/// block's own height is no reference, being its content's).
#[test]
fn a_percentage_height_passes_through_an_anonymous_block() {
    let button = |height: Length| Style {
        display: Display::Flex,
        direction: FlexDirection::Column,
        justify_content: JustifyContent::Center,
        width: p(40.0),
        height,
        padding: EdgeLengths::all(p(5.0)),
        box_sizing: BoxSizing::BorderBox,
        ..Style::default()
    };
    let half = Style { display: Display::Block, height: Length::Percent(50.0), ..Style::default() };
    // In a 100 high row: a 40 high button, one stretched, one with no height to refer to.
    for (height, align, anonymous, wanted) in [
        (p(40.0), Align::FlexStart, true, (12.5, 15.0)),
        (Length::Auto, Align::Stretch, true, (27.5, 45.0)),
        (Length::Auto, Align::FlexStart, true, (5.0, 0.0)),
        (p(40.0), Align::FlexStart, false, (20.0, 0.0)),
    ] {
        let mut tree = FlexTree::new(Style { align_items: align, ..container(200.0, 100.0) });
        let outer = tree.add(NodeId::ROOT, button(height)).unwrap();
        let block = tree.add(outer, Style { display: Display::Block, shrink: 0.0, anonymous, ..Style::default() }).unwrap();
        let inner = tree.add(block, half.clone()).unwrap();
        let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
        let laid = bounds(&layout, inner);
        assert_eq!((bounds(&layout, block).y + laid.y, laid.height), wanted, "{height:?} {align:?} {anonymous}");
    }
}

/// A button with no line in its content is on its line by its content box's bottom, wherever the content is in it
/// (Chromium 158: 40 high with 10 of padding below, its baseline at 30, not at its centred block's bottom); with one, by
/// that line's.
#[test]
fn a_button_without_a_line_is_aligned_by_its_content_box() {
    for (anonymous, wanted) in [(true, 30.0), (false, 17.5)] {
        let mut tree = FlexTree::new(Style { align_items: Align::Baseline, ..container(200.0, 100.0) });
        let tall = tree.add(NodeId::ROOT, Style { width: p(10.0), height: p(60.0), ..Style::default() }).unwrap();
        let button = tree
            .add(NodeId::ROOT, Style {
                display: Display::Flex,
                direction: FlexDirection::Column,
                justify_content: JustifyContent::Center,
                width: p(40.0),
                height: p(40.0),
                box_sizing: BoxSizing::BorderBox,
                padding: EdgeLengths { bottom: p(10.0), ..EdgeLengths::all(p(0.0)) },
                ..Style::default()
            })
            .unwrap();
        let block = tree.add(button, Style { display: Display::Block, shrink: 0.0, anonymous, ..Style::default() }).unwrap();
        tree.add(block, Style { display: Display::Block, height: p(5.0), ..Style::default() }).unwrap();
        let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
        assert_eq!(bounds(&layout, tall).y + 60.0 - bounds(&layout, button).y, wanted, "{anonymous}");
    }
}

/// Rows that collapse take no spacing in their group, which keeps the one before it (Chromium 152, a `border-spacing` of
/// 3: two groups of a collapsed row each make a table 9 high, one group of two makes it 6; WPT CSS2
/// `row-visibility-002`).
#[test]
fn a_group_of_collapsed_rows_keeps_its_spacing() {
    for (groups, height, last) in [(2, 9.0, 6.0), (1, 6.0, 3.0)] {
        let mut tree = FlexTree::new(Style { display: Display::Block, width: p(200.0), ..Style::default() });
        let spacing = TableStyle { spacing_x: 3.0, spacing_y: 3.0, ..TableStyle::default() };
        let table = tree.add(NodeId::ROOT, Style { display: Display::Table, table: spacing, ..Style::default() }).unwrap();
        let (mut group, mut bottom) = (table, table);
        for index in 0..2 {
            if index < groups {
                group = tree.add(table, Style { display: Display::TableRowGroup, ..Style::default() }).unwrap();
            }
            let track = TableStyle { track_collapsed: true, ..TableStyle::default() };
            bottom = tree.add(group, Style { display: Display::TableRow, table: track, ..Style::default() }).unwrap();
            let cell = tree.add(bottom, Style { display: Display::TableCell, ..Style::default() }).unwrap();
            tree.add(cell, block(Style { width: p(60.0), height: p(50.0), ..Style::default() })).unwrap();
        }
        let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
        assert_eq!(bounds(&layout, table).height, height, "{groups}");
        let top = if group == table { 0.0 } else { bounds(&layout, group).y };
        assert_eq!((top + bounds(&layout, bottom).y, bounds(&layout, bottom).height), (last, 0.0), "{groups}");
    }
}

/// A collapsing table has no padding, for what holds it as for itself (Chromium 152, WPT CSS2
/// `collapsing-border-model-013`: a float around an empty one with a padding of 100 is as wide as its `width`, 100).
#[test]
fn percentage_heights_go_up_through_the_blocks_of_an_old_page() {
    // A block, a float in it and a flex container of auto heights in a box 400 high, each marked but the last.
    let passing = || block(Style { margin_trim: margin_trim::PASSES, ..Style::default() });
    let half = || block(Style { width: p(10.0), height: Length::Percent(50.0), ..Style::default() });
    let mut tree = FlexTree::new(block(container(500.0, 400.0)));
    let outer = tree.add(NodeId::ROOT, passing()).unwrap();
    let float = tree.add(outer, Style { float: Float::Left, ..passing() }).unwrap();
    let inside = tree.add(float, half()).unwrap();
    let plain = tree.add(outer, block(Style::default())).unwrap();
    let nothing = tree.add(plain, half()).unwrap();
    // The offset of a relative box is of its own container's height.
    let moved = tree
        .add(outer, block(Style { position: Position::Relative, height: p(5.0), inset: EdgeLengths { top: Length::Percent(50.0), ..Style::default().inset }, ..Style::default() }))
        .unwrap();
    // A height of its own is what counts.
    let sized = tree.add(NodeId::ROOT, Style { height: p(60.0), ..passing() }).unwrap();
    let within = tree.add(sized, half()).unwrap();
    let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
    assert_eq!([inside, float, nothing, within].map(|node| bounds(&layout, node).height), [200.0, 200.0, 0.0, 30.0]);
    assert_eq!(bounds(&layout, moved).y, 0.0);
}

#[test]
fn a_collapsing_table_s_padding_makes_no_room() {
    for (width, wanted) in [(p(100.0), 100.0), (Length::Auto, 0.0)] {
        let mut tree = FlexTree::new(Style { display: Display::Block, width: p(500.0), ..Style::default() });
        let float = tree.add(NodeId::ROOT, Style { display: Display::Block, float: Float::Left, ..Style::default() }).unwrap();
        let table = tree
            .add(float, Style {
                display: Display::Table,
                width,
                height: p(100.0),
                padding: EdgeLengths::all(p(100.0)),
                table: TableStyle { collapse: true, ..TableStyle::default() },
                ..Style::default()
            })
            .unwrap();
        let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
        assert_eq!((bounds(&layout, float).width, bounds(&layout, table).width), (wanted, wanted), "{width:?}");
    }
}

/// A table in a flex column (Chromium 152): its automatic minimum is its rows, never its own height, and it is never
/// shorter than them.
#[test]
fn a_table_shrinks_in_a_column_down_to_its_rows() {
    for (height, min_height, shrink, expected) in [
        (p(100.0), Length::Auto, 1.0, 40.0),
        (p(100.0), p(70.0), 1.0, 70.0),
        (p(100.0), Length::Auto, 0.0, 100.0),
        (p(30.0), Length::Auto, 1.0, 40.0),
        (Length::Auto, p(0.0), 1.0, 40.0),
    ] {
        let mut tree = FlexTree::new(Style { direction: FlexDirection::Column, ..container(200.0, 20.0) });
        let table = tree
            .add(NodeId::ROOT, Style { display: Display::Table, height, min_height, shrink, ..Style::default() })
            .unwrap();
        let row = tree.add(table, Style { display: Display::TableRow, ..Style::default() }).unwrap();
        let cell = tree.add(row, Style { display: Display::TableCell, ..Style::default() }).unwrap();
        tree.add(cell, block(leaf(10.0, 40.0, Style::default()))).unwrap();
        let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
        assert_eq!(bounds(&layout, table).height, expected, "{height:?} {min_height:?} {shrink}");
    }
}

/// A percentage in a minimum's `calc()` is 0 where the containing block's size is not known, the length beside it counts
/// (Chromium 152, WPT css-values `calc-min-height-block-1`); in a maximum, or alone, it is no limit.
#[test]
fn a_minimum_keeps_its_length_beside_an_unknown_percentage() {
    let calc = |px, percent| Length::Calc { px, percent, nonnegative: true };
    let block = Style { display: Display::Block, ..Style::default() };
    for (min_height, max_height, expected) in [
        (calc(25.0, 50.0), Length::Auto, 25.0),
        (Length::Percent(50.0), Length::Auto, 10.0),
        (Length::Bounded { bound: Bound::Max, px: 0.0, percent: 50.0, limit: 30.0, nonnegative: true }, Length::Auto, 30.0),
        (Length::Auto, calc(5.0, 50.0), 10.0),
    ] {
        let mut tree = FlexTree::new(Style { width: p(100.0), ..block });
        let inner = tree.add(NodeId::ROOT, Style { min_height, max_height, ..block }).unwrap();
        tree.add(inner, Style { height: p(10.0), ..block }).unwrap();
        let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
        equal(expected, layout.node(inner).bounds.height);
    }
}

/// A size-contained block that a minimum height makes higher keeps its last child's bottom margin to itself; without a
/// limit it goes on below the block (WPT css-contain `contain-size-min-height-margin-001`, Chromium's
/// `block_layout_algorithm.cc`: the end margin strut is dropped where the height is not the intrinsic one).
#[test]
fn a_minimum_height_parts_a_contained_child_s_margin() {
    let block = Style { display: Display::Block, ..Style::default() };
    for (min_height, next) in [(p(50.0), 57.0), (Length::Auto, 100.0)] {
        let mut tree = FlexTree::new(Style { width: p(100.0), ..block });
        let margin = |bottom| EdgeLengths { bottom: p(bottom), ..EdgeLengths::all(p(0.0)) };
        let held = tree.add(NodeId::ROOT, Style { contain: contain::SIZE, min_height, margin: margin(7.0), ..block }).unwrap();
        tree.add(held, Style { height: p(60.0), margin: margin(100.0), ..block }).unwrap();
        let after = tree.add(NodeId::ROOT, Style { height: p(50.0), ..block }).unwrap();
        let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
        equal(next, layout.node(after).bounds.y);
    }
}

/// A box whose height its ratio gives drops its last child's bottom margin, neither in it nor after it (Edge 159, WPT
/// css-sizing `aspect-ratio/block-aspect-ratio-with-margin-collapsing-003` and `-004`); padding keeps it inside.
#[test]
fn a_ratio_height_drops_the_last_childs_margin() {
    let block = Style { display: Display::Block, ..Style::default() };
    for (ratio, child, bottom, expected) in [(2.0, 25.0, 0.0, 50.0), (4.0, 50.0, 0.0, 50.0), (4.0, 50.0, 10.0, 160.0)] {
        let mut tree = FlexTree::new(Style { width: p(100.0), ..block });
        let padding = EdgeLengths { bottom: p(bottom), ..EdgeLengths::all(p(0.0)) };
        let boxed = tree.add(NodeId::ROOT, Style { width: p(100.0), aspect_ratio: Some(ratio), padding, ..block }).unwrap();
        let margin = EdgeLengths { bottom: p(100.0), ..EdgeLengths::all(p(0.0)) };
        tree.add(boxed, Style { height: p(child), margin, ..block }).unwrap();
        let next = tree.add(NodeId::ROOT, Style { height: p(50.0), ..block }).unwrap();
        let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
        assert_eq!((bounds(&layout, boxed).height, bounds(&layout, next).y), (expected, expected), "{ratio} {child} {bottom}");
    }
}

/// `stretch` leaves room for the margins across its container's lines, and along its block axis for those its container's
/// border keeps in, whichever way the box's own lines go (Edge 159, WPT css-sizing `stretch/block-height-007` and
/// `-008`).
#[test]
fn a_stretched_box_across_its_containers_lines_keeps_their_margins() {
    use crate::flex::WritingMode::{HorizontalTb, VerticalRl};
    let block = Style { display: Display::Block, ..Style::default() };
    let margin = EdgeLengths { top: p(1.0), right: p(3.0), bottom: p(5.0), left: p(7.0) };
    for (outer, inner, width, height, expected) in [
        (HorizontalTb, HorizontalTb, p(20.0), Length::Stretch, (20.0, 49.0)),
        (HorizontalTb, VerticalRl, p(20.0), Length::Stretch, (20.0, 49.0)),
        (HorizontalTb, VerticalRl, Length::Stretch, p(20.0), (40.0, 20.0)),
        (VerticalRl, HorizontalTb, p(20.0), Length::Stretch, (20.0, 44.0)),
        (VerticalRl, HorizontalTb, Length::Stretch, p(20.0), (50.0, 20.0)),
    ] {
        let mut tree = FlexTree::new(Style { width: p(200.0), writing_mode: outer, ..block });
        let mid = tree.add(NodeId::ROOT, Style { writing_mode: outer, ..block }).unwrap();
        let border = Edges { top: 5.0, ..Edges::default() };
        let boxed = tree.add(mid, Style { width: p(50.0), height: p(50.0), border, writing_mode: outer, ..block }).unwrap();
        let child = tree.add(boxed, Style { width, height, margin, writing_mode: inner, ..block }).unwrap();
        let layout = compute_layout(&tree, Constraints { width: Some(200.0), height: Some(400.0) }, None).unwrap();
        let laid = bounds(&layout, child);
        assert_eq!((laid.width, laid.height), expected, "{outer:?} {inner:?} {width:?} {height:?}");
    }
}

/// A block of automatic height in a cell does not hand the cell's height to the percentages in it, as a quirks page's
/// other blocks do (Edge 159, WPT css-tables `percentages-grandchildren-quirks-mode-001`).
#[test]
fn a_cells_height_stops_at_its_children() {
    let block = Style { display: Display::Block, ..Style::default() };
    for (display, expected) in [(Display::TableCell, 0.0), (Display::Block, 100.0)] {
        let mut tree = FlexTree::new(Style { width: p(100.0), ..block });
        let outer = tree.add(NodeId::ROOT, Style { display, height: p(100.0), ..Style::default() }).unwrap();
        let mid = tree.add(outer, Style { width: p(100.0), margin_trim: margin_trim::PASSES, ..block }).unwrap();
        let inner = tree.add(mid, Style { height: Length::Percent(100.0), ..block }).unwrap();
        let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
        assert_eq!(bounds(&layout, inner).height, expected, "{display:?}");
    }
}

/// A size-contained box's ratio height takes no minimum from what it holds (Edge 159, WPT css-contain
/// `contain-size-014`).
#[test]
fn a_contained_box_keeps_its_ratio_height() {
    let block = Style { display: Display::Block, ..Style::default() };
    for (contain, expected) in [(0, 200.0), (contain::BLOCK_SIZE, 100.0)] {
        let mut tree = FlexTree::new(Style { width: p(300.0), ..block });
        let boxed = tree.add(NodeId::ROOT, Style { width: p(100.0), aspect_ratio: Some(1.0), contain, ..block }).unwrap();
        tree.add(boxed, Style { height: p(200.0), ..block }).unwrap();
        let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
        assert_eq!(bounds(&layout, boxed).height, expected, "{contain}");
    }
}

/// The automatic minimum of a vertical item in a row is its lines' block size, not its longest word's length (Edge 159,
/// WPT css-flexbox `intrinsic-width-orthogonal-writing-mode`), and a vertical table's own width is none of its own
/// (`table-as-item-specified-width-vertical`).
#[test]
fn an_item_across_its_rows_lines_is_no_less_than_its_block_size() {
    struct Line;
    impl ContentMeasurer for Line {
        fn measure(&mut self, _: NodeId, _: MeasureRequest) -> Size {
            Size { width: 64.0, height: 20.0 }
        }
    }
    let mode = crate::flex::WritingMode::VerticalLr;
    for (display, width, basis, expected) in [(Display::Block, Length::Auto, Length::Auto, 20.0), (Display::Table, p(500.0), p(100.0), 100.0)] {
        let mut tree = FlexTree::new(Style { align_items: Align::FlexStart, ..container(300.0, 200.0) });
        let style = Style { display, width, basis, shrink: 0.0, writing_mode: mode, ..Style::default() };
        // A line of its own, 64 long and 20 across; an empty table.
        let item = if display == Display::Block { tree.add_measured(NodeId::ROOT, style) } else { tree.add(NodeId::ROOT, style) }.unwrap();
        let layout = compute_layout(&tree, Constraints { width: Some(300.0), height: Some(200.0) }, Some(&mut Line)).unwrap();
        assert_eq!(bounds(&layout, item).width, expected, "{display:?}");
    }
}

/// A compressible field's percentage counts for nothing in its automatic minimum, the length beside it does (Edge 159, WPT
/// css-flexbox `flex-item-compressible-001`).
#[test]
fn a_compressible_field_keeps_the_length_beside_its_percentage() {
    for (width, expected) in [(Length::Percent(100.0), 100.0), (Length::Calc { px: 140.0, percent: 100.0, nonnegative: true }, 140.0)] {
        let mut tree = FlexTree::new(container(300.0, 40.0));
        tree.add(NodeId::ROOT, Style { basis: p(200.0), shrink: 0.0, ..Style::default() }).unwrap();
        let item = tree.add(NodeId::ROOT, Style { width, compressible: true, ..Style::default() }).unwrap();
        let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
        assert_eq!(bounds(&layout, item).width, expected, "{width:?}");
    }
}

/// The page zoomed: its lengths are cut to 64ths of the screen's pixels, as Edge 159 gives them back (a box at 8 px is at
/// 7.986 at 90 % and 7.997 at 110 %, a line of 19.5 px 19.489 high at 110 %), a length so cut is cut to itself, and at 100 %
/// all is as without a zoom.
#[test]
fn a_zoomed_page_is_laid_out_in_the_units_of_its_zoom() {
    use super::style::{in_units, layout_unit, of_units, percent_unit};
    let still: Vec<f64> = [8.0, 33.999, 19.5, 0.3].map(layout_unit).to_vec();
    assert_eq!(still, [8.0, 33.984375, 19.5, 0.296875]);
    let near = |a: f64, b: f64| assert!((a - b).abs() < 0.0006, "{a}, not {b}");
    for (zoom, eight, line) in [(0.9, 7.986, 19.497), (1.1, 7.997, 19.489), (1.25, 8.0, 19.5), (1.5, 8.0, 19.5), (2.0, 8.0, 19.5)] {
        crate::text::set_zoom(f64::from(zoom as f32));
        near(layout_unit(8.0), eight);
        near(layout_unit(19.5), line);
        for units in (0..200_000).step_by(37) {
            let length = of_units(f64::from(units));
            assert_eq!(in_units(length), f64::from(units), "at {zoom}");
            assert_eq!(layout_unit(length), length, "{units} at {zoom}");
            assert_eq!(percent_unit(length, 100.0), length);
        }
    }
    crate::text::set_zoom(1.0);
    assert_eq!([8.0, 33.999, 19.5, 0.3].map(layout_unit).to_vec(), still);
}

/// `flex-wrap: wrap-reverse balance`: the lines of `balance`, the first at the bottom (Edge 159, WPT css-flexbox
/// `balance/balance-003`: four 25 px items 10 apart in 100 are two lines of two).
#[test]
fn balanced_lines_stack_in_reverse() {
    let places = |wrap: FlexWrap| {
        let root = Style { wrap, row_gap: p(10.0), column_gap: p(10.0), width: p(100.0), height: Length::Auto, ..Style::default() };
        let (layout, ids) = flex(root, &[leaf(25.0, 25.0, Style::default()); 4]);
        ids.iter().map(|&id| (bounds(&layout, id).x, bounds(&layout, id).y)).collect::<Vec<_>>()
    };
    assert_eq!(places(FlexWrap::Balance), [(0.0, 0.0), (35.0, 0.0), (0.0, 35.0), (35.0, 35.0)]);
    assert_eq!(places(FlexWrap::BalanceReverse), [(0.0, 35.0), (35.0, 35.0), (0.0, 0.0), (35.0, 0.0)]);
}

/// An automatic minimum is 0 along the axis its item scrolls on, and its content's along one it only clips (Edge 159, WPT
/// css-flexbox `flex-minimum-size-single-axis-scroll-container`).
#[test]
fn an_item_that_scrolls_across_its_row_keeps_its_minimum_along_it() {
    for (direction, x, y, expected) in [
        (FlexDirection::Row, Overflow::Hidden, Overflow::Clip, 0.0),
        (FlexDirection::Row, Overflow::Clip, Overflow::Hidden, 100.0),
        (FlexDirection::Column, Overflow::Clip, Overflow::Hidden, 0.0),
        (FlexDirection::Column, Overflow::Hidden, Overflow::Clip, 100.0),
    ] {
        let row = direction == FlexDirection::Row;
        let mut tree = FlexTree::new(Style { direction, align_items: Align::FlexStart, ..if row { container(0.0, 200.0) } else { container(200.0, 0.0) } });
        let item = tree.add(NodeId::ROOT, Style { display: Display::Block, overflow: x, overflow_y: Some(y), ..Style::default() }).unwrap();
        tree.add(item, Style { display: Display::Block, ..container(100.0, 100.0) }).unwrap();
        let laid = bounds(&compute_layout(&tree, Constraints::default(), None).unwrap(), item);
        assert_eq!(if row { laid.width } else { laid.height }, expected, "{direction:?} {x:?} {y:?}");
    }
}

/// An item whose baseline is past its own end does not make its line larger (Edge 159, WPT css-flexbox
/// `baseline-outside-flex-item`).
#[test]
fn a_baseline_past_its_items_end_leaves_the_line_its_size() {
    let mut tree = FlexTree::new(Style { align_items: Align::Baseline, width: p(100.0), ..Style::default() });
    let item = tree.add(NodeId::ROOT, Style { display: Display::Block, ..container(100.0, 100.0) }).unwrap();
    let margin = EdgeLengths { top: p(200.0), ..EdgeLengths::all(p(0.0)) };
    tree.add_measured(item, Style { display: Display::Block, margin, ..Style::default() }).unwrap();
    let layout = compute_layout(&tree, Constraints::default(), Some(&mut Baselined)).unwrap();
    assert_eq!((bounds(&layout, NodeId::ROOT).height, bounds(&layout, item).y), (100.0, 0.0));
}

/// A minimum height that makes a size-contained block higher drops its last child's bottom margin (Edge 159, WPT
/// css-contain `contain-size-min-height-margin-001`).
#[test]
fn a_contained_blocks_minimum_height_drops_the_margin_at_its_end() {
    let block = Style { display: Display::Block, ..Style::default() };
    let mut tree = FlexTree::new(Style { width: p(100.0), ..block });
    let boxed = tree.add(NodeId::ROOT, Style { contain: contain::BLOCK_SIZE, min_height: p(50.0), ..block }).unwrap();
    tree.add(boxed, Style { height: p(60.0), margin: EdgeLengths { bottom: p(100.0), ..EdgeLengths::all(p(0.0)) }, ..block }).unwrap();
    let next = tree.add(NodeId::ROOT, Style { height: p(50.0), ..block }).unwrap();
    let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
    assert_eq!((bounds(&layout, boxed).height, bounds(&layout, next).y), (50.0, 50.0));
}

/// A replaced box's percentage height in a cell is of the cell's own height, whatever its row's, and gives the cell its
/// width; another box's is of the height its row gives the cell (Edge 159, probed).
#[test]
fn a_replaced_boxs_percentage_is_of_its_cells_own_height() {
    let block = Style { display: Display::Block, ..Style::default() };
    for (replaced, beside, min_height, expected) in [
        (true, 0.0, Length::Auto, (100.0, 100.0, 100.0)),
        (true, 150.0, Length::Auto, (100.0, 150.0, 100.0)),
        (true, 150.0, p(80.0), (160.0, 160.0, 160.0)),
        (false, 150.0, Length::Auto, (40.0, 150.0, 300.0)),
    ] {
        let mut tree = FlexTree::new(Style { width: p(500.0), ..block });
        let table = tree.add(NodeId::ROOT, Style { display: Display::Table, ..Style::default() }).unwrap();
        let row = tree.add(table, Style { display: Display::TableRow, ..Style::default() }).unwrap();
        let cell = tree.add(row, Style { display: Display::TableCell, height: p(50.0), min_height, ..Style::default() }).unwrap();
        let height = Length::Percent(200.0);
        let boxed = if replaced {
            let boxed = tree.add_measured(cell, Style { height, aspect_ratio: Some(1.0), ..block }).unwrap();
            tree.set_replaced(boxed).unwrap();
            boxed
        } else {
            tree.add(cell, Style { width: p(40.0), height, ..block }).unwrap()
        };
        let other = tree.add(row, Style { display: Display::TableCell, ..Style::default() }).unwrap();
        tree.add(other, Style { height: p(beside), ..block }).unwrap();
        let layout = compute_layout(&tree, Constraints::default(), Some(&mut Picture(40.0, 40.0))).unwrap();
        assert_eq!((bounds(&layout, cell).width, bounds(&layout, cell).height, bounds(&layout, boxed).height), expected, "{replaced} {beside} {min_height:?}");
    }
}

/// An absolute box in a flex container of another writing mode than its containing block is at its place in the flex
/// container's own axes (Edge 159, WPT css-flexbox `abspos/flex-abspos-align-self-safe-outer-cb-003.tentative`: centered
/// across a vertical container's lines, at their start along them).
#[test]
fn an_absolute_box_of_a_vertical_flex_container_is_placed_in_its_axes() {
    let mode = crate::flex::WritingMode::VerticalRl;
    for (direction, expected) in [(FlexDirection::Row, (-2.0, 3.0)), (FlexDirection::Column, (-7.0, 8.0))] {
        let mut tree = FlexTree::new(Style { display: Display::Block, position: Position::Relative, width: p(200.0), ..Style::default() });
        let margin = EdgeLengths { left: p(100.0), ..EdgeLengths::all(p(0.0)) };
        let outer = tree
            .add(NodeId::ROOT, Style { direction, margin, border: Edges::all(3.0), writing_mode: mode, position: Position::Static, ..container(50.0, 50.0) })
            .unwrap();
        let boxed = tree
            .add(outer, Style { position: Position::Absolute, align_self: Align::Center, ..container(60.0, 40.0) })
            .unwrap();
        let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
        let laid = bounds(&layout, boxed);
        assert_eq!((laid.x, laid.y), expected, "{direction:?}");
    }
}

/// A table's minimum height, through its ratio, makes it that much wider (Edge 159, WPT css-sizing
/// `aspect-ratio/table-element-intrinsic-contribution-001`), within its own maximum.
#[test]
fn a_tables_minimum_height_widens_it_through_its_ratio() {
    let block = Style { display: Display::Block, ..Style::default() };
    for (max_width, expected) in [(Length::Auto, 200.0), (p(150.0), 150.0)] {
        let mut tree = FlexTree::new(Style { width: p(500.0), ..block });
        let table = tree
            .add(NodeId::ROOT, Style { display: Display::Table, aspect_ratio: Some(2.0), min_height: p(100.0), max_width, ..Style::default() })
            .unwrap();
        let row = tree.add(table, Style { display: Display::TableRow, ..Style::default() }).unwrap();
        let cell = tree.add(row, Style { display: Display::TableCell, ..Style::default() }).unwrap();
        tree.add(cell, Style { width: p(10.0), height: p(10.0), ..block }).unwrap();
        let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
        assert_eq!((bounds(&layout, table).width, bounds(&layout, table).height), (expected, 100.0), "{max_width:?}");
    }
}

/// A size-contained box decides its automatic scrollbars at its contained height, and its limits bound its scrollbar with
/// its content (Edge 159, probed around 100 x 100 with bars of 15; WPT css-contain `contain-size-block-002`, `-003`).
#[test]
fn a_contained_scrollers_bars_go_by_its_contained_size() {
    let block = Style { display: Display::Block, ..Style::default() };
    for (overflow, intrinsic, min_height, expected) in [
        (Overflow::Auto, Length::Auto, Length::Auto, (0.0, 0.0)),
        (Overflow::Auto, p(30.0), Length::Auto, (45.0, 45.0)),
        (Overflow::Scroll, Length::Auto, Length::Auto, (15.0, 15.0)),
        (Overflow::Scroll, Length::Auto, p(30.0), (15.0, 30.0)),
    ] {
        let mut tree = FlexTree::new(Style { width: p(500.0), ..block });
        let scroller = Style {
            float: Float::Left,
            overflow,
            scrollbar_width: 15.0,
            contain: contain::INLINE_SIZE | contain::BLOCK_SIZE,
            contain_intrinsic_width: intrinsic,
            contain_intrinsic_height: intrinsic,
            min_height,
            ..block
        };
        let boxed = tree.add(NodeId::ROOT, scroller).unwrap();
        tree.add(boxed, Style { width: p(100.0), height: p(100.0), ..block }).unwrap();
        let laid = bounds(&compute_layout(&tree, Constraints::default(), None).unwrap(), boxed);
        assert_eq!((laid.width, laid.height), expected, "{overflow:?} {intrinsic:?} {min_height:?}");
    }
}

// ───────────────────────── a grid's content height, at the width it has ─────────────────────────

/// A 200 wide column around `wrap` around a grid of two `1fr` columns, whose first item holds five boxes of 20 on wrapping
/// lines and gives no width of its own (`container-type: inline-size`): the heights of the column and of the grid.
fn column_around_a_grid(grid: Style, wrap: Option<Style>) -> (f64, f64) {
    let mut tree = FlexTree::new(Style { display: Display::Flex, direction: FlexDirection::Column, width: p(200.0), ..Style::default() });
    let outer = wrap.map_or(NodeId::ROOT, |style| tree.add(NodeId::ROOT, style).unwrap());
    let grid = tree.add(outer, Style { display: Display::Grid, ..grid }).unwrap();
    tree.set_grid_text(grid, "minmax(0,1fr) minmax(0,1fr)").unwrap();
    let lines = Style { display: Display::Flex, wrap: FlexWrap::Wrap, contain: contain::INLINE_SIZE, ..Style::default() };
    let lines = tree.add(grid, lines).unwrap();
    for _ in 0..5 {
        tree.add(lines, leaf(20.0, 10.0, Style { shrink: 0.0, ..Style::default() })).unwrap();
    }
    tree.add(grid, leaf(5.0, 10.0, Style::default())).unwrap();
    let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
    (bounds(&layout, NodeId::ROOT).height, bounds(&layout, grid).height)
}

/// The least height of a column's item is its content's at the width it is stretched to: a grid there was measured as wide
/// as its content, narrower when that content says no width (stripe.com: 22,401 px high for Chromium's 15,150).
#[test]
fn a_grid_that_fills_its_container_is_measured_at_that_width() {
    let block = || Style { display: Display::Block, ..Style::default() };
    assert_eq!(column_around_a_grid(Style::default(), None), (10.0, 10.0));
    assert_eq!(column_around_a_grid(Style::default(), Some(block())), (10.0, 10.0));
    // Margins and a maximum are taken out of it: 80 wide columns, four boxes a line, then 50, two a line.
    let margins = Style { margin: EdgeLengths { left: p(40.0), ..EdgeLengths::all(p(0.0)) }, ..Style::default() };
    assert_eq!(column_around_a_grid(margins.clone(), None), (20.0, 20.0));
    assert_eq!(column_around_a_grid(margins, Some(block())), (20.0, 20.0));
    let narrow = Style { max_width: p(100.0), ..Style::default() };
    assert_eq!(column_around_a_grid(narrow, Some(block())), (30.0, 30.0));
    // One that fits its content does: two columns of 5, a box a line.
    let start = Style { align_self: Align::FlexStart, ..Style::default() };
    assert_eq!(column_around_a_grid(start, None), (50.0, 50.0));
}

/// One whose lines are across its container's fits its content (WPT css-grid
/// `column-auto-placed-subgrid-inherited-tracks-001`, `grid-lanes` not read, as in Chromium 152): beside a 50 by 100 box, a
/// vertical grid whose square is as high as the grid is nothing wide.
#[test]
fn a_grid_across_its_container_is_not_measured_at_its_room() {
    let mut tree = FlexTree::new(Style { display: Display::Block, width: p(1000.0), height: p(1000.0), ..Style::default() });
    let fitted = tree.add(NodeId::ROOT, Style { display: Display::Block, position: Position::Absolute, ..Style::default() }).unwrap();
    tree.add(fitted, Style { display: Display::Block, width: p(50.0), height: p(100.0), ..Style::default() }).unwrap();
    let grid = tree.add(fitted, Style { display: Display::Grid, writing_mode: WritingMode::VerticalRl, ..Style::default() }).unwrap();
    tree.add(grid, Style { display: Display::Block, height: Length::Percent(100.0), aspect_ratio: Some(1.0), ..Style::default() }).unwrap();
    let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
    assert_eq!((bounds(&layout, fitted).width, bounds(&layout, grid).width), (50.0, 0.0));
}

/// A fixed child of a grid that contains absolute boxes starts in the area its lines name, the padding box where they name
/// none (WPT css-grid `abspos/grid-fixedpos-static-position-not-containing-block`); of any other grid, at its content box.
#[test]
fn a_fixed_child_starts_in_its_area_of_a_positioned_grid() {
    let place = |position: Position, line: GridLine, align: Align| {
        let mut tree = FlexTree::new(Style { display: Display::Block, width: p(500.0), height: p(500.0), ..Style::default() });
        let around = |size: f64| EdgeLengths { left: p(size), right: p(size), top: p(size), bottom: p(size) };
        let grid = Style {
            display: Display::Grid,
            position,
            margin: around(40.0),
            border: Edges { left: 10.0, right: 10.0, top: 10.0, bottom: 10.0 },
            padding: around(20.0),
            align_items: align,
            ..Style::default()
        };
        let grid = tree.add(NodeId::ROOT, grid).unwrap();
        tree.set_grid_text(grid, "50px 50px\050px 50px").unwrap();
        let mut fixed = Style { display: Display::Block, position: Position::Fixed, width: p(10.0), height: p(10.0), ..Style::default() };
        (fixed.grid.column_start, fixed.grid.row_start) = (line, line);
        let fixed = tree.add(grid, fixed).unwrap();
        let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
        // (From the grid's border box.)
        (bounds(&layout, fixed).x, bounds(&layout, fixed).y)
    };
    let second = GridLine::Line { number: 2, named: false };
    assert_eq!(place(Position::Relative, second, Align::Stretch), (80.0, 80.0));
    assert_eq!(place(Position::Relative, second, Align::FlexEnd), (80.0, 140.0));
    assert_eq!(place(Position::Relative, GridLine::Auto, Align::Stretch), (10.0, 10.0));
    assert_eq!(place(Position::Static, second, Align::Stretch), (30.0, 30.0));
}

/// A replaced box's keyword limits (Edge 159, probed around a canvas of 100 x 40 or 50 x 50): its content's own size, a
/// minimum over a maximum, and in the min-content width of its container whatever percentage it has (Edge 158 left it out:
/// WPT css-sizing `replaced-percent-min-width-max-content`, `replaced-aspect-ratio-stretch-fit-003`,
/// `keyword-sizes-for-intrinsic-contributions-002`).
#[test]
fn a_replaced_boxs_keyword_limits_are_its_contents() {
    let half = Length::Percent(50.0);
    let laid = |outer: Style, item: Style, natural: (f64, f64)| {
        let mut tree = FlexTree::new(Style { display: Display::Block, width: p(500.0), ..Style::default() });
        let outer = tree.add(NodeId::ROOT, outer).unwrap();
        let picture = tree.add_measured(outer, Style { aspect_ratio: Some(natural.0 / natural.1), replaced: true, ..item }).unwrap();
        tree.set_replaced(picture).unwrap();
        let layout = compute_layout(&tree, Constraints::default(), Some(&mut Picture(natural.0, natural.1))).unwrap();
        let (outer, picture) = (bounds(&layout, outer), bounds(&layout, picture));
        (outer.width, picture.width, picture.height)
    };
    for display in [Display::Block, Display::Flex] {
        let outer = Style { display, width: Length::MinContent, align_items: Align::FlexStart, ..Style::default() };
        for keyword in [Length::MinContent, Length::MaxContent, Length::FitContent] {
            let item = Style { display: Display::Block, min_width: keyword, ..Style::default() };
            assert_eq!(laid(outer, Style { width: half, ..item }, (100.0, 40.0)), (100.0, 100.0, 40.0), "{display:?} width {keyword:?}");
            assert_eq!(laid(outer, Style { max_width: half, ..item }, (100.0, 40.0)), (100.0, 100.0, 40.0), "{display:?} max-width {keyword:?}");
        }
        let plain = Style { display: Display::Block, width: half, ..Style::default() };
        assert_eq!(laid(outer, plain, (100.0, 40.0)), (0.0, 0.0, 0.0), "{display:?}");
        let tall = Style { display: Display::Block, height: p(100.0), max_height: Length::MaxContent, ..Style::default() };
        assert_eq!(laid(outer, tall, (50.0, 50.0)), (50.0, 50.0, 50.0), "{display:?} max-height");
    }
}

/// A row that fits its content is as wide as its items' contributions, not as their flex bases (Edge 159, probed; WPT
/// css-flexbox `flex-basis-min-content-dynamic-001`, `intrinsic-size/row-005`).
#[test]
fn a_floated_row_is_as_wide_as_its_items_contribute() {
    let block = Style { display: Display::Block, ..Style::default() };
    for (grow, shrink, basis, width, expected) in [
        (1.0, 1.0, p(200.0), Length::Auto, 100.0),
        (1.0, 1.0, p(200.0), p(50.0), 50.0),
        (0.0, 1.0, p(200.0), p(50.0), 50.0),
        (1.0, 1.0, p(50.0), p(200.0), 200.0),
        (1.0, 0.0, p(200.0), p(50.0), 200.0),
        (0.0, 0.0, p(200.0), p(50.0), 200.0),
        (0.0, 0.0, Length::MinContent, p(50.0), 50.0),
        (0.0, 0.0, Length::MinContent, p(150.0), 150.0),
    ] {
        let mut tree = FlexTree::new(Style { width: p(1000.0), ..block });
        let row = tree.add(NodeId::ROOT, Style { float: Float::Left, ..Style::default() }).unwrap();
        let item = tree.add(row, Style { grow, shrink, basis, width, ..block }).unwrap();
        tree.add(item, Style { width: p(100.0), height: p(10.0), ..block }).unwrap();
        let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
        assert_eq!(bounds(&layout, row).width, expected, "{grow} {shrink} {basis:?} {width:?}");
    }
}

/// A row group without rows counts its own height in its table, and shares a taller one; a table without a cell has no
/// spacing (Edge 159, probed; WPT css-tables `tentative/tbody-height-redistribution`).
#[test]
fn a_row_group_without_rows_has_its_height() {
    let part = |display| Style { display, ..Style::default() };
    for (table_height, rows, group_height, expected) in [
        (Length::Auto, true, p(20.0), (55.0, 15.0, 20.0)),
        (p(100.0), true, p(20.0), (100.0, 50.0, 20.0)),
        (p(100.0), true, Length::Percent(50.0), (100.0, 35.0, 35.0)),
        (Length::Auto, false, Length::Auto, (0.0, 0.0, 0.0)),
    ] {
        let mut tree = FlexTree::new(Style { display: Display::Block, width: p(500.0), ..Style::default() });
        let spacing = TableStyle { spacing_x: 6.0, spacing_y: 10.0, ..TableStyle::default() };
        let table = tree.add(NodeId::ROOT, Style { height: table_height, table: spacing, ..part(Display::Table) }).unwrap();
        let body = tree.add(table, part(Display::TableRowGroup)).unwrap();
        let row = tree.add(body, part(Display::TableRow)).unwrap();
        if rows {
            let cell = tree.add(row, part(Display::TableCell)).unwrap();
            tree.add(cell, Style { width: p(20.0), height: p(15.0), ..part(Display::Block) }).unwrap();
        }
        let empty = tree.add(table, Style { height: group_height, ..part(Display::TableRowGroup) }).unwrap();
        let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
        let heights = [table, body, empty].map(|node| bounds(&layout, node).height);
        assert_eq!((heights[0], heights[1], heights[2]), expected, "{table_height:?} {rows} {group_height:?}");
    }
}

/// A percentage height in a cell is counted where the cell aligns what it holds (Edge 159, probed on 112 cases; WPT
/// css-tables `tentative/td-box-sizing-003`): `height: 100%` fills the cell, half of it is centered or at the bottom, in
/// a layout answered from the cache too.
#[test]
fn a_cell_aligns_its_percentage_heights_as_laid_out() {
    let block = Style { display: Display::Block, ..Style::default() };
    for (align, percent, expected) in [
        (VerticalAlign::Middle, 100.0, 0.0),
        (VerticalAlign::Bottom, 100.0, 0.0),
        (VerticalAlign::Middle, 50.0, 25.0),
        (VerticalAlign::Bottom, 50.0, 50.0),
        (VerticalAlign::Top, 50.0, 0.0),
    ] {
        let mut tree = FlexTree::new(Style { width: p(500.0), ..block });
        let table = tree.add(NodeId::ROOT, Style { display: Display::Table, ..Style::default() }).unwrap();
        let row = tree.add(table, Style { display: Display::TableRow, ..Style::default() }).unwrap();
        let cell = tree.add(row, Style { display: Display::TableCell, height: p(100.0), vertical_align: align, ..Style::default() }).unwrap();
        let half = tree.add(cell, Style { height: Length::Percent(percent), ..block }).unwrap();
        tree.add(half, Style { width: p(10.0), height: p(20.0), ..block }).unwrap();
        let mut workspace = pass::Workspace::default();
        for pass in 0..2 {
            let layout = compute_layout_in(&mut workspace, &tree, Constraints::default(), None).unwrap();
            assert_eq!((bounds(&layout, half).y, bounds(&layout, half).height), (expected, percent), "{align:?} {percent} pass {pass}");
        }
    }
}

/// Rows that fit their content in each other are laid out a number of times that grows with their depth, not one that doubles
/// at each level: twice as many levels, about twice as many layouts (`items_share_width`).
#[test]
fn nested_rows_that_fit_their_content_are_not_laid_out_exponentially() {
    // (Eighty boxes deep: past a test thread's 2 MiB in a debug build.)
    let size = if cfg!(debug_assertions) { 4 << 20 } else { 1 << 20 };
    let worker = std::thread::Builder::new().stack_size(size).spawn(deep_nested_rows_that_fit_their_content_are_not_laid_out_exponentially).unwrap();
    if let Err(panic) = worker.join() {
        std::panic::resume_unwind(panic);
    }
}

fn deep_nested_rows_that_fit_their_content_are_not_laid_out_exponentially() {
    let block = Style { display: Display::Block, ..Style::default() };
    let layouts = |levels: usize, float: Float, basis: Length, width: Length| {
        let mut tree = FlexTree::new(Style { width: p(1000.0), ..block });
        let mut at = NodeId::ROOT;
        for _ in 0..levels {
            let row = tree.add(at, Style { float, ..Style::default() }).unwrap();
            at = tree.add(row, Style { grow: 1.0, shrink: 1.0, basis, width, ..block }).unwrap();
            let beside = tree.add(row, Style { basis: p(30.0), ..block }).unwrap();
            tree.add(beside, Style { width: p(5.0), height: p(5.0), ..block }).unwrap();
        }
        tree.add(at, Style { width: p(60.0), height: p(5.0), ..block }).unwrap();
        let mut workspace = pass::Workspace::default();
        compute_layout_in(&mut workspace, &tree, Constraints::default(), None).unwrap();
        workspace.layout_entry_count()
    };
    for float in [Float::Left, Float::None] {
        for (basis, width) in [(p(200.0), Length::Auto), (Length::MinContent, p(50.0)), (Length::Percent(0.0), Length::Auto), (Length::Auto, Length::Auto)] {
            let (few, many) = (layouts(20, float, basis, width), layouts(40, float, basis, width));
            assert!(many <= few * 5 / 2, "{float:?} {basis:?} {width:?}: {few} then {many}");
        }
    }
}

/// `scrollbar-gutter: stable` keeps a scrollbar's room in a scroll container without one, `both-edges` as much before its
/// content; a box that does not scroll keeps none (Edge 159, probed on 218 cases; WPT css-overflow `scrollbar-gutter-*`).
#[test]
fn a_stable_gutter_keeps_a_scrollbars_room() {
    let block = Style { display: Display::Block, ..Style::default() };
    let (none, stable) = (ScrollbarGutter::default(), ScrollbarGutter { stable: true, both_edges: false, on_right: false });
    let both = ScrollbarGutter { stable: true, both_edges: true, on_right: false };
    for (overflow, gutter, tall, expected) in [
        (Overflow::Auto, none, 10.0, (0.0, 100.0)),
        (Overflow::Auto, stable, 10.0, (0.0, 85.0)),
        (Overflow::Auto, stable, 200.0, (0.0, 85.0)),
        (Overflow::Hidden, stable, 10.0, (0.0, 85.0)),
        (Overflow::Scroll, stable, 10.0, (0.0, 85.0)),
        (Overflow::Auto, both, 10.0, (15.0, 70.0)),
        (Overflow::Auto, both, 200.0, (15.0, 70.0)),
        (Overflow::Visible, both, 10.0, (0.0, 100.0)),
        (Overflow::Clip, both, 10.0, (0.0, 100.0)),
    ] {
        let mut tree = FlexTree::new(Style { width: p(500.0), ..block });
        let scroller = Style { width: p(100.0), height: p(60.0), overflow, scrollbar_width: 15.0, scrollbar_gutter: gutter, position: Position::Relative, ..block };
        let scroller = tree.add(NodeId::ROOT, scroller).unwrap();
        let content = tree.add(scroller, Style { height: p(tall), ..block }).unwrap();
        let zero = Length::Points(0.0);
        let absolute = tree
            .add(scroller, Style { position: Position::Absolute, inset: EdgeLengths { left: zero, right: zero, top: zero, bottom: Length::Auto }, height: p(5.0), ..block })
            .unwrap();
        // Around its content, one that fits it is wider by them.
        let fitted = tree.add(NodeId::ROOT, Style { float: Float::Left, overflow, scrollbar_width: 15.0, scrollbar_gutter: gutter, ..block }).unwrap();
        tree.add(fitted, Style { width: p(20.0), height: p(10.0), ..block }).unwrap();
        let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
        for node in [content, absolute] {
            assert_eq!((bounds(&layout, node).x, bounds(&layout, node).width), expected, "{overflow:?} {gutter:?} {tall}");
        }
        if overflow != Overflow::Scroll {
            assert_eq!(bounds(&layout, fitted).width, 120.0 - expected.1, "{overflow:?} {gutter:?}");
        }
    }
}

/// A box whose lines run right to left has its vertical bar on its left, a window (`on_right`) on its right, whatever holds
/// the bar's room: the bar itself, a stable gutter, one at both edges (Chromium 152's window; Edge 159's boxes, probed).
#[test]
fn a_right_to_left_window_keeps_its_bar_on_its_right() {
    let block = Style { display: Display::Block, text_direction: Direction::Rtl, ..Style::default() };
    let zero = Length::Points(0.0);
    for (overflow, stable, both_edges, tall, boxes, window) in [
        (Overflow::Auto, false, false, 10.0, (0.0, 100.0), (0.0, 100.0)),
        (Overflow::Auto, false, false, 200.0, (15.0, 85.0), (0.0, 85.0)),
        (Overflow::Scroll, false, false, 10.0, (15.0, 85.0), (0.0, 85.0)),
        (Overflow::Auto, true, false, 10.0, (15.0, 85.0), (0.0, 85.0)),
        (Overflow::Auto, true, true, 200.0, (15.0, 70.0), (15.0, 70.0)),
    ] {
        for (on_right, expected) in [(false, boxes), (true, window)] {
            let scrollbar_gutter = ScrollbarGutter { stable, both_edges, on_right };
            let mut tree = FlexTree::new(Style { width: p(100.0), height: p(60.0), overflow, scrollbar_width: 15.0, scrollbar_gutter, position: Position::Relative, ..block });
            let content = tree.add(NodeId::ROOT, Style { height: p(tall), ..block }).unwrap();
            let narrow = tree.add(NodeId::ROOT, Style { width: p(20.0), height: zero, ..block }).unwrap();
            let inset = EdgeLengths { left: zero, right: zero, top: zero, bottom: Length::Auto };
            let absolute = tree.add(NodeId::ROOT, Style { position: Position::Absolute, inset, height: p(5.0), ..block }).unwrap();
            let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
            let at = |node| (bounds(&layout, node).x, bounds(&layout, node).width);
            let told = format!("{overflow:?} stable {stable} both {both_edges} {tall} {on_right}");
            assert_eq!([at(content), at(absolute)], [expected; 2], "{told}");
            assert_eq!(at(narrow), (expected.0 + expected.1 - 20.0, 20.0), "{told}: it starts at the right");
        }
    }
}

/// A table finds each of its children's rows, groups and cells right after the last one's: the steps grow as the rows do. It
/// looked at all of them for each child (80,000 rows took 7 s where as many blocks took half a second).
#[test]
fn a_long_table_is_laid_out_in_linear_time() {
    let part = |display| Style { display, ..Style::default() };
    let cell = |tree: &mut FlexTree, row| {
        let cell = tree.add(row, part(Display::TableCell)).unwrap();
        tree.add(cell, Style { width: p(10.0), height: p(3.0), ..part(Display::Block) }).unwrap();
    };
    type Fill = fn(&mut FlexTree, NodeId, usize, &dyn Fn(&mut FlexTree, NodeId));
    let shapes: [(&str, Fill); 6] = [
        ("rows", |tree, table, n, cell| (0..n).for_each(|_| { let row = tree.add(table, Style { display: Display::TableRow, ..Style::default() }).unwrap(); cell(tree, row) })),
        ("rows in a body", |tree, table, n, cell| {
            let body = tree.add(table, Style { display: Display::TableRowGroup, ..Style::default() }).unwrap();
            (0..n).for_each(|_| { let row = tree.add(body, Style { display: Display::TableRow, ..Style::default() }).unwrap(); cell(tree, row) })
        }),
        ("bodies", |tree, table, n, cell| (0..n).for_each(|_| {
            let body = tree.add(table, Style { display: Display::TableRowGroup, ..Style::default() }).unwrap();
            let row = tree.add(body, Style { display: Display::TableRow, ..Style::default() }).unwrap();
            cell(tree, row)
        })),
        // The header after the bodies, and the footer before them: each is looked for once.
        ("a footer first, a header last", |tree, table, n, cell| (0..n).for_each(|at| {
            let display = if at == 0 { Display::TableFooterGroup } else if at == n - 1 { Display::TableHeaderGroup } else { Display::TableRowGroup };
            let body = tree.add(table, Style { display, ..Style::default() }).unwrap();
            let row = tree.add(body, Style { display: Display::TableRow, ..Style::default() }).unwrap();
            cell(tree, row)
        })),
        ("a row then a cell", |tree, table, n, cell| (0..n / 2).for_each(|_| {
            let row = tree.add(table, Style { display: Display::TableRow, ..Style::default() }).unwrap();
            cell(tree, row);
            cell(tree, table)
        })),
        ("a row then a cell, in a body", |tree, table, n, cell| {
            let body = tree.add(table, Style { display: Display::TableRowGroup, ..Style::default() }).unwrap();
            (0..n / 2).for_each(|_| {
                let row = tree.add(body, Style { display: Display::TableRow, ..Style::default() }).unwrap();
                cell(tree, row);
                cell(tree, body)
            })
        }),
    ];
    for (name, fill) in shapes {
        for n in [200, 800] {
            let mut tree = FlexTree::new(Style { width: p(500.0), ..part(Display::Block) });
            let table = tree.add(NodeId::ROOT, part(Display::Table)).unwrap();
            fill(&mut tree, table, n, &cell);
            let mut workspace = pass::Workspace::default();
            let layout = compute_layout_in(&mut workspace, &tree, Constraints::default(), None).unwrap();
            assert_eq!(bounds(&layout, table).height, 3.0 * n as f64, "{name}, {n}");
            let steps = workspace.table_steps();
            assert!(steps > 0 && steps <= 6 * n + 20, "{name}: {steps} steps for {n} rows");
        }
    }
}

/// `align-content` on a block whose content is higher than it: from the top, but where `unsafe` is written, which lets it
/// out above as it is aligned (Edge 159, probed on 320 cases; WPT css-align `blocks/align-content-block-003`).
#[test]
fn a_blocks_unsafe_content_goes_out_above_it() {
    let block = Style { display: Display::Block, ..Style::default() };
    for (align, spills, tall, expected) in [
        (AlignContent::Center, false, 50.0, 0.0),
        (AlignContent::FlexEnd, false, 50.0, 0.0),
        (AlignContent::Center, true, 50.0, -15.0),
        (AlignContent::FlexEnd, true, 50.0, -30.0),
        (AlignContent::FlexStart, true, 50.0, 0.0),
        // Room to spare: the same either way.
        (AlignContent::Center, true, 10.0, 5.0),
        (AlignContent::Center, false, 10.0, 5.0),
    ] {
        let mut tree = FlexTree::new(Style { width: p(100.0), ..block });
        let outer = tree.add(NodeId::ROOT, Style { height: p(20.0), align_content: align, align_content_unsafe: spills, ..block }).unwrap();
        let content = tree.add(outer, Style { height: p(tall), ..block }).unwrap();
        let still = tree.add(outer, Style { position: Position::Absolute, height: p(5.0), ..block }).unwrap();
        let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
        assert_eq!(bounds(&layout, content).y, expected, "{align:?} {spills} {tall}");
        assert_eq!(bounds(&layout, still).y, expected + tall, "{align:?} {spills} {tall}: a static position moves with it");
    }
}

/// An item stretched across a row or in its grid area is no higher than a content keyword as its maximum height says, nor
/// lower than one as its minimum (Edge 159, probed on 336 cases; WPT css-sizing `keyword-sizes-on-flex-item-001`).
#[test]
fn a_stretched_items_height_keeps_within_its_content_keywords() {
    let block = Style { display: Display::Block, ..Style::default() };
    for display in [Display::Flex, Display::Grid] {
        for (limits, expected) in [
            (Style { ..block }, 100.0),
            (Style { max_height: Length::MinContent, ..block }, 16.0),
            (Style { max_height: Length::MaxContent, ..block }, 16.0),
            (Style { max_height: Length::FitContent, ..block }, 16.0),
            (Style { min_height: p(30.0), max_height: Length::MinContent, ..block }, 36.0),
        ] {
            let mut tree = FlexTree::new(Style { width: p(100.0), ..block });
            let parent = tree.add(NodeId::ROOT, Style { display, width: p(100.0), height: p(100.0), ..Style::default() }).unwrap();
            let item = tree.add(parent, Style { border: Edges::all(3.0), ..limits }).unwrap();
            tree.add(item, Style { width: p(10.0), height: p(10.0), ..block }).unwrap();
            let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
            assert_eq!(bounds(&layout, item).height, expected, "{display:?} {:?} {:?}", limits.min_height, limits.max_height);
        }
        // In a container of 8, its content of 16 with its borders.
        let mut tree = FlexTree::new(Style { width: p(100.0), ..block });
        let parent = tree.add(NodeId::ROOT, Style { display, width: p(100.0), height: p(8.0), ..Style::default() }).unwrap();
        let item = tree.add(parent, Style { border: Edges::all(3.0), min_height: Length::MaxContent, ..block }).unwrap();
        tree.add(item, Style { width: p(10.0), height: p(10.0), ..block }).unwrap();
        let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
        assert_eq!(bounds(&layout, item).height, 16.0, "{display:?}");
    }
}

/// The percentages in a box whose lines cross its container's are of the width its content has within its room, in the size
/// it contributes as in its layout (Edge 159, probed; WPT css-sizing `ortho-writing-mode-001`): `margin-right: 50%` in a
/// vertical box 20 high is 10, not half the window.
#[test]
fn percentages_in_an_orthogonal_box_are_of_its_own_width() {
    let block = Style { display: Display::Block, ..Style::default() };
    let half = |edge: &str| {
        let edges = EdgeLengths { left: p(0.0), right: Length::Percent(50.0), top: p(0.0), bottom: p(0.0) };
        if edge == "margin" { Style { margin: edges, ..block } } else { Style { padding: edges, ..block } }
    };
    for mode in [WritingMode::VerticalRl, WritingMode::VerticalLr] {
        for edge in ["margin", "padding"] {
            for outer in [Style { width: Length::MinContent, ..block }, Style { width: Length::MaxContent, ..block }, Style { float: Float::Left, ..block }] {
                let mut tree = FlexTree::new(Style { width: p(1000.0), height: p(1000.0), ..block });
                let outer = tree.add(NodeId::ROOT, outer).unwrap();
                let across = tree.add(outer, Style { writing_mode: mode, ..block }).unwrap();
                tree.add(across, Style { width: p(50.0), height: p(20.0), writing_mode: mode, ..half(edge) }).unwrap();
                let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
                assert_eq!((bounds(&layout, outer).width, bounds(&layout, across).height), (60.0, 20.0), "{mode:?} {edge}");
            }
        }
    }
}

/// A content keyword as a minimum height wins over any maximum, with or without a height, and a column that wraps has the
/// content height of the lines its own height breaks (Edge 159, probed on 86 cases; WPT css-flexbox
/// `flex-container-max-content-002.tentative`).
#[test]
fn a_keyword_minimum_height_wins_over_a_maximum() {
    let block = Style { display: Display::Block, ..Style::default() };
    for display in [Display::Block, Display::FlowRoot, Display::Flex, Display::Grid] {
        for keyword in [Length::MinContent, Length::MaxContent, Length::FitContent] {
            for (height, maximum, expected) in [
                (Length::Auto, p(5.0), 20.0),
                (Length::Auto, Length::Percent(5.0), 20.0),
                (Length::Auto, p(50.0), 20.0),
                (p(40.0), p(30.0), 30.0),
            ] {
                let mut tree = FlexTree::new(Style { width: p(100.0), height: p(100.0), ..block });
                let around = tree.add(NodeId::ROOT, Style { height: p(100.0), ..block }).unwrap();
                let outer = tree.add(around, Style { display, height, min_height: keyword, max_height: maximum, ..Style::default() }).unwrap();
                tree.add(outer, Style { width: p(10.0), height: p(20.0), ..block }).unwrap();
                let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
                assert_eq!(bounds(&layout, outer).height, expected, "{display:?} {keyword:?} {height:?} {maximum:?}");
            }
        }
    }
    // Three items 20 high: a line each in a height of 0, two and one in 45.
    for (height, expected, second) in [(0.0, 20.0, (20.0, 0.0)), (45.0, 45.0, (0.0, 20.0))] {
        let mut tree = FlexTree::new(Style { width: p(100.0), ..block });
        let column = Style { direction: FlexDirection::Column, wrap: FlexWrap::Wrap, align_content: AlignContent::FlexStart, ..Style::default() };
        let column = tree.add(NodeId::ROOT, Style { height: p(height), min_height: Length::MaxContent, ..column }).unwrap();
        let items: Vec<_> = (0..3).map(|_| tree.add(column, Style { width: p(20.0), height: p(20.0), shrink: 0.0, ..block }).unwrap()).collect();
        let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
        assert_eq!(bounds(&layout, column).height, expected, "{height}");
        let at = bounds(&layout, items[1]);
        assert_eq!((at.x, at.y), second, "{height}");
    }
}

/// A box of a preferred ratio that fills its container's height with `stretch`, as its height or as a limit of it, is as wide
/// as that gives it in the width a row's stretched item takes from it, as with `height: 100%` (Edge 159, probed; WPT
/// css-sizing `stretch/flex-item-height-002`): it was nothing wide.
#[test]
fn a_ratio_transfers_a_stretched_height_to_a_flex_items_width() {
    let block = Style { display: Display::Block, ..Style::default() };
    for sizes in [
        Style { height: Length::Percent(100.0), ..block },
        Style { height: Length::Stretch, ..block },
        Style { min_height: Length::Stretch, ..block },
        Style { height: p(200.0), max_height: Length::Stretch, ..block },
    ] {
        for float in [Float::Left, Float::None] {
            let mut tree = FlexTree::new(Style { width: p(1000.0), ..block });
            let row = tree.add(NodeId::ROOT, Style { height: p(60.0), ..Style::default() }).unwrap();
            let item = tree.add(row, block).unwrap();
            let filling = tree.add(item, Style { float, aspect_ratio: Some(2.0), ..sizes }).unwrap();
            let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
            let (item, filling) = (bounds(&layout, item), bounds(&layout, filling));
            assert_eq!((item.width, filling.width, filling.height), (120.0, 120.0, 60.0), "{:?} {:?} {:?} {float:?}", sizes.height, sizes.min_height, sizes.max_height);
        }
    }
}

/// The automatic minimum height of a column's item counts a block of a preferred ratio at the width it is given, not as if it
/// were empty (Edge 159, probed on 346 cases): in a column 60 high and 300 wide, an item around an `aspect-ratio: 2` block
/// was shrunk to 60, its content past it.
#[test]
fn a_column_item_is_as_high_as_the_ratio_boxes_in_it() {
    let block = Style { display: Display::Block, ..Style::default() };
    for height in [Length::Auto, Length::Percent(100.0)] {
        for grow in [0.0, 1.0] {
            for nested in [false, true] {
                let mut tree = FlexTree::new(Style { width: p(1000.0), ..block });
                let column = Style { direction: FlexDirection::Column, width: p(300.0), height: p(60.0), ..Style::default() };
                let column = tree.add(NodeId::ROOT, column).unwrap();
                let item = tree.add(column, Style { grow, ..block }).unwrap();
                let parent = if nested && height.is_auto() { tree.add(item, block).unwrap() } else { item };
                let ratio = tree.add(parent, Style { height, aspect_ratio: Some(2.0), ..block }).unwrap();
                let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
                let (item, ratio) = (bounds(&layout, item), bounds(&layout, ratio));
                assert_eq!((item.height, ratio.width, ratio.height), (150.0, 300.0, 150.0), "{height:?} {grow} {nested}");
            }
        }
    }
}

/// `safe` keeps an absolute box at its static position in a block container from going back past its containing block's
/// start, in both axes, whether that container is the containing block or a block in it (Edge 159, probed on 342 cases; WPT
/// css-grid `column-grid-lanes-alignment-positioned-items-002`): 10 in and down, an `end` box 90 x 70 starts at 0, not 60
/// above it; `unsafe`, or neither, leaves it there.
#[test]
fn safe_keeps_an_absolute_box_in_a_block_in_its_containing_block() {
    let block = Style { display: Display::Block, ..Style::default() };
    let place = |justify: Justify, align: Align, safe: bool, nested: bool, (width, height): (f64, f64)| {
        let mut tree = FlexTree::new(Style { width: p(1000.0), ..block });
        let padding = EdgeLengths { left: p(10.0), top: p(10.0), right: p(10.0), bottom: p(10.0) };
        let around = tree
            .add(NodeId::ROOT, Style { width: p(60.0), height: p(40.0), padding, position: Position::Relative, ..block })
            .unwrap();
        let parent =
            if nested { tree.add(around, Style { position: Position::Static, ..block }).unwrap() } else { around };
        let absolute = Style {
            position: Position::Absolute,
            width: p(width),
            height: p(height),
            justify_self: JustifyAlign { value: justify, safe },
            align_self: align,
            align_self_safe: safe,
            ..block
        };
        let absolute = tree.add(parent, absolute).unwrap();
        let layout = compute_layout(&tree, Constraints::default(), None).unwrap();
        // (In its parent's border box: the block in the containing block is 10 in and down.)
        let (within, inner) = (if nested { 10.0 } else { 0.0 }, bounds(&layout, absolute));
        (within + inner.x, within + inner.y)
    };
    for nested in [false, true] {
        let large = (90.0, 70.0);
        assert_eq!(place(Justify::End, Align::FlexEnd, true, nested, large), (0.0, 0.0), "{nested}");
        assert_eq!(place(Justify::End, Align::FlexEnd, false, nested, large), (-20.0, -60.0), "{nested}");
        assert_eq!(place(Justify::Center, Align::Center, true, nested, large), (0.0, 0.0), "{nested}");
        assert_eq!(place(Justify::Center, Align::Center, false, nested, large), (-5.0, -25.0), "{nested}");
        // With room enough, where it is aligned.
        assert_eq!(place(Justify::End, Align::FlexEnd, true, nested, (20.0, 10.0)), (50.0, 0.0), "{nested}");
        assert_eq!(place(Justify::Center, Align::Center, true, nested, (20.0, 10.0)), (30.0, 5.0), "{nested}");
    }
}

/// What a level of nested blocks takes of the stack: `Pass::block` and what it is called through hold their frames at every
/// one, and the deepest page (`MAX_FLEX_DEPTH`) is to fit in the 4 MiB the host's tests of deep pages give a Windows debug
/// build (`structure.rs`), whose overflow ends the program without a word. 21,592 bytes of `block` alone ended them
/// (2026-12-24). An optimised build takes far less.
#[test]
fn a_level_of_blocks_takes_little_of_the_stack() {
    /// The lowest address a leaf was measured at.
    struct Lowest(usize);
    impl ContentMeasurer for Lowest {
        fn measure(&mut self, _: NodeId, _: MeasureRequest) -> Size {
            let here = 0u8;
            self.0 = self.0.min(std::hint::black_box(&raw const here) as usize);
            Size { width: 10.0, height: 10.0 }
        }
    }
    let lowest = |levels: usize| {
        let block = Style { display: Display::Block, position: Position::Static, ..Style::default() };
        let mut tree = FlexTree::new(Style { width: p(100.0), ..block });
        let mut parent = NodeId::ROOT;
        for _ in 0..levels {
            parent = tree.add(parent, block).unwrap();
        }
        tree.add_measured(parent, block).unwrap();
        let mut measurer = Lowest(usize::MAX);
        compute_layout(&tree, Constraints::default(), Some(&mut measurer)).unwrap();
        measurer.0
    };
    let level = std::thread::Builder::new().stack_size(32 << 20).spawn(move || (lowest(20) - lowest(100)) / 80).unwrap().join().unwrap();
    println!("a level of blocks takes {level} bytes of the stack");
    if cfg!(all(windows, debug_assertions)) {
        let most = 30_000;
        let frames = "Pass::compute, compute_core, lay_out_box and block";
        assert!(level <= most, "a level of blocks takes {level} bytes of the stack, more than {most}: the frames of {frames} are to be made smaller");
    }
}
