use std::sync::Arc;

use super::*;
use crate::flex::tests::Seeded;
use crate::flex::{self, Align, BoxSizing, Length};
use crate::retained::{Label, Mutation, NodeRef, Role, Style, Text};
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

fn label(text: &mut String, string: &str) -> Option<Label> {
    let start = text.len() as u32;
    text.push_str(string);
    Some(Label {
        start,
        length: string.len() as u32,
    })
}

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

#[test]
fn every_node_comes_in_tree_order_with_its_strings() {
    let mut text = String::new();
    let mut gone = sized(10.0, 10.0);
    gone.layout.display = flex::Display::None;
    let mut contents = sized(10.0, 10.0);
    contents.layout.display = flex::Display::Contents;
    let dialog = Style {
        role: Role::Dialog,
        label: label(&mut text, "Settings"),
        ..sized(400.0, 400.0)
    };
    let operations = [
        insert(None, dialog),
        // 1: a plain container (the accessibility tree leaves it out; this one does not) with a text leaf (2).
        insert(Some(0), sized(100.0, 20.0)),
        insert(Some(1), words(&mut text, "Account")),
        // 3: not displayed, with a child (4); 5: no box of its own, with a labelled button (6).
        insert(Some(0), gone),
        insert(Some(3), sized(10.0, 10.0)),
        insert(Some(0), contents),
        insert(
            Some(5),
            Style {
                role: Role::Button,
                label: label(&mut text, "Save"),
                ..sized(40.0, 20.0)
            },
        ),
    ];
    let (document, ids) = build(&operations, &text);
    let tree = document.document_tree();
    assert_eq!(
        tree.nodes.iter().map(|n| n.node).collect::<Vec<_>>(),
        ids,
        "pre-order is insertion order here"
    );
    let parents: Vec<Option<u32>> = tree.nodes.iter().map(|n| n.parent).collect();
    assert_eq!(
        parents,
        [None, Some(0), Some(1), Some(0), Some(3), Some(0), Some(5)]
    );
    let depths: Vec<u32> = tree.nodes.iter().map(|n| n.depth).collect();
    assert_eq!(depths, [0, 1, 2, 1, 2, 1, 2]);
    assert_eq!(tree.nodes[0].role, Role::Dialog as u32);
    assert_eq!(tree.nodes[0].flags, tree_flags::LABEL);
    assert_eq!(tree.label_of(&tree.nodes[0]), "Settings");
    assert_eq!(tree.nodes[2].flags, tree_flags::TEXT);
    assert_eq!(tree.text_of(&tree.nodes[2]), "Account");
    assert_eq!(tree.label_of(&tree.nodes[2]), "");
    assert_eq!(tree.nodes[6].role, Role::Button as u32);
    assert_eq!(tree.label_of(&tree.nodes[6]), "Save");
    assert_eq!(tree.nodes[1].flags, 0);
    assert_eq!(tree.text, "SettingsAccountSave");
    let counts = document.tree(&mut DocumentTree::default());
    assert_eq!(
        counts,
        TreeCounts {
            nodes: 7,
            text_bytes: 19
        }
    );
}

#[test]
fn an_empty_document_has_no_tree() {
    let document = UiDocument::new().unwrap();
    assert_eq!(document.document_tree(), DocumentTree::default());
}

#[test]
fn moves_and_removals_show_in_the_next_tree() {
    let mut text = String::new();
    let operations = [
        insert(None, sized(100.0, 100.0)),
        insert(Some(0), sized(10.0, 10.0)),
        insert(Some(0), words(&mut text, "b")),
        insert(Some(1), sized(5.0, 5.0)),
    ];
    let (mut document, ids) = build(&operations, &text);
    let revision = document.document_revision();
    // The text leaf goes first, the box (and its child) goes away.
    document
        .apply_batch_text(
            revision,
            &[
                Mutation::Move {
                    target: NodeRef::Existing(ids[2]),
                    parent: NodeRef::Existing(ids[0]),
                    before: Some(NodeRef::Existing(ids[1])),
                },
                Mutation::RemoveSubtree {
                    target: NodeRef::Existing(ids[1]),
                },
            ],
            "",
            None,
        )
        .unwrap();
    let tree = document.document_tree();
    assert_eq!(
        tree.nodes.iter().map(|n| n.node).collect::<Vec<_>>(),
        [ids[0], ids[2]]
    );
    assert_eq!(tree.text_of(&tree.nodes[1]), "b");
    assert_eq!(tree.nodes[1].parent, Some(0));
}

/// The tree a recursive walk of the model finds: (inserted index, parent entry, depth) in pre-order.
fn expected(
    children: &[Vec<usize>],
    node: usize,
    parent: Option<u32>,
    depth: u32,
    out: &mut Vec<(usize, Option<u32>, u32)>,
) {
    let entry = out.len() as u32;
    out.push((node, parent, depth));
    for &child in &children[node] {
        expected(children, child, Some(entry), depth + 1, out);
    }
}

#[test]
fn seeded_random_trees_match_a_recursive_walk() {
    let mut random = Seeded(0x7EE5_1A7E);
    for _ in 0..200 {
        let count = random.next(1, 80) as usize;
        let mut text = String::new();
        let mut operations = vec![insert(None, sized(500.0, 500.0))];
        let mut children = vec![Vec::new(); count];
        let mut strings = vec![(String::new(), String::new()); count];
        // A text leaf holds no children: parents are drawn from the containers.
        let mut containers = vec![0usize];
        for index in 1..count {
            let parent = containers[random.next(0, containers.len() as u64) as usize];
            children[parent].push(index);
            let leaf = random.next(0, 3) == 0;
            if !leaf {
                containers.push(index);
            }
            let mut style = if leaf {
                let string = format!("t{index}");
                strings[index].0 = string.clone();
                words(&mut text, &string)
            } else {
                sized(random.next(1, 50) as f64, random.next(1, 50) as f64)
            };
            if random.next(0, 4) == 0 {
                let string = format!("label {index}");
                strings[index].1 = string.clone();
                style.label = label(&mut text, &string);
            }
            if random.next(0, 6) == 0 {
                style.layout.display = flex::Display::None;
            }
            operations.push(insert(Some(parent), style));
        }
        let (document, ids) = build(&operations, &text);
        let mut walk = Vec::new();
        expected(&children, 0, None, 0, &mut walk);
        let tree = document.document_tree();
        assert_eq!(tree.nodes.len(), count);
        let mut bytes = 0;
        for (node, &(index, parent, depth)) in tree.nodes.iter().zip(&walk) {
            assert_eq!(node.node, ids[index]);
            assert_eq!(node.parent, parent);
            assert_eq!(node.depth, depth);
            assert_eq!(tree.text_of(node), strings[index].0);
            assert_eq!(tree.label_of(node), strings[index].1);
            bytes += strings[index].0.len() + strings[index].1.len();
        }
        assert_eq!(tree.text.len(), bytes);
    }
}

/// A sink with room for a fixed tree, which never grows.
struct Bounded {
    nodes: Vec<TreeNode>,
    text: String,
}

impl TreeSink for Bounded {
    fn text(&mut self, piece: &str) {
        if self.text.len() + piece.len() <= self.text.capacity() {
            self.text.push_str(piece);
        }
    }

    fn node(&mut self, node: TreeNode) {
        if self.nodes.len() < self.nodes.capacity() {
            self.nodes.push(node);
        }
    }
}

#[test]
fn walking_allocates_nothing() {
    let mut text = String::new();
    let mut operations = vec![insert(None, sized(500.0, 500.0))];
    for index in 0..100 {
        operations.push(insert(Some(0), sized(50.0, 10.0)));
        let item = operations.len() - 1;
        operations.push(insert(
            Some(item),
            words(&mut text, &format!("item {index}")),
        ));
    }
    let (document, _) = build(&operations, &text);
    let counts = document.tree(&mut DocumentTree::default());
    let mut bounded = Bounded {
        nodes: Vec::with_capacity(counts.nodes),
        text: String::with_capacity(counts.text_bytes),
    };
    let before = allocations();
    for _ in 0..20 {
        bounded.nodes.clear();
        bounded.text.clear();
        assert_eq!(document.tree(&mut bounded), counts);
    }
    assert_eq!(allocations(), before);
    assert_eq!(bounded.nodes.len(), 201);
}
