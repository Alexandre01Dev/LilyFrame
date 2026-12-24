//! Measured leaves through the C ABI: a real `extern "C"` measure callback, its failures, calls that
//! re-enter the document from inside it, malformed content records, and the zero-allocation steady state.

use std::ptr::{null, null_mut};

use super::*;
use crate::retained::{Style, fields, semantic_fields};
use crate::test_alloc::allocations;

/// `IntrinsicMeasurer` of L5's `IntrinsicAndSizingTests.cs` as a function of the content key: min-content width
/// in the high 32 bits, max-content width in the low 32 bits, text wrapping in 20-point lines.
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

fn text(minimum: u32, maximum: u32) -> u64 {
    (u64::from(minimum) << 32) | u64::from(maximum)
}

/// The same measurer, as a host reads a raw request.
fn answer(request: &RawMeasureRequest) -> RawSize {
    let axis = |axis: RawMeasureAxis| {
        let mode = match axis.mode {
            MEASURE_UNDEFINED => MeasureMode::Undefined,
            MEASURE_EXACTLY => MeasureMode::Exactly,
            MEASURE_AT_MOST => MeasureMode::AtMost,
            MEASURE_MIN_CONTENT => MeasureMode::MinContent,
            other => panic!("unknown measure mode {other}"),
        };
        assert_eq!(axis.reserved, 0);
        MeasureAxis::new(mode, axis.size)
    };
    let size = intrinsic(
        request.content,
        MeasureRequest {
            width: axis(request.width),
            height: axis(request.height),
        },
    );
    RawSize {
        width: size.width,
        height: size.height,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Behaviour {
    Answer,
    Refuse,
    AnswerTwo,
    NotFinite,
    Negative,
    /// Answer, after calling every export of `reenter` once.
    Reenter,
}

struct Host {
    behaviour: Behaviour,
    requests: Vec<RawMeasureRequest>,
    counts: Vec<u32>,
    reenter: *mut UiDocumentHandle,
    reentrant: Vec<u32>,
}

impl Host {
    fn new(behaviour: Behaviour) -> Self {
        Host {
            behaviour,
            requests: Vec::new(),
            counts: Vec::new(),
            reenter: null_mut(),
            reentrant: Vec::new(),
        }
    }
}

unsafe extern "C" fn measure(
    context: *mut c_void,
    requests: *const RawMeasureRequest,
    count: u32,
    sizes: *mut RawSize,
) -> u32 {
    // SAFETY: the test passes a live `Host` it does not touch during the call.
    let host = unsafe { &mut *context.cast::<Host>() };
    // SAFETY: the document passes `count` readable requests and as many writable sizes.
    let (requests, sizes) = unsafe {
        (
            slice::from_raw_parts(requests, count as usize),
            slice::from_raw_parts_mut(sizes, count as usize),
        )
    };
    host.counts.push(count);
    host.requests.extend_from_slice(requests);
    if host.behaviour == Behaviour::Reenter && !host.reenter.is_null() {
        let document = host.reenter;
        host.reenter = null_mut();
        reenter_everything(document, &mut host.reentrant);
    }
    for (request, size) in requests.iter().zip(sizes.iter_mut()) {
        *size = answer(request);
        match host.behaviour {
            Behaviour::NotFinite => size.height = f64::NAN,
            Behaviour::Negative => size.width = -1.0,
            _ => {}
        }
    }
    match host.behaviour {
        Behaviour::Refuse => 0,
        Behaviour::AnswerTwo => count + 1,
        _ => count,
    }
}

/// Call every export of `document` from inside its own measure callback, recording the statuses.
fn reenter_everything(document: *mut UiDocumentHandle, statuses: &mut Vec<u32>) {
    let mut result = RawBatchResult {
        document_revision: 77,
        ..RawBatchResult::default()
    };
    let mut info = RawSceneInfo::default();
    let mut pointer = pointer::RawPointerResult::default();
    // SAFETY: valid (empty or local) buffers; the document refuses before touching its state.
    unsafe {
        statuses.push(lf_ui_document_apply(
            document,
            0,
            null(),
            0,
            std::ptr::null(),
            0,
            null_mut(),
            0,
            null_mut(),
            0,
            None,
            null_mut(),
            &mut result,
        ));
        statuses.push(lf_ui_document_read_scene(
            document,
            null_mut(),
            0,
            &mut info,
        ));
        statuses.push(lf_ui_document_hit_test(
            document,
            null(),
            0,
            null_mut(),
            0,
            &mut pointer,
        ));
        statuses.push(lf_ui_document_pointer_events(
            document,
            null(),
            0,
            null_mut(),
            0,
            null_mut(),
            0,
            &mut pointer,
        ));
        // Ignored: the document is in use.
        lf_ui_document_destroy(document);
    }
    assert_eq!(
        result.document_revision, 0,
        "a refused call writes an empty result"
    );
    assert_eq!(result.error_operation, NO_OPERATION);
}

struct Doc {
    handle: *mut UiDocumentHandle,
    inserted: Vec<RawNodeId>,
    commands: Vec<RawSceneCommand>,
    items: Vec<RawSceneItem>,
}

impl Doc {
    fn new() -> Self {
        let mut handle = null_mut();
        // SAFETY: live writable slot.
        assert_eq!(
            unsafe { lf_ui_document_create(DOCUMENT_ABI_VERSION, 64, &mut handle) },
            OK
        );
        // SAFETY: just created; the test owns it.
        unsafe { (*handle).state_mut().document.verify_measurer = Some(intrinsic) };
        Doc {
            handle,
            inserted: vec![RawNodeId::default(); 64],
            commands: vec![RawSceneCommand::default(); 256],
            items: vec![RawSceneItem::default(); 64],
        }
    }

    fn revision(&mut self) -> u64 {
        let mut info = RawSceneInfo::default();
        // SAFETY: live distinct buffers.
        unsafe { lf_ui_document_read_scene(self.handle, null_mut(), 0, &mut info) };
        info.document_revision
    }

    fn apply(
        &mut self,
        operations: &[RawOperation],
        host: Option<&mut Host>,
    ) -> (u32, RawBatchResult) {
        let revision = self.revision();
        let mut result = RawBatchResult::default();
        let (callback, context): (Option<MeasureFn>, *mut c_void) = match host {
            Some(host) => (Some(measure), (host as *mut Host).cast()),
            None => (None, null_mut()),
        };
        // SAFETY: live distinct buffers; the host outlives the call.
        let status = unsafe {
            lf_ui_document_apply(
                self.handle,
                revision,
                operations.as_ptr(),
                operations.len() as u32,
                std::ptr::null(),
                0,
                self.inserted.as_mut_ptr(),
                self.inserted.len() as u32,
                self.commands.as_mut_ptr(),
                self.commands.len() as u32,
                callback,
                context,
                &mut result,
            )
        };
        (status, result)
    }

    fn scene(&mut self) -> Vec<RawSceneItem> {
        let mut info = RawSceneInfo::default();
        // SAFETY: live distinct buffers.
        let status = unsafe {
            lf_ui_document_read_scene(
                self.handle,
                self.items.as_mut_ptr(),
                self.items.len() as u32,
                &mut info,
            )
        };
        assert_eq!(status, OK);
        self.items[..info.item_count as usize].to_vec()
    }
}

impl Drop for Doc {
    fn drop(&mut self) {
        // SAFETY: created by this test and not used afterwards.
        unsafe { lf_ui_document_destroy(self.handle) };
    }
}

fn raw(layout: crate::flex::Style, content: Option<u64>) -> RawStyle {
    raw_style(&Style {
        layout,
        rgba: 0,
        content,
        ..Style::default()
    })
}

fn width(value: f64) -> crate::flex::Style {
    crate::flex::Style {
        width: Length::Points(value),
        ..crate::flex::Style::DEFAULT
    }
}

fn insert(parent: Option<u32>, style: RawStyle) -> RawOperation {
    RawOperation {
        kind: OP_INSERT,
        fields: fields::ALL,
        semantics: semantic_fields::ALL,
        parent: parent.map_or(RawNodeRef::default(), |operation| RawNodeRef {
            kind: REF_INSERTED,
            operation,
            id: RawNodeId::default(),
        }),
        style,
        ..RawOperation::default()
    }
}

fn patch(target: RawNodeId, fields: u32, style: RawStyle) -> RawOperation {
    RawOperation {
        kind: OP_PATCH,
        fields,
        target: RawNodeRef {
            kind: REF_EXISTING,
            operation: 0,
            id: target,
        },
        style,
        ..RawOperation::default()
    }
}

/// L5's TextIsRemeasuredAfterFlexingMainAxis, then a paragraph row, through the ABI.
fn paragraphs() -> Vec<RawOperation> {
    let row = crate::flex::Style {
        wrap: crate::flex::FlexWrap::Wrap,
        column_gap: Length::Points(4.0),
        ..width(150.0)
    };
    vec![
        insert(None, raw(row, None)),
        insert(
            Some(0),
            raw(crate::flex::Style::DEFAULT, Some(text(40, 200))),
        ),
        insert(
            Some(0),
            raw(
                crate::flex::Style {
                    shrink: 0.0,
                    ..width(50.0)
                },
                None,
            ),
        ),
        insert(
            Some(0),
            raw(crate::flex::Style::DEFAULT, Some(text(30, 90))),
        ),
    ]
}

#[test]
fn a_host_callback_sizes_measured_leaves_as_the_rust_api_does() {
    let mut doc = Doc::new();
    let mut host = Host::new(Behaviour::Answer);
    let (status, result) = doc.apply(&paragraphs(), Some(&mut host));
    assert_eq!(status, OK, "{result:?}");
    assert_eq!(result.placed_count, 4);
    let ids = doc.inserted[..4].to_vec();
    let scene = doc.scene();
    // The first text (max-content 200) takes a line of its own and shrinks to 150: two 20-point lines. The
    // fixed box and the second text (90) share the next line, 4 apart, and the box stretches to its height.
    assert_eq!((scene[1].width, scene[1].height), (150.0, 40.0));
    assert_eq!(
        (scene[3].x, scene[3].y, scene[3].width, scene[3].height),
        (54.0, 40.0, 90.0, 20.0)
    );
    assert_eq!((scene[2].y, scene[2].height), (40.0, 20.0));
    // One request per call, each naming a measured leaf and its content, with tags the header defines.
    assert!(host.counts.iter().all(|&count| count == 1));
    assert!(host.requests.len() >= 4);
    for request in &host.requests {
        let expected = if request.node == ids[1] {
            text(40, 200)
        } else {
            assert_eq!(request.node, ids[3]);
            text(30, 90)
        };
        assert_eq!(request.content, expected);
        assert!(request.width.mode <= MEASURE_MIN_CONTENT);
    }
    assert!(
        host.requests
            .iter()
            .any(|request| request.width.mode == MEASURE_MIN_CONTENT)
    );
    assert!(host.requests.iter().any(|request| {
        request.width
            == RawMeasureAxis {
                mode: MEASURE_EXACTLY,
                reserved: 0,
                size: 150.0,
            }
    }));

    // The same batch through the Rust API gives the same boxes.
    let mut rust = UiDocument::new().unwrap();
    rust.verify_measurer = Some(intrinsic);
    struct Pure;
    impl Measurer for Pure {
        fn measure(&mut self, _: NodeId, content: u64, request: MeasureRequest) -> Option<Size> {
            Some(intrinsic(content, request))
        }
    }
    let operations: Vec<Mutation> = paragraphs()
        .iter()
        .map(|operation| decode_operation(operation).unwrap())
        .collect();
    rust.apply_batch_with(0, &operations, Some(&mut Pure))
        .unwrap();
    let expected = rust.snapshot().rects;
    assert_eq!(expected.len(), scene.len());
    for (item, rect) in scene.iter().zip(expected) {
        assert_eq!(
            (item.x, item.y, item.width, item.height),
            (rect.x, rect.y, rect.width, rect.height)
        );
    }

    // A color change and a resize the document already answered need no callback at all.
    let (status, _) = doc.apply(
        &[patch(
            ids[1],
            fields::RGBA,
            RawStyle {
                rgba: 5,
                ..RawStyle::default()
            },
        )],
        None,
    );
    assert_eq!(status, OK);
    // A new text needs it: without one the batch fails, names the leaf and commits nothing.
    let before = doc.scene();
    let new_text = patch(
        ids[3],
        fields::CONTENT,
        RawStyle {
            content_kind: CONTENT_MEASURED,
            content: text(10, 300),
            ..RawStyle::default()
        },
    );
    let (status, result) = doc.apply(&[new_text], None);
    assert_eq!((status, result.error_node), (MEASUREMENT_FAILED, ids[3]));
    assert_eq!(doc.scene(), before);
    let mut host = Host::new(Behaviour::Answer);
    assert_eq!(doc.apply(&[new_text], Some(&mut host)).0, OK);
    assert!(host.requests.iter().all(|request| request.node == ids[3]));
}

#[test]
fn a_host_that_fails_or_answers_nonsense_commits_nothing_and_names_the_leaf() {
    let mut doc = Doc::new();
    let mut host = Host::new(Behaviour::Answer);
    assert_eq!(doc.apply(&paragraphs(), Some(&mut host)).0, OK);
    let ids = doc.inserted[..4].to_vec();
    let before = doc.scene();
    let revision = doc.revision();
    let change = patch(
        ids[1],
        fields::CONTENT,
        RawStyle {
            content_kind: CONTENT_MEASURED,
            content: text(45, 210),
            ..RawStyle::default()
        },
    );
    for (behaviour, status) in [
        (Behaviour::Refuse, MEASUREMENT_FAILED),
        (Behaviour::AnswerTwo, MEASUREMENT_FAILED),
        (Behaviour::NotFinite, INVALID_MEASUREMENT),
        (Behaviour::Negative, INVALID_MEASUREMENT),
    ] {
        doc.inserted.fill(RawNodeId {
            document: 9,
            slot: 9,
            generation: 9,
        });
        doc.commands.fill(RawSceneCommand::default());
        let mut bad = Host::new(behaviour);
        let (actual, result) = doc.apply(&[change], Some(&mut bad));
        assert_eq!((actual, result.error_node), (status, ids[1]));
        assert_eq!(result.error_operation, NO_OPERATION);
        assert_eq!((result.inserted_count, result.command_count), (0, 0));
        assert!(
            doc.commands
                .iter()
                .all(|command| *command == RawSceneCommand::default())
        );
        assert_eq!(doc.scene(), before);
        assert_eq!(doc.revision(), revision);
    }
    let mut host = Host::new(Behaviour::Answer);
    assert_eq!(doc.apply(&[change], Some(&mut host)).0, OK);
}

#[test]
fn calls_into_the_document_from_its_own_callback_are_refused() {
    let mut doc = Doc::new();
    let mut host = Host::new(Behaviour::Reenter);
    host.reenter = doc.handle;
    let (status, result) = doc.apply(&paragraphs(), Some(&mut host));
    assert_eq!(status, OK, "{result:?}");
    assert_eq!(host.reentrant, [REENTRANT_CALL; 4]);
    // The ignored destroy left the document intact and usable.
    assert_eq!(doc.scene().len(), 4);
    assert_eq!(doc.revision(), 1);
}

#[test]
fn malformed_content_records_are_refused_with_their_index() {
    let mut doc = Doc::new();
    let mut host = Host::new(Behaviour::Answer);
    assert_eq!(doc.apply(&paragraphs(), Some(&mut host)).0, OK);
    let leaf = doc.inserted[1];
    let measured = raw(crate::flex::Style::DEFAULT, Some(text(1, 2)));
    let cases = [
        // An unknown content tag, a nonzero reserved word, a key without content.
        insert(
            Some(0),
            RawStyle {
                content_kind: 2,
                ..measured
            },
        ),
        insert(
            Some(0),
            RawStyle {
                justify_items: 0x200,
                ..measured
            },
        ),
        insert(
            Some(0),
            RawStyle {
                content_kind: CONTENT_NONE,
                content: 5,
                ..measured
            },
        ),
        // The reserved word is checked even outside the mask; unmasked content must be zero.
        patch(
            leaf,
            fields::RGBA,
            RawStyle {
                justify_items: 0x200,
                ..RawStyle::default()
            },
        ),
        patch(
            leaf,
            fields::RGBA,
            RawStyle {
                content_kind: CONTENT_MEASURED,
                ..RawStyle::default()
            },
        ),
        patch(
            leaf,
            fields::RGBA,
            RawStyle {
                content: 1,
                ..RawStyle::default()
            },
        ),
        // A radius outside the mask.
        patch(
            leaf,
            fields::RGBA,
            RawStyle {
                radii: RawCorners {
                    bottom_left: 1.0,
                    ..RawCorners::default()
                },
                ..RawStyle::default()
            },
        ),
        // Text fields on a measured leaf.
        patch(
            leaf,
            fields::CONTENT,
            RawStyle {
                content_kind: CONTENT_MEASURED,
                content: 9,
                font: 1,
                ..RawStyle::default()
            },
        ),
        // A text leaf with a content key, and a nonzero text reserved word.
        patch(
            leaf,
            fields::CONTENT,
            RawStyle {
                content_kind: CONTENT_TEXT,
                content: 9,
                font: 1,
                ..RawStyle::default()
            },
        ),
        patch(
            leaf,
            fields::RGBA,
            RawStyle {
                justify_self: 0x200,
                ..RawStyle::default()
            },
        ),
        // An unknown content kind.
        patch(
            leaf,
            fields::CONTENT,
            RawStyle {
                content_kind: 5,
                ..RawStyle::default()
            },
        ),
    ];
    for case in cases {
        let color = patch(
            leaf,
            fields::RGBA,
            RawStyle {
                rgba: 3,
                ..RawStyle::default()
            },
        );
        let mut operations = vec![color, case];
        if case.kind == OP_INSERT {
            // An insert's parent must exist: the root.
            operations[1].parent = RawNodeRef {
                kind: REF_EXISTING,
                operation: 0,
                id: doc.inserted[0],
            };
        }
        let (status, result) = doc.apply(&operations, Some(&mut host));
        assert_eq!((status, result.error_operation), (MALFORMED_OPERATION, 1));
    }
    // Content set or cleared through a patch is well formed.
    let set = patch(
        leaf,
        fields::CONTENT,
        RawStyle {
            content_kind: CONTENT_MEASURED,
            content: 0,
            ..RawStyle::default()
        },
    );
    assert_eq!(doc.apply(&[set], Some(&mut host)).0, OK);
    let clear = patch(leaf, fields::CONTENT, RawStyle::default());
    assert_eq!(doc.apply(&[clear], Some(&mut host)).0, OK);
}

static STEADY_CALLS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// A callback that answers and allocates nothing.
unsafe extern "C" fn answer_only(
    _: *mut c_void,
    requests: *const RawMeasureRequest,
    count: u32,
    sizes: *mut RawSize,
) -> u32 {
    STEADY_CALLS.fetch_add(count as usize, std::sync::atomic::Ordering::Relaxed);
    for index in 0..count as usize {
        // SAFETY: `count` readable requests and writable sizes, for this call only.
        unsafe { sizes.add(index).write(answer(&*requests.add(index))) };
    }
    count
}

#[test]
fn steady_state_batches_with_measured_leaves_allocate_nothing_natively() {
    crate::retained::as_shipped();
    let mut doc = Doc::new();
    // SAFETY: the test owns the handle; the verifier allocates, so it is off for this test.
    unsafe { (*doc.handle).state_mut().document.verify_commits = false };
    let mut operations = vec![insert(
        None,
        raw(
            crate::flex::Style {
                wrap: crate::flex::FlexWrap::Wrap,
                ..width(300.0)
            },
            None,
        ),
    )];
    for index in 0..30 {
        operations.push(insert(
            Some(0),
            raw(
                crate::flex::Style::DEFAULT,
                Some(text(20 + index, 60 + 7 * index)),
            ),
        ));
    }
    let mut result = RawBatchResult::default();
    let apply = |doc: &mut Doc, operations: &[RawOperation], result: &mut RawBatchResult| {
        let revision = doc.revision();
        // SAFETY: live distinct buffers; the callback needs no context.
        let status = unsafe {
            lf_ui_document_apply(
                doc.handle,
                revision,
                operations.as_ptr(),
                operations.len() as u32,
                std::ptr::null(),
                0,
                doc.inserted.as_mut_ptr(),
                doc.inserted.len() as u32,
                doc.commands.as_mut_ptr(),
                doc.commands.len() as u32,
                Some(answer_only),
                null_mut(),
                result,
            )
        };
        assert_eq!(status, OK);
    };
    apply(&mut doc, &operations, &mut result);
    let root = doc.inserted[0];
    let leaf = doc.inserted[5];
    // The page narrows and widens, and one paragraph cycles through three texts.
    let batches: Vec<RawOperation> = [300.0, 240.0, 270.0]
        .iter()
        .map(|&value| {
            let width = RawLength {
                unit: LENGTH_POINTS,
                reserved: 0,
                value,
            };
            patch(
                root,
                fields::WIDTH,
                RawStyle {
                    width,
                    ..RawStyle::default()
                },
            )
        })
        .chain((0..3).map(|index| {
            patch(
                leaf,
                fields::CONTENT,
                RawStyle {
                    content_kind: CONTENT_MEASURED,
                    content: text(25, 100 + 40 * index),
                    ..RawStyle::default()
                },
            )
        }))
        .collect();
    let run = |doc: &mut Doc, result: &mut RawBatchResult| {
        for batch in &batches {
            apply(doc, std::slice::from_ref(batch), result);
        }
    };
    for _ in 0..300 {
        run(&mut doc, &mut result);
    }
    let before = allocations();
    let calls = STEADY_CALLS.load(std::sync::atomic::Ordering::Relaxed);
    for _ in 0..300 {
        run(&mut doc, &mut result);
    }
    let allocated = allocations() - before;
    assert_eq!(
        allocated, 0,
        "steady-state measured batches allocated {allocated} times"
    );
    // A text change forgets that leaf's answers, so the callback is still called in steady state.
    assert!(STEADY_CALLS.load(std::sync::atomic::Ordering::Relaxed) > calls);
}
