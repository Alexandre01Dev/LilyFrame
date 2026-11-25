//! Document ABI 4 across the C ABI: fonts, text leaves from the batch's text, and the display list.

use std::ffi::c_void;
use std::ptr::{null, null_mut};

use super::*;
use crate::ffi::text::{
    RawFontMetrics, RawGlyphAdvance, TEXT_ABI_VERSION, lf_ui_text_font_create,
    lf_ui_text_font_destroy,
};
use crate::flex::{self, Length};
use crate::retained::{DisplayList, Text, fields, semantic_fields};
use crate::test_alloc::allocations;

const METRICS: RawFontMetrics = RawFontMetrics {
    pixel_size: 16.0,
    ascent: 12.0,
    descent: -4.0,
    line_gap: 2.0,
    missing_advance: 0.0,
};

fn font() -> *mut UiTextFont {
    let mut glyphs = vec![RawGlyphAdvance {
        codepoint: ' ' as u32,
        reserved: 0,
        advance: 4.0,
    }];
    glyphs.extend(('a'..='z').map(|letter| RawGlyphAdvance {
        codepoint: letter as u32,
        reserved: 0,
        advance: 8.0,
    }));
    let mut font = null_mut();
    // SAFETY: live local buffers.
    let status = unsafe {
        lf_ui_text_font_create(
            TEXT_ABI_VERSION,
            &METRICS,
            glyphs.as_ptr(),
            glyphs.len() as u32,
            &mut font,
        )
    };
    assert_eq!(status, OK);
    font
}

fn sized(width: f64, height: f64) -> Style {
    Style {
        layout: flex::Style {
            width: Length::Points(width),
            height: Length::Points(height),
            shrink: 0.0,
            align_items: flex::Align::FlexStart,
            ..flex::Style::DEFAULT
        },
        ..Style::default()
    }
}

fn text_style(font: u32, start: u32, length: u32) -> Style {
    Style {
        text: Some(Text {
            font,
            style: crate::text::TextStyle {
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
            },
            start,
            length,
        }),
        text_rgba: 0x1122_33ff,
        ..Style::default()
    }
}

fn reference(kind: u32, operation: u32, id: RawNodeId) -> RawNodeRef {
    RawNodeRef {
        kind,
        operation,
        id,
    }
}

fn insert(parent: Option<u32>, style: &Style) -> RawOperation {
    RawOperation {
        kind: OP_INSERT,
        fields: fields::ALL,
        semantics: semantic_fields::ALL,
        parent: parent.map_or(RawNodeRef::default(), |operation| {
            reference(REF_INSERTED, operation, RawNodeId::default())
        }),
        style: raw_style(style),
        ..RawOperation::default()
    }
}

/// A patch of the fields `style` sets: a text leaf's content, or else its color.
fn patch(target: RawNodeId, fields: u32, style: &Style) -> RawOperation {
    let full = raw_style(style);
    let style = if fields == fields::CONTENT {
        RawStyle {
            content_kind: full.content_kind,
            content: full.content,
            font: full.font,
            text_offset: full.text_offset,
            text_length: full.text_length,
            font_size: full.font_size,
            line_height: full.line_height,
            letter_spacing: full.letter_spacing,
            word_spacing: full.word_spacing,
            text_indent: full.text_indent,
            font_kerning: full.font_kerning,
            text_flags: full.text_flags,
            white_space: full.white_space,
            text_align: full.text_align,
            line_height_unit: full.line_height_unit,
            ..RawStyle::default()
        }
    } else {
        assert_eq!(fields, fields::RGBA);
        RawStyle {
            rgba: full.rgba,
            ..RawStyle::default()
        }
    };
    RawOperation {
        kind: OP_PATCH,
        fields,
        target: reference(REF_EXISTING, 0, target),
        style,
        ..RawOperation::default()
    }
}

struct Doc {
    handle: *mut UiDocumentHandle,
    inserted: Vec<RawNodeId>,
    commands: Vec<RawSceneCommand>,
    paint: Vec<RawPaintCommand>,
    glyphs: Vec<RawPaintGlyph>,
}

impl Doc {
    fn new() -> Doc {
        let mut handle = null_mut();
        // SAFETY: live writable slot.
        assert_eq!(
            unsafe { lf_ui_document_create(DOCUMENT_ABI_VERSION, 0, &mut handle) },
            OK
        );
        Doc {
            handle,
            inserted: vec![RawNodeId::default(); 64],
            commands: vec![RawSceneCommand::default(); 256],
            paint: vec![RawPaintCommand::default(); 256],
            glyphs: vec![RawPaintGlyph::default(); 1024],
        }
    }

    fn add_font(&mut self, font: *const UiTextFont) -> (u32, u32) {
        let mut number = 0xdead;
        // SAFETY: live handle and slot.
        let status = unsafe { lf_ui_document_add_font(self.handle, font, &mut number) };
        (status, number)
    }

    fn apply_text(
        &mut self,
        operations: &[RawOperation],
        text: *const u8,
        length: u32,
    ) -> (u32, RawBatchResult) {
        let mut result = RawBatchResult::default();
        let revision = self.document().document_revision();
        // SAFETY: live, distinct buffers used only by this call.
        let status = unsafe {
            lf_ui_document_apply(
                self.handle,
                revision,
                operations.as_ptr(),
                operations.len() as u32,
                text,
                length,
                self.inserted.as_mut_ptr(),
                self.inserted.len() as u32,
                self.commands.as_mut_ptr(),
                self.commands.len() as u32,
                None,
                null_mut(),
                &mut result,
            )
        };
        (status, result)
    }

    fn apply(&mut self, operations: &[RawOperation], text: &[u8]) -> (u32, RawBatchResult) {
        self.apply_text(operations, text.as_ptr(), text.len() as u32)
    }

    fn read_paint(&mut self, commands: u32, glyphs: u32) -> (u32, RawPaintInfo) {
        let mut info = RawPaintInfo::default();
        // SAFETY: live, distinct buffers used only by this call; capacities within them.
        let status = unsafe {
            lf_ui_document_read_paint(
                self.handle,
                self.paint.as_mut_ptr(),
                commands.min(self.paint.len() as u32),
                self.glyphs.as_mut_ptr(),
                glyphs.min(self.glyphs.len() as u32),
                &mut info,
            )
        };
        (status, info)
    }

    fn document(&mut self) -> &mut UiDocument {
        // SAFETY: live handle, not inside a call.
        &mut unsafe { &mut *self.handle }.state_mut().document
    }
}

impl Drop for Doc {
    fn drop(&mut self) {
        // SAFETY: created by this test, destroyed once.
        unsafe { lf_ui_document_destroy(self.handle) };
    }
}

#[test]
fn fonts_text_leaves_and_the_display_list_cross_the_abi() {
    let mut doc = Doc::new();
    let text_font = font();
    assert_eq!(doc.add_font(text_font), (OK, 1));
    assert_eq!(doc.add_font(text_font), (OK, 2));
    let mut root = sized(200.0, 100.0);
    root.rgba = 0x0000_00ff;
    root.radii = crate::retained::Corners {
        top_left: 4.0,
        top_right: 4.0,
        bottom_right: 4.0,
        bottom_left: 4.0,
    };
    root.layout.overflow = flex::Overflow::Hidden;
    let text = "xx hello wörld";
    // "hello" from byte 3, in font 1.
    let leaf = text_style(1, 3, 5);
    let (status, result) = doc.apply(
        &[insert(None, &root), insert(Some(0), &leaf)],
        text.as_bytes(),
    );
    assert_eq!(status, OK, "{result:?}");
    let leaf_id = doc.inserted[1];

    // Too small: the counts come back.
    let (status, info) = doc.read_paint(0, 0);
    assert_eq!(status, BUFFER_TOO_SMALL);
    assert_eq!(
        (info.command_count, info.glyph_count, info.clip_depth),
        (4, 5, 1)
    );
    assert_eq!(info.document_revision, result.document_revision);
    let (status, _) = doc.read_paint(4, 4);
    assert_eq!(status, BUFFER_TOO_SMALL);

    let (status, info) = doc.read_paint(u32::MAX, u32::MAX);
    assert_eq!(status, OK);
    assert_eq!(info.scene_revision, result.scene_revision);
    let expected: Vec<RawPaintCommand> = doc
        .document()
        .display_list()
        .commands
        .into_iter()
        .map(raw_paint)
        .collect();
    assert_eq!(&doc.paint[..4], expected.as_slice());
    assert_eq!(
        doc.paint[..4]
            .iter()
            .map(|command| command.kind)
            .collect::<Vec<_>>(),
        vec![PAINT_FILL, PAINT_PUSH_CLIP, PAINT_TEXT, PAINT_POP_CLIP]
    );
    let line = doc.paint[2];
    assert_eq!(line.node, leaf_id);
    assert_eq!(
        (line.font, line.first_glyph, line.glyph_count, line.rgba),
        (1, 0, 5, 0x1122_33ff)
    );
    assert_eq!(
        (line.rect.width, line.rect.height, line.baseline),
        (40.0, 18.0, 13.0)
    );
    assert_eq!(line.font_size, 16.0);
    let glyphs: Vec<(u32, f32)> = doc.glyphs[..5]
        .iter()
        .map(|glyph| (glyph.codepoint, glyph.x))
        .collect();
    assert_eq!(
        glyphs,
        vec![
            ('h' as u32, 0.0),
            ('e' as u32, 8.0),
            ('l' as u32, 16.0),
            ('l' as u32, 24.0),
            ('o' as u32, 32.0)
        ]
    );
    // Reserved and unused fields are zero.
    assert_eq!(doc.paint[0].reserved, 0);
    assert_eq!(doc.paint[0].font, 0);
    assert_eq!(doc.paint[3].rect, RawPaintRect::default());

    // The document shares the font: destroying the handle keeps it, and a new string is set in it.
    // SAFETY: created above, destroyed once.
    unsafe { lf_ui_text_font_destroy(text_font) };
    // "wörld": the ö is a missing glyph (no advance) but still a glyph.
    let world = text_style(2, 9, 6);
    let (status, _) = doc.apply(&[patch(leaf_id, fields::CONTENT, &world)], text.as_bytes());
    assert_eq!(status, OK);
    let (status, info) = doc.read_paint(u32::MAX, u32::MAX);
    assert_eq!((status, info.glyph_count), (OK, 5));
    assert_eq!(doc.glyphs[1].codepoint, 'ö' as u32);
    assert_eq!((doc.glyphs[1].x, doc.glyphs[2].x), (8.0, 8.0));
    assert_eq!(doc.paint[2].font, 2);
}

#[test]
fn invalid_text_fonts_and_buffers_are_refused_without_a_commit() {
    let mut doc = Doc::new();
    let text_font = font();
    assert_eq!(doc.add_font(text_font), (OK, 1));
    let (status, _) = doc.apply(
        &[
            insert(None, &sized(100.0, 50.0)),
            insert(Some(0), &sized(10.0, 10.0)),
        ],
        b"",
    );
    assert_eq!(status, OK);
    let leaf = doc.inserted[1];
    let revision = doc.document().document_revision();

    // The batch's text is not UTF-8.
    let (status, result) = doc.apply(
        &[patch(leaf, fields::CONTENT, &text_style(1, 0, 1))],
        b"a\xff",
    );
    assert_eq!(
        (status, result.error_operation),
        (INVALID_TEXT, NO_OPERATION)
    );
    // A range outside it, or inside a character: the operation is named.
    let (status, result) = doc.apply(
        &[
            patch(leaf, fields::RGBA, &Style::default()),
            patch(leaf, fields::CONTENT, &text_style(1, 1, 1)),
        ],
        "é".as_bytes(),
    );
    assert_eq!((status, result.error_operation), (INVALID_TEXT, 1));
    // A font the document does not hold: the node is named.
    let (status, result) = doc.apply(&[patch(leaf, fields::CONTENT, &text_style(2, 0, 1))], b"a");
    assert_eq!((status, result.error_node), (INVALID_FONT, leaf));
    // A null text with a length; a text over the limit.
    let operations = [patch(leaf, fields::RGBA, &Style::default())];
    assert_eq!(doc.apply_text(&operations, null(), 1).0, INVALID_ARGUMENT);
    assert_eq!(
        doc.apply_text(&operations, b"a".as_ptr(), (MAX_TEXT_BYTES + 1) as u32)
            .0,
        INVALID_COUNT
    );
    // A null text of length zero is no text.
    assert_eq!(doc.apply_text(&operations, null(), 0).0, OK);
    assert_eq!(doc.document().document_revision(), revision);

    // Fonts: a null font, a null or overlapping output.
    assert_eq!(doc.add_font(null()), (INVALID_FONT, 0));
    // SAFETY: the argument checks fail before anything is read.
    unsafe {
        assert_eq!(
            lf_ui_document_add_font(doc.handle, text_font, null_mut()),
            INVALID_ARGUMENT
        );
        assert_eq!(
            lf_ui_document_add_font(doc.handle, text_font, doc.handle.cast()),
            INVALID_ARGUMENT
        );
    }
    // Paint buffers: a null buffer with a capacity, overlapping buffers.
    let mut info = RawPaintInfo::default();
    // SAFETY: the argument checks fail before anything is written but the info.
    unsafe {
        assert_eq!(
            lf_ui_document_read_paint(doc.handle, null_mut(), 1, null_mut(), 0, &mut info),
            INVALID_ARGUMENT
        );
        let shared = doc.paint.as_mut_ptr();
        assert_eq!(
            lf_ui_document_read_paint(doc.handle, shared, 2, shared.cast(), 2, &mut info),
            INVALID_ARGUMENT
        );
        lf_ui_text_font_destroy(text_font);
    }
}

#[test]
fn reading_the_display_list_allocates_nothing_and_is_refused_from_a_callback() {
    let mut doc = Doc::new();
    let text_font = font();
    assert_eq!(doc.add_font(text_font), (OK, 1));
    let mut text = String::new();
    let mut operations = vec![insert(None, &sized(400.0, 2000.0))];
    for index in 0..40 {
        let start = text.len() as u32;
        text.push_str("some words in a row ");
        let mut leaf = text_style(1, start, 19);
        leaf.layout.width = Length::Points(80.0 + index as f64);
        leaf.rgba = 0x2222_22ff;
        operations.push(insert(Some(0), &leaf));
    }
    doc.paint = vec![RawPaintCommand::default(); 4096];
    doc.glyphs = vec![RawPaintGlyph::default(); 4096];
    let (status, _) = doc.apply(&operations, text.as_bytes());
    assert_eq!(status, OK);
    let (status, info) = doc.read_paint(u32::MAX, u32::MAX);
    assert_eq!(status, OK);
    assert_eq!(info.glyph_count, 40 * 15);
    let before = allocations();
    for _ in 0..50 {
        assert_eq!(doc.read_paint(u32::MAX, u32::MAX), (OK, info));
    }
    assert_eq!(allocations(), before);

    // From inside the document's own measure callback, reading is refused.
    struct Probe {
        document: *mut UiDocumentHandle,
        status: u32,
    }
    unsafe extern "C" fn measure(
        context: *mut c_void,
        _requests: *const RawMeasureRequest,
        count: u32,
        sizes: *mut RawSize,
    ) -> u32 {
        // SAFETY: the test passes a live probe and one writable size.
        unsafe {
            let probe = &mut *context.cast::<Probe>();
            let mut info = RawPaintInfo::default();
            probe.status =
                lf_ui_document_read_paint(probe.document, null_mut(), 0, null_mut(), 0, &mut info);
            sizes.write(RawSize {
                width: 5.0,
                height: 5.0,
            });
        }
        count
    }
    let mut probe = Probe {
        document: doc.handle,
        status: 0,
    };
    let host = Style {
        content: Some(3),
        ..Style::default()
    };
    let mut result = RawBatchResult::default();
    doc.document().verify_measurer = Some(|_, _| crate::flex::Size {
        width: 5.0,
        height: 5.0,
    });
    let revision = doc.document().document_revision();
    let operations = [insert(Some(0), &host)];
    let mut operations = operations;
    operations[0].parent = reference(REF_EXISTING, 0, doc.inserted[0]);
    // SAFETY: live buffers; the probe outlives the call.
    let status = unsafe {
        lf_ui_document_apply(
            doc.handle,
            revision,
            operations.as_ptr(),
            1,
            null(),
            0,
            doc.inserted.as_mut_ptr(),
            doc.inserted.len() as u32,
            doc.commands.as_mut_ptr(),
            doc.commands.len() as u32,
            Some(measure),
            (&raw mut probe).cast(),
            &mut result,
        )
    };
    assert_eq!(status, OK);
    assert_eq!(probe.status, REENTRANT_CALL);
    // SAFETY: created above, destroyed once.
    unsafe { lf_ui_text_font_destroy(text_font) };
    let list: DisplayList = doc.document().display_list();
    assert!(
        list.commands
            .iter()
            .any(|command| matches!(command, PaintCommand::Content { key: 3, .. }))
    );
}

#[test]
fn fonts_are_removed_and_replaced_across_the_abi() {
    let mut doc = Doc::new();
    let text_font = font();
    assert_eq!(doc.add_font(text_font), (OK, 1));
    assert_eq!(doc.add_font(text_font), (OK, 2));
    let text = "hello";
    let (status, _) = doc.apply(
        &[
            insert(None, &sized(200.0, 100.0)),
            insert(Some(0), &text_style(1, 0, 5)),
        ],
        text.as_bytes(),
    );
    assert_eq!(status, OK);
    // SAFETY: live handle and font; null pointers are documented.
    unsafe {
        assert_eq!(lf_ui_document_remove_font(doc.handle, 1), FONT_IN_USE);
        assert_eq!(
            lf_ui_document_replace_font(doc.handle, 1, text_font),
            FONT_IN_USE
        );
        assert_eq!(lf_ui_document_remove_font(doc.handle, 3), INVALID_FONT);
        assert_eq!(
            lf_ui_document_replace_font(doc.handle, 2, null_mut()),
            INVALID_FONT
        );
        assert_eq!(lf_ui_document_remove_font(null_mut(), 2), INVALID_ARGUMENT);
        assert_eq!(lf_ui_document_replace_font(doc.handle, 2, text_font), OK);
        assert_eq!(lf_ui_document_remove_font(doc.handle, 2), OK);
        assert_eq!(lf_ui_document_remove_font(doc.handle, 2), INVALID_FONT);
    }
    // The removed number comes back first.
    assert_eq!(doc.add_font(text_font), (OK, 2));
    // SAFETY: created above, destroyed once; the document keeps its shares.
    unsafe { lf_ui_text_font_destroy(text_font) };
    let (status, info) = doc.read_paint(u32::MAX, u32::MAX);
    assert_eq!((status, info.glyph_count), (OK, 5));
}

// ───────────────────────── Document ABI 43 at the boundary: hostile inputs (security rule 6b) ─────────────────────────

/// An insert under the existing node `parent`.
fn insert_under(parent: RawNodeId, style: RawStyle) -> RawOperation {
    RawOperation {
        kind: OP_INSERT,
        fields: fields::ALL,
        semantics: semantic_fields::ALL,
        parent: reference(REF_EXISTING, 0, parent),
        style,
        ..RawOperation::default()
    }
}

/// A patch of `target` under `fields` with `style`.
fn raw_patch(target: RawNodeId, fields: u32, style: RawStyle) -> RawOperation {
    RawOperation {
        kind: OP_PATCH,
        fields,
        target: reference(REF_EXISTING, 0, target),
        style,
        ..RawOperation::default()
    }
}

/// ABI 43 security: `paint_flags` with any bit but `LF_UI_PAINT_FLAG_OUTLINE`, or the outline set without the
/// background's mask, makes its operation malformed, in an insert as in a patch: the batch is refused at that
/// operation (after a valid one), nothing commits, and the display list reads as before.
#[test]
fn abi43_hostile_paint_flags_are_refused_and_commit_nothing() {
    let mut doc = Doc::new();
    let mut root = sized(100.0, 100.0);
    root.rgba = 0x0000_ffff;
    assert_eq!(doc.apply(&[insert(None, &root)], b"").0, OK);
    let root_id = doc.inserted[0];
    let (status, before) = doc.read_paint(256, 0);
    assert_eq!(status, OK);
    let listed: Vec<RawPaintCommand> = doc.paint[..before.command_count as usize].to_vec();
    let revision = doc.document().document_revision();
    let mut child = raw_style(&sized(10.0, 10.0));
    child.rgba = 0xff00_00ff;
    let valid = raw_patch(root_id, fields::RGBA, RawStyle { rgba: 0x00ff_00ff, ..RawStyle::default() });
    let mut hostile: Vec<u32> = (1..32).map(|bit| 1u32 << bit).collect();
    hostile.extend([u32::MAX, u32::MAX - 1, 0x8000_0001, 3, PAINT_FLAG_OUTLINE | (1 << 7)]);
    let mut cases = Vec::new();
    for &flags in &hostile {
        cases.push(insert_under(root_id, RawStyle { paint_flags: flags, ..child }));
        cases.push(raw_patch(root_id, fields::RGBA, RawStyle { rgba: 1, paint_flags: flags, ..RawStyle::default() }));
    }
    // The outline without the background's mask: a patch of the width alone, an insert under every mask but RGBA.
    cases.push(raw_patch(
        root_id,
        fields::WIDTH,
        RawStyle { width: raw_style(&sized(50.0, 0.0)).width, paint_flags: PAINT_FLAG_OUTLINE, ..RawStyle::default() },
    ));
    cases.push(RawOperation {
        fields: fields::ALL & !fields::RGBA,
        ..insert_under(root_id, RawStyle { rgba: 0, paint_flags: PAINT_FLAG_OUTLINE, ..child })
    });
    for case in cases {
        let (status, result) = doc.apply(&[valid, case], b"");
        assert_eq!(status, MALFORMED_OPERATION, "{case:?}");
        assert_eq!(result.error_operation, 1, "{case:?}");
        assert_eq!(doc.document().document_revision(), revision);
        let (status, after) = doc.read_paint(256, 0);
        assert_eq!(status, OK);
        assert_eq!(doc.paint[..after.command_count as usize], listed[..]);
    }
}

/// ABI 43 security: reading a display list with outlines (and the clips popped and pushed again around a clipping
/// box's own outline) writes nothing past the capacity given, whatever it is: below the count, `BUFFER_TOO_SMALL`
/// with the full count and every slot from the capacity on untouched; at the count, the same list as a roomy read.
#[test]
fn abi43_outline_commands_never_write_past_the_capacity() {
    use crate::flex::{Overflow, Position};
    let mut doc = Doc::new();
    let mut root = sized(300.0, 300.0);
    root.rgba = 0x0000_ffff;
    root.outline = true;
    root.layout.overflow = Overflow::Hidden;
    let mut operations = vec![insert(None, &root)];
    for index in 0..12u32 {
        let mut child = sized(20.0, 20.0);
        child.layout.display = flex::Display::Block;
        child.layout.position = if index % 3 == 0 { Position::Relative } else { Position::Static };
        child.layout.overflow = if index % 2 == 0 { Overflow::Hidden } else { Overflow::Visible };
        child.rgba = 0xff00_00ff;
        child.outline = index % 4 != 3;
        // Every other one inside the previous one, the rest under the root.
        let parent = if index % 2 == 1 { operations.len() as u32 - 1 } else { 0 };
        operations.push(insert(Some(parent), &child));
    }
    assert_eq!(doc.apply(&operations, b"").0, OK);
    let (status, full) = doc.read_paint(256, 0);
    assert_eq!(status, OK);
    let needed = full.command_count;
    let listed: Vec<RawPaintCommand> = doc.paint[..needed as usize].to_vec();
    assert!(listed.iter().filter(|command| command.kind == PAINT_OUTLINE).count() >= 9);
    let sentinel = RawPaintCommand {
        kind: 0xdead_beef,
        reserved: 0x5a5a_5a5a,
        ..RawPaintCommand::default()
    };
    for capacity in 0..=needed {
        doc.paint.iter_mut().for_each(|command| *command = sentinel);
        let (status, info) = doc.read_paint(capacity, 0);
        assert_eq!(info.command_count, needed, "capacity {capacity}");
        if capacity < needed {
            assert_eq!(status, BUFFER_TOO_SMALL, "capacity {capacity}");
        } else {
            assert_eq!(status, OK);
            assert_eq!(doc.paint[..needed as usize], listed[..]);
        }
        assert!(doc.paint[capacity as usize..].iter().all(|command| *command == sentinel), "capacity {capacity}");
    }
}

/// ABI 43 security, seeded: random documents of hostile styles through the C ABI (transformations all zero, the
/// identity, scaled, flipped, huge, -0.0, NaN or infinite; paint flags valid or random; clips, positions, z-indexes,
/// floats, display none) never panic across the boundary. A batch is applied or refused whole; every read of the
/// display list succeeds with its clips and transformations balanced, and an outline only for a node that has one.
#[test]
fn abi43_seeded_hostile_documents_never_panic_across_the_abi() {
    use crate::flex::{Display, Float, Overflow, Position};
    struct Lcg(u64);
    impl Lcg {
        fn next(&mut self) -> u64 {
            self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            self.0 >> 33
        }
        fn below(&mut self, n: u64) -> u64 {
            self.next() % n
        }
    }
    let mut random = Lcg(0x43_5ec_u64);
    let transforms: [[f64; 10]; 9] = [
        [0.0; 10],
        [1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
        [2.0, 0.0, 0.0, 0.5, 10.0, -5.0, -0.5, 0.0, 0.0, -0.25],
        [-1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, -1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
        [1e300, 0.0, 0.0, 1e300, 1e300, -1e300, 0.0, 0.0, 0.0, 0.0],
        [-0.0, 0.0, 0.0, -0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
        [f64::NAN, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0, f64::INFINITY, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
    ];
    let (mut applied, mut refused) = (0, 0);
    for _ in 0..200 {
        let mut doc = Doc::new();
        // Each node in a batch of its own: a refused one leaves the document as it was, the others build it.
        let mut live: Vec<(RawNodeId, u32)> = Vec::new();
        let count = 1 + random.below(30) as usize;
        for _ in 0..count {
            let mut style = sized(1.0 + random.below(120) as f64, 1.0 + random.below(80) as f64);
            style.layout.display = match random.below(6) {
                0 => Display::None,
                1 => Display::Flex,
                2 => Display::FlowRoot,
                _ => Display::Block,
            };
            style.layout.inline = random.below(5) == 0;
            style.layout.position = match random.below(6) {
                0 => Position::Absolute,
                1 => Position::Fixed,
                2 | 3 => Position::Static,
                _ => Position::Relative,
            };
            style.layout.float = if random.below(6) == 0 { Float::Left } else { Float::None };
            style.layout.overflow = if random.below(3) == 0 { Overflow::Hidden } else { Overflow::Visible };
            style.z_index = (random.below(4) == 0).then(|| random.below(5) as i32 - 2);
            style.rgba = random.next() as u32 | 0xff;
            let mut raw = raw_style(&style);
            raw.transform = transforms[random.below(transforms.len() as u64) as usize];
            raw.paint_flags = match random.below(8) {
                0 => random.next() as u32,
                1 | 2 => 0,
                _ => PAINT_FLAG_OUTLINE,
            };
            let operation = match live.len() {
                0 => insert(None, &style),
                n => insert_under(live[random.below(n as u64) as usize].0, raw),
            };
            let operation = RawOperation { style: raw, ..operation };
            let (status, _) = doc.apply(&[operation], b"");
            assert_ne!(status, PANIC);
            match status {
                OK => live.push((doc.inserted[0], raw.paint_flags)),
                MALFORMED_OPERATION => refused += 1,
                other => panic!("status {other}"),
            }
            let (status, info) = doc.read_paint(256, 0);
            assert_eq!(status, OK);
            let commands = &doc.paint[..info.command_count as usize];
            let (mut clips, mut transforms_open) = (0i64, 0i64);
            for command in commands {
                match command.kind {
                    PAINT_PUSH_CLIP => clips += 1,
                    PAINT_POP_CLIP => clips -= 1,
                    PAINT_PUSH_TRANSFORM => transforms_open += 1,
                    PAINT_POP_TRANSFORM => transforms_open -= 1,
                    _ => {}
                }
                assert!(clips >= 0 && transforms_open >= 0);
            }
            assert_eq!((clips, transforms_open), (0, 0));
            for command in commands.iter().filter(|command| command.kind == PAINT_OUTLINE) {
                let flags = live.iter().find(|(id, _)| *id == command.node).expect("a live node").1;
                assert_eq!(flags, PAINT_FLAG_OUTLINE);
                applied += 1;
            }
        }
    }
    // Both paths are exercised: outlines drawn, and hostile operations refused.
    assert!(applied > 200 && refused > 100, "{applied} outlines, {refused} refused");
}

// ───────────────────────── Style table consistency at the boundary (audit of 2026-11-25, E2) ─────────────────────────

/// E2: a node whose style goes A, B, A, B in one batch released A twice; the table freed it twice and two later new
/// styles shared its id, so one node read another's style (the audit's probe: P, 20 wide and 0x333333ff, read 30 and
/// 0x444444ff). Each new node now keeps its own style, and the table recounts after every batch (test builds).
#[test]
fn e2_a_style_released_twice_in_a_batch_is_freed_once() {
    let mut doc = Doc::new();
    let mut root = sized(300.0, 300.0);
    root.layout.display = flex::Display::Block;
    let mut node = sized(10.0, 10.0);
    node.layout.display = flex::Display::Block;
    node.rgba = 0x1111_11ff;
    assert_eq!(doc.apply(&[insert(None, &root), insert(Some(0), &node)], b"").0, OK);
    let (root_id, node_id) = (doc.inserted[0], doc.inserted[1]);
    let color = |rgba: u32| raw_patch(node_id, fields::RGBA, RawStyle { rgba, ..RawStyle::default() });
    // A (0x111111ff) -> B -> A -> B in one batch.
    let (status, _) = doc.apply(&[color(0x2222_22ff), color(0x1111_11ff), color(0x2222_22ff)], b"");
    assert_eq!(status, OK);
    // Two new nodes with styles of their own.
    let mut p = sized(20.0, 10.0);
    p.layout.display = flex::Display::Block;
    p.rgba = 0x3333_33ff;
    let mut q = sized(30.0, 10.0);
    q.layout.display = flex::Display::Block;
    q.rgba = 0x4444_44ff;
    let (status, _) = doc.apply(
        &[insert_under(root_id, raw_style(&p)), insert_under(root_id, raw_style(&q))],
        b"",
    );
    assert_eq!(status, OK);
    let (p_id, q_id) = (doc.inserted[0], doc.inserted[1]);
    let style = |doc: &mut Doc, id: RawNodeId| {
        let node = NodeId::from_parts(id.document, id.slot, id.generation);
        doc.document().style_of(node).map(|style| (style.rgba, style.layout.width))
    };
    assert_eq!(style(&mut doc, p_id), Some((0x3333_33ff, Length::Points(20.0))));
    assert_eq!(style(&mut doc, q_id), Some((0x4444_44ff, Length::Points(30.0))));
    assert_eq!(style(&mut doc, node_id).map(|(rgba, _)| rgba), Some(0x2222_22ff));
}

/// E2 and F4, seeded: random batches of patches (colours, outlines, z-indexes from a small palette, so that styles are
/// shared, released and taken again), removals, reinsertions and rolled-back batches (a last operation that moves the
/// root) through the C ABI. No status is PANIC; after each batch the document's own consistency check (test builds:
/// style counts recounted from the slots, no style free twice, \`z_indexed\` and \`outlined\` recounted) holds, every
/// read of the display list succeeds with its clips balanced and finite rectangles, and an outline only for a live
/// node whose style has one.
#[test]
fn e2_seeded_patches_removals_and_rollbacks_keep_the_styles_consistent() {
    use crate::flex::Position;
    struct Lcg(u64);
    impl Lcg {
        fn next(&mut self) -> u64 {
            self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            self.0 >> 33
        }
        fn below(&mut self, n: u64) -> u64 {
            self.next() % n
        }
    }
    let mut random = Lcg(0xe2_5717_u64);
    let palette = [0x1111_11ff, 0x2222_22ff, 0x3333_33ff, 0x4444_44ff];
    let (mut committed, mut rolled_back, mut outlines) = (0, 0, 0);
    for _ in 0..60 {
        let mut doc = Doc::new();
        let mut root = sized(400.0, 400.0);
        root.layout.display = flex::Display::Block;
        root.layout.position = Position::Relative;
        assert_eq!(doc.apply(&[insert(None, &root)], b"").0, OK);
        let root_id = doc.inserted[0];
        let mut live: Vec<RawNodeId> = vec![root_id];
        for _ in 0..40 {
            let mut operations = Vec::new();
            for _ in 0..(1 + random.below(6)) {
                match random.below(5) {
                    // A colour and an outline flag from the palette.
                    0 | 1 => {
                        let target = live[random.below(live.len() as u64) as usize];
                        operations.push(raw_patch(
                            target,
                            fields::RGBA,
                            RawStyle {
                                rgba: palette[random.below(4) as usize],
                                paint_flags: if random.below(2) == 0 { PAINT_FLAG_OUTLINE } else { 0 },
                                ..RawStyle::default()
                            },
                        ));
                    }
                    // A z-index on or off (the position field).
                    2 => {
                        let target = live[random.below(live.len() as u64) as usize];
                        let mut style = sized(10.0, 10.0);
                        style.layout.position = if random.below(2) == 0 { Position::Relative } else { Position::Static };
                        style.z_index = (random.below(2) == 0).then(|| random.below(3) as i32 - 1);
                        operations.push(raw_patch(target, fields::POSITION, raw_style(&style)));
                    }
                    // A new node under a live one, its style from the palette.
                    3 => {
                        let parent = live[random.below(live.len() as u64) as usize];
                        let mut style = sized(10.0 + random.below(3) as f64, 10.0);
                        style.layout.display = flex::Display::Block;
                        style.rgba = palette[random.below(4) as usize];
                        style.outline = random.below(2) == 0;
                        operations.push(insert_under(parent, raw_style(&style)));
                    }
                    // A subtree removed (not the root).
                    _ => {
                        if live.len() > 1 {
                            let target = live[1 + random.below(live.len() as u64 - 1) as usize];
                            operations.push(RawOperation {
                                kind: OP_REMOVE_SUBTREE,
                                target: reference(REF_EXISTING, 0, target),
                                ..RawOperation::default()
                            });
                        }
                    }
                }
            }
            // One batch in four is rolled back by a last operation the document refuses after staging the others.
            let roll_back = random.below(4) == 0;
            if roll_back {
                operations.push(RawOperation {
                    kind: OP_MOVE,
                    target: reference(REF_EXISTING, 0, root_id),
                    parent: reference(REF_EXISTING, 0, root_id),
                    ..RawOperation::default()
                });
            }
            let (status, _) = doc.apply(&operations, b"");
            assert_ne!(status, PANIC);
            if status == OK {
                committed += 1;
            } else {
                rolled_back += 1;
            }
            // The live nodes, from the document.
            let document = doc.document();
            live.retain(|id| {
                let node = NodeId::from_parts(id.document, id.slot, id.generation);
                document.style_of(node).is_some()
            });
            if status == OK {
                // Inserted ids come in insert order (all zero for one removed in the same batch).
                let inserts = operations.iter().filter(|operation| operation.kind == OP_INSERT).count();
                for &id in &doc.inserted[..inserts] {
                    if id != RawNodeId::default() {
                        live.push(id);
                    }
                }
            }
            let (status, info) = doc.read_paint(256, 0);
            if status == BUFFER_TOO_SMALL {
                continue;
            }
            assert_eq!(status, OK);
            let commands = doc.paint[..info.command_count as usize].to_vec();
            let mut clips = 0i64;
            for command in &commands {
                match command.kind {
                    PAINT_PUSH_CLIP => clips += 1,
                    PAINT_POP_CLIP => clips -= 1,
                    _ => {}
                }
                assert!(clips >= 0);
                let rect = command.rect;
                assert!(
                    rect.x.is_finite() && rect.y.is_finite() && rect.width.is_finite() && rect.height.is_finite(),
                    "{command:?}"
                );
            }
            assert_eq!(clips, 0);
            for command in commands.iter().filter(|command| command.kind == PAINT_OUTLINE) {
                let node = NodeId::from_parts(command.node.document, command.node.slot, command.node.generation);
                assert_eq!(doc.document().style_of(node).map(|style| style.outline), Some(true));
                outlines += 1;
            }
        }
    }
    assert!(committed > 500 && rolled_back > 300 && outlines > 1000, "{committed} {rolled_back} {outlines}");
}

/// F5 (audit of 2026-11-25): finite but huge transformations, axis-aligned or not, around boxes with backgrounds,
/// borders, radii and outlines give a display list whose every value is a finite float (rectangles, radii, border
/// widths, matrices, baselines): within 1e18, never infinite or NaN.
#[test]
fn f5_huge_transformations_give_finite_paint_values() {
    let transforms: [[f64; 10]; 4] = [
        [1e300, 0.0, 0.0, 1e300, 1e300, -1e300, 0.0, 0.0, 0.0, 0.0],
        [0.0, 1e300, -1e300, 0.0, 1e300, 1e300, 1e300, 0.0, 0.0, 1e300],
        [1e-300, 0.0, 0.0, 1e-300, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
        [-1e300, 1e300, 1e300, -1e300, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
    ];
    for transform in transforms {
        let mut doc = Doc::new();
        let mut root = sized(300.0, 300.0);
        root.layout.display = flex::Display::Block;
        let mut boxed = sized(100.0, 100.0);
        boxed.layout.display = flex::Display::Block;
        boxed.layout.border = crate::flex::Edges { left: 2.0, top: 2.0, right: 2.0, bottom: 2.0 };
        boxed.border_rgba = 0xff;
        boxed.rgba = 0xff00_00ff;
        boxed.radii = crate::retained::Corners { top_left: 8.0, top_right: 8.0, bottom_right: 8.0, bottom_left: 8.0 };
        boxed.outline = true;
        let mut raw = raw_style(&boxed);
        raw.transform = transform;
        let mut inner = sized(10.0, 10.0);
        inner.rgba = 0x00ff_00ff;
        inner.outline = true;
        let (status, _) = doc.apply(
            &[insert(None, &root), RawOperation { style: raw, ..insert(Some(0), &boxed) }, insert(Some(1), &inner)],
            b"",
        );
        assert_eq!(status, OK, "{transform:?}");
        let (status, info) = doc.read_paint(256, 0);
        assert_eq!(status, OK);
        for command in &doc.paint[..info.command_count as usize] {
            let values = [
                command.rect.x,
                command.rect.y,
                command.rect.width,
                command.rect.height,
                command.radii.top_left,
                command.radii.top_right,
                command.radii.bottom_right,
                command.radii.bottom_left,
                command.border.left,
                command.border.top,
                command.border.right,
                command.border.bottom,
                command.font_size,
                command.baseline,
            ];
            assert!(values.iter().all(|value| value.is_finite() && value.abs() <= 1e18), "{transform:?} {command:?}");
        }
    }
}
