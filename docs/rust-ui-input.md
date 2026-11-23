# Input: hit-testing, press, click and bubbling paths (document ABI 5)

Document ABI 2 already had batched pointer events: each pointer keeps its hover chain, each input diffs the old and
new chains (`LEAVE` deepest first, `ENTER` outermost first) and then `MOVE`, `DOWN` or `UP` goes to the topmost node.
This step makes that input what a UI needs on top of the display list ([rust-ui-paint.md](rust-ui-paint.md)).

## Hit-testing follows the display list

A point hits what the display list draws there:

- a box contains a point when `x <= px < x + width` and `y <= py < y + height` (half-open) and the point is not outside
  one of its rounded corners (the same clamped radii the display list draws);
- a node whose overflow is not `visible` clips its descendants to its padding box, with the inner radii, as its
  `PUSH_CLIP` does: a child overflowing its clipping parent is not hit outside the clip;
- a `display: none` subtree is never hit;
- a node with `pointer-events: none` is never hit, its children still can be (document ABI 17);
- a scroll container's descendants are hit where they are drawn, moved by its scroll offset (document ABI 18): the
  point goes into each scroll container's content moved by its offset, the container's own box and clip where they
  are. A seeded test scrolls every scroll container of 20 random documents and compares 8,000 points with the
  independent scan, each box moved by its ancestors' offsets, and the display list's boxes and clips with where the
  boxes are hit;
- a fixed box (document ABI 19) takes the point as it comes, cut off by no clip but the root's: the walk goes on below a
  clip that does not hold the point only where a fixed box is (a flag each node keeps, set with its bounds), and the
  seeded test has fixed boxes too, the display list's clip stack at each box checked against its clipping ancestors.

The search runs the display list's stacking order backwards (document ABI 12): in a stacking context, its positive
layers from the highest, its positioned boxes, its in-flow boxes, its negative layers, then its own box. Each walk is
still pruned by subtree bounds, children from the last; a clipping node's descendants are not searched at all when the
point is outside its clip. A document without `z-index` does not look for layers. A seeded test compares 8,000 points
over 20 random documents (clips, radii, borders, absolute and static boxes, z-indexes, hidden nodes) with an
independent scan of every node in the reference painter's order.

## Press, release and click

A pointer's **first** pressed button presses its hover chain: `PRESS` for each node, outermost first, after the
`ENTER`s and before the `DOWN`. The chain stays pressed — CSS `:active` — wherever the pointer goes, until its last
button is released (or it leaves), when `RELEASE` follows, deepest first. A `LEAVE` input (cancel) releases before
it leaves.

Releasing a button over a node fires `CLICK`, with that button, on the deepest node that both the pressed chain and
the new hover chain hold: the DOM's rule (the nearest common ancestor of the down and up targets). Press on a button,
drag off it and release over its sibling: the click goes to their parent; release outside every box: no click. The
click comes after the `UP` and before the `RELEASE`s. Every button release clicks (the host tells the primary button
from the others by `button`, as `click` and `auxclick` do). A pressed node removed meanwhile is released with
`TARGET_REMOVED`, and a removed node is never the click's target.

## Bubbling paths

`DOWN`, `UP`, `MOVE` and `CLICK` bubble: each carries its propagation path, `path_length` identities from
`path_start` in a second output buffer, the target first and then each ancestor up to the root — the order a host
dispatches handlers in, stopping where one stops propagation. `ENTER`, `LEAVE`, `PRESS` and `RELEASE` go to their
node only (as `pointerenter`/`pointerleave` do not bubble), with an empty path.

```c
uint32_t lf_ui_document_pointer_events(lf_ui_document *document, const lf_ui_pointer_input *inputs,
                                       uint32_t input_count, lf_ui_pointer_event *events,
                                       uint32_t event_capacity, lf_ui_node_id *paths,
                                       uint32_t path_capacity, lf_ui_pointer_result *out_result);
```

`lf_ui_pointer_event` grows from 72 to 80 bytes (`path_start` at 72, `path_length` at 76) and `lf_ui_pointer_result`
from 16 to 24 (`path_count` at 16). All or nothing as before: `BUFFER_TOO_SMALL` reports both required counts and
commits no pointer state. Event kinds: `ENTER` 1, `LEAVE` 2, `DOWN` 3, `UP` 4, `MOVE` 5, `PRESS` 6, `RELEASE` 7,
`CLICK` 8.

## Node states

```c
uint32_t lf_ui_document_node_states(lf_ui_document *document, const lf_ui_node_id *nodes,
                                    uint32_t node_count, uint32_t *states, uint32_t state_capacity,
                                    lf_ui_pointer_result *out_result);
```

One word per node, from every pointer's committed state: `LF_UI_STATE_HOVERED` (1, a pointer is over the node or a
descendant) and `LF_UI_STATE_PRESSED` (2, a pointer pressed it or a descendant and holds a button); zero for an
identity that names no live node. The events tell a host *when* states change (restyle on `ENTER`/`LEAVE` and
`PRESS`/`RELEASE`); this tells it *what* they are, for a first frame or after a resynchronization.

## C#

`UiPointerEvent` gains `PathStart`, `PathLength` and `Path(paths)`; `UiPointerResult` gains `PathCount`;
`UiPointerEventKind` gains `Press`, `Release`, `Click`; `UiNodeStates` (`Hovered`, `Pressed`).
`RustUiDocument.DispatchPointer(inputs, events, paths, out result)` returns the paths;
`DispatchPointer(inputs, events, out result)` still works for hosts that do not bubble (the binding keeps the paths in
a scratch buffer it grows when a batch outgrows it). `RustUiDocument.ReadNodeStates(nodes, states, out result)`.

## Tests

- Rust (`retained/pointer/input_tests.rs`): clips, rounded corners (outer and inner arcs) and hidden nodes are not hit;
  20 seeded documents × 400 points equal to an independent painter-order scan; press, drag, release with the click on
  the common ancestor, its path and button, the click on the pressed node itself, no click outside; a pressed node
  removed is released with the removed flag; hit-testing follows a radius and overflow patch. The ABI 2 pointer tests
  keep their hover expectations and now see `PRESS`, `CLICK` and `RELEASE` too.
- Rust FFI: event kinds, paths and the path count across the ABI; a path buffer too small commits nothing; node
  states from two pointers, stale and zero identities, small and overlapping buffers; no allocation over 100 rounds of
  move, press, release, leave and hit-tests (the existing test, now with paths).
- C header: MSVC `/W4 /WX`, 61 static asserts; the smoke test checks `PRESS` and the `DOWN`'s path.
- C#: layouts and tags; a press dragged to a sibling and its click; paths, node states, a small path buffer, the
  path-less overload, and a clipped child hit only inside its clipping parent.

## Measured costs

Windows 11, x64, release, through C# (`examples/RustUiRetainedBench`, 200 calls × 9 samples), no managed allocation:

| Document | Hit-test one point | Two moves between leaves | Press and release (9 events) |
|---|---|---|---|
| 100 nodes | 0.61 µs | 1.61 µs | 1.68 µs |
| 1,001 nodes | 0.68 µs | 1.76 µs | 1.97 µs |
| 9,901 nodes | 1.24 µs | 2.73 µs | 2.98 µs |

## Not yet

Pointer capture (`setPointerCapture`), wheel input (the host turns it into scroll offsets, document ABI 18), double
clicks and click counts, gestures, touch-action.
