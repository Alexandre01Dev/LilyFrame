use std::ffi::c_void;
use std::ptr::{null, null_mut};

use super::*;
use crate::ffi::document::{
    DOCUMENT_ABI_VERSION, RawBatchResult, RawEdgeLengths, RawLength, RawNodeId, RawNodeRef,
    RawOperation, RawSceneCommand, RawSceneInfo, RawSceneItem, RawStyle, UiDocumentHandle,
    lf_ui_document_apply, lf_ui_document_create, lf_ui_document_destroy, lf_ui_document_read_scene,
};
use crate::retained::{fields, semantic_fields};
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

/// FrogEngine-like advances: space 4, letters 8.
fn glyphs() -> Vec<RawGlyphAdvance> {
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
    glyphs
}

fn create(metrics: &RawFontMetrics, glyphs: &[RawGlyphAdvance]) -> (u32, *mut UiTextFont) {
    let mut font = 0x10 as *mut UiTextFont;
    // SAFETY: live local buffers.
    let status = unsafe {
        lf_ui_text_font_create(
            TEXT_ABI_VERSION,
            metrics,
            glyphs.as_ptr(),
            glyphs.len() as u32,
            &mut font,
        )
    };
    (status, font)
}

struct Font(*mut UiTextFont);

impl Font {
    fn new() -> Font {
        let (status, font) = create(&METRICS, &glyphs());
        assert_eq!(status, OK);
        Font(font)
    }
}

impl Drop for Font {
    fn drop(&mut self) {
        // SAFETY: created by this test, not used afterwards.
        unsafe { lf_ui_text_font_destroy(self.0) };
    }
}

const STYLE: RawTextStyle = RawTextStyle {
    font_size: 16.0,
    line_height: 0.0,
    letter_spacing: 0.0,
};

fn request(mode: u32, size: f64) -> RawMeasureRequest {
    RawMeasureRequest {
        width: RawMeasureAxis {
            mode,
            reserved: 0,
            size,
        },
        ..RawMeasureRequest::default()
    }
}

fn measure(
    font: &Font,
    text: &[u8],
    style: &RawTextStyle,
    request: &RawMeasureRequest,
) -> (u32, RawSize) {
    let mut size = RawSize {
        width: -7.0,
        height: -7.0,
    };
    // SAFETY: live local buffers; the font is alive.
    let status = unsafe {
        lf_ui_text_measure(
            font.0,
            text.as_ptr(),
            text.len() as u32,
            style,
            request,
            &mut size,
        )
    };
    (status, size)
}

const UNWRITTEN: RawSize = RawSize {
    width: -7.0,
    height: -7.0,
};

#[test]
fn fonts_are_created_strictly_and_measure_as_frogengine_does_on_one_line() {
    assert_eq!(lf_ui_text_abi_version(), 4);
    // Another text ABI version (1: no kerning, 2: no x-height, 3: no cap height) is refused, and nothing is written.
    for version in [0, 1, 2, 3, 5] {
        let mut font = 0x10 as *mut UiTextFont;
        // SAFETY: live local buffers.
        let status = unsafe { lf_ui_text_font_create(version, &METRICS, null(), 0, &mut font) };
        assert_eq!((status, font.addr()), (ABI_MISMATCH, 0x10));
    }
    let font = Font::new();
    let (status, size) = measure(&font, b"hello world", &STYLE, &request(0, 0.0));
    assert_eq!(status, OK);
    assert_eq!((size.width, size.height), (84.0, 18.0));
    let (status, size) = measure(&font, b"hello world", &STYLE, &request(1, 50.0));
    assert_eq!((status, size.width, size.height), (OK, 50.0, 36.0));
    // The request's node and content are the document's; the text measure ignores them.
    let mut named = request(0, 0.0);
    named.node = RawNodeId {
        document: 3,
        slot: 1,
        generation: 1,
    };
    named.content = 42;
    assert_eq!(measure(&font, b"hello", &STYLE, &named).1.width, 40.0);
}

#[test]
fn invalid_fonts_are_refused_without_writing() {
    let mut reserved = glyphs();
    reserved[3].reserved = 1;
    let mut unsorted = glyphs();
    unsorted.swap(1, 2);
    let mut surrogate = glyphs();
    surrogate.push(RawGlyphAdvance {
        codepoint: 0xD800,
        reserved: 0,
        advance: 8.0,
    });
    let cases: [(RawFontMetrics, Vec<RawGlyphAdvance>); 5] = [
        (METRICS, reserved),
        (METRICS, unsorted),
        (METRICS, surrogate),
        (
            RawFontMetrics {
                pixel_size: 0.0,
                ..METRICS
            },
            glyphs(),
        ),
        (
            RawFontMetrics {
                descent: 3.0,
                ..METRICS
            },
            glyphs(),
        ),
    ];
    for (metrics, glyphs) in cases {
        let (status, font) = create(&metrics, &glyphs);
        assert_eq!((status, font.addr()), (INVALID_FONT, 0x10));
    }
    // Shape errors come first: a null output, null metrics, and a count past every scalar value.
    // SAFETY: the checks reject these before reading.
    unsafe {
        assert_eq!(
            lf_ui_text_font_create(TEXT_ABI_VERSION, &METRICS, null(), 0, null_mut()),
            INVALID_ARGUMENT
        );
        let mut font = 0x10 as *mut UiTextFont;
        assert_eq!(
            lf_ui_text_font_create(TEXT_ABI_VERSION, null(), null(), 0, &mut font),
            INVALID_ARGUMENT
        );
        assert_eq!(
            lf_ui_text_font_create(TEXT_ABI_VERSION, &METRICS, null(), 0x11_0001, &mut font),
            INVALID_COUNT
        );
        lf_ui_text_font_destroy(null_mut());
    }
}

#[test]
fn malformed_text_styles_and_requests_are_refused_without_writing() {
    let font = Font::new();
    let refused =
        |text: &[u8], style: &RawTextStyle, request: &RawMeasureRequest, expected: u32| {
            let (status, size) = measure(&font, text, style, request);
            assert_eq!((status, size), (expected, UNWRITTEN), "{text:?}");
        };
    // Not UTF-8: a lone continuation byte, an overlong form, a surrogate.
    for text in [&b"ab\x80"[..], b"\xC0\xAF", b"\xED\xA0\x80"] {
        refused(text, &STYLE, &request(0, 0.0), INVALID_TEXT);
    }
    for style in [
        RawTextStyle {
            font_size: 0.0,
            ..STYLE
        },
        RawTextStyle {
            line_height: f64::NAN,
            ..STYLE
        },
        RawTextStyle {
            letter_spacing: f64::INFINITY,
            ..STYLE
        },
    ] {
        refused(b"ab", &style, &request(0, 0.0), INVALID_TEXT_STYLE);
    }
    // Negative letter spacing narrows.
    let narrow = RawTextStyle {
        letter_spacing: -1.0,
        ..STYLE
    };
    assert_eq!(
        measure(&font, b"ab", &narrow, &request(0, 0.0)),
        (
            OK,
            RawSize {
                width: 14.0,
                height: 18.0
            }
        )
    );
    let mut reserved = request(0, 0.0);
    reserved.height.reserved = 1;
    for bad in [
        request(4, 0.0),
        request(0, 5.0),
        request(1, f64::NAN),
        request(2, -1.0),
        reserved,
    ] {
        refused(b"ab", &STYLE, &bad, MALFORMED_REQUEST);
    }
    // The output may not alias an input; an over-long text is refused before it is read.
    let mut text = *b"hello, overlapping world";
    // SAFETY: the shape check rejects the overlap before anything is read or written.
    unsafe {
        let out = text.as_mut_ptr().add(8).cast::<RawSize>();
        if out.is_aligned() {
            assert_eq!(
                lf_ui_text_measure(font.0, text.as_ptr(), 24, &STYLE, &request(0, 0.0), out),
                INVALID_ARGUMENT
            );
        }
        let mut size = UNWRITTEN;
        assert_eq!(
            lf_ui_text_measure(
                font.0,
                null(),
                (1 << 24) + 1,
                &STYLE,
                &request(0, 0.0),
                &mut size
            ),
            INVALID_COUNT
        );
        assert_eq!(size, UNWRITTEN);
        assert_eq!(
            lf_ui_text_measure(
                null(),
                b"a".as_ptr(),
                1,
                &STYLE,
                &request(0, 0.0),
                &mut size
            ),
            INVALID_ARGUMENT
        );
    }
}

/// A host: content keys index texts, and the document's measure callback measures them with the text export.
struct Host {
    font: *const UiTextFont,
    texts: Vec<&'static [u8]>,
    calls: usize,
}

unsafe extern "C" fn host_measure(
    context: *mut c_void,
    requests: *const RawMeasureRequest,
    count: u32,
    sizes: *mut RawSize,
) -> u32 {
    // SAFETY: the test passes a live host it does not touch during the call.
    let host = unsafe { &mut *context.cast::<Host>() };
    for index in 0..count as usize {
        // SAFETY: the document passes `count` requests and as many sizes.
        let request = unsafe { &*requests.add(index) };
        let text = host.texts[request.content as usize];
        let mut size = RawSize::default();
        // SAFETY: live font and buffers.
        let status = unsafe {
            lf_ui_text_measure(
                host.font,
                text.as_ptr(),
                text.len() as u32,
                &STYLE,
                request,
                &mut size,
            )
        };
        if status != OK {
            return 0;
        }
        host.calls += 1;
        // SAFETY: as above.
        unsafe { sizes.add(index).write(size) };
    }
    count
}

#[test]
fn a_host_measures_its_document_through_the_text_export_without_allocating() {
    crate::retained::as_shipped();
    let font = Font::new();
    let mut host = Host {
        font: font.0,
        texts: vec![
            b"the document asks its host",
            b"to measure each leaf",
            b"and keeps the answers until the text changes",
        ],
        calls: 0,
    };
    let mut document: *mut UiDocumentHandle = null_mut();
    // SAFETY: live slot.
    assert_eq!(
        unsafe { lf_ui_document_create(DOCUMENT_ABI_VERSION, 16, &mut document) },
        OK
    );
    // SAFETY: just created; the verifier allocates, so it is off for the allocation count.
    unsafe { (*document).state_mut().document.verify_commits = false };
    let points = |value: f64| RawLength {
        unit: 1,
        reserved: 0,
        value,
    };
    let zero_edges = RawEdgeLengths {
        left: points(0.0),
        top: points(0.0),
        right: points(0.0),
        bottom: points(0.0),
    };
    let base = RawStyle {
        align_items: 4,
        shrink: 1.0,
        row_gap: points(0.0),
        column_gap: points(0.0),
        padding: zero_edges,
        margin: zero_edges,
        ..RawStyle::default()
    };
    let mut operations = vec![RawOperation {
        kind: 1,
        fields: fields::ALL,
        semantics: semantic_fields::ALL,
        style: RawStyle {
            direction: 2,
            width: points(200.0),
            ..base
        },
        ..RawOperation::default()
    }];
    for content in 0..3 {
        operations.push(RawOperation {
            kind: 1,
            fields: fields::ALL,
            semantics: semantic_fields::ALL,
            parent: RawNodeRef {
                kind: 2,
                operation: 0,
                id: RawNodeId::default(),
            },
            style: RawStyle {
                content_kind: 1,
                content,
                ..base
            },
            ..RawOperation::default()
        });
    }
    let mut ids = [RawNodeId::default(); 4];
    let mut commands = [RawSceneCommand::default(); 16];
    let mut items = [RawSceneItem::default(); 4];
    let mut apply = |document: *mut UiDocumentHandle,
                     revision: u64,
                     operations: &[RawOperation],
                     host: &mut Host| {
        let mut result = RawBatchResult::default();
        // SAFETY: live, distinct buffers; the host outlives the call.
        let status = unsafe {
            lf_ui_document_apply(
                document,
                revision,
                operations.as_ptr(),
                operations.len() as u32,
                std::ptr::null(),
                0,
                ids.as_mut_ptr(),
                ids.len() as u32,
                commands.as_mut_ptr(),
                commands.len() as u32,
                Some(host_measure),
                (host as *mut Host).cast(),
                &mut result,
            )
        };
        assert_eq!(status, OK);
        (result.document_revision, ids[0])
    };
    let (mut revision, root) = apply(document, 0, &operations, &mut host);
    let mut info = RawSceneInfo::default();
    // SAFETY: live distinct buffers.
    assert_eq!(
        unsafe { lf_ui_document_read_scene(document, items.as_mut_ptr(), 4, &mut info) },
        OK
    );
    // 200 wide, stretched: the first two texts (192 and 148 points) fit on a line; the third (324) wraps after
    // "until", which ends exactly at 200.
    assert_eq!((items[1].width, items[1].height), (200.0, 18.0));
    assert_eq!((items[2].width, items[2].height), (200.0, 18.0));
    assert_eq!((items[3].width, items[3].height), (200.0, 36.0));
    assert!(host.calls > 0);

    // Steady state: the column narrows and widens; the answers for both widths are kept.
    let widths: Vec<RawOperation> = [150.0, 200.0]
        .iter()
        .map(|&width| RawOperation {
            kind: 2,
            fields: fields::WIDTH,
            target: RawNodeRef {
                kind: 1,
                operation: 0,
                id: root,
            },
            style: RawStyle {
                width: points(width),
                ..RawStyle::default()
            },
            ..RawOperation::default()
        })
        .collect();
    for _ in 0..20 {
        for patch in &widths {
            revision = apply(document, revision, std::slice::from_ref(patch), &mut host).0;
        }
    }
    let before = allocations();
    for _ in 0..200 {
        for patch in &widths {
            revision = apply(document, revision, std::slice::from_ref(patch), &mut host).0;
        }
    }
    assert_eq!(allocations() - before, 0);
    // A direct measure allocates nothing either.
    let before = allocations();
    for _ in 0..1000 {
        let (status, _) = measure(&font, host.texts[2], &STYLE, &request(2, 120.0));
        assert_eq!(status, OK);
    }
    assert_eq!(allocations() - before, 0);
    // SAFETY: created above, not used afterwards.
    unsafe { lf_ui_document_destroy(document) };
}

/// `lf_ui_text_font_create_kerned`: a font with its pairs measures with them; unsorted or invalid pairs are refused.
#[test]
fn a_kerned_font_measures_with_its_pairs() {
    let create_kerned = |pairs: &[RawKernPair]| {
        let mut font = 0x10 as *mut UiTextFont;
        let glyphs = glyphs();
        // SAFETY: live local buffers.
        let status = unsafe {
            lf_ui_text_font_create_kerned(
                TEXT_ABI_VERSION,
                &METRICS,
                glyphs.as_ptr(),
                glyphs.len() as u32,
                pairs.as_ptr(),
                pairs.len() as u32,
                &mut font,
            )
        };
        (status, font)
    };
    let pair = |left: char, right: char, adjustment: f64| RawKernPair {
        left: left as u32,
        right: right as u32,
        adjustment,
    };
    let (status, font) = create_kerned(&[pair('a', 'v', -2.0), pair('t', 'o', -1.5)]);
    assert_eq!(status, OK);
    let font = Font(font);
    let (status, size) = measure(&font, b"av to", &STYLE, &request(0, 0.0));
    assert_eq!((status, size.width), (OK, 14.0 + 4.0 + 14.5));
    // Unsorted, or a NaN adjustment: refused, nothing written.
    for pairs in [
        vec![pair('t', 'o', -1.5), pair('a', 'v', -2.0)],
        vec![pair('a', 'v', f64::NAN)],
    ] {
        let (status, font) = create_kerned(&pairs);
        assert_eq!((status, font.addr()), (INVALID_FONT, 0x10));
    }
}

/// `lf_ui_text_font_create_with`: a font measures the same whatever its traits; what is out of range is refused.
#[test]
fn a_font_is_made_with_its_traits() {
    let create_with = |traits: RawFontTraits| {
        let mut font = 0x10 as *mut UiTextFont;
        let glyphs = glyphs();
        // SAFETY: live local buffers.
        let status = unsafe {
            lf_ui_text_font_create_with(
                TEXT_ABI_VERSION,
                &METRICS,
                glyphs.as_ptr(),
                glyphs.len() as u32,
                null(),
                0,
                &traits,
                &mut font,
            )
        };
        (status, font)
    };
    let height = |traits: RawFontTraits| {
        let (status, font) = create_with(traits);
        assert_eq!(status, OK);
        let (status, size) = measure(&Font(font), b"av", &STYLE, &request(0, 0.0));
        assert_eq!((status, size.width), (OK, 16.0));
        size.height
    };
    let none = RawFontTraits::default();
    assert_eq!(height(none), 18.0);
    assert_eq!(height(RawFontTraits { flags: FONT_SPLIT_KERNING, ..none }), 18.0);
    assert_eq!(height(RawFontTraits { over: 9.0, under: 5.0, em_ascent: 11.0, ..none }), 18.0);
    for wrong in [
        RawFontTraits { over: f64::NAN, ..none },
        RawFontTraits { under: -1.0, ..none },
        RawFontTraits { under: 1e12, ..none },
        RawFontTraits { em_ascent: f64::INFINITY, ..none },
        RawFontTraits { em_ascent: -1.0, ..none },
        RawFontTraits { em_ascent: METRICS.pixel_size + 1.0, ..none },
        RawFontTraits { flags: 2, ..none },
        RawFontTraits { reserved: 1, ..none },
    ] {
        let (status, font) = create_with(wrong);
        assert_eq!((status, font.addr()), (INVALID_FONT, 0x10), "{wrong:?}");
    }
    let mut font = null_mut();
    // SAFETY: a null `traits` is refused before it is read; the rest are live local buffers.
    let status = unsafe { lf_ui_text_font_create_with(TEXT_ABI_VERSION, &METRICS, null(), 0, null(), 0, null(), &mut font) };
    assert_eq!((status, font.is_null()), (INVALID_ARGUMENT, true));
}
