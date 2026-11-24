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
