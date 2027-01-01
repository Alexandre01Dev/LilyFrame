//! In a stacking context: the backgrounds and borders of its blocks, then its floats, each as a whole, then what is in lines (CSS 2,
//! appendix E.2, steps 4, 5 and 7).
use super::*;
use crate::flex::Float;

struct Page {
    font: u32,
    text: String,
    operations: Vec<Mutation>,
    names: Vec<&'static str>,
}

impl Page {
    fn new() -> (UiDocument, Page) {
        let (document, font) = document();
        let mut page = Page { font, text: String::new(), operations: Vec::new(), names: Vec::new() };
        page.add("page", None, block_of(Some(400.0), Some(600.0)));
        (document, page)
    }

    fn add(&mut self, name: &'static str, parent: Option<usize>, style: Style) -> usize {
        self.operations.push(insert(parent, style));
        self.names.push(name);
        self.operations.len() - 1
    }

    /// A block with a background, and words in its lines.
    fn block(&mut self, name: &'static str, words: &'static str, parent: usize, style: Style) -> usize {
        let own = self.add(name, Some(parent), Style { rgba: INK, ..style });
        let mut line = text_leaf(Style::default(), self.font, &mut self.text, "ab cd ef");
        line.layout.inline = true;
        (line.layout.display, line.layout.position) = (Display::Block, Position::Static);
        self.add(words, Some(own), line);
        own
    }

    /// The order things are painted in: a background by its box's name, words by theirs.
    fn painted(self, mut document: UiDocument) -> Vec<&'static str> {
        let ids = apply(&mut document, &self.operations, &self.text);
        let mut order: Vec<&'static str> = Vec::new();
        for command in &document.display_list().commands {
            let node = match command {
                PaintCommand::Fill { node, .. } | PaintCommand::Border { node, .. } | PaintCommand::Text { node, .. } => *node,
                _ => continue,
            };
            let name = self.names[ids.iter().position(|id| *id == node).unwrap()];
            if order.last() != Some(&name) {
                order.push(name);
            }
        }
        order
    }
}

fn plain() -> Style {
    block_of(None, None)
}

fn float(side: Float) -> Style {
    let mut style = block_of(Some(60.0), Some(30.0));
    style.layout.position = Position::Static;
    style.layout.float = side;
    style
}

fn still(mut style: Style) -> Style {
    style.layout.position = Position::Static;
    style
}

#[test]
fn a_float_is_above_the_blocks_beside_it_and_under_the_words() {
    let (document, mut page) = Page::new();
    page.block("before", "words before", 0, still(plain()));
    page.block("float", "words in it", 0, float(Float::Left));
    let outer = page.block("block", "words", 0, still(plain()));
    page.block("block in it", "its words", outer, still(plain()));
    assert_eq!(page.painted(document), ["before", "block", "block in it", "float", "words in it", "words before", "words", "its words"]);
}

#[test]
fn a_float_goes_with_the_box_it_is_painted_from() {
    // In a float and in an inline block: painted whole in their turns, their own floats in them.
    let (document, mut page) = Page::new();
    let outer = page.block("block", "words", 0, plain());
    let float_around = page.block("float", "words in it", outer, Style { layout: crate::flex::Style { height: Length::Auto, ..float(Float::Left).layout }, ..float(Float::Left) });
    page.block("float in it", "words deep", float_around, float(Float::Right));
    page.block("block in it", "words flat", float_around, plain());
    page.block("after", "words after", 0, plain());
    assert_eq!(
        page.painted(document),
        ["block", "after", "float", "block in it", "float in it", "words deep", "words in it", "words flat", "words", "words after"]
    );
}

#[test]
fn a_clip_is_pushed_again_for_what_shows_in_each_turn() {
    let (mut document, mut page) = Page::new();
    let mut clip = block_of(Some(200.0), Some(40.0));
    clip.layout.overflow = Overflow::Clip;
    let clipping = page.block("clip", "words", 0, clip);
    page.block("float", "words in it", clipping, float(Float::Left));
    page.block("block", "its words", clipping, plain());
    page.block("empty", "alone", 0, plain());
    let ids = apply(&mut document, &page.operations, &page.text);
    let list = document.display_list();
    let mut open = 0;
    for (at, command) in list.commands.iter().enumerate() {
        match command {
            PaintCommand::PushClip { .. } => {
                open += 1;
                assert!(!matches!(list.commands[at + 1], PaintCommand::PopClip { .. }), "a clip with nothing in it");
            }
            PaintCommand::PopClip { .. } => open -= 1,
            PaintCommand::Fill { node, .. } | PaintCommand::Text { node, .. } => {
                let at = ids.iter().position(|id| id == node).unwrap();
                assert_eq!(open, i32::from((clipping + 1..ids.len() - 2).contains(&at)), "{}", page.names[at]);
            }
            _ => {}
        }
    }
    assert_eq!(open, 0);
}

/// What is painted of a page, in its order, written again as lists (not as the painter's walks): a box (`false`) or a text.
struct Turns<'d> {
    document: &'d UiDocument,
    out: Vec<u32>,
}

impl Turns<'_> {
    fn children(&self, slot: u32) -> Vec<u32> {
        let node = |slot: u32| self.document.slots[slot as usize].node.unwrap();
        std::iter::successors(node(slot).first_child, |&child| node(child).next_sibling).collect()
    }

    fn layout(&self, slot: u32) -> &crate::flex::Style {
        &self.document.styles[slot as usize].layout
    }

    fn text(&self, slot: u32) -> bool {
        self.document.styles[slot as usize].text.is_some()
    }

    fn float(&self, slot: u32) -> bool {
        self.layout(slot).float != Float::None
    }

    fn whole(&self, slot: u32) -> bool {
        self.float(slot) || self.layout(slot).inline && !self.text(slot)
    }

    /// The boxes of the flow painted from `slot`, in the page's order.
    fn owned(&self, slot: u32, out: &mut Vec<u32>) {
        for child in self.children(slot) {
            if self.layout(child).position != Position::Static && !self.text(child) {
                continue;
            }
            out.push(child);
            if !self.whole(child) {
                self.owned(child, out);
            }
        }
    }

    /// The words in the lines of `slot`.
    fn lines(&mut self, slot: u32) {
        let words: Vec<u32> = self.children(slot).into_iter().filter(|&child| self.text(child)).collect();
        self.out.extend(words);
    }

    /// `slot`, then the positioned boxes in it.
    fn from(&mut self, slot: u32) {
        self.out.push(slot);
        let mut owned = Vec::new();
        self.owned(slot, &mut owned);
        let blocks: Vec<u32> = owned.iter().copied().filter(|&slot| !self.text(slot)).collect();
        if owned.iter().any(|&slot| self.float(slot)) {
            let (whole, apart): (Vec<u32>, Vec<u32>) = blocks.iter().partition(|&&slot| self.whole(slot));
            let floats: Vec<u32> = whole.into_iter().filter(|&slot| self.float(slot)).collect();
            self.out.extend(apart);
            for float in floats {
                self.from(float);
            }
            self.lines(slot);
            for &slot in &blocks {
                match (self.float(slot), self.whole(slot)) {
                    (true, _) => {}
                    (_, true) => self.from(slot),
                    _ => self.lines(slot),
                }
            }
        } else {
            self.lines(slot);
            for &slot in &blocks {
                if self.whole(slot) {
                    self.from(slot);
                } else {
                    self.out.push(slot);
                    self.lines(slot);
                }
            }
        }
    }

    fn positioned(&mut self, slot: u32) {
        for child in self.children(slot) {
            if self.layout(child).position != Position::Static && !self.text(child) {
                self.from(child);
            }
            self.positioned(child);
        }
    }
}

/// Pages made at random: painted in the order the lists above say; and the pointer is on what was painted last under it.
#[test]
fn pages_with_floats_are_painted_in_their_turns() {
    let (mut floats, mut points, mut beside) = (0, 0, 0);
    for seed in 1..=300 {
        let mut random = Seeded(seed * 104_729);
        let (mut document, mut page) = Page::new();
        page.operations[0] = insert(None, Style { rgba: 0xffff_ffff, ..block_of(Some(400.0), Some(600.0)) });
        let mut blocks = vec![(0usize, 0usize)];
        for _ in 0..random.next(3, 26) {
            let (parent, depth) = blocks[random.next(0, blocks.len() as u64) as usize];
            let mut style = block_of(None, None);
            let kind = random.next(0, 10);
            match kind {
                0..=2 => {
                    style = float(if random.next(0, 2) == 0 { Float::Left } else { Float::Right });
                    style.layout.width = Length::Points(random.next(20, 120) as f64);
                    floats += 1;
                }
                3 => {
                    style.layout.inline = true;
                    style.layout.display = Display::Flex;
                    style.layout.width = Length::Points(random.next(20, 90) as f64);
                }
                4 => style.layout.position = Position::Relative,
                _ => {}
            }
            style.layout.height = Length::Points(random.next(8, 60) as f64);
            if random.next(0, 3) == 0 {
                style.layout.margin.top = Length::Points(random.next(0, 40) as f64 - 30.0);
            }
            if random.next(0, 6) == 0 {
                style.layout.overflow = Overflow::Clip;
            }
            style.rgba = random.next(1, 1 << 24) as u32 | 0xff;
            let own = page.add("box", Some(parent), style);
            if random.next(0, 3) > 0 && kind != 3 {
                let said = ["ab", "ab cd ef gh ij kl mn op", "ab cd"][random.next(0, 3) as usize];
                let mut line = text_leaf(Style::default(), page.font, &mut page.text, said);
                line.layout.inline = true;
                (line.layout.display, line.layout.position) = (Display::Block, Position::Static);
                page.add("words", Some(own), line);
            }
            if kind != 3 && depth < 6 {
                blocks.push((own, depth + 1));
            }
        }
        apply(&mut document, &page.operations, &page.text);
        let list = document.display_list();
        let mut painted: Vec<u32> = Vec::new();
        for command in &list.commands {
            if let PaintCommand::Fill { node, .. } | PaintCommand::Text { node, .. } = command
                && painted.last() != Some(&node.slot())
            {
                painted.push(node.slot());
            }
        }
        let mut turns = Turns { document: &document, out: Vec::new() };
        let root = document.root.unwrap();
        turns.from(root);
        turns.positioned(root);
        // (What shows nothing is not painted: out of its clips, of no size.)
        let expected: Vec<u32> = turns.out.iter().copied().filter(|slot| painted.contains(slot)).collect();
        assert_eq!(painted, expected, "page {seed}");
        for _ in 0..40 {
            let at = (random.next(0, 400) as f64 + 0.5, random.next(0, 600) as f64 + 0.5);
            let on = |rect: &PaintRect| at.0 >= rect.x && at.0 < rect.x + rect.width && at.1 >= rect.y && at.1 < rect.y + rect.height;
            let (mut clips, mut last, mut between) = (vec![true], None, false);
            for command in &list.commands {
                let open = *clips.last().unwrap();
                match command {
                    PaintCommand::PushClip { rect, .. } => clips.push(open && on(rect)),
                    PaintCommand::PopClip { .. } => drop(clips.pop()),
                    PaintCommand::Fill { node, rect, .. } if open && on(rect) => (last, between) = (Some(node.slot()), false),
                    PaintCommand::Text { node, line, .. } if open && on(line) => {
                        (last, between) = (Some(node.slot()), !document.is_at(*node, at.0, at.1));
                    }
                    _ => {}
                }
            }
            // (Between the words and the edge of their line, Chromium answers the block they are in, though another is over it. Here
            // it is what is under the words: a fault of its own, with floats or without, not looked at here.)
            if between {
                beside += 1;
                continue;
            }
            let hit = document.hit_test(at.0, at.1).map(|node| node.slot());
            assert_eq!(hit, last, "page {seed}, at {at:?}");
            points += usize::from(last.is_some_and(|slot| slot != root));
        }
    }
    assert!(floats > 500 && points > 1500 && beside * 5 < points, "{floats} floats, {points} points on something, {beside} between words and the edge of their line");
}
