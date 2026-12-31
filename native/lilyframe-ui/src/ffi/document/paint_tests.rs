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
    x_height: 0.0,
    cap_height: 0.0,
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
                orientation: crate::text::TextOrientation::Mixed,
                combine_upright: false,
                autospace: false,
                hollow: false,
                fit: crate::text::TextFit::NONE,
                hyphen: crate::text::Hyphen::DASH,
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
                justify: Default::default(),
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
    assert_eq!(doc.paint[0].flags, 0);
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
    // (The second paint keeps what the first gave.)
    let _once = crate::retained::AsInAProgram::begin();
    assert_eq!(doc.read_paint(u32::MAX, u32::MAX), (OK, info));
    assert_eq!(doc.read_paint(u32::MAX, u32::MAX), (OK, info));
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
    // Bit 1 is the stacking context's marker since document ABI 45.
    let mut hostile: Vec<u32> = (2..32).map(|bit| 1u32 << bit).collect();
    hostile.extend([u32::MAX, u32::MAX - 1, 0x8000_0001, 7, PAINT_FLAG_OUTLINE | (1 << 7)]);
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
        flags: 0x5a5a_5a5a,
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

// ───────────────────────── Document ABI 44 at the boundary: hostile columns (security rule 6b) ─────────────────────────

/// A valid multi-column record: three columns 100 wide at least, a solid rule.
fn columns_record() -> RawMulticol {
    RawMulticol {
        column_height: 0.0,
        column_count: 3,
        flags: 0,
        column_width: 100.0,
        rule_width: 1.0,
        rule_rgba: 0xff,
        rule_style: crate::flex::column_rule::SOLID,
    }
}

/// ABI 44: a valid record decodes into the node's columns with `LF_UI_EXTRA_MULTICOL`, in an insert as in a patch.
#[test]
fn abi44_a_multicol_record_crosses_the_abi() {
    let mut doc = Doc::new();
    let mut root = sized(600.0, 400.0);
    root.layout.display = flex::Display::Block;
    let mut operation = insert(None, &root);
    operation.extras = extras::MULTICOL;
    operation.multicol = columns_record();
    assert_eq!(doc.apply(&[operation], b"").0, OK);
    let root_id = doc.inserted[0];
    let node = NodeId::from_parts(root_id.document, root_id.slot, root_id.generation);
    let expected = crate::flex::Multicol {
        height: 0.0,
        count: 3,
        width: 100.0,
        flags: 0,
        rule_width: 1.0,
        rule_rgba: 0xff,
        rule_style: crate::flex::column_rule::SOLID,
    };
    assert_eq!(doc.document().style_of(node).and_then(|style| style.multicol), Some(expected));
    // A patch with the extra and an all-zero record takes the columns away; without the extra it keeps them.
    let mut keep = raw_patch(root_id, fields::RGBA, RawStyle { rgba: 0x10, ..RawStyle::default() });
    assert_eq!(doc.apply(&[keep], b"").0, OK);
    assert_eq!(doc.document().style_of(node).and_then(|style| style.multicol), Some(expected));
    keep.extras = extras::MULTICOL;
    keep.multicol = RawMulticol::default();
    assert_eq!(doc.apply(&[keep], b"").0, OK);
    assert_eq!(
        doc.document().style_of(node).and_then(|style| style.multicol),
        Some(crate::flex::Multicol::default())
    );
}

/// ABI 44 security: hostile multi-column records are malformed, in an insert as in a patch, and so is a record set
/// without its extra, an unknown extra, and a record in a MOVE or a REMOVE: the batch is refused at that operation
/// (after a valid one), nothing commits, and the display list reads as before.
#[test]
fn abi44_hostile_multicol_records_are_refused_and_commit_nothing() {
    let mut doc = Doc::new();
    let mut root = sized(300.0, 300.0);
    root.rgba = 0x0000_ffff;
    let child = sized(10.0, 10.0);
    let mut operations = vec![insert(None, &root), insert(Some(0), &child)];
    operations[0].extras = extras::MULTICOL;
    operations[0].multicol = columns_record();
    assert_eq!(doc.apply(&operations, b"").0, OK);
    let (root_id, child_id) = (doc.inserted[0], doc.inserted[1]);
    let (status, before) = doc.read_paint(256, 0);
    assert_eq!(status, OK);
    let listed: Vec<RawPaintCommand> = doc.paint[..before.command_count as usize].to_vec();
    let revision = doc.document().document_revision();
    let valid = raw_patch(root_id, fields::RGBA, RawStyle { rgba: 0x00ff_00ff, ..RawStyle::default() });
    let good = columns_record();
    let mut records = vec![
        RawMulticol { column_count: crate::flex::Multicol::MAX_COUNT + 1, ..good },
        RawMulticol { column_count: u32::MAX, ..good },
        RawMulticol { column_width: f64::NAN, ..good },
        RawMulticol { column_width: f64::INFINITY, ..good },
        RawMulticol { column_width: -1.0, ..good },
        RawMulticol { column_width: f64::MIN, ..good },
        RawMulticol { rule_width: f64::NAN, ..good },
        RawMulticol { rule_width: f64::NEG_INFINITY, ..good },
        RawMulticol { rule_width: -0.5, ..good },
        // Finite but past the core's coordinate limit (audit of 2026-11-25, A4: a rule 1e300 wide was an infinite
        // rectangle in the display list).
        RawMulticol { column_width: 1e300, ..good },
        RawMulticol { column_width: crate::layout::MAX_COORDINATE * 2.0, ..good },
        RawMulticol { rule_width: 1e300, ..good },
        RawMulticol { rule_width: f64::MAX, ..good },
        RawMulticol { rule_style: crate::flex::column_rule::LAST + 1, ..good },
        RawMulticol { rule_style: u32::MAX, ..good },
    ];
    // Bit 9 is `box-decoration-break: clone`; the bits past it are unknown.
    for bit in 10..32 {
        records.push(RawMulticol { flags: 1 << bit, ..good });
    }
    let mut cases = Vec::new();
    for record in records {
        let mut inserted = insert_under(root_id, raw_style(&child));
        inserted.extras = extras::MULTICOL;
        inserted.multicol = record;
        cases.push(inserted);
        let mut patched = raw_patch(child_id, 0, RawStyle::default());
        patched.extras = extras::MULTICOL;
        patched.multicol = record;
        cases.push(patched);
    }
    // A record without its extra; unknown extras; a record or an extra in a MOVE or a REMOVE.
    let mut stray = insert_under(root_id, raw_style(&child));
    stray.multicol = good;
    cases.push(stray);
    // (Bit 2, a shape, comes with a display alone; bit 3, a depth, with none.)
    for bit in (2..32).filter(|&bit| bit != 3) {
        let mut unknown = raw_patch(child_id, 0, RawStyle::default());
        unknown.extras = 1 << bit;
        cases.push(unknown);
    }
    let moved = RawOperation {
        kind: OP_MOVE,
        target: reference(REF_EXISTING, 0, child_id),
        parent: reference(REF_EXISTING, 0, root_id),
        multicol: good,
        ..RawOperation::default()
    };
    cases.push(moved);
    cases.push(RawOperation { multicol: RawMulticol::default(), extras: extras::MULTICOL, ..moved });
    cases.push(RawOperation {
        kind: OP_REMOVE_SUBTREE,
        target: reference(REF_EXISTING, 0, child_id),
        multicol: good,
        ..RawOperation::default()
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

/// ABI 44 security: the extreme columns a record may ask for lay out and paint in bounded time with finite boxes: the
/// most columns (65 535) in a box 10 wide and in one 1e8 wide, a column width at the coordinate limit and of 1e-300, a zero
/// count and width with every flag (a child's place, not a container), `column-fill: auto` in a height of 0, rules of
/// 1e6, gaps of 0 and 1e8; the display list has at most one rule fewer than the container's children. Columns that would
/// lie past the core's coordinate limit refuse the batch (`GEOMETRY_LIMIT`), committing nothing.
#[test]
fn abi44_extreme_columns_lay_out_and_paint_within_bounds() {
    use crate::flex::{Multicol, multicol_flags};
    let cases: [(f64, f64, RawMulticol); 8] = [
        (10.0, 0.0, RawMulticol { column_count: Multicol::MAX_COUNT, column_width: 0.0, ..columns_record() }),
        (1e8, 0.0, RawMulticol { column_count: Multicol::MAX_COUNT, column_width: 0.0, ..columns_record() }),
        (300.0, 0.0, RawMulticol { column_count: 0, column_width: crate::layout::MAX_COORDINATE, ..columns_record() }),
        (300.0, 0.0, RawMulticol { column_count: 0, column_width: 1e-300, ..columns_record() }),
        (300.0, 0.0, RawMulticol { column_count: 0, column_width: 0.0, flags: multicol_flags::ALL & !multicol_flags::WRAP_WRAP, ..columns_record() }),
        (300.0, 1e8, RawMulticol { column_count: 2, flags: multicol_flags::FILL_AUTO, ..columns_record() }),
        (300.0, 0.0, RawMulticol { column_count: 4, rule_width: crate::layout::MAX_COORDINATE, ..columns_record() }),
        (300.0, 1e8, RawMulticol { column_count: 3, ..columns_record() }),
    ];
    for (width, gap, record) in cases {
        let mut doc = Doc::new();
        let mut container = sized(width, 0.0);
        container.layout.display = flex::Display::Block;
        container.layout.height = if record.flags & multicol_flags::FILL_AUTO != 0 {
            Length::Points(0.0)
        } else {
            Length::Auto
        };
        container.layout.column_gap = Length::Points(gap);
        let mut operations = vec![insert(None, &container)];
        operations[0].extras = extras::MULTICOL;
        operations[0].multicol = record;
        for index in 0..40u32 {
            let mut child = sized(0.0, f64::from(index % 7) * 3.0 + 1.0);
            child.layout.display = flex::Display::Block;
            child.layout.width = Length::Auto;
            child.layout.position = crate::flex::Position::Static;
            // Clipped, so kept whole (the columns cut an empty block, step 2a, with a background too, 2c;
            // `abi44_sliced_*` cuts them).
            child.layout.overflow = flex::Overflow::Hidden;
            operations.push(insert(Some(0), &child));
        }
        let (status, _) = doc.apply(&operations, b"");
        let (read, info) = doc.read_paint(256, 0);
        assert_eq!(read, OK, "{record:?}");
        if status == GEOMETRY_LIMIT {
            // Columns past the core's coordinate limit (one per child, 1e8 apart): refused whole, nothing committed.
            assert_eq!(record.flags & multicol_flags::FILL_AUTO, multicol_flags::FILL_AUTO, "{record:?}");
            assert_eq!(info.command_count, 0);
            continue;
        }
        assert_eq!(status, OK, "{record:?}");
        let commands = &doc.paint[..info.command_count as usize];
        let rules = commands.iter().filter(|command| command.kind == PAINT_COLUMN_RULE).count();
        assert!(rules < 40, "{record:?}: {rules} rules");
        for command in commands.iter().filter(|command| command.kind == PAINT_FILL) {
            let rect = command.rect;
            assert!(rect.width >= 0.0 && rect.height >= 0.0, "{record:?}: {rect:?}");
            assert!(rect.x.is_finite() && rect.y.is_finite(), "{record:?}: {rect:?}");
        }
    }
}

/// ABI 44 security, seeded: random multi-column containers and children through the C ABI (random counts, widths,
/// flags, rules, gaps, heights; records valid or random; nested containers; display none, positions, floats) never
/// panic across the boundary: each operation is applied or refused, every read of the display list succeeds with its
/// clips balanced, and a rule only for a live node that is a multi-column container.
#[test]
fn abi44_seeded_hostile_columns_never_panic_across_the_abi() {
    use crate::flex::{Display, Float, Position};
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
    let mut random = Lcg(0x44_c01_u64);
    let (mut applied, mut refused, mut rules) = (0, 0, 0);
    for _ in 0..150 {
        let mut doc = Doc::new();
        let mut live: Vec<(RawNodeId, bool)> = Vec::new();
        for _ in 0..(1 + random.below(30)) {
            let mut style = sized(random.below(400) as f64, random.below(120) as f64);
            style.layout.display = match random.below(6) {
                0 => Display::None,
                1 => Display::Flex,
                2 => Display::FlowRoot,
                _ => Display::Block,
            };
            if random.below(3) == 0 {
                style.layout.height = Length::Auto;
            }
            if random.below(3) == 0 {
                style.layout.width = Length::Auto;
            }
            style.layout.position = match random.below(6) {
                0 => Position::Absolute,
                1 | 2 => Position::Static,
                _ => Position::Relative,
            };
            style.layout.float = if random.below(8) == 0 { Float::Left } else { Float::None };
            style.layout.column_gap = Length::Points(random.below(40) as f64);
            style.rgba = 0xff;
            let record = match random.below(6) {
                0 => RawMulticol {
                    column_height: 0.0,
                    column_count: random.next() as u32,
                    flags: random.next() as u32,
                    column_width: f64::from_bits(random.next() << 31 | random.next()),
                    rule_width: f64::from_bits(random.next() << 31 | random.next()),
                    rule_rgba: random.next() as u32,
                    rule_style: random.next() as u32,
                },
                1 | 2 => RawMulticol::default(),
                _ => RawMulticol {
                    column_height: 0.0,
                    column_count: random.below(6) as u32,
                    flags: random.below(32) as u32,
                    column_width: [0.0, 30.0, 100.0, 1e12][random.below(4) as usize],
                    rule_width: random.below(5) as f64,
                    rule_rgba: 0xff,
                    rule_style: random.below(11) as u32,
                },
            };
            let mut operation = match live.len() {
                0 => insert(None, &style),
                n => insert_under(live[random.below(n as u64) as usize].0, raw_style(&style)),
            };
            if record != RawMulticol::default() || random.below(2) == 0 {
                operation.extras = extras::MULTICOL;
            }
            operation.multicol = record;
            let (status, _) = doc.apply(&[operation], b"");
            assert_ne!(status, PANIC);
            if status == OK {
                applied += 1;
                let container = operation.extras & extras::MULTICOL != 0
                    && (record.column_count > 0 || record.column_width > 0.0);
                live.push((doc.inserted[0], container));
            } else {
                refused += 1;
            }
            let (status, info) = doc.read_paint(256, 0);
            assert_eq!(status, OK);
            let commands = &doc.paint[..info.command_count as usize];
            let mut clips = 0i64;
            for command in commands {
                match command.kind {
                    PAINT_PUSH_CLIP => clips += 1,
                    PAINT_POP_CLIP => clips -= 1,
                    _ => {}
                }
                assert!(clips >= 0);
            }
            assert_eq!(clips, 0);
            for command in commands.iter().filter(|command| command.kind == PAINT_COLUMN_RULE) {
                let container = live.iter().find(|(id, _)| *id == command.node).expect("a live node").1;
                assert!(container);
                rules += 1;
            }
        }
    }
    assert!(applied > 1000 && refused > 50 && rules > 20, "{applied} applied, {refused} refused, {rules} rules");
}

/// ABI 44 security (audit of 2026-11-25, A1): children moved by a margin of 1e6 to 1e9, or by `position: relative`
/// with `left: 1e9`, in two columns and in 65 535 columns of 1/64 px, give fewer rules than children, whatever their
/// boxes say: the rules are the columns layout filled. A child past the coordinate limit refuses the batch.
#[test]
fn abi44_offset_children_draw_fewer_rules_than_children() {
    use crate::flex::{Multicol, Position};
    let mut laid_out = 0;
    for (count, width) in [(2, 300.0), (Multicol::MAX_COUNT, 1024.0)] {
        for offset in [1e6, 1e7, 1e8, 1e9] {
            for relative in [false, true] {
                let mut doc = Doc::new();
                let mut container = sized(width, 0.0);
                container.layout.display = flex::Display::Block;
                container.layout.height = Length::Auto;
                container.layout.column_gap = Length::Points(0.0);
                let mut operations = vec![insert(None, &container)];
                operations[0].extras = extras::MULTICOL;
                operations[0].multicol = RawMulticol { column_count: count, column_width: 0.0, ..columns_record() };
                for index in 0..8u32 {
                    let mut child = sized(0.0, 10.0);
                    child.layout.display = flex::Display::Block;
                    child.layout.width = Length::Auto;
                    child.layout.position = Position::Static;
                    // Clipped, so kept whole (the columns cut an empty block, step 2a, with a background too, 2c).
                    child.layout.overflow = flex::Overflow::Hidden;
                    if index % 2 == 0 {
                        if relative {
                            child.layout.position = Position::Relative;
                            child.layout.inset.left = Length::Points(offset);
                        } else {
                            child.layout.margin.left = Length::Points(offset);
                        }
                    }
                    operations.push(insert(Some(0), &child));
                }
                let started = std::time::Instant::now();
                let (status, _) = doc.apply(&operations, b"");
                let (read, info) = doc.read_paint(256, 0);
                assert_eq!(read, OK);
                assert!(started.elapsed().as_secs() < 5, "{count} {offset} {relative}");
                if status == GEOMETRY_LIMIT {
                    assert_eq!(info.command_count, 0);
                    continue;
                }
                assert_eq!(status, OK, "{count} {offset} {relative}");
                laid_out += 1;
                let rules =
                    doc.paint[..info.command_count as usize].iter().filter(|command| command.kind == PAINT_COLUMN_RULE).count();
                assert!(rules < 8, "{count} columns, offset {offset}, relative {relative}: {rules} rules");
                // Two columns of four, or eight columns of one: a rule between each two.
                assert_eq!(rules, if count == 2 { 1 } else { 7 }, "{count} columns, offset {offset}, relative {relative}");
            }
        }
    }
    assert!(laid_out >= 12, "{laid_out}");
}

/// ABI 44 security (audit of 2026-11-25, A2): 19 999 children with `break-before: column` on every other one, in
/// 65 535 columns, lay out within a second or so (the estimate's implicit breaks through a heap; before, 3 s for
/// 10 000 children in a release build, about 20 s at the worst).
#[test]
fn abi44_many_runs_in_the_most_columns_lay_out_quickly() {
    use crate::flex::Multicol;
    let mut doc = Doc::new();
    // Room for a batch of 10 000 inserts and the scene updates of 20 000 nodes.
    doc.inserted.resize(10_000, RawNodeId::default());
    doc.commands.resize(65_536, RawSceneCommand::default());
    let mut container = sized(1e6, 0.0);
    container.layout.display = flex::Display::Block;
    container.layout.height = Length::Auto;
    container.layout.column_gap = Length::Points(0.0);
    let mut operations = vec![insert(None, &container)];
    operations[0].extras = extras::MULTICOL;
    operations[0].multicol = RawMulticol { column_count: Multicol::MAX_COUNT, column_width: 0.0, ..columns_record() };
    let child_of = |index: u32| {
        let mut child = sized(0.0, f64::from(index % 5) + 1.0);
        child.layout.display = flex::Display::Block;
        child.layout.width = Length::Auto;
        child.layout.position = crate::flex::Position::Static;
        let (extras, multicol) = if index % 2 == 1 {
            (
                extras::MULTICOL,
                RawMulticol {
                    flags: crate::flex::multicol_flags::BREAK_BEFORE,
                    column_count: 0,
                    column_width: 0.0,
                    ..columns_record()
                },
            )
        } else {
            (0, RawMulticol::default())
        };
        (child, extras, multicol)
    };
    // A batch holds at most 10 000 operations: the container and 9 999 children, then 10 001 more in a second batch
    // that lays the 20 000 out again (as the audit's probe did).
    for index in 0..9_999u32 {
        let (child, extras, multicol) = child_of(index);
        operations.push(RawOperation { extras, multicol, ..insert(Some(0), &child) });
    }
    assert_eq!(doc.apply(&operations, b"").0, OK);
    let container_id = doc.inserted[0];
    let more: Vec<RawOperation> = (9_999..19_999u32)
        .map(|index| {
            let (child, extras, multicol) = child_of(index);
            RawOperation { extras, multicol, ..insert_under(container_id, raw_style(&child)) }
        })
        .collect();
    let started = std::time::Instant::now();
    let (status, _) = doc.apply(&more, b"");
    let elapsed = started.elapsed();
    assert_eq!(status, OK);
    // A debug build with the consistency checks: generous, still far below the seconds of the scan.
    assert!(elapsed.as_secs_f64() < 4.0, "{elapsed:?}");
    let (read, info) = doc.read_paint(256, 0);
    assert!(read == OK || read == BUFFER_TOO_SMALL);
    assert!(info.command_count < 60_000, "{}", info.command_count);
}

/// Builds a multi-column container (`count` columns `width` wide without gaps, `fill_auto` in a definite `height`)
/// with `children` (height, painted) under it, or nested `depth` deep around one: the operations of one batch.
fn split_columns_batch(
    width: f64,
    count: u32,
    fill_auto: Option<f64>,
    children: &[(f64, bool)],
    depth: usize,
) -> Vec<RawOperation> {
    let mut container = sized(width, 0.0);
    container.layout.display = flex::Display::Block;
    container.layout.height = fill_auto.map_or(Length::Auto, Length::Points);
    container.layout.column_gap = Length::Points(0.0);
    let mut operations = vec![insert(None, &container)];
    operations[0].extras = extras::MULTICOL;
    operations[0].multicol = RawMulticol {
        column_count: count,
        column_width: 0.0,
        flags: if fill_auto.is_some() { crate::flex::multicol_flags::FILL_AUTO } else { 0 },
        ..columns_record()
    };
    let block = |height: f64, painted: bool| {
        let mut child = sized(0.0, height);
        child.layout.display = flex::Display::Block;
        child.layout.width = Length::Auto;
        child.layout.position = crate::flex::Position::Static;
        if painted {
            child.rgba = 0x8080_80ff;
        }
        child
    };
    let mut parent = 0u32;
    for _ in 0..depth {
        let mut around = block(0.0, false);
        around.layout.height = Length::Auto;
        operations.push(insert(Some(parent), &around));
        parent = operations.len() as u32 - 1;
    }
    for &(height, painted) in children {
        operations.push(insert(Some(parent), &block(height, painted)));
    }
    operations
}

/// ABI 44 step 2a security (rule 6b): blocks cut between columns stay within bounds through the C ABI. An empty block
/// 1e8 high in 65 535 columns; the same in \`column-fill: auto\` columns 1/64 px high (cut into at most 131 070 columns,
/// the rest overflowing the last); 2 500 whole children of 1 px and 2 500 cut ones of 1e5 in 65 535 columns of 1/64 px
/// (the balancing passes count the cuts, never walk them); 120 nested blocks around one 1e6 high (the core's depth
/// limit is 128), and 200 (refused: `LF_UI_DEPTH_LIMIT`). Each lays out in bounded time with finite boxes, or is
/// refused whole with a limit status; the rules are at most 65 534, as many in the first two (all the columns hold a
/// fragment), none in columns 0 high (nothing is cut).
///
/// The nests are laid out on a stack of the size the layout's depth limit is held to (4 MiB in a debug build, which
/// needs about 2.1 MB at that depth, past a test thread's 2 MiB; 1 MiB in release), as the other deep trees' tests.
#[test]
fn abi44_sliced_blocks_stay_within_bounds() {
    let size = if cfg!(debug_assertions) { 4 << 20 } else { 1 << 20 };
    let worker = std::thread::Builder::new().stack_size(size).spawn(sliced_blocks_stay_within_bounds).unwrap();
    if let Err(panic) = worker.join() {
        std::panic::resume_unwind(panic);
    }
}

fn sliced_blocks_stay_within_bounds() {
    use crate::flex::Multicol;
    let mixed: Vec<(f64, bool)> = (0..5_000).map(|index| if index % 2 == 0 { (1.0, true) } else { (1e5, false) }).collect();
    let cases: [(f64, u32, Option<f64>, Vec<(f64, bool)>, usize); 6] = [
        (1e6, Multicol::MAX_COUNT, None, vec![(1e8, false)], 0),
        (1e6, Multicol::MAX_COUNT, Some(1.0 / 64.0), vec![(1e8, false)], 0),
        (1e6, Multicol::MAX_COUNT, Some(0.0), vec![(1e8, false)], 0),
        (1024.0, Multicol::MAX_COUNT, None, mixed, 0),
        (300.0, 3, None, vec![(1e6, false)], 120),
        (300.0, 3, None, vec![(1e6, false)], 200),
    ];
    let mut laid_out = 0;
    for (case, (width, count, fill_auto, children, depth)) in cases.into_iter().enumerate() {
        let mut doc = Doc::new();
        doc.inserted.resize(10_000, RawNodeId::default());
        doc.commands.resize(16_384, RawSceneCommand::default());
        doc.paint.resize(140_000, RawPaintCommand::default());
        let operations = split_columns_batch(width, count, fill_auto, &children, depth);
        let label = format!("{width} wide, {count} columns, fill {fill_auto:?}, {} children, {depth} deep", children.len());
        let started = std::time::Instant::now();
        let (status, _) = doc.apply(&operations, b"");
        assert!(
            [OK, GEOMETRY_LIMIT, DEPTH_LIMIT, WORK_LIMIT, BUFFER_TOO_SMALL].contains(&status),
            "{label}: status {status}"
        );
        let (read, info) = doc.read_paint(doc.paint.len() as u32, 0);
        assert!(started.elapsed().as_secs() < 10, "{label}: {:?}", started.elapsed());
        assert_eq!(read, OK, "{label}");
        let commands = &doc.paint[..info.command_count as usize];
        let rules = commands.iter().filter(|command| command.kind == PAINT_COLUMN_RULE).count();
        assert!(rules <= usize::from(u16::MAX) - 1, "{label}: {rules} rules");
        match case {
            // Every column filled, the rules within the document's budget: its two nodes and 256.
            0 | 1 => assert_eq!(rules, 2 + 256, "{label}"),
            2 => assert_eq!(rules, 0, "{label}"),
            5 => assert_eq!(status, DEPTH_LIMIT, "{label}"),
            _ => {}
        }
        laid_out += usize::from(status == OK);
        for command in commands {
            let rect = command.rect;
            assert!(
                [rect.x, rect.y, rect.width, rect.height].iter().all(|value| value.is_finite() && value.abs() <= 1e18),
                "{label}: {command:?}"
            );
        }
        if status == OK && depth > 0 {
            // Every box of the nest is one rectangle, the union of its fragments over the three columns.
            let snapshot = doc.document().snapshot();
            assert!(snapshot.rects.iter().all(|rect| rect.width.is_finite() && rect.height.is_finite()));
            // The innermost block, cut over the three columns: the union of its fragments, 1e6 / 3 high.
            let innermost = snapshot.rects.last().unwrap();
            assert_eq!((innermost.width, innermost.height), (300.0, (1e6f64 / 3.0 * 64.0).ceil() / 64.0), "{label}");
        }
    }
    assert_eq!(laid_out, 5);
}

/// ABI 44 step 2a security, seeded: random trees of blocks in random columns through the C ABI (empty blocks cut
/// anywhere, blocks split between their children, painted or bordered ones kept whole, margins, forced breaks and
/// \`break-inside: avoid\` on any of them, \`column-fill: auto\` in random heights), then batches that paint and unpaint
/// them (each laying the columns out again), resize them and remove some. No status is PANIC; every read of the
/// display list succeeds with its clips balanced and finite rectangles; the document's consistency check holds after
/// each batch (test builds).
#[test]
fn abi44_seeded_split_trees_never_panic_across_the_abi() {
    use crate::flex::multicol_flags;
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
    let mut random = Lcg(0x2a_5117);
    let (mut laid_out, mut cut) = (0, 0);
    for _ in 0..120 {
        let mut doc = Doc::new();
        doc.paint.resize(4_096, RawPaintCommand::default());
        let mut container = sized(100.0 + random.below(400) as f64, 0.0);
        container.layout.display = flex::Display::Block;
        let fill_auto = random.below(4) == 0;
        container.layout.height =
            if fill_auto { Length::Points(random.below(300) as f64) } else { Length::Auto };
        container.layout.column_gap = Length::Points(random.below(30) as f64);
        let mut operations = vec![insert(None, &container)];
        operations[0].extras = extras::MULTICOL;
        operations[0].multicol = RawMulticol {
            column_count: [1, 2, 3, 5, 65_535][random.below(5) as usize],
            column_width: 0.0,
            flags: if fill_auto { multicol_flags::FILL_AUTO } else { 0 },
            ..columns_record()
        };
        // Parents are earlier inserts: a tree up to five deep.
        let mut depths = vec![0usize];
        for _ in 0..(1 + random.below(30)) {
            let parent = random.below(depths.len() as u64) as usize;
            if depths[parent] >= 5 {
                continue;
            }
            let mut child = sized(0.0, random.below(200) as f64);
            child.layout.display = flex::Display::Block;
            child.layout.width = Length::Auto;
            child.layout.position = crate::flex::Position::Static;
            if random.below(3) == 0 {
                child.layout.height = Length::Auto;
            }
            child.layout.margin.top = Length::Points(random.below(60) as f64 - 20.0);
            child.layout.margin.bottom = Length::Points(random.below(60) as f64 - 20.0);
            match random.below(6) {
                0 => child.rgba = 0x8080_80ff,
                1 => child.layout.border = crate::flex::Edges { left: 1.0, top: 1.0, right: 1.0, bottom: 1.0 },
                _ => {}
            }
            let mut operation = insert(Some(parent as u32), &child);
            if random.below(3) == 0 {
                operation.extras = extras::MULTICOL;
                operation.multicol = RawMulticol {
                    column_count: 0,
                    column_width: 0.0,
                    flags: [
                        multicol_flags::BREAK_BEFORE,
                        multicol_flags::BREAK_AFTER,
                        multicol_flags::AVOID_BREAK_INSIDE,
                        multicol_flags::BREAK_BEFORE | multicol_flags::BREAK_AFTER,
                        multicol_flags::SPAN_ALL,
                        multicol_flags::SPAN_ALL | multicol_flags::BREAK_BEFORE,
                    ][random.below(6) as usize],
                    ..columns_record()
                };
            }
            operations.push(operation);
            depths.push(depths[parent] + 1);
        }
        let inserts = operations.len();
        let (status, _) = doc.apply(&operations, b"");
        assert_ne!(status, PANIC);
        if status != OK {
            continue;
        }
        laid_out += 1;
        let ids: Vec<RawNodeId> = doc.inserted[..inserts].to_vec();
        if ids.len() < 2 {
            continue;
        }
        for batch in 0..6 {
            let check = |doc: &mut Doc| {
                let (read, info) = doc.read_paint(4_096, 0);
                if read == BUFFER_TOO_SMALL {
                    return 0;
                }
                assert_eq!(read, OK);
                let mut clips = 0i64;
                for command in &doc.paint[..info.command_count as usize] {
                    match command.kind {
                        PAINT_PUSH_CLIP => clips += 1,
                        PAINT_POP_CLIP => clips -= 1,
                        _ => {}
                    }
                    assert!(clips >= 0);
                    let rect = command.rect;
                    assert!(rect.x.is_finite() && rect.y.is_finite() && rect.width.is_finite() && rect.height.is_finite());
                }
                assert_eq!(clips, 0);
                doc.document().snapshot().rects.iter().filter(|rect| rect.width > 0.0 && rect.height > 0.0).count()
            };
            if batch == 0 && check(&mut doc) > 0 {
                cut += 1;
            }
            let mut patches = Vec::new();
            for _ in 0..(1 + random.below(4)) {
                let target = ids[1 + random.below(ids.len() as u64 - 1) as usize];
                patches.push(match random.below(4) {
                    0 | 1 => raw_patch(
                        target,
                        fields::RGBA,
                        RawStyle { rgba: if random.below(2) == 0 { 0x3366_99ff } else { 0 }, ..RawStyle::default() },
                    ),
                    2 => {
                        let mut style = sized(0.0, random.below(400) as f64);
                        style.layout.width = Length::Auto;
                        raw_patch(target, fields::HEIGHT, raw_style(&style))
                    }
                    _ => RawOperation {
                        kind: OP_REMOVE_SUBTREE,
                        target: reference(REF_EXISTING, 0, target),
                        ..RawOperation::default()
                    },
                });
            }
            let (status, _) = doc.apply(&patches, b"");
            assert_ne!(status, PANIC);
            check(&mut doc);
        }
    }
    assert!(laid_out > 80 && cut > 40, "{laid_out} {cut}");
}

/// A block of one run of text for the multicol line tests through the C ABI, as operations `at` and `at + 1` of a
/// batch: a block under operation `parent` holding an inline text leaf of `length` bytes from `start` of the batch's
/// text, in font 1.
fn paragraph_operations(parent: u32, at: u32, start: u32, length: u32) -> [RawOperation; 2] {
    let mut block = sized(0.0, 0.0);
    block.layout.display = flex::Display::Block;
    (block.layout.width, block.layout.height) = (Length::Auto, Length::Auto);
    block.layout.position = crate::flex::Position::Static;
    let mut leaf = text_style(1, start, length);
    leaf.layout.display = flex::Display::Block;
    leaf.layout.inline = true;
    leaf.layout.shrink = 1.0;
    (leaf.layout.width, leaf.layout.height) = (Length::Auto, Length::Auto);
    leaf.layout.position = crate::flex::Position::Static;
    [insert(Some(parent), &block), insert(Some(at), &leaf)]
}

/// Checks a document's display list after a batch: read in full, its clips balanced, every rectangle and glyph
/// finite and within 1e18, at most 65 534 column rules; returns how many lines it draws and at how many lefts.
fn check_columns_display_list(doc: &mut Doc, label: &str) -> (usize, usize) {
    let (read, info) = doc.read_paint(doc.paint.len() as u32, doc.glyphs.len() as u32);
    assert_eq!(read, OK, "{label}");
    let mut clips = 0i64;
    let mut lines = 0;
    let commands = &doc.paint[..info.command_count as usize];
    for command in commands {
        match command.kind {
            PAINT_PUSH_CLIP => clips += 1,
            PAINT_POP_CLIP => clips -= 1,
            PAINT_TEXT => lines += 1,
            _ => {}
        }
        assert!(clips >= 0, "{label}");
        let rect = command.rect;
        assert!(
            [rect.x, rect.y, rect.width, rect.height, command.baseline]
                .iter()
                .all(|value| value.is_finite() && value.abs() <= 1e18),
            "{label}: {command:?}"
        );
    }
    assert_eq!(clips, 0, "{label}");
    let rules = commands.iter().filter(|command| command.kind == PAINT_COLUMN_RULE).count();
    assert!(rules <= usize::from(u16::MAX) - 1, "{label}: {rules}");
    for glyph in &doc.glyphs[..info.glyph_count as usize] {
        assert!(glyph.x.is_finite() && glyph.x.abs() <= 1e18, "{label}: {glyph:?}");
    }
    let mut lefts: Vec<u32> =
        commands.iter().filter(|command| command.kind == PAINT_TEXT).map(|command| command.rect.x.to_bits()).collect();
    lefts.sort_unstable();
    lefts.dedup();
    (lines, lefts.len())
}

/// ABI 44 step 2b security (rule 6b): lines broken between columns stay within bounds through the C ABI. A paragraph
/// of 5 000 words, one per line, in 65 535 columns 15 px wide (a line in each, 4 999 rules) and in 65 535 columns of
/// 1/64 px; one of 3 000 lines in two columns (the balancing passes and the \`widows\` steps back over long runs of
/// lines); 1 000 paragraphs of three lines in 65 535 columns (\`orphans\` and \`widows\` broken at every column). Each
/// lays out in bounded time, its display list finite, every line drawn once.
#[test]
fn abi44_split_lines_stay_within_bounds() {
    use crate::flex::Multicol;
    let word = "aaaaaaaaaa ";
    let cases: [(f64, u32, usize, usize); 4] = [
        (1e6, Multicol::MAX_COUNT, 1, 5_000),
        (1024.0, Multicol::MAX_COUNT, 1, 2_000),
        (300.0, 2, 1, 3_000),
        (1e6, Multicol::MAX_COUNT, 1_000, 3),
    ];
    for (width, count, paragraphs, words) in cases {
        let label = format!("{width} wide, {count} columns, {paragraphs} paragraphs of {words} words");
        let mut doc = Doc::new();
        assert_eq!(doc.add_font(font()), (OK, 1));
        doc.inserted.resize(10_000, RawNodeId::default());
        doc.commands.resize(16_384, RawSceneCommand::default());
        doc.paint.resize(80_000, RawPaintCommand::default());
        doc.glyphs.resize(80_000, RawPaintGlyph::default());
        let mut container = sized(width, 0.0);
        container.layout.display = flex::Display::Block;
        container.layout.height = Length::Auto;
        container.layout.column_gap = Length::Points(0.0);
        let mut operations = vec![insert(None, &container)];
        operations[0].extras = extras::MULTICOL;
        operations[0].multicol = RawMulticol { column_count: count, column_width: 0.0, ..columns_record() };
        let text = word.repeat(words);
        for _ in 0..paragraphs {
            let at = operations.len() as u32;
            operations.extend(paragraph_operations(0, at, 0, text.len() as u32 - 1));
        }
        let started = std::time::Instant::now();
        let (status, result) = doc.apply(&operations, text.as_bytes());
        assert_eq!(status, OK, "{label}: {result:?}");
        let (lines, lefts) = check_columns_display_list(&mut doc, &label);
        assert!(started.elapsed().as_secs() < 20, "{label}: {:?}", started.elapsed());
        assert_eq!(lines, paragraphs * words, "{label}");
        // The lines went into the columns.
        assert!(lefts > 1, "{label}: {lefts}");
    }
}

/// ABI 45 security (rule 6b): `orphans` and `widows` at their extremes (1, and 65 535: every break violates them, and
/// the balancing stretches the columns, then searches the lattice for them) on the paragraphs of the ABI 44 bounds
/// cases: 5 000 lines in 65 535 columns 15 px wide and of 1/64 px, 3 000 lines in two columns, 1 000 paragraphs of
/// three lines in 65 535 columns. Each lays out in bounded time (test builds also hold each pass of the columns to its steps), its
/// display list finite, every line drawn once.
#[test]
fn abi45_extreme_orphans_and_widows_stay_within_bounds() {
    use crate::flex::Multicol;
    let word = "aaaaaaaaaa ";
    let cases: [(f64, u32, usize, usize); 4] = [
        (1e6, Multicol::MAX_COUNT, 1, 5_000),
        (1024.0, Multicol::MAX_COUNT, 1, 2_000),
        (300.0, 2, 1, 3_000),
        (1e6, Multicol::MAX_COUNT, 1_000, 3),
    ];
    for (orphans, widows) in [(1, 1), (u16::MAX, u16::MAX), (u16::MAX, 1), (1, u16::MAX), (3, 1_000)] {
        for (width, count, paragraphs, words) in cases {
            let label = format!(
                "{width} wide, {count} columns, {paragraphs} paragraphs of {words} words, orphans {orphans}, widows {widows}"
            );
            let mut doc = Doc::new();
            assert_eq!(doc.add_font(font()), (OK, 1));
            doc.inserted.resize(10_000, RawNodeId::default());
            doc.commands.resize(16_384, RawSceneCommand::default());
            doc.paint.resize(80_000, RawPaintCommand::default());
            doc.glyphs.resize(80_000, RawPaintGlyph::default());
            let mut container = sized(width, 0.0);
            container.layout.display = flex::Display::Block;
            container.layout.height = Length::Auto;
            container.layout.column_gap = Length::Points(0.0);
            let mut operations = vec![insert(None, &container)];
            operations[0].extras = extras::MULTICOL;
            operations[0].multicol = RawMulticol { column_count: count, column_width: 0.0, ..columns_record() };
            let text = word.repeat(words);
            for _ in 0..paragraphs {
                let at = operations.len() as u32;
                let mut paragraph = paragraph_operations(0, at, 0, text.len() as u32 - 1);
                (paragraph[0].style.orphans, paragraph[0].style.widows) = (orphans, widows);
                operations.extend(paragraph);
            }
            let started = std::time::Instant::now();
            let (status, result) = doc.apply(&operations, text.as_bytes());
            assert_eq!(status, OK, "{label}: {result:?}");
            let (lines, _) = check_columns_display_list(&mut doc, &label);
            assert!(started.elapsed().as_secs() < 20, "{label}: {:?}", started.elapsed());
            assert_eq!(lines, paragraphs * words, "{label}");
        }
    }
}

/// ABI 45 security (rule 6b): elliptical corners' `radii_y` that are not finite, negative or past the core's coordinates
/// make the style invalid (`INVALID_STYLE`), in an insert as in a patch, and so does the horizontal radius beside them as
/// before; set without the radii's mask, the operation is malformed. Each batch is refused, nothing commits, the display
/// list reads as before. Valid elliptical radii, however large (scaled down to the box), reach the paint commands'
/// `radii_y` (at 104) finite, through the C ABI's read.
#[test]
fn abi45_hostile_elliptical_radii_are_refused_and_commit_nothing() {
    let mut doc = Doc::new();
    let mut root = sized(100.0, 60.0);
    root.rgba = 0x0000_ffff;
    assert_eq!(doc.apply(&[insert(None, &root)], b"").0, OK);
    let root_id = doc.inserted[0];
    let (status, before) = doc.read_paint(256, 0);
    assert_eq!(status, OK);
    let listed: Vec<RawPaintCommand> = doc.paint[..before.command_count as usize].to_vec();
    let revision = doc.document().document_revision();
    let corners = |value: f64| RawCorners { top_left: value, top_right: 0.0, bottom_right: value, bottom_left: 0.0 };
    let mut child = raw_style(&sized(10.0, 10.0));
    child.rgba = 0xff00_00ff;
    let valid = raw_patch(root_id, fields::RGBA, RawStyle { rgba: 0x00ff_00ff, ..RawStyle::default() });
    let mut cases = Vec::new();
    for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1.0, -0.5, 1e300, crate::layout::MAX_COORDINATE * 2.0] {
        cases.push((INVALID_STYLE, insert_under(root_id, RawStyle { radii_y: corners(value), ..child })));
        cases.push((INVALID_STYLE, raw_patch(root_id, fields::RADII, RawStyle { radii_y: corners(value), ..RawStyle::default() })));
    }
    // Without the radii's mask: a patch of the background carrying them.
    cases.push((
        MALFORMED_OPERATION,
        raw_patch(root_id, fields::RGBA, RawStyle { rgba: 1, radii_y: corners(4.0), ..RawStyle::default() }),
    ));
    for (expected, case) in cases {
        let (status, result) = doc.apply(&[valid, case], b"");
        assert_eq!(status, expected, "{case:?}");
        // A malformed operation is named; an invalid style is the batch's (as a horizontal radius's was).
        if expected == MALFORMED_OPERATION {
            assert_eq!(result.error_operation, 1, "{case:?}");
        }
        assert_eq!(doc.document().document_revision(), revision);
        let (status, after) = doc.read_paint(256, 0);
        assert_eq!(status, OK);
        assert_eq!(doc.paint[..after.command_count as usize], listed[..]);
    }
    // Valid and far too large: scaled to the box on both axes (each side holds one of the two corners: 100 / 1e9 on the
    // width, 60 / 1e9 on the height, the tighter), read back finite.
    let large = RawStyle { radii: corners(1e9), radii_y: corners(1e9), ..RawStyle::default() };
    assert_eq!(doc.apply(&[raw_patch(root_id, fields::RADII, large)], b"").0, OK);
    let (status, after) = doc.read_paint(256, 0);
    assert_eq!(status, OK);
    let fill = doc.paint[..after.command_count as usize].iter().find(|command| command.kind == PAINT_FILL).copied();
    let fill = fill.expect("the root's fill");
    assert_eq!((fill.radii.top_left, fill.radii_y.top_left, fill.radii.top_right, fill.radii_y.top_right), (60.0, 60.0, 0.0, 0.0));
    let elliptical = RawStyle { radii: corners(50.0), radii_y: corners(30.0), ..RawStyle::default() };
    assert_eq!(doc.apply(&[raw_patch(root_id, fields::RADII, elliptical)], b"").0, OK);
    let (status, after) = doc.read_paint(256, 0);
    assert_eq!(status, OK);
    let fill = doc.paint[..after.command_count as usize].iter().find(|command| command.kind == PAINT_FILL).copied();
    let fill = fill.expect("the root's fill");
    assert_eq!((fill.radii.top_left, fill.radii_y.top_left, fill.radii.bottom_right, fill.radii_y.bottom_right), (50.0, 30.0, 50.0, 30.0));
}

/// ABI 45 security (rule 6b): `baseline_flags` with an unknown bit or both edges, or `orphans`, `widows` or
/// `baseline_flags` set without the display's mask, make their operation malformed, in an insert as in a patch: the
/// batch is refused at that operation (after a valid one), nothing commits, and the display list reads as before. A
/// valid patch of them commits.
#[test]
fn abi45_hostile_orphans_widows_and_baselines_are_refused_and_commit_nothing() {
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
    // A patch of the display alone: every other member zero.
    let display = RawStyle { display: raw_style(&root).display, ..RawStyle::default() };
    let mut hostile: Vec<u32> = (5..32).map(|bit| 1u32 << bit).collect();
    hostile.extend([u32::MAX, 6, 7, 24, BASELINE_IGNORES_OVERFLOW | (1 << 9)]);
    let mut cases = Vec::new();
    for &flags in &hostile {
        cases.push(insert_under(root_id, RawStyle { baseline_flags: flags, ..child }));
        cases.push(raw_patch(root_id, fields::DISPLAY, RawStyle { baseline_flags: flags, ..display }));
    }
    // Set without the display's mask: a patch of the background alone carrying them.
    for raw in [
        RawStyle { rgba: 1, orphans: 3, ..RawStyle::default() },
        RawStyle { rgba: 1, widows: u16::MAX, ..RawStyle::default() },
        RawStyle { rgba: 1, baseline_flags: BASELINE_EDGE_CONTENT, ..RawStyle::default() },
    ] {
        cases.push(raw_patch(root_id, fields::RGBA, raw));
    }
    let node = NodeId::from_parts(root_id.document, root_id.slot, root_id.generation);
    let kept = |doc: &mut Doc| {
        doc.document()
            .style_of(node)
            .map(|style| (style.rgba, style.layout.orphans, style.layout.widows, style.layout.inline_baseline))
    };
    let before_style = kept(&mut doc);
    assert_eq!(before_style, Some((0x0000_ffff, 2, 2, flex::InlineBaseline::default())));
    for case in cases {
        let (status, result) = doc.apply(&[valid, case], b"");
        assert_eq!(status, MALFORMED_OPERATION, "{case:?}");
        assert_eq!(result.error_operation, 1, "{case:?}");
        assert_eq!(doc.document().document_revision(), revision);
        assert_eq!(kept(&mut doc), before_style, "{case:?}");
        let (status, after) = doc.read_paint(256, 0);
        assert_eq!(status, OK);
        assert_eq!(doc.paint[..after.command_count as usize], listed[..]);
    }
    // The same fields under the display's mask, valid: committed.
    let patch = raw_patch(
        root_id,
        fields::DISPLAY,
        RawStyle { orphans: 4, widows: 1, baseline_flags: BASELINE_IGNORES_OVERFLOW | BASELINE_EDGE_CONTENT, ..display },
    );
    assert_eq!(doc.apply(&[patch], b"").0, OK);
    let button = flex::InlineBaseline { ignores_overflow: true, edge: flex::BaselineEdge::Content, ..Default::default() };
    assert_eq!(kept(&mut doc), Some((0x0000_ffff, 4, 1, button)));
    // The stacking context's marker goes with the background (document ABI 45), and comes off with it.
    let marked = |doc: &mut Doc| doc.document().style_of(node).map(|style| (style.stacking_context, style.outline));
    let marker = RawStyle { rgba: 0x0000_ffff, paint_flags: PAINT_FLAG_STACKING_CONTEXT, ..RawStyle::default() };
    assert_eq!(doc.apply(&[raw_patch(root_id, fields::RGBA, marker)], b"").0, OK);
    assert_eq!(marked(&mut doc), Some((true, false)));
    let both = RawStyle { paint_flags: PAINT_FLAG_STACKING_CONTEXT | PAINT_FLAG_OUTLINE, ..marker };
    assert_eq!(doc.apply(&[raw_patch(root_id, fields::RGBA, both)], b"").0, OK);
    assert_eq!(marked(&mut doc), Some((true, true)));
    let none = RawStyle { paint_flags: 0, ..marker };
    assert_eq!(doc.apply(&[raw_patch(root_id, fields::RGBA, none)], b"").0, OK);
    assert_eq!(marked(&mut doc), Some((false, false)));
}

/// ABI 44 step 2b security, seeded: random paragraphs (one to forty words of one to twelve letters), empty and
/// painted blocks and nested blocks of paragraphs, forced breaks and `break-inside: avoid` on any, in random columns
/// (counts up to 65 535, widths from 8 px, gaps, `column-fill: auto` in random heights) through the C ABI; then
/// batches that narrow or widen the container, paint and unpaint paragraphs and remove some. No status is PANIC; every
/// display list reads in full, finite, with its clips balanced; the document's consistency check holds (test builds).
#[test]
fn abi44_seeded_split_paragraphs_never_panic_across_the_abi() {
    use crate::flex::multicol_flags;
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
    let mut random = Lcg(0x2b_5117);
    let (mut laid_out, mut split) = (0, 0);
    for _ in 0..100 {
        let mut doc = Doc::new();
        assert_eq!(doc.add_font(font()), (OK, 1));
        doc.paint.resize(8_192, RawPaintCommand::default());
        doc.glyphs.resize(16_384, RawPaintGlyph::default());
        let mut text = String::new();
        let mut container = sized(8.0 + random.below(600) as f64, 0.0);
        container.layout.display = flex::Display::Block;
        let fill_auto = random.below(5) == 0;
        container.layout.height = if fill_auto { Length::Points(random.below(200) as f64) } else { Length::Auto };
        container.layout.column_gap = Length::Points(random.below(20) as f64);
        let mut operations = vec![insert(None, &container)];
        operations[0].extras = extras::MULTICOL;
        operations[0].multicol = RawMulticol {
            column_count: [1, 2, 3, 7, 65_535][random.below(5) as usize],
            column_width: 0.0,
            flags: if fill_auto { multicol_flags::FILL_AUTO } else { 0 },
            ..columns_record()
        };
        // Parents: the container and the nested blocks made so far.
        let mut parents = vec![0u32];
        let mut paragraphs = Vec::new();
        for _ in 0..(1 + random.below(12)) {
            let parent = parents[random.below(parents.len() as u64) as usize];
            match random.below(5) {
                0 => {
                    let mut block = sized(0.0, random.below(120) as f64);
                    block.layout.display = flex::Display::Block;
                    block.layout.width = Length::Auto;
                    block.layout.position = crate::flex::Position::Static;
                    if random.below(2) == 0 {
                        block.layout.height = Length::Auto;
                        parents.push(operations.len() as u32);
                    } else if random.below(2) == 0 {
                        block.rgba = 0x8080_80ff;
                    }
                    operations.push(insert(Some(parent), &block));
                }
                _ => {
                    let start = text.len() as u32;
                    for _ in 0..(1 + random.below(40)) {
                        for _ in 0..(1 + random.below(12)) {
                            text.push('a');
                        }
                        text.push(' ');
                    }
                    let at = operations.len() as u32;
                    let [mut block, leaf] = paragraph_operations(parent, at, start, text.len() as u32 - start);
                    if random.below(4) == 0 {
                        block.extras = extras::MULTICOL;
                        block.multicol = RawMulticol {
                            column_count: 0,
                            column_width: 0.0,
                            flags: [
                                multicol_flags::BREAK_BEFORE,
                                multicol_flags::BREAK_AFTER,
                                multicol_flags::AVOID_BREAK_INSIDE,
                                multicol_flags::SPAN_ALL,
                            ][random.below(4) as usize],
                            ..columns_record()
                        };
                    }
                    paragraphs.push(operations.len());
                    operations.push(block);
                    operations.push(leaf);
                }
            }
        }
        let (status, _) = doc.apply(&operations, text.as_bytes());
        assert_ne!(status, PANIC);
        if status != OK {
            continue;
        }
        laid_out += 1;
        let ids: Vec<RawNodeId> = doc.inserted[..operations.len()].to_vec();
        let label = format!("{} paragraphs", paragraphs.len());
        // Lines drawn at more than one left: in more than one column (or indented by nesting).
        let (_, lefts) = check_columns_display_list(&mut doc, &label);
        split += usize::from(lefts > 1);
        for _ in 0..5 {
            let mut batch = Vec::new();
            for _ in 0..(1 + random.below(3)) {
                batch.push(match random.below(4) {
                    0 => {
                        let mut style = sized(8.0 + random.below(600) as f64, 0.0);
                        style.layout.height = Length::Auto;
                        raw_patch(ids[0], fields::WIDTH, raw_style(&style))
                    }
                    1 | 2 if !paragraphs.is_empty() => {
                        let target = ids[paragraphs[random.below(paragraphs.len() as u64) as usize]];
                        raw_patch(
                            target,
                            fields::RGBA,
                            RawStyle { rgba: if random.below(2) == 0 { 0x3366_99ff } else { 0 }, ..RawStyle::default() },
                        )
                    }
                    _ if !paragraphs.is_empty() => RawOperation {
                        kind: OP_REMOVE_SUBTREE,
                        target: reference(REF_EXISTING, 0, ids[paragraphs[random.below(paragraphs.len() as u64) as usize]]),
                        ..RawOperation::default()
                    },
                    _ => raw_patch(ids[0], fields::RGBA, RawStyle::default()),
                });
            }
            let (status, _) = doc.apply(&batch, b"");
            assert_ne!(status, PANIC);
            check_columns_display_list(&mut doc, &label);
        }
    }
    assert!(laid_out > 80 && split > 20, "{laid_out} {split}");
}

/// ABI 44 step 2a security: the column rules of the whole display list stay within the document's size. 2 000
/// containers of 65 535 columns, each holding one empty block 1e5 high cut into all of them, would draw 1.3e8 rules (one
/// per gap of each); the list draws at most the live nodes plus 65 535 of them, the first containers' (`Counting::rules`).
#[test]
fn abi44_column_rules_stay_within_the_documents_size() {
    use crate::flex::Multicol;
    let mut doc = Doc::new();
    doc.inserted.resize(10_000, RawNodeId::default());
    doc.commands.resize(16_384, RawSceneCommand::default());
    doc.paint.resize(160_000, RawPaintCommand::default());
    let mut root = sized(1024.0, 0.0);
    root.layout.display = flex::Display::Block;
    root.layout.height = Length::Auto;
    let mut operations = vec![insert(None, &root)];
    for _ in 0..2_000 {
        let mut container = sized(1024.0, 0.0);
        container.layout.display = flex::Display::Block;
        container.layout.height = Length::Auto;
        container.layout.column_gap = Length::Points(0.0);
        container.layout.position = crate::flex::Position::Static;
        let mut operation = insert(Some(0), &container);
        operation.extras = extras::MULTICOL;
        operation.multicol = RawMulticol { column_count: Multicol::MAX_COUNT, column_width: 0.0, ..columns_record() };
        let at = operations.len() as u32;
        operations.push(operation);
        let mut block = sized(0.0, 1e5);
        block.layout.display = flex::Display::Block;
        block.layout.width = Length::Auto;
        block.layout.position = crate::flex::Position::Static;
        operations.push(insert(Some(at), &block));
    }
    let started = std::time::Instant::now();
    let (status, _) = doc.apply(&operations, b"");
    assert!(status == OK || status == GEOMETRY_LIMIT, "{status}");
    let (read, info) = doc.read_paint(doc.paint.len() as u32, 0);
    assert!(started.elapsed().as_secs() < 20, "{:?}", started.elapsed());
    if status == OK {
        assert_eq!(read, OK, "{} commands", info.command_count);
        let rules = doc.paint[..info.command_count as usize]
            .iter()
            .filter(|command| command.kind == PAINT_COLUMN_RULE)
            .count();
        // The budget, all of it: the live nodes (one per operation) and 256.
        assert_eq!(rules, operations.len() + 256, "{rules}");
    }
}

/// ABI 44 security (rule 6b), `column-span: all`: 5 000 children through the C ABI, every other one a spanner, in
/// 65 535 columns of 1/64 px, each block between two of them an empty block 1e4 high cut into columns: 2 500 rows,
/// each balanced and placed on its own, laid out in bounded time with finite boxes, the rules within the document's
/// budget (its nodes and 256). Flagged boxes that are not the container's in-flow block children do not span (the
/// verification of 939d3e4, C4): one in 97 absolute and one in 89 floated, each laid out in its column, 3 high and
/// narrower than the content box. A grandchild in one block of 83 spans (the block lets it through, its fragments
/// empty, the block the last one, below the spanner in its column: Chromium 152, probed): the
/// spanners across the content box are exactly the in-flow children and the grandchildren.
#[test]
fn abi44_spanner_rows_stay_within_bounds() {
    use crate::flex::{Multicol, multicol_flags};
    let mut doc = Doc::new();
    doc.inserted.resize(10_000, RawNodeId::default());
    doc.commands.resize(16_384, RawSceneCommand::default());
    doc.paint.resize(80_000, RawPaintCommand::default());
    let mut container = sized(1024.0, 0.0);
    container.layout.display = flex::Display::Block;
    container.layout.height = Length::Auto;
    container.layout.column_gap = Length::Points(0.0);
    let mut operations = vec![insert(None, &container)];
    operations[0].extras = extras::MULTICOL;
    operations[0].multicol = RawMulticol { column_count: Multicol::MAX_COUNT, column_width: 0.0, ..columns_record() };
    let spanning = |operation: &mut RawOperation| {
        operation.extras = extras::MULTICOL;
        operation.multicol =
            RawMulticol { flags: multicol_flags::SPAN_ALL, column_count: 0, column_width: 0.0, ..columns_record() };
    };
    let (mut spanners_in_flow, mut others, mut around) = (0usize, 0usize, 0usize);
    for index in 0..4_960u32 {
        let mut child = sized(0.0, if index % 2 == 0 { 1e4 } else { 3.0 });
        child.layout.display = flex::Display::Block;
        child.layout.width = Length::Auto;
        child.layout.position = crate::flex::Position::Static;
        if index % 2 == 0 && index % 83 == 0 {
            // A block whose child is flagged: a grandchild of the container.
            child.layout.height = Length::Auto;
            let at = operations.len() as u32;
            operations.push(insert(Some(0), &child));
            let mut deep = sized(0.0, 3.0);
            deep.layout.display = flex::Display::Block;
            deep.layout.width = Length::Auto;
            deep.layout.position = crate::flex::Position::Static;
            let mut operation = insert(Some(at), &deep);
            spanning(&mut operation);
            operations.push(operation);
            spanners_in_flow += 1;
            // Its block: empty, in its column.
            around += 1;
            continue;
        }
        if index % 2 == 1 && index % 97 == 5 {
            child.layout.position = crate::flex::Position::Absolute;
        } else if index % 2 == 1 && index % 89 == 7 {
            child.layout.float = crate::flex::Float::Left;
        }
        let mut operation = insert(Some(0), &child);
        if index % 2 == 1 {
            spanning(&mut operation);
            if index % 97 == 5 || index % 89 == 7 {
                others += 1;
            } else {
                spanners_in_flow += 1;
            }
        }
        operations.push(operation);
    }
    let started = std::time::Instant::now();
    let (status, _) = doc.apply(&operations, b"");
    assert_eq!(status, OK);
    let (read, info) = doc.read_paint(doc.paint.len() as u32, 0);
    assert!(started.elapsed().as_secs() < 20, "{:?}", started.elapsed());
    assert_eq!(read, OK, "{} commands", info.command_count);
    let rules = doc.paint[..info.command_count as usize].iter().filter(|command| command.kind == PAINT_COLUMN_RULE).count();
    // Within the document's budget (its nodes and 256).
    assert!(rules <= operations.len() + 256, "{rules}");
    let snapshot = doc.document().snapshot();
    assert!(snapshot.rects.iter().all(|rect| [rect.x, rect.y, rect.width, rect.height].iter().all(|value| value.is_finite())));
    // Every spanner across the content box, each below the last; the other flagged boxes in their columns.
    let spanners: Vec<_> = snapshot.rects.iter().filter(|rect| rect.width == 1024.0 && rect.height == 3.0).collect();
    assert_eq!(spanners.len(), spanners_in_flow);
    assert!(spanners.windows(2).all(|pair| pair[0].y < pair[1].y));
    let narrow = snapshot.rects.iter().filter(|rect| rect.height == 3.0 && rect.width < 1024.0).count();
    assert_eq!(narrow, others);
    let empty = snapshot.rects.iter().filter(|rect| rect.height == 0.0 && rect.width < 1024.0).count();
    assert_eq!(empty, around);
}

/// ABI 44 security (counter-check of the audit, frames): a page's frames are documents of their own, and each draws at
/// most its live nodes plus 256 column rules. 300 documents, each one container of 65 535 columns filled by one empty
/// block cut into all of them, draw 258 rules each (6.5e7 for 1 000 frames when the allowance was 65 535).
#[test]
fn abi44_small_documents_draw_few_column_rules_each() {
    use crate::flex::Multicol;
    let mut total = 0;
    for _ in 0..300 {
        let mut doc = Doc::new();
        doc.paint.resize(1_024, RawPaintCommand::default());
        let mut container = sized(1024.0, 0.0);
        container.layout.display = flex::Display::Block;
        container.layout.height = Length::Auto;
        container.layout.column_gap = Length::Points(0.0);
        let mut operation = insert(None, &container);
        operation.extras = extras::MULTICOL;
        operation.multicol = RawMulticol { column_count: Multicol::MAX_COUNT, column_width: 0.0, ..columns_record() };
        let mut block = sized(0.0, 1e5);
        block.layout.display = flex::Display::Block;
        block.layout.width = Length::Auto;
        block.layout.position = crate::flex::Position::Static;
        let (status, _) = doc.apply(&[operation, insert(Some(0), &block)], b"");
        assert_eq!(status, OK);
        let (read, info) = doc.read_paint(1_024, 0);
        assert_eq!(read, OK, "{} commands", info.command_count);
        let rules =
            doc.paint[..info.command_count as usize].iter().filter(|command| command.kind == PAINT_COLUMN_RULE).count();
        assert_eq!(rules, 2 + 256);
        total += rules;
    }
    assert_eq!(total, 300 * 258);
}

/// ABI 44 security (rule 6b), multicol step 2c: through the C ABI, 5 000 boxes with a background, a border and padding,
/// each an empty block 1e4 high, in 65 535 columns of 1/64 px: each cut into as many columns as the columns can be
/// (131 070), laid out in bounded time with finite boxes, its fragments drawn within the display list's budget (four
/// for each node and 256, then each box once over its union: without it, 6.6e8 fills and as many borders); then 2 500 such boxes, ten deep, each around
/// an empty block 1e3 high, a forced break before one in seven: each split over many columns, every fill within its
/// box.
#[test]
fn abi44_decorated_fragments_stay_within_bounds() {
    use crate::flex::{Multicol, multicol_flags};
    for nested in [false, true] {
        let mut doc = Doc::new();
        doc.inserted.resize(12_000, RawNodeId::default());
        doc.commands.resize(16_384, RawSceneCommand::default());
        // The fragments and the rules (each within its own budget).
        doc.paint.resize(200_000, RawPaintCommand::default());
        let mut container = sized(1024.0, 0.0);
        container.layout.display = flex::Display::Block;
        container.layout.height = Length::Auto;
        container.layout.column_gap = Length::Points(0.0);
        let mut operations = vec![insert(None, &container)];
        operations[0].extras = extras::MULTICOL;
        operations[0].multicol = RawMulticol { column_count: Multicol::MAX_COUNT, column_width: 0.0, ..columns_record() };
        let decorated = |height: f64| {
            let mut child = sized(0.0, height);
            child.layout.display = flex::Display::Block;
            child.layout.width = Length::Auto;
            child.layout.position = crate::flex::Position::Static;
            child.layout.border = crate::flex::Edges { left: 1.0, top: 2.0, right: 1.0, bottom: 3.0 };
            child.layout.padding = crate::flex::EdgeLengths {
                left: Length::Points(1.0),
                top: Length::Points(4.0),
                right: Length::Points(1.0),
                bottom: Length::Points(5.0),
            };
            (child.rgba, child.border_rgba) = (0x8080_80ff, 0x0000_00ff);
            child
        };
        // As many operations as a batch takes (each nested box two of them).
        for index in 0..if nested { 2_500u32 } else { 5_000 } {
            if !nested {
                operations.push(insert(Some(0), &decorated(1e4)));
                continue;
            }
            // Boxes in boxes, ten deep, each around an empty block 1e3 high; a forced break now and then.
            let parent = if index % 10 == 0 { 0 } else { operations.len() as u32 - 2 };
            let mut outer = decorated(0.0);
            outer.layout.height = Length::Auto;
            let mut operation = insert(Some(parent), &outer);
            if index % 7 == 3 {
                operation.extras = extras::MULTICOL;
                operation.multicol =
                    RawMulticol { flags: multicol_flags::BREAK_BEFORE, column_count: 0, column_width: 0.0, ..columns_record() };
            }
            let at = operations.len() as u32;
            operations.push(operation);
            operations.push(insert(Some(at), &decorated(1e3)));
        }
        let started = std::time::Instant::now();
        let (status, _) = doc.apply(&operations, b"");
        assert_eq!(status, OK, "nested {nested}");
        let (read, info) = doc.read_paint(doc.paint.len() as u32, 0);
        assert!(started.elapsed().as_secs() < 20, "nested {nested}: {:?}", started.elapsed());
        assert_eq!(read, OK, "nested {nested}: {} commands", info.command_count);
        let commands = doc.paint[..info.command_count as usize].to_vec();
        // The budget, then each box once.
        let budget = 5 * operations.len() + 256;
        for kind in [PAINT_FILL, PAINT_BORDER] {
            let count = commands.iter().filter(|command| command.kind == kind).count();
            assert!(count <= budget, "nested {nested}: {count} of kind {kind}");
            assert!(count > operations.len(), "nested {nested}: {count} of kind {kind}");
        }
        let snapshot = doc.document().snapshot();
        assert!(snapshot.rects.iter().all(|rect| [rect.x, rect.y, rect.width, rect.height].iter().all(|value| value.is_finite())));
        // Every fill within its box (the union of its fragments).
        let rects: std::collections::HashMap<(u32, u32), &crate::retained::RetainedRect> = snapshot
            .rects
            .iter()
            .map(|rect| {
                let id = raw_id(Some(rect.id));
                ((id.slot, id.generation), rect)
            })
            .collect();
        let within = |value: f32, low: f64, high: f64| {
            let value = f64::from(value);
            let slack = 0.01 + 1e-6 * value.abs();
            value >= low - slack && value <= high + slack
        };
        for command in commands.iter().filter(|command| command.kind == PAINT_FILL) {
            let Some(rect) = rects.get(&(command.node.slot, command.node.generation)) else { continue };
            let fill = command.rect;
            assert!(within(fill.x, rect.x, rect.x + rect.width) && within(fill.x + fill.width, rect.x, rect.x + rect.width));
            assert!(within(fill.y, rect.y, rect.y + rect.height) && within(fill.y + fill.height, rect.y, rect.y + rect.height));
        }
    }
}

/// ABI 44 security (rule 6b), spanners deeper than a container's children: through the C ABI, 60 nested blocks with a
/// background, a border and padding, the deepest holding 2 400 children, every other one a spanner 3 high and the
/// others empty blocks 1e4 high, in 65 535 columns of 1/64 px: 1 200 rows that every block of the nest is split
/// across (72 000 runs of fragments). Laid out in bounded time with finite boxes, every spanner across the content box
/// below the last, the fills and borders within the display list's budget (four for each node and 256, then each box
/// once over its union); then the same nest with every spanner's ancestors kept whole by `overflow: hidden` halfway
/// down: no spanner spans.
#[test]
fn abi44_nested_spanners_stay_within_bounds() {
    use crate::flex::{Multicol, multicol_flags};
    for hidden in [false, true] {
        let mut doc = Doc::new();
        doc.inserted.resize(4_096, RawNodeId::default());
        doc.commands.resize(16_384, RawSceneCommand::default());
        doc.paint.resize(200_000, RawPaintCommand::default());
        let mut container = sized(1024.0, 0.0);
        container.layout.display = flex::Display::Block;
        container.layout.height = Length::Auto;
        container.layout.column_gap = Length::Points(0.0);
        let mut operations = vec![insert(None, &container)];
        operations[0].extras = extras::MULTICOL;
        operations[0].multicol = RawMulticol { column_count: Multicol::MAX_COUNT, column_width: 0.0, ..columns_record() };
        let block = |height: Option<f64>| {
            let mut child = sized(0.0, height.unwrap_or(0.0));
            child.layout.display = flex::Display::Block;
            child.layout.width = Length::Auto;
            child.layout.position = crate::flex::Position::Static;
            if height.is_none() {
                child.layout.height = Length::Auto;
            }
            child
        };
        for depth in 0..60u32 {
            let mut nest = block(None);
            nest.layout.border = crate::flex::Edges { left: 1.0, top: 2.0, right: 1.0, bottom: 3.0 };
            nest.layout.padding.top = Length::Points(1.0);
            (nest.rgba, nest.border_rgba) = (0x8080_80ff, 0x0000_00ff);
            if hidden && depth == 30 {
                nest.layout.overflow = crate::flex::Overflow::Hidden;
            }
            operations.push(insert(Some(depth), &nest));
        }
        let deepest = operations.len() as u32 - 1;
        for index in 0..2_400u32 {
            let mut operation = insert(Some(deepest), &block(Some(if index % 2 == 0 { 1e4 } else { 3.0 })));
            if index % 2 == 1 {
                operation.extras = extras::MULTICOL;
                operation.multicol =
                    RawMulticol { flags: multicol_flags::SPAN_ALL, column_count: 0, column_width: 0.0, ..columns_record() };
            }
            operations.push(operation);
        }
        let started = std::time::Instant::now();
        let (status, _) = doc.apply(&operations, b"");
        assert_eq!(status, OK, "hidden {hidden}");
        let (read, info) = doc.read_paint(doc.paint.len() as u32, 0);
        assert!(started.elapsed().as_secs() < 20, "hidden {hidden}: {:?}", started.elapsed());
        assert_eq!(read, OK, "hidden {hidden}: {} commands", info.command_count);
        let commands = doc.paint[..info.command_count as usize].to_vec();
        let budget = 5 * operations.len() + 256;
        for kind in [PAINT_FILL, PAINT_BORDER] {
            let count = commands.iter().filter(|command| command.kind == kind).count();
            assert!(count <= budget, "hidden {hidden}: {count} of kind {kind}");
        }
        let snapshot = doc.document().snapshot();
        assert!(snapshot.rects.iter().all(|rect| [rect.x, rect.y, rect.width, rect.height].iter().all(|value| value.is_finite())));
        let spanners: Vec<_> = snapshot.rects.iter().filter(|rect| rect.height == 3.0).collect();
        assert_eq!(spanners.len(), 1_200, "hidden {hidden}");
        if hidden {
            // Laid out in a column (1/64 px wide, less the nest's borders), not across the content box.
            assert!(spanners.iter().all(|rect| rect.width < 1.0), "hidden {hidden}");
        } else {
            assert!(spanners.iter().all(|rect| rect.width == 1024.0 && rect.x == 0.0));
            assert!(spanners.windows(2).all(|pair| pair[0].y < pair[1].y));
        }
    }
}

/// ABI 44 security (rule 6b), the counter-check of the audit of step 2c (C1-bis): balancing columns whose height is
/// searched for past 2^47 px ends. Through the C ABI, two columns, 100 whole blocks 1e13 px high, one 1e15 high and 100
/// more: the search counted 64ths of a pixel in floats and went on forever; it is refused with the geometry limit (past
/// the core's coordinates) in bounded time.
#[test]
fn abi44_columns_searched_past_2_47_px_end() {
    let mut doc = Doc::new();
    doc.inserted.resize(512, RawNodeId::default());
    doc.commands.resize(4_096, RawSceneCommand::default());
    doc.paint.resize(4_096, RawPaintCommand::default());
    let mut container = sized(300.0, 0.0);
    container.layout.display = flex::Display::Block;
    container.layout.height = Length::Auto;
    let mut operations = vec![insert(None, &container)];
    operations[0].extras = extras::MULTICOL;
    operations[0].multicol = RawMulticol { column_count: 2, column_width: 0.0, ..columns_record() };
    for index in 0..201u32 {
        let mut child = sized(0.0, if index == 100 { 1e15 } else { 1e13 });
        child.layout.display = flex::Display::Block;
        child.layout.width = Length::Auto;
        child.layout.position = crate::flex::Position::Static;
        // Clipped, so kept whole.
        child.layout.overflow = flex::Overflow::Hidden;
        operations.push(insert(Some(0), &child));
    }
    let started = std::time::Instant::now();
    let (status, _) = doc.apply(&operations, b"");
    assert!(started.elapsed().as_secs() < 10, "{:?}", started.elapsed());
    assert!([OK, GEOMETRY_LIMIT].contains(&status), "{status}");
}

/// The command budget (rule 6b): a display list that asks for more commands than its document's budget
/// (`UiDocument::command_budget`: 32 a node, a command a byte of text, 4 096) is refused whole across the C ABI, with
/// a limit status whatever the room given, and nothing is written past the budget. 9 000 stacking contexts under 100
/// nested clipping boxes: of as many z-indices, they share the clips (9 000 fills and a few hundred clips, well
/// within the budget; they were 200 commands each); every other one fixed, each fixed box closes the 100 clips and
/// opens them again around itself, 900 000 commands: refused, in bounded time.
#[test]
fn a_display_list_past_the_command_budget_is_refused_whole() {
    // Deep trees: on a stack of the size the depth limit is held to, 1 MiB in release (the hosts' bound) and
    // 4 MiB in debug, whose frames went past a test thread's 2 MiB on main 3fdc464.
    let size = if cfg!(debug_assertions) { 4 << 20 } else { 1 << 20 };
    let worker = std::thread::Builder::new().stack_size(size).spawn(deep_a_display_list_past_the_command_budget_is_refused_whole).unwrap();
    if let Err(panic) = worker.join() {
        std::panic::resume_unwind(panic);
    }
}

fn deep_a_display_list_past_the_command_budget_is_refused_whole() {
    use crate::flex::Position;
    const WRAPPERS: u32 = 100;
    const CONTEXTS: u32 = 9_000;
    let build = |alternate_fixed: bool| {
        let mut doc = Doc::new();
        doc.inserted.resize(10_000, RawNodeId::default());
        doc.commands.resize(32_768, RawSceneCommand::default());
        let mut root = sized(400.0, 400.0);
        root.layout.display = flex::Display::Block;
        let mut operations = vec![insert(None, &root)];
        for depth in 0..WRAPPERS {
            let mut wrapper = sized(300.0, 300.0);
            wrapper.layout.display = flex::Display::Block;
            wrapper.layout.overflow = flex::Overflow::Hidden;
            operations.push(insert(Some(depth), &wrapper));
        }
        for index in 0..CONTEXTS {
            let mut boxed = sized(10.0, 10.0);
            boxed.rgba = 0x1000_00ff;
            boxed.layout.position = if alternate_fixed && index % 2 == 1 { Position::Fixed } else { Position::Relative };
            boxed.z_index = Some(index as i32 + 1);
            operations.push(insert(Some(WRAPPERS), &boxed));
        }
        let (status, _) = doc.apply(&operations, b"");
        assert_eq!(status, OK);
        doc
    };
    let nodes = (1 + WRAPPERS + CONTEXTS) as usize;

    let mut shared = build(false);
    let budget = shared.document().command_budget();
    assert_eq!(budget, crate::retained::CommandBudget { others: nodes * 32 + 4096, text: 0 });
    let budget = budget.others;
    shared.paint.resize(budget, RawPaintCommand::default());
    let (status, info) = shared.read_paint(budget as u32, 0);
    assert_eq!(status, OK);
    let drawn = info.command_count as usize;
    assert!(drawn >= CONTEXTS as usize && drawn <= (CONTEXTS + 5 * WRAPPERS + 1) as usize, "{drawn} commands");
    assert!(drawn * 10 < budget, "{drawn} commands, a budget of {budget}");

    let mut hostile = build(true);
    assert_eq!(hostile.document().command_budget().others, budget);
    hostile.paint.resize(budget + 64, RawPaintCommand::default());
    for command in &mut hostile.paint[budget..] {
        command.kind = 0xdead;
    }
    let started = std::time::Instant::now();
    // Room for glyphs too, each marked: none may be written past the budget (the audit's mutant X3).
    hostile.glyphs.resize(4_096, RawPaintGlyph::default());
    for glyph in &mut hostile.glyphs {
        glyph.codepoint = 0xdead;
    }
    let (status, info) = hostile.read_paint((budget + 64) as u32, 4_096);
    assert!(started.elapsed().as_secs() < 5, "{:?}", started.elapsed());
    assert_eq!(status, GEOMETRY_LIMIT);
    // The walk stops at the first command past the budget (it went on to count 900 000 before the audit).
    assert_eq!(info.command_count as usize, budget + 1, "{} commands asked", info.command_count);
    assert!(hostile.paint[budget..].iter().all(|command| command.kind == 0xdead));
    assert!(hostile.glyphs.iter().all(|glyph| glyph.codepoint == 0xdead));
    // Refused with no room too, not asked to grow: a host that grew its buffer would be refused again.
    let (status, _) = hostile.read_paint(0, 0);
    assert_eq!(status, GEOMETRY_LIMIT);
    // The Rust API says so and gives no list; the document is still read (its boxes, a hit test).
    let document = hostile.document();
    let mut list = DisplayList::default();
    let counts = document.paint(&mut list);
    assert!(counts.over_budget && list.commands.len() == budget, "{} commands kept", list.commands.len());
    assert!(document.display_list().commands.is_empty());
    assert!(document.hit_test(5.0, 5.0).is_some());
    // A document within its budget says so.
    let counts = shared.document().paint(&mut list);
    assert!(!counts.over_budget);
}
