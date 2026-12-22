//! Timings of real pages: documents a host recorded (`record.rs`, feature `record`), replayed through the decoder and
//! the retained document, with the core's pass or, with `--features taffy`, Taffy. Run on demand:
//! `LILYFRAME_REPLAY=<recording> cargo test --offline --release replay_tests -- --ignored --nocapture
//! --test-threads=1` (several recordings: separated by `;`, but time each in a process of its own: one replayed after
//! another runs on the heap the first left, and its times drift).
//!
//! Each recording reports three medians, summed over its documents: building every document and its first layout
//! (fonts and every batch as recorded), a whole relayout (the root's width changes) and a small change (the last
//! inserted box's width changes).

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use super::*;
use crate::flex;
use crate::text::{Font, FontMetrics};

const RUNS: usize = 7;
const ITERATIONS: u32 = 10;

/// One recorded document: its fonts, then its batches (decoded operations and their text).
#[derive(Default)]
struct Recorded {
    fonts: Vec<Arc<Font>>,
    batches: Vec<(Vec<Mutation>, String)>,
    /// A font was removed or replaced: the replay adds every font first, so it cannot number them as the host did.
    renumbered: bool,
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn take(&mut self, count: usize) -> &[u8] {
        let slice = &self.bytes[self.at..self.at + count];
        self.at += count;
        slice
    }
    fn u8(&mut self) -> u8 {
        self.take(1)[0]
    }
    fn u32(&mut self) -> u32 {
        u32::from_le_bytes(self.take(4).try_into().unwrap())
    }
    fn u64(&mut self) -> u64 {
        u64::from_le_bytes(self.take(8).try_into().unwrap())
    }
    fn f64(&mut self) -> f64 {
        f64::from_le_bytes(self.take(8).try_into().unwrap())
    }
}

/// The documents of a recording, in the order they were destroyed (or left open); those with a batch the decoder
/// refuses are dropped.
fn read(path: &str) -> Vec<Recorded> {
    let bytes = std::fs::read(path).unwrap_or_else(|error| panic!("{path}: {error}"));
    let mut reader = Reader {
        bytes: &bytes,
        at: 0,
    };
    let mut open: HashMap<u64, Recorded> = HashMap::new();
    let mut done = Vec::new();
    let mut refused = 0;
    while reader.at < bytes.len() {
        let tag = reader.u8();
        let handle = reader.u64();
        match tag {
            b'D' => {
                if let Some(old) = open.insert(handle, Recorded::default()) {
                    done.push(old);
                }
            }
            b'R' => {
                reader.u32();
                open.entry(handle).or_default().renumbered = true;
            }
            b'F' | b'P' => {
                if tag == b'P' {
                    reader.u32();
                    open.entry(handle).or_default().renumbered = true;
                }
                let metrics = FontMetrics {
                    x_height: 0.0,
                    cap_height: 0.0,
                    pixel_size: reader.f64(),
                    ascent: reader.f64(),
                    descent: reader.f64(),
                    line_gap: reader.f64(),
                    missing_advance: reader.f64(),
                };
                let count = reader.u32() as usize;
                let glyphs: Vec<(u32, f64)> =
                    (0..count).map(|_| (reader.u32(), reader.f64())).collect();
                let count = reader.u32() as usize;
                let pairs: Vec<(u32, u32, f64)> = (0..count)
                    .map(|_| (reader.u32(), reader.u32(), reader.f64()))
                    .collect();
                open.entry(handle)
                    .or_default()
                    .fonts
                    .push(Arc::new(Font::kerned(metrics, &glyphs, &pairs).unwrap()));
            }
            b'A' => {
                let count = reader.u32() as usize;
                let raw = reader.take(count * size_of::<RawOperation>());
                let operations: Option<Vec<Mutation>> = raw
                    .as_chunks::<{ size_of::<RawOperation>() }>()
                    .0
                    .iter()
                    // SAFETY: the bytes of `RawOperation`s as the recorder wrote them; read unaligned.
                    .map(|chunk| {
                        decode_operation(&unsafe {
                            chunk.as_ptr().cast::<RawOperation>().read_unaligned()
                        })
                    })
                    .collect();
                let length = reader.u32() as usize;
                let text = String::from_utf8(reader.take(length).to_vec()).unwrap();
                match operations {
                    Some(operations) => open
                        .entry(handle)
                        .or_default()
                        .batches
                        .push((operations, text)),
                    None => refused += 1,
                }
            }
            b'X' => {
                if let Some(document) = open.remove(&handle) {
                    done.push(document);
                }
            }
            other => panic!("{path}: unknown record {other} at {}", reader.at - 9),
        }
    }
    done.extend(open.into_values());
    assert_eq!(refused, 0, "{path}: batches the decoder refuses");
    let renumbered = done.iter().filter(|document| document.renumbered).count();
    if renumbered > 0 {
        println!("{path}: {renumbered} documents removed or replaced fonts: not replayed");
    }
    done.retain(|document| !document.batches.is_empty() && !document.renumbered);
    done
}

fn median(mut values: Vec<Duration>) -> f64 {
    values.sort();
    values[values.len() / 2].as_secs_f64() * 1000.0
}

fn width_patch(target: NodeId, width: f64) -> Mutation {
    Mutation::Patch {
        target: NodeRef::Existing(target),
        fields: StylePatch {
            fields: fields::WIDTH,
            semantics: 0,
            extras: 0,
            style: Style {
                layout: flex::Style {
                    width: flex::Length::Points(width),
                    ..flex::Style::DEFAULT
                },
                ..Style::default()
            },
        },
    }
}

/// A recording's three medians (ms, summed over its documents), its node count and the bytes its documents allocate
/// (fonts aside), on average.
fn time(documents: &[Recorded]) -> (f64, f64, f64, usize, u64) {
    let (mut builds, mut wholes, mut ones) = (Vec::new(), Vec::new(), Vec::new());
    let mut nodes = 0;
    let mut bytes = 0;
    for _ in 0..RUNS {
        let mut laid_out = Vec::with_capacity(documents.len());
        nodes = 0;
        let allocated = crate::test_alloc::allocated_bytes();
        let start = Instant::now();
        for recorded in documents {
            let mut document = UiDocument::new().unwrap();
            document.verify_commits = false;
            for font in &recorded.fonts {
                document.add_font(Arc::clone(font)).unwrap();
            }
            let mut ids = Vec::new();
            for (operations, text) in &recorded.batches {
                let result = document
                    .apply_batch_text(
                        document.document_revision(),
                        operations,
                        text,
                        Some(&mut FixedMeasurer),
                    )
                    .unwrap();
                ids.extend(result.inserted_ids.into_iter().flatten());
            }
            nodes += ids.len();
            laid_out.push((document, ids));
        }
        builds.push(start.elapsed());
        bytes = (crate::test_alloc::allocated_bytes() - allocated) / documents.len() as u64;

        let start = Instant::now();
        for i in 0..ITERATIONS {
            for (document, ids) in &mut laid_out {
                let width = 800.0 - (1 + i % 10) as f64 * 13.0;
                document
                    .apply_batch(document.document_revision(), &[width_patch(ids[0], width)])
                    .unwrap();
            }
        }
        wholes.push(start.elapsed() / ITERATIONS);

        let start = Instant::now();
        for i in 0..ITERATIONS {
            for (document, ids) in &mut laid_out {
                let width = 20.0 + (i % 10) as f64 * 3.0;
                let last = *ids.last().unwrap();
                document
                    .apply_batch(document.document_revision(), &[width_patch(last, width)])
                    .unwrap();
            }
        }
        ones.push(start.elapsed() / ITERATIONS);
    }
    (median(builds), median(wholes), median(ones), nodes, bytes)
}

#[test]
#[ignore = "timings of recorded pages, run on demand with LILYFRAME_REPLAY, --release --ignored --nocapture"]
fn recorded_page_times() {
    let Some(paths) = std::env::var_os("LILYFRAME_REPLAY") else {
        eprintln!("LILYFRAME_REPLAY is not set: nothing to replay");
        return;
    };
    let engine = if cfg!(feature = "taffy") {
        "taffy"
    } else {
        "core"
    };
    eprintln!(
        "engine | recording | documents | nodes | build and first layout | whole relayout | one change (ms, summed, medians of {RUNS}) | KB a document"
    );
    for path in paths
        .to_string_lossy()
        .split(';')
        .filter(|path| !path.is_empty())
    {
        let documents = read(path);
        let (build, whole, one, nodes, bytes) = time(&documents);
        let name = std::path::Path::new(path)
            .file_stem()
            .map_or(path.into(), |stem| stem.to_string_lossy());
        eprintln!(
            "{engine} | {name} | {} | {nodes} | {build:.3} | {whole:.3} | {one:.3} | {}",
            documents.len(),
            bytes / 1024
        );
    }
}

/// Replaced content (images) measured as a fixed box: the recording keeps no answers, the memory does not depend on them.
struct FixedMeasurer;

impl crate::retained::Measurer for FixedMeasurer {
    fn measure(&mut self, _: NodeId, _: u64, _: flex::MeasureRequest) -> Option<flex::Size> {
        Some(flex::Size {
            width: 100.0,
            height: 60.0,
        })
    }
}

/// What a recorded page's documents hold once built (`LILYFRAME_REPLAY`, `--ignored --nocapture`): live bytes and the
/// document's own audit, by store, per node.
#[test]
#[ignore = "memory of recorded pages, run on demand with LILYFRAME_REPLAY"]
fn recorded_page_memory() {
    let Some(paths) = std::env::var_os("LILYFRAME_REPLAY") else {
        return;
    };
    for path in paths
        .to_string_lossy()
        .split(';')
        .filter(|path| !path.is_empty())
    {
        for recorded in read(path) {
            let before = crate::test_alloc::live_bytes();
            let mut document = UiDocument::new().unwrap();
            document.verify_commits = false;
            for font in &recorded.fonts {
                document.add_font(Arc::clone(font)).unwrap();
            }
            let mut nodes = 0usize;
            for (operations, text) in &recorded.batches {
                let result = document
                    .apply_batch_text(
                        document.document_revision(),
                        operations,
                        text,
                        Some(&mut FixedMeasurer),
                    )
                    .unwrap();
                nodes += result.inserted_ids.into_iter().flatten().count();
            }
            let live = crate::test_alloc::live_bytes() - before;
            let (live_styles, distinct) = document.distinct_styles();
            println!("  styles: {live_styles} live, {distinct} distinct");
            let report = document.heap_report();
            let audited: usize = report.iter().map(|(_, bytes)| bytes).sum();
            println!(
                "{} batches, {nodes} nodes: {} KB live, {} B a node; audited {} KB",
                recorded.batches.len(),
                live / 1024,
                live / nodes.max(1) as i64,
                audited / 1024
            );
            for (name, bytes) in report {
                println!(
                    "  {name:24} {:7} KB {:6} B a node",
                    bytes / 1024,
                    bytes / nodes.max(1)
                );
            }
        }
    }
}

#[test]
#[ignore = "memory of recorded pages while their width changes, run on demand with LILYFRAME_REPLAY"]
fn recorded_resize_memory() {
    let Some(paths) = std::env::var_os("LILYFRAME_REPLAY") else {
        return;
    };
    let steps: usize = std::env::var("LILYFRAME_RESIZE_STEPS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(40);
    for path in paths
        .to_string_lossy()
        .split(';')
        .filter(|path| !path.is_empty())
    {
        for recorded in read(path) {
            let mut document = UiDocument::new().unwrap();
            document.verify_commits = false;
            for font in &recorded.fonts {
                document.add_font(Arc::clone(font)).unwrap();
            }
            let mut ids = Vec::new();
            for (operations, text) in &recorded.batches {
                let result = document
                    .apply_batch_text(
                        document.document_revision(),
                        operations,
                        text,
                        Some(&mut FixedMeasurer),
                    )
                    .unwrap();
                ids.extend(result.inserted_ids.into_iter().flatten());
            }
            let used = |document: &UiDocument| {
                let report = document.heap_report();
                let get = |name: &str| {
                    report
                        .iter()
                        .find(|(n, _)| n.trim() == name)
                        .map_or(0, |(_, b)| *b)
                };
                (
                    get("records used"),
                    get("records"),
                    get("layout entries used"),
                    get("layout_entries"),
                )
            };
            let (records, reserved, entries, entries_reserved) = used(&document);
            println!(
                "{} nodes: records used {} KB of {} KB, layout entries {} KB of {} KB",
                ids.len(),
                records / 1024,
                reserved / 1024,
                entries / 1024,
                entries_reserved / 1024
            );
            let mut high = records;
            for step in 1..=steps {
                let width = 1000.0 - step as f64 * 10.0;
                let start = Instant::now();
                document
                    .apply_batch(document.document_revision(), &[width_patch(ids[0], width)])
                    .unwrap();
                let took = start.elapsed().as_secs_f64() * 1000.0;
                let (records, reserved, entries, _) = used(&document);
                high = high.max(records);
                if step <= 5 || step % 5 == 0 {
                    println!(
                        "  width {width}: {took:.1} ms, records used {} KB (high {} KB) of {} KB, layout entries {} KB",
                        records / 1024,
                        high / 1024,
                        reserved / 1024,
                        entries / 1024
                    );
                }
            }
        }
    }
}
