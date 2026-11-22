# The accessibility tree (document ABI 7)

The last N1 interaction step: what a host hands to the platform's accessibility API (UI Automation on Windows,
NSAccessibility on macOS, AT-SPI on Linux) for the committed document, written by one call into caller buffers.

## Names

The semantic block of document ABI 6 reserved a label range; ABI 7 gives it meaning under `LF_UI_SEMANTIC_LABEL` (4;
`LF_UI_SEMANTIC_ALL` is now 7): `label_length` bytes at `label_offset` in the batch's text, on character boundaries,
copied by the document like a text leaf's string (length 0, with offset 0, is no label; an offset without a length is
malformed). The same string again changes nothing; a failed batch keeps the old name. The document's per-slot
strings (text leaves and labels) now share one staging type (`retained/strings.rs`).

## What the tree holds

- The root, every node with a role, every node that takes focus, and every text leaf (role `TEXT` when it has none).
  Generic containers (no role, not focusable, no text) are left out and their children attached to the nearest
  node that is in: platform trees do not want the layout's wrappers.
- Left out whole: `display: none` subtrees, `LF_UI_ACCESS_HIDDEN` subtrees (`aria-hidden`), and the descendants of
  roles whose children are presentational in ARIA (button, check box, radio, switch, image, slider, progress bar,
  tab): they only name their parent.
- **Name**: the label; else a text leaf's string; else, for roles named from content (button, check box, radio,
  switch, link, heading, tab, menu item, list item, text), the names of its descendants in tree order (a labelled
  descendant gives its label, a text leaf its string). White space is collapsed into single spaces and trimmed.
- **States**: the `LF_UI_ACCESS_*` bits of the style, plus `LF_UI_ACCESS_FOCUSABLE` (1 << 16) when the node takes
  focus and `LF_UI_ACCESS_FOCUSED` (1 << 17) when it has it.
- **Bounds**: the border box in scene coordinates (as the display list's `float`).

## C ABI

```c
typedef struct lf_ui_access_node {
    lf_ui_node_id node;      /* offset 0 */
    uint32_t parent;         /* offset 16: the parent's entry, UINT32_MAX for the root */
    uint32_t depth;          /* offset 20: 0 for the root */
    uint32_t role;           /* offset 24: LF_UI_ROLE_* */
    uint32_t states;         /* offset 28: LF_UI_ACCESS_* */
    uint32_t name_start;     /* offset 32: UTF-8 bytes in the names buffer */
    uint32_t name_length;    /* offset 36 */
    lf_ui_paint_rect bounds; /* offset 40 */
} lf_ui_access_node;         /* size 56 */

typedef struct lf_ui_access_info {
    uint64_t document_revision; /* offset 0 */
    uint32_t node_count;        /* offset 8 */
    uint32_t name_bytes;        /* offset 12 */
    uint32_t focused;           /* offset 16: the focused node's entry, or UINT32_MAX */
    uint32_t reserved;          /* offset 20 */
} lf_ui_access_info;            /* size 24 */

uint32_t lf_ui_document_read_accessibility(lf_ui_document *document, lf_ui_access_node *nodes,
                                           uint32_t node_capacity, uint8_t *names, uint32_t name_capacity,
                                           lf_ui_access_info *out_info);
```

Entries come in tree order, each naming its parent's entry, so a host builds the platform's children lists in one
pass. The buffers are filled while they have room and `out_info` always holds the counts (`BUFFER_TOO_SMALL` when they
did not fit). Nothing is allocated. The tree changes with the document revision and with the focus (which moves
without a new revision): re-read it on either, or on a host's `FOCUS_IN`/`FOCUS_OUT`.

## C#

`UiStyle.LabelOffset`/`LabelLength` and `SetLabel(range)`; `UiSemanticFields.Label`; `UiAccess.Focusable` and
`Focused` (reported only: a style with them is malformed); `UiAccessNode`, `UiAccessInfo`;
`RustUiDocument.ReadAccessibility(nodes, names, out info)`; and `UiAccessibilityTree`, the reader a host keeps:
`Refresh(document)` reads only when the document revision or the focus changed, buffers grow on `BufferTooSmall`,
`Nodes`, `NameBytes(node)` and `NameOf(node)`. Steady-state reads allocate nothing (`NameOf` makes a string).

## Tests

- Rust (`retained/accessibility/tests.rs`): a dialog of a heading, a button named through a plain container, a link
  named from two text leaves, a labelled check box (checked, focused), hidden and undisplayed subtrees, a labelled
  image and a focusable plain node: entries, parents, depths, roles, names, states, focused entry and bounds; labels
  in transactions; 50 seeded documents (random roles, states, labels, text, hidden and undisplayed nodes, focus) equal
  to an independent recursive export with names built by string joins; no allocation.
- Rust FFI: entries and names across the ABI equal to the Rust tree, `BUFFER_TOO_SMALL` with the counts, the
  focused entry, strict label decoding (an offset without a length, a label outside its mask, a range outside the
  text), bad buffers, no native allocation.
- C header: MSVC `/W4 /WX`, 67 static asserts.
- C#: layouts; a dialog of a heading, a check box and a button with real text leaves; `Refresh` across a focus
  change without a new revision; a label patch; an output-only state refused; no managed allocation.

## Not yet

Relations (labelled-by, described-by, controls), values and ranges (sliders, progress), heading levels, live
regions, actions (the platform's invoke/toggle mapped back to events), text ranges for screen-reader reading, and
the platform adapters themselves (UI Automation, NSAccessibility, AT-SPI), which belong to the hosts.
