use std::sync::Arc;

use super::*;
use crate::flex::tests::Seeded;
use crate::flex::{self, Align, BoxSizing, Length};
use crate::retained::{
    KeyAction, KeyInput, Label, Mutation, NodeRef, RetainedError, StylePatch, Text, semantic_fields,
};
use crate::test_alloc::allocations;
use crate::text::{Font, FontMetrics, TextStyle};

fn font() -> Arc<Font> {
    let glyphs: Vec<(u32, f64)> = (32u32..127).map(|c| (c, 8.0)).collect();
    let metrics = FontMetrics {
        pixel_size: 16.0,
        ascent: 12.0,
        descent: -4.0,
        line_gap: 2.0,
        missing_advance: 0.0,
    };
    Arc::new(Font::new(metrics, &glyphs).unwrap())
}

fn sized(width: f64, height: f64) -> Style {
    Style {
        layout: flex::Style {
            width: Length::Points(width),
            height: Length::Points(height),
            shrink: 0.0,
            box_sizing: BoxSizing::BorderBox,
            align_items: Align::FlexStart,
            ..flex::Style::DEFAULT
        },
        ..Style::default()
    }
}

fn with_role(role: Role) -> Style {
    Style {
        role,
        ..sized(80.0, 20.0)
    }
}

/// Appends `string` to the batch's text and returns its label.
fn label(text: &mut String, string: &str) -> Option<Label> {
    let start = text.len() as u32;
    text.push_str(string);
    Some(Label {
        start,
        length: string.len() as u32,
    })
}

/// A text leaf of `string`.
fn words(text: &mut String, string: &str) -> Style {
    let start = text.len() as u32;
    text.push_str(string);
    Style {
        text: Some(Text {
            font: 1,
            style: TextStyle {
                font_size: 16.0,
                line_height: crate::text::LineHeight::Normal,
                letter_spacing: 0.0,
                word_spacing: 0.0,
                indent: crate::text::TextIndent::NONE,
                kerning: crate::text::FontKerning::Auto,
                wrap: crate::text::TextWrap::NORMAL,
                bidi: crate::text::UnicodeBidi::Normal,
                white_space: crate::text::WhiteSpace::Normal,
                align: crate::text::TextAlign::Start,
                align_last: Default::default(),
            },
            start,
            length: string.len() as u32,
        }),
        ..Style::default()
    }
}

fn insert(parent: Option<usize>, style: Style) -> Mutation {
    Mutation::Insert {
        parent: parent.map(NodeRef::Inserted),
        before: None,
        style,
    }
}

fn build(operations: &[Mutation], text: &str) -> (UiDocument, Vec<NodeId>) {
    let mut document = UiDocument::new().unwrap();
    document.add_font(font()).unwrap();
    let ids = document
        .apply_batch_text(0, operations, text, None)
        .unwrap()
        .inserted_ids
        .into_iter()
        .map(Option::unwrap)
        .collect();
    (document, ids)
}

fn keys(action: KeyAction) -> KeyInput {
    KeyInput {
        action,
        key: 0,
        modifiers: 0,
        codepoint: 0,
        repeat: false,
    }
}

#[test]
fn the_tree_keeps_meaningful_nodes_and_names_them() {
    let mut text = String::new();
    let mut hidden = with_role(Role::Group);
    hidden.access = access::HIDDEN;
    let mut gone = with_role(Role::Group);
    gone.layout.display = flex::Display::None;
    let mut check = with_role(Role::Checkbox);
    check.access = access::CHECKED;
    check.focus = Some(0);
    check.label = label(&mut text, "  Remember   me ");
    let mut image = with_role(Role::Image);
    image.label = label(&mut text, "Logo");
    let mut focusable = sized(10.0, 10.0);
    focusable.focus = Some(-1);
    let dialog = Style {
        role: Role::Dialog,
        label: label(&mut text, "Settings"),
        ..sized(400.0, 400.0)
    };
    let operations = [
        // 0: the root, a dialog.
        insert(None, dialog),
        // 1: a heading named by its text leaf (2), which is also static text.
        insert(Some(0), with_role(Role::Heading)),
        insert(Some(1), words(&mut text, "Account\n details")),
        // 3: a button named by the text under a plain container (4, 5); its children are presentational.
        insert(Some(0), with_role(Role::Button)),
        insert(Some(3), sized(40.0, 10.0)),
        insert(Some(4), words(&mut text, "Save")),
        // 6: a link named from two text leaves (7, 8), which stay in the tree.
        insert(Some(0), with_role(Role::Link)),
        insert(Some(6), words(&mut text, "Read")),
        insert(Some(6), words(&mut text, "more")),
        // 9: a plain container (left out) holding a labelled check box (10).
        insert(Some(0), sized(100.0, 50.0)),
        insert(Some(9), check),
        // 11: hidden from assistive technologies, with its subtree (12); 13: not displayed (14).
        insert(Some(0), hidden),
        insert(Some(11), with_role(Role::Button)),
        insert(Some(0), gone),
        insert(Some(13), with_role(Role::Button)),
        // 15: a labelled image; 16: a focusable plain node.
        insert(Some(0), image),
        insert(Some(0), focusable),
    ];
    let (mut document, ids) = build(&operations, &text);
    document
        .dispatch_keys(&[keys(KeyAction::Focus {
            node: ids[10],
            visible: true,
        })])
        .unwrap();
    let tree = document.accessibility_tree();
    let summary: Vec<(NodeId, Option<u32>, u32, Role, &str)> = tree
        .nodes
        .iter()
        .map(|node| {
            (
                node.node,
                node.parent,
                node.depth,
                node.role,
                tree.name_of(node),
            )
        })
        .collect();
    assert_eq!(
        summary,
        [
            (ids[0], None, 0, Role::Dialog, "Settings"),
            (ids[1], Some(0), 1, Role::Heading, "Account details"),
            (ids[2], Some(1), 2, Role::Text, "Account details"),
            (ids[3], Some(0), 1, Role::Button, "Save"),
            (ids[6], Some(0), 1, Role::Link, "Read more"),
            (ids[7], Some(4), 2, Role::Text, "Read"),
            (ids[8], Some(4), 2, Role::Text, "more"),
            (ids[10], Some(0), 1, Role::Checkbox, "Remember me"),
            (ids[15], Some(0), 1, Role::Image, "Logo"),
            (ids[16], Some(0), 1, Role::None, ""),
        ]
    );
    let check = tree.nodes[7];
    assert_eq!(
        check.states,
        access::CHECKED | access_states::FOCUSABLE | access_states::FOCUSED
    );
    assert_eq!(tree.nodes[9].states, access_states::FOCUSABLE);
    let counts = document.accessibility(&mut AccessTree::default());
    assert_eq!(counts.focused, Some(7));
    assert_eq!(counts.nodes, 10);
    assert_eq!(counts.name_bytes, tree.names.len());
    // Bounds are the committed border boxes.
    for node in &tree.nodes {
        let rect = document
            .snapshot()
            .rects
            .iter()
            .find(|rect| rect.id == node.node)
            .copied()
            .unwrap();
        assert_eq!(
            (
                node.bounds.x,
                node.bounds.y,
                node.bounds.width,
                node.bounds.height
            ),
            (rect.x, rect.y, rect.width, rect.height)
        );
    }
    assert_eq!(document.label_of(ids[10]), Some("  Remember   me "));
}

#[test]
fn labels_are_transactional_and_the_same_label_changes_nothing() {
    let mut text = String::new();
    let mut button = with_role(Role::Button);
    button.label = label(&mut text, "Open");
    let (mut document, ids) = build(
        &[insert(None, sized(100.0, 100.0)), insert(Some(0), button)],
        &text,
    );
    let patch = |label: Option<Label>| Mutation::Patch {
        target: NodeRef::Existing(ids[1]),
        fields: StylePatch {
            fields: 0,
            semantics: semantic_fields::LABEL,
            extras: 0,
            style: Style {
                label,
                ..Style::default()
            },
        },
    };
    let revision = document.document_revision();
    let mut text = String::from("xx");
    let same = label(&mut text, "Open");
    document
        .apply_batch_text(revision, &[patch(same)], &text, None)
        .unwrap();
    assert_eq!(document.document_revision(), revision);

    // A new label in a failed batch: the old one stays.
    let mut text = String::new();
    let new = label(&mut text, "Close the window");
    let stale = NodeId::from_parts(ids[0].document(), 77, 1);
    let failed = document.apply_batch_text(
        revision,
        &[
            patch(new),
            Mutation::RemoveSubtree {
                target: NodeRef::Existing(stale),
            },
        ],
        &text,
        None,
    );
    assert!(failed.is_err());
    assert_eq!(document.label_of(ids[1]), Some("Open"));
    document
        .apply_batch_text(revision, &[patch(new)], &text, None)
        .unwrap();
    assert_eq!(document.label_of(ids[1]), Some("Close the window"));
    assert_eq!(document.accessibility_tree().names, "Close the window");
    // No label: named from its (empty) content.
    let revision = document.document_revision();
    document
        .apply_batch_text(revision, &[patch(None)], "", None)
        .unwrap();
    assert_eq!(document.label_of(ids[1]), None);
    // A range outside the batch's text.
    let outside = Some(Label {
        start: 1,
        length: 9,
    });
    let revision = document.document_revision();
    assert_eq!(
        document
            .apply_batch_text(revision, &[patch(outside)], "abc", None)
            .unwrap_err(),
        RetainedError::InvalidText
    );
}

type Entry = (NodeId, Option<usize>, Role, u32, String);

/// An independent export: recursion over the committed tree, names built by string joins.
fn reference(document: &UiDocument) -> Vec<Entry> {
    fn collapse(source: &str) -> Vec<String> {
        source.split_whitespace().map(str::to_string).collect()
    }
    fn content(document: &UiDocument, slot: u32, out: &mut Vec<String>) {
        let mut child = document.slots[slot as usize].node.unwrap().first_child;
        while let Some(index) = child {
            let style = &document.styles[index as usize];
            let shown =
                style.layout.display != flex::Display::None && style.access & access::HIDDEN == 0;
            if shown {
                if style.label.is_some_and(|label| label.length > 0) {
                    out.extend(collapse(&document.labels[index as usize]));
                } else if style.text.is_some() {
                    out.extend(collapse(&document.texts[index as usize]));
                } else {
                    content(document, index, out);
                }
            }
            child = document.slots[index as usize].node.unwrap().next_sibling;
        }
    }
    fn visit(
        document: &UiDocument,
        slot: u32,
        parent: Option<usize>,
        root: bool,
        out: &mut Vec<Entry>,
    ) {
        let style = &document.styles[slot as usize];
        if style.layout.display == flex::Display::None || style.access & access::HIDDEN != 0 {
            return;
        }
        let id = document.id_of_slot_access(slot);
        let role = if style.text.is_some() && style.role == Role::None {
            Role::Text
        } else {
            style.role
        };
        let included =
            root || style.role != Role::None || style.focus.is_some() || style.text.is_some();
        let mut here = parent;
        if included {
            let mut name = Vec::new();
            if style.label.is_some_and(|label| label.length > 0) {
                name = collapse(&document.labels[slot as usize]);
            } else if style.text.is_some() {
                name = collapse(&document.texts[slot as usize]);
            } else if named_from_content(role) {
                content(document, slot, &mut name);
            }
            let mut states = style.access;
            if document.takes_focus(id) {
                states |= access_states::FOCUSABLE;
            }
            if document.focused() == Some(id) {
                states |= access_states::FOCUSED;
            }
            out.push((id, parent, role, states, name.join(" ")));
            here = Some(out.len() - 1);
            if presentational_children(role) {
                return;
            }
        }
        let mut child = document.slots[slot as usize].node.unwrap().first_child;
        while let Some(index) = child {
            visit(document, index, here, false, out);
            child = document.slots[index as usize].node.unwrap().next_sibling;
        }
    }
    let mut out = Vec::new();
    if let Some(root) = document.root {
        visit(document, root, None, true, &mut out);
    }
    out
}

const PHRASES: [&str; 6] = ["ok", "  cancel  ", "save\nall", "", "lily frame", "é ü"];

#[test]
fn seeded_documents_export_like_an_independent_recursion() {
    let mut random = Seeded(0x0a11_7ee5);
    let mut exported = 0;
    for _document in 0..50 {
        let mut text = String::new();
        let count = random.next(2, 50) as usize;
        let mut operations = vec![insert(None, sized(500.0, 500.0))];
        let mut leaf = vec![false];
        for index in 1..count {
            let parent = loop {
                let candidate = random.next(0, index as u64) as usize;
                if !leaf[candidate] {
                    break candidate;
                }
            };
            let is_text = random.next(0, 4) == 0;
            let mut style = if is_text {
                words(&mut text, PHRASES[random.next(0, 6) as usize])
            } else {
                sized(20.0, 20.0)
            };
            style.role = Role::from_raw(random.next(0, 22) as u32).unwrap();
            if random.next(0, 3) == 0 {
                style.role = Role::None;
            }
            style.access = random.next(0, 1 << 9) as u32 & !access::HIDDEN;
            if random.next(0, 12) == 0 {
                style.access |= access::HIDDEN;
            }
            if random.next(0, 12) == 0 {
                style.layout.display = flex::Display::None;
            }
            if random.next(0, 3) == 0 {
                style.focus = Some(random.next(0, 3) as i32 - 1);
            }
            if random.next(0, 4) == 0 {
                style.label = label(&mut text, PHRASES[random.next(0, 6) as usize]);
                if style.label.is_some_and(|label| label.length == 0) {
                    style.label = None;
                }
            }
            leaf.push(is_text);
            operations.push(insert(Some(parent), style));
        }
        let (mut document, _) = build(&operations, &text);
        document
            .dispatch_keys(&[keys(KeyAction::FocusNext)])
            .unwrap();
        let tree = document.accessibility_tree();
        let actual: Vec<Entry> = tree
            .nodes
            .iter()
            .map(|node| {
                (
                    node.node,
                    node.parent.map(|parent| parent as usize),
                    node.role,
                    node.states,
                    tree.name_of(node).to_string(),
                )
            })
            .collect();
        assert_eq!(actual, reference(&document));
        exported += actual.len();
        // Depths follow the parents.
        for node in &tree.nodes {
            let expected = node
                .parent
                .map_or(0, |parent| tree.nodes[parent as usize].depth + 1);
            assert_eq!(node.depth, expected);
        }
    }
    assert!(exported > 250, "{exported}");
}

/// Writes into preallocated buffers, as the C ABI does.
struct Bounded {
    nodes: Vec<AccessNode>,
    names: String,
}

impl AccessSink for Bounded {
    fn name(&mut self, piece: &str) {
        if self.names.len() + piece.len() <= self.names.capacity() {
            self.names.push_str(piece);
        }
    }

    fn node(&mut self, node: AccessNode) {
        if self.nodes.len() < self.nodes.capacity() {
            self.nodes.push(node);
        }
    }
}

#[test]
fn exporting_allocates_nothing() {
    let mut text = String::new();
    let mut operations = vec![insert(None, with_role(Role::List))];
    for index in 0..100 {
        operations.push(insert(Some(0), with_role(Role::ListItem)));
        let item = operations.len() - 1;
        operations.push(insert(
            Some(item),
            words(&mut text, &format!("item {index}")),
        ));
    }
    let (document, _) = build(&operations, &text);
    let counts = document.accessibility(&mut AccessTree::default());
    let mut bounded = Bounded {
        nodes: Vec::with_capacity(counts.nodes),
        names: String::with_capacity(counts.name_bytes),
    };
    let before = allocations();
    for _ in 0..20 {
        bounded.nodes.clear();
        bounded.names.clear();
        assert_eq!(document.accessibility(&mut bounded), counts);
    }
    assert_eq!(allocations(), before);
    assert_eq!(bounded.nodes.len(), 201);
}
