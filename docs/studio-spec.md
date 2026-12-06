> **Historical specification, not an implementation status report.** This document originated as FrogWeb Studio;
> its architecture and examples include superseded proposals. For the current direction see `LILYFRAME_PROMPT.md`
> and `LILYFRAME_WEB_MIGRATION.md` in the FrogEngine integration worktree.
> In particular:
> - **No SkiaSharp renderer is planned for FrogLight.** Native integration is intended to reuse FrogEngine's existing
>   renderer, but its host and bridge are not yet implemented.
> - Froglet and LilyFrame live in separate repositories. An eventual native integration needs an explicit public
>   interface; LilyFrame does not directly reference Core or FrogUI projects.
> - Licence: Studio, in `studio/`, and the rest of LilyFrame follow the root `LICENSE`.
> - LilyFrame Studio is not implemented. The existing FrogStudio editor and operation log are separate projects;
>   cross-target UI editing, MOSS/CSS integration, AI and plugin panels remain future work.

# LilyFrame Studio Specification

LilyFrame Studio is the visual builder for LilyFrame documents: a set of panels in the existing FrogStudio shell that
edit a web page directly, on desktop and in the browser, with an AI agent participating as an author rather than
as a code generator.

This document specifies version 0.1 and depends on `docs/spec.md`, which defines the document model, the style
model, and the two renderers. Read that first; this document assumes it.

---

## 1. Why This Can Be Better Than a Wix

A visual website builder is hard for one reason: its output is HTML and CSS, which are unbounded and unverifiable.
The builder cannot know what a given stylesheet will do, so it either restricts the user to templates it has
tested, or it lets them produce pages it cannot reason about. Every such product ends up on one side of that line.

LilyFrame removes the cause. Its document model is a **closed, typed, finite** tree: a fixed set of node kinds
(`docs/spec.md` section 3.1), a fixed set of properties with resolved values, no cascade, no selectors, no
specificity (section 4). Three things follow, and none of them is available to a builder that emits CSS:

1. **The canvas is the renderer.** The editing canvas is the native LilyFrame backend rendering the same model the
   production page renders, and layout parity between the two is already a build gate (section 13.2). What you see
   is not an approximation of the result; it is the result, computed by the implementation whose agreement with the
   browser is tested per property.
2. **Every edit is a serialized operation.** The FrogStudio kernel already defines `IStudioOperation` with `Apply`,
   `Revert`, `Targets`, and `ToPayload`, an `OperationLog` with transactions and `ApplyRemote(operation, revert,
   author)`, plus `DocumentSnapshot`, `DocumentFingerprint`, and `OperationSerializer`. Undo, collaboration,
   review, and AI edits are therefore one mechanism, not four.
3. **Generated output is mechanically validatable.** A tree either satisfies the closed schema or it does not, and
   the property registry of the conformance suite says which properties exist at all. An AI cannot produce a
   LilyFrame document that "looks fine but renders wrong", because a document that would render wrong does not type
   check. This is the difference between a model writing CSS and a model editing a typed tree.

The ambition in one line: **a builder whose visual output is reviewable source, whose canvas is the renderer, and
whose AI is an attributable co-author.**

---

## 2. What Already Exists

The builder is mostly assembly, not invention. From this repository:

| Need | Existing | Where |
|---|---|---|
| Docking shell, panels, layouts | `DockDragController`, `StudioLayoutController`, `StudioPanel`, `PanelWheel` | `Studio/FrogStudio/Shell/` |
| Tree panel pattern | `HierarchyPanel` | `Studio/FrogStudio/Panels/` |
| Property panel pattern | `InspectorPanel`, `ComponentMetadata` | `Panels/`, `Kernel/Inspection/` |
| Asset browser, drag and drop | `AssetBrowserPanel`, `AssetDropArea`, `AssetTile` | `Studio/FrogStudio/Panels/` |
| Code editor with LSP | `CodeEditorView`, `PieceTable`, `Kernel/Code/Lsp` | `Panels/`, `Kernel/Code/` |
| Undo, redo, transactions | `OperationLog`, `CompositeOperation` | `Kernel/Operations/` |
| Multi-user editing | `FrogCollabServer`, `PresenceClient`, `DocumentClient`, `RemoteCursor` | `Tools/`, `Studio/FrogStudio.Collab/` |
| Runs in the browser | the FrogStudio shell compiled to `browser-wasm`, WebGL2 | `Web/FrogStudioWeb/` |
| Screenshot capture | `RenderGolden`, `shot.sh` | `Tools/`, repository root |
| Theme, tokens, materials | `StudioTheme`, `StudioPalette`, `MaterialStyle` | `Shell/`, `FrogUI/Styling/` |

What has to be built is the document-specific part: a canvas panel, a LilyFrame tree panel, a property panel driven
by the LilyFrame property registry, a token panel, the operation set for document edits, the source round-trip of
section 4, and the AI layer of section 5.

Because the shell already runs in `browser-wasm`, the browser version of the builder is the same code, not a
second implementation. That is what makes "a Wix, in the browser" a port rather than a product rewrite.

---

## 3. Panels

| Panel | Role |
|---|---|
| **Canvas** | the document, rendered by `LilyFrame.Native`, with selection, hover, drag, resize handles, and snapping; renders several declared breakpoints side by side (`docs/spec.md` section 4.7) |
| **Tree** | the node tree, with drag reparenting, keys shown, and dynamic nodes marked (section 4.3) |
| **Properties** | the selected node's style and props, generated from the property registry, so an unsupported property cannot be set |
| **Tokens** | the theme: colours, spacing, fonts, breakpoints — editing a token updates every usage live |
| **Assets** | the existing panel; images and fonts |
| **Code** | the existing editor on the page source, two-way with the canvas (section 4) |
| **Agent** | the AI conversation, its plan, and its pending proposals (section 5) |
| **Diagnostics** | the existing panel; compile diagnostics and accessibility failures |
| **Preview** | the real emitted page in a browser view, served by `lilyframe serve` |

The Canvas has three modes: **Design** (edit), **Preview** (interactive, handlers live, native backend), and
**Browser** (the emitted page in a real browser, which is the only mode that proves the output).

---

## 4. The Source Question

This is the decision that determines whether the product is a toy, and it has to be made explicitly.

### 4.1 The Three Options

| Option | Model | Failure |
|---|---|---|
| (a) visual tool owns the document; code is generated output | Wix, most builders | hand edits are lost; nothing is reviewable or diffable |
| (b) source is the truth; the visual tool edits it as an AST | some design-to-code tools | breaks as soon as source is not a literal tree |
| (c) data file for structure, code for behaviour | some app builders | two sources of truth, one of them invisible |

### 4.2 The Decision: Source Is the Truth, over a Restricted Declarative Form

A LilyFrame page file is ordinary Froglet source. A **page expression** is the restricted form the visual editor can
round-trip losslessly:

- node constructor calls from the closed kind set;
- map and list literals whose values are literals, token references, or other page expressions;
- references to handlers and components **by name**;
- nothing else.

The visual editor reads a page expression into a tree, edits the tree, and writes the page expression back,
preserving formatting outside the edited span and comment placement. The source after a visual edit is the source
a person would have written, which is what makes it reviewable and mergeable.

### 4.3 Dynamic Nodes

Anything outside the page expression — a loop building children, a computed style, a conditional subtree, a call
into application logic — is a **dynamic node**. The tree shows it, marked. The canvas renders it by evaluating it
(the VM is right there). The editor may select it, move it, reparent it, and style the node that contains it, but
it may not edit its internals visually; the Code panel opens at the expression instead.

This is the whole answer to option (b)'s failure. The user is never trapped: they can always drop to code, and
code never becomes unreachable to the visual tool. It is also honest in a way a builder that silently regenerates
is not — the tree shows exactly which parts the visual editor owns.

### 4.4 Consequence

Visual edits produce diffs. A page lives in git, is reviewed in a pull request, merges, and conflicts in the
normal way. Nothing about the builder requires a proprietary project format, and `DocumentFingerprint` already
gives the LilyFrame Studio a way to verify that two collaborators hold the same document.

---

## 5. The AI Layer

### 5.1 The Principle

> The agent is an author in the operation log, not a code generator.

`OperationLog.ApplyRemote(operation, revert, author)` already exists for remote collaborators. An AI author uses
the same entry point. Therefore, with no new mechanism: every AI change is a diff, is attributed, is undoable with
the existing per-user undo, is replicated to collaborators, and appears in the same history as human edits.

The product that "describes a site and gets a site" is a demonstration, not a tool: its output cannot be steered,
cannot be reviewed hunk by hunk, and overwrites work. LilyFrame Studio's agent is specified to be the opposite on
all three counts.

### 5.2 The Edit Protocol

The agent does not emit source and does not emit HTML. It emits **operations** from a closed set:

```text
insertNode(parent, index, kind, props, style)
removeNode(target)
moveNode(target, newParent, index)
setProps(target, {...})
setStyle(target, {...})
wrapNodes(targets, kind, style)          grouping, e.g. into a Row
extractComponent(targets, name)          promotes a subtree to a reusable function
setText(target, text)
setToken(name, value)                    a theme edit, applying everywhere at once
bindHandler(target, event, handlerName)  references code; never writes logic
```

Every operation is validated before it reaches the log: the kind must exist, the properties must be in the
registry, the values must type check, required props (`Image.alt`, `Button.label`) must be present, keys must be
unique. An invalid batch is **rejected whole** and returned to the model with the diagnostic. A half-applied
generation is not a possible state.

`bindHandler` is the boundary: the agent wires behaviour to code that exists, and writing application logic is the
Code panel's job with the ordinary assistant. The agent does not author program logic in 0.1, because a wrong
style is visible and a wrong behaviour is not.

### 5.3 Proposals, Not Applications

An agent batch arrives as a **proposal**, not an edit:

- the canvas renders the result as a ghost overlay, with changed nodes outlined;
- the Agent panel lists the batch as readable hunks ("3 nodes added to `hero`", "`spacing.lg` 24 → 32");
- the user accepts the batch, accepts individual hunks, or rejects it;
- acceptance commits one `CompositeOperation` with the agent as author, so one undo reverts the whole batch.

A proposal is computed against a `DocumentSnapshot`. If the document changed underneath (a collaborator, the
user), the proposal is rebased or, when that fails, invalidated and shown as stale. Silent application over a
changed document is not permitted.

### 5.4 The Three Scopes

| Scope | Example | Response |
|---|---|---|
| **Selection** | "make this card breathe more" | a small batch, usually style only, applied in under a second |
| **Page** | "a pricing page with three tiers, our tokens" | a larger batch built from the token set and existing components |
| **Task** | "make the whole site work on mobile" | a plan the user approves, then a sequence of proposals, one per page |

Only the Task scope shows a plan first. The Selection scope must feel immediate, which constrains the model
choice, not the architecture.

### 5.5 What the Model Is Given

- the serialized document tree, which is small because the model is closed;
- the token set, so that generated styles use tokens rather than literal colours — a generated literal where a
  token exists is a diagnostic in the proposal, shown to the user;
- the property registry, which is the exhaustive list of what it may use;
- the component inventory (named page expressions in the project);
- a screenshot of the canvas when the instruction is visual ("this looks cramped"), which FrogStudio can already
  produce;
- the accessibility rules it must not violate.

It is not given the whole repository, the user's other projects, or anything the project manifest has not
authorized.

### 5.6 Providers and Data

An AI provider is an interface with one implementation per backend: a remote API, or a local model. The project
manifest authorizes it through the existing feature mechanism, consistent with `docs/spec.md` section 11:

```text
feature lilyframe.ai runtime
```

Three rules, specified rather than left to implementation:

1. **Nothing leaves the machine unless the manifest says it may**, and the Agent panel states which provider is
   active and what was sent.
2. **No credential is stored in the project.** In the browser build, requests go through a server-side proxy,
   because a key in a WebAssembly bundle is a published key.
3. **A local provider must be a first-class path**, not a fallback, so that a project that forbids outbound data
   can still use the agent.

### 5.7 Deliberately Not in 0.1

Automatic agent action without a proposal; agents editing application logic; generating images; writing copy
without the text being marked as generated; any flow in which the user cannot see the diff before it lands.

---

## 6. Collaboration

Multi-user editing is close to free. `FrogStudio.Collab` already carries the socket protocol, document messages,
presence, named remote cursors, reconnection policy, and session invitations; `OperationLog` already has
`ApplyRemote` and `IOperationSink` for replication, per-author undo, `RefuseEdits(reason)` for the offline case,
and `DocumentFingerprint` to verify that two clients agree.

What LilyFrame Studio adds is document-specific: selection presence on the canvas (who has which node selected), and
the agent as a visible participant so that a collaborator sees the AI's proposals as they see each other's.

---

## 7. Publishing

`lilyframe build --target web` emits `dist/` — static files, no server runtime (`docs/spec.md` section 7). The
LilyFrame Studio adds a Publish action that runs the build, shows the per-route report (HTML size, class count, inline-style
count, JavaScript size), runs the accessibility checks, and writes the output directory. Deployment is the user's
hosting of choice; the LilyFrame Studio does not host and does not lock the output to an account.

That is also the strongest practical answer to "better than Wix": the output is a directory of static files that
belongs to the user, and the source is theirs in git.

---

## 8. MVP Acceptance Criteria

LilyFrame Studio 0.1 is functional when it can:

1. open a `.flet` page, show its tree, and render it on the canvas with the native backend;
2. select a node on the canvas and in the tree, with the two kept in sync;
3. edit every Tier 1 property through the Properties panel, generated from the registry, with live canvas update;
4. insert, move, reparent, and delete nodes by drag, in canvas and tree, with snapping to the layout;
5. write every such edit back into the source as a page expression, preserving surrounding formatting;
6. show dynamic nodes as dynamic, render them, and open the Code panel at their expression;
7. reload a source edit made in the Code panel into the canvas without losing selection;
8. undo and redo every document edit through the existing `OperationLog`;
9. edit a token and see every usage update across the canvas;
10. show the three declared breakpoints side by side and edit per breakpoint;
11. preview the page in Design, Preview, and Browser modes, the last served by `lilyframe serve`;
12. accept an agent proposal at Selection and Page scope, rendered as a ghost overlay with per-hunk accept and
    reject, committed as one undoable `CompositeOperation` attributed to the agent;
13. reject an invalid agent batch whole, with the diagnostic returned to the model and nothing applied;
14. invalidate a stale proposal when the document changed underneath it;
15. edit the same page from two Studios at once, with selection presence and per-author undo;
16. publish `dist/` with the per-route report and the accessibility checks passing;
17. run all of the above in the browser build, with the agent reaching its provider through a proxy.

---

## 9. Out of Scope for 0.1

- a template gallery and a component marketplace;
- hosting, domains, analytics, forms-as-a-service, e-commerce;
- CMS and structured content modelling, which is the natural 0.2;
- grid-based freeform positioning, which waits on Tier 2 `position` and grid;
- animation timeline editing, which waits on Tier 2 `@keyframes`;
- agent authoring of application logic (section 5.7);
- mobile targets, per `docs/spec.md` section 6.4.

---

## 10. Open Questions

1. **Breakpoint editing semantics.** When a user drags a margin in the `wide` view, does it set the `wide` value
   or the base value? Both are defensible and the choice must be one rule, visible in the UI.
2. **Component instances.** `extractComponent` creates a function. Is an instance's override set part of the
   model, or does an override force the instance to become a dynamic node?
3. **Agent latency at Selection scope.** A proposal overlay that takes four seconds is worse than no agent. Does
   the Selection scope need a small local model, or a restricted operation set that a fast model can produce
   reliably?
4. **Text authoring.** Does the canvas get direct text editing in place, with the source round-trip, or does text
   stay a Properties-panel field in 0.1?
5. **Stale proposal rebasing.** How far can a proposal be rebased before it must be recomputed, and is the model
   asked to rebase or is it mechanical?
6. **The browser build's code editor.** The Code panel depends on the LSP in `Tools/FrogletLanguageServer`; what
   is the in-browser story — a worker, a server, or a reduced editor?
