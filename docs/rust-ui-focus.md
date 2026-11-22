# Focus and keyboard (document ABI 6)

The third input step of the Rust UI core: which node takes keys, the Tab order, and keys routed to the focus, with
the same batching, atomicity and zero-allocation rules as pointer input ([rust-ui-input.md](rust-ui-input.md)).

## Semantics in the style

`lf_ui_style` gains a semantic block (24 bytes, 560 in all), under its own mask so that the 32 style field bits stay
as they were: `lf_ui_op.semantics` (`LF_UI_SEMANTIC_FOCUS` 1, `LF_UI_SEMANTIC_ROLE` 2, `ALL` 3) after the style, with a
reserved word (`lf_ui_op` 648 bytes). An insert sets every semantic field; a patch any subset, the others zero.

```c
    /* lf_ui_style, after letter_spacing (offset 528): */
    uint32_t focus;             /* offset 536: LF_UI_FOCUS_NONE 0 or LF_UI_FOCUS_FOCUSABLE 1 */
    int32_t tab_index;          /* offset 540: as HTML's tabindex; 0 when not focusable */
    uint32_t role;              /* offset 544: LF_UI_ROLE_* (0 none ... 21 scroll area) */
    uint32_t access;            /* offset 548: LF_UI_ACCESS_* bits (DISABLED, CHECKED, ...) */
    uint32_t label_offset;      /* offset 552: reserved for the accessible name (ABI 7), zero */
    uint32_t label_length;      /* offset 556: reserved, zero */
} lf_ui_style;                  /* size 560 */
```

The role and the accessibility states are what the accessibility tree (the next step) exports; `DISABLED` already
matters here, since a disabled node takes no focus. Unknown roles or state bits, and a label range, are
`LF_UI_MALFORMED_OPERATION`. Semantic changes advance the document revision, never the layout or the scene.

## Who takes focus

A node takes focus when its focus is `FOCUSABLE`, it is not `DISABLED`, and neither it nor an ancestor has
`display: none`. The document focuses at most one node; `lf_ui_document_focused` reports it and whether its focus is
*visible* (CSS `:focus-visible`: it was moved by the keyboard), and `lf_ui_document_node_states` gains `FOCUSED` (4),
`FOCUS_VISIBLE` (8) and `FOCUS_WITHIN` (16, the node or one of its descendants is focused: CSS `:focus-within`).

**Tab order** is HTML's: nodes with a positive index first, by index then in tree order, then nodes with index 0 in
tree order; negative indices are focusable but skipped. `FOCUS_NEXT` goes to the node after the focused one and wraps
around; `FOCUS_PREVIOUS` goes back. From a node outside the order (a negative index), Tab continues after its tree
position. The core does not take Tab itself: keys reach the host's handlers first, so a host sends `FOCUS_NEXT` for a
Tab they left alone, as a browser's default action does.

**Pointers focus too**: a pointer's first button down focuses the deepest node of its hover chain that takes focus,
or blurs when none does (a click on a button's label focuses the button), after the `DOWN`, not visibly. Pointer
batches report it with two new pointer events, `FOCUS_OUT` (9) and `FOCUS_IN` (10).

## Key batches

```c
uint32_t lf_ui_document_key_events(lf_ui_document *document, const lf_ui_key_input *inputs,
                                   uint32_t input_count, lf_ui_key_event *events, uint32_t event_capacity,
                                   lf_ui_node_id *paths, uint32_t path_capacity,
                                   lf_ui_pointer_result *out_result);
```

| Input (`lf_ui_key_input`, 40 bytes) | Uses | Effect |
|---|---|---|
| `KEY_DOWN` 1 | `key`, `modifiers`, `REPEAT` flag | `KEY_DOWN` at the focus |
| `KEY_UP` 2 | `key`, `modifiers` | `KEY_UP` at the focus |
| `TEXT` 3 | `codepoint` (a Unicode scalar value), `modifiers` | `TEXT` at the focus |
| `FOCUS_NEXT` 4, `FOCUS_PREVIOUS` 5 | — | focus moves in the sequential order, visibly |
| `FOCUS_NODE` 6 | `node`, `FOCUS_VISIBLE` flag | focus that node (`LF_UI_NOT_FOCUSABLE`, 36, if it takes no focus) |
| `BLUR` 7 | — | focus nothing |

Key codes and modifiers are the host's: the core passes them through. Keys go to the focused node, or to the root
when nothing is focused (as keys go to the body), and bubble: each `lf_ui_key_event` (48 bytes: kind, input, key,
modifiers, codepoint, flags, target, `path_start`, `path_length`) carries its path, the target first, then each
ancestor up to the root. Focus changes are `FOCUS_OUT` (the old node) then `FOCUS_IN` (the new one), without a path.
When the focused node was removed, or can no longer take focus (disabled, hidden, made unfocusable), it is not
focused any more at once, and the next batch reports its `FOCUS_OUT` first (`TARGET_REMOVED` if it is gone). Strict
decoding: unknown kinds and flags, a reserved word, and any field an input does not use are
`LF_UI_MALFORMED_INPUT`. All or nothing: on error, or when an output buffer is too small (`BUFFER_TOO_SMALL` reports
both counts), the focus does not change.

## C#

`UiStyle.Focus`, `TabIndex`, `SetFocusable(index)`, `Role` (`UiRole`), `Access` (`UiAccess`); `UiSemanticFields` and
`UiOperation.Patch(target, fields, semantics, style)`; `UiKeyInput` (`Down`, `Up`, `Text(Rune)`, `FocusNext`,
`FocusPrevious`, `Focus(node, visible)`, `Blur`), `UiKeyEvent` with `Path(paths)`, `UiKeyEventKind`,
`UiKeyEventFlags`; `RustUiDocument.DispatchKeys(inputs, events, paths, out result)` and `Focused(out visible)`;
`UiPointerEventKind.FocusOut`/`FocusIn`; `UiNodeStates.Focused`/`FocusVisible`/`FocusWithin`;
`UiDocumentStatus.NotFocusable`.

## Tests

- Rust (`retained/focus/tests.rs`): HTML's order through positive, zero and negative indices, disabled, hidden and
  plain nodes, wrapping both ways and continuing from a negative index; keys, text and repeat routed to the focus
  with their paths, or to the root; a bad codepoint failing the batch atomically; a press focusing a button through
  its label, after the `DOWN`, and blurring on a plain panel, with `:focus-within` on the ancestors; focus lost by a
  style patch or a removal, reported by the next batch; 30 seeded documents tabbed through forward and backward,
  equal to an independent recursive walk and sort; no allocation over 100 key batches.
- Rust FFI (`ffi/document/keys/tests.rs`): events, flags, paths and node states across the ABI; the pointer
  `FOCUS_OUT`/`FOCUS_IN`; twelve malformed inputs and `NOT_FOCUSABLE` changing nothing; too-small buffers and bad
  arguments; no native allocation. The raw style round trip now covers focus, role and access.
- C header: MSVC `/W4 /WX`, 65 static asserts.
- C#: layouts and tags; Tab order, keys and text with paths, `Focused`, node states, a refused focus, click-to-focus
  and blur, a semantic patch disabling a node; no managed allocation.

## Not yet

The accessible name and the accessibility tree (next: document ABI 7 fills the reserved label range), focus traps
and `inert`, scrolling a focused node into view, text editing (selection, caret, IME composition), shortcuts and
access keys.
