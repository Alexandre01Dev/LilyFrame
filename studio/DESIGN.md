---
version: alpha
name: LilyFrame Studio
description: Browser workspace for editing and inspecting LilyFrame projects.
colors:
  primary: "#c3e46a"
  on-primary: "#152010"
  surface: "#101310"
  surface-raised: "#1b1f1a"
  on-surface: "#eef1e8"
  on-surface-muted: "#9aa194"
  outline: "rgb(255 255 255 / .16)"
  error: "#f3a08c"
  warning: "#ecc373"
  success: "#9fd99a"
  light-primary: "#2b5d44"
  light-on-primary: "#ffffff"
  light-surface: "#eef1ea"
  light-surface-raised: "#fbfcf9"
  light-on-surface: "#17201a"
  light-on-surface-muted: "#5a665d"
  light-outline: "rgb(23 45 30 / .2)"
  light-error: "#ad3f2b"
  light-warning: "#8d5f10"
  light-success: "#2f7046"
  shop-frame: "#0b0d0a"
  shop-ink: "#15231b"
  shop-text: "#1d2b24"
  shop-selection: "#2b5d44"
  shop-action: "#2c6248"
  shop-ok: "#2f6f45"
  shop-muted: "#56635c"
  shop-warning: "#8a5d12"
  shop-maximize: "#8fc47e"
  shop-error: "#a8412f"
  shop-outline: "#d6ddd9"
  shop-divider: "#dde5df"
  shop-border: "#dfe5e1"
  shop-paid: "#e1f0e6"
  shop-close: "#e3887a"
  shop-minimize: "#e8c36b"
  shop-selected: "#e8f1ec"
  shop-chrome: "#eef2ef"
  shop-header: "#f3f6f4"
  shop-pending: "#f6ecd9"
  shop-mobile: "#f7f9f6"
  shop-detail: "#fafcfb"
  shop-return: "#fbece8"
  shop-paper: "#ffffff"
  guide-warning: "#f59e0b"
  guide-label: "#fbbf24"
  guide-distance: "#ff4fa3"
  guide-fill: "rgba(255, 79, 163, 0.08)"
  guide-border: "rgba(245, 158, 11, 0.6)"
  guide-soft: "rgba(245, 158, 11, 0.14)"
  guide-hover: "rgba(245, 158, 11, 0.24)"
  canvas-scrim: "rgba(8, 10, 8, 0.55)"
typography:
  headline-lg: {fontFamily: "Instrument Serif", fontSize: 28px, fontWeight: 400, lineHeight: 1.2}
  body-md: {fontFamily: Inter, fontSize: 14px, fontWeight: 400, lineHeight: 1.5}
  body-sm: {fontFamily: Inter, fontSize: 13px, fontWeight: 400, lineHeight: 1.5}
  label-md: {fontFamily: Inter, fontSize: 12px, fontWeight: 600, lineHeight: 1.5}
  action: {fontFamily: Inter, fontSize: 13.5px, fontWeight: 600, lineHeight: 1.5}
  section: {fontFamily: Inter, fontSize: 14px, fontWeight: 600, lineHeight: 1.5}
  source: {fontFamily: "JetBrains Mono", fontSize: 13px, fontWeight: 400, lineHeight: 1.7}
rounded: {none: 0px, sm: 6px, md: 8px, lg: 12px, dialog: 24px, full: 50%}
spacing: {line: 1px, focus: 2px, xs: 4px, sm: 8px, control: 10px, md: 12px, inset: 14px, lg: 16px, xl: 24px}
motion:
  state-change: {duration: 150ms, delay: 0ms, timingFunction: ease-out}
  surface-enter: {duration: 200ms, delay: 0ms, timingFunction: ease-out}
components:
  button-primary: {backgroundColor: "{colors.primary}", textColor: "{colors.on-primary}", typography: "{typography.action}", rounded: "{rounded.md}", height: 38px}
  input: {backgroundColor: "{colors.surface-raised}", textColor: "{colors.on-surface}", rounded: "{rounded.md}", height: 36px}
  rail: {width: 84px, itemHeight: 56px, gap: 4px}
  header: {height: 60px, searchWidth: 250px}
  navigation: {width: 256px}
  inspector: {width: 340px}
  editor: {minHeight: 180px}
---

# LilyFrame Studio

## Overview

In Operate mode a designer or developer follows a change from a specification to its wiring, canvas and code.
Keep the workspace docked, legible and quiet. Documents, diagrams and diagnostic locations get priority over
window decoration. A browser tab can contain a demonstration and the user's own temporary text at the same time.
Distinguish them in the interface. Preserve the existing identity and both interface languages.

### References

1. [Penpot workspace](https://help.penpot.app/user-guide/first-steps/the-interface/) (2026).
   Keep the object hierarchy on the left and selected properties on the right. Leave rulers to the canvas.
2. [VS Code workbench](https://code.visualstudio.com/docs/configure/custom-layout) (2026).
   Borrow its title-bar controls for hiding sidebars. Leave arbitrary view dragging out of this fixed shell.
3. [IntelliJ IDEA Problems](https://www.jetbrains.com/help/idea/problems-tool-window.html) (2026).
   Pair a problem with its source location and keyboard action. Skip the IDE tool window hierarchy.

Penpot guides the wide workspace. VS Code takes precedence in a narrow window because the document must
remain editable. No new brand decisions are required. The installed fonts and palette come from Studio.

## Colors

The runtime names in ecrans.fletx are acc, on-acc, page, solid, text, muted, bd2, err, warn and ok in token
order. MOSS reads these properties on the root with var(). The same names switch from Nuit to Neutre.
Use the accent for focus, current selection and the one primary action. Give status a word as well as color.
Target 4.5:1 for normal text and 3:1 for large text and meaningful control boundaries. The outline token
divides surfaces, it cannot identify focus. Use a two-pixel accent ring for that. hyla supplies rule results.
Studio owns presentation through lily.app, studio.moss and the embedded module styles.

The shop tokens reproduce the editable boutique-demo document on light paper even when Studio is dark.
Keep these values independent of the Studio palette. Guide colors indicate distances, bounds and
selection over the document. Use dark ink on the pink measurement label. Window elevation retains its
neutral shadow. The generated lily.app sheet uses Studio's solid surface in both themes.

## Typography

The three fonts ship under src/polices. Use Instrument Serif for a document heading only, Inter for UI
text and JetBrains Mono for editable Markdown, identifiers and locations. Use sentence case and normal tracking.

## Layout

For component creation, group children by their destination like the
[Webflow Navigator](https://help.webflow.com/hc/en-us/articles/33961320786451-Navigator).
Provide a choice of data source for bound components as in [Budibase](https://docs.budibase.com/docs/blocks)
and keyboard alternatives to dragging as in [WordPress](https://wordpress.org/documentation/article/moving-blocks/).
Keep the selected item visible after a move. Empty regions must accept a drop without
leaving blank space in the published application.

Keep section movement on a dedicated handle. Use the [WordPress block editor](https://wordpress.org/documentation/article/moving-blocks/)
as a reference for visible up and down alternatives and [Penpot's layer shortcuts](https://help.penpot.app/user-guide/first-steps/shortcuts/)
for Ctrl+Up and Ctrl+Down. Keep controls in the property inspector and reveal the handle
in context like the [Grafana panel editor](https://grafana.com/docs/grafana/latest/visualizations/dashboards/build-dashboards/create-dashboard/).
Announce the resulting position, keep focus on the moved section and support cancellation.

The local project workspace uses Design and Code on the same rail. Design fits the real
compiled page between a layer tree and the inspector. Use [Penpot's layer tree](https://help.penpot.app/user-guide/first-steps/the-interface/)
for selection, [Webflow's viewport controls](https://help.webflow.com/hc/en-us/articles/33961334731411-Overflow-hidden)
for distinguishing zoom from page size and [Zed's project panel](https://zed.dev/docs/project-panel)
for source navigation. Opening Code from a field selects its Flet declaration. Give Ribbit
the entire work area. Keep drafts in memory when switching modes. Saving builds the candidate
and refreshes the preview. Conflicts preserve the current draft and expose a reload action.

Align document content and inspector labels left. From 1360px the rail, file column, flexible workspace
and inspector can coexist. Below that, release the navigation column first. Below 1080px start with both
panels folded. Keep independent access to either panel, one at a time in the narrower layout. Collapse
search to an icon before sacrificing document space. Let the rail scroll in short windows.

## Elevation & Depth

Keep the page flat, docked panes opaque and the workspace unobstructed. Reserve elevation for floating
menus and modal sheets. The design board may retain its own grid to help position content.

## Shapes

Use small corners for rows, medium corners for controls, large corners for docks and the dialog radius
for lily.app sheets. Keep the existing logo silhouette. A badge should communicate actual state.

## Motion & Micro-interaction

Reply to actions with short state changes. Honor reduced motion. Show checks as text. Never animate a
waiting state indefinitely when no service is connected. Keep the button gallery's required motion samples
isolated from the editor. Impeccable flags bounce and bounceAgain on btnTile. Those two samples
are required by boutons_test.flet as the reference interaction for Settings → Buttons and switch off
with reduced motion. Do not copy their easing into the workspace.

## Voice & Content Strategy

Keep control names and corrective guidance in locales/fr.json and locales/en.json. Preserve source identifiers
and engine diagnostics verbatim. Name the scope of a check, errors and how to recover from them. Say when
a change exists only in this tab. The draft is separate from project storage.

## Components

Use studio.moss controls for rest, hover, pressed, disabled and keyboard focus. A page-local hyla check is
synchronous. Invalidate stale diagnostics on edit. Distinguish an empty or malformed document, no findings,
a failed gate, advisory findings and an unavailable backend. Show a loading state only during a pending
request. Separate the local spec results from Tadpole's code report, which requires pond.

## Test proposals

Keep the failure and its source visible until the user opens a proposal. Offer the individual actions
beside the result and a grouped action in the failure summary. An opaque, keyboard-accessible dialog
previews exactly what will be sent. Allow edits and dismissal before contacting the module. Preserve
the active language and light or dark theme on first entry. The expanded dialog reserves space for
Kassina's own review controls. Keep the close button outside the frame. An unavailable model links to
Kassina settings. With no module, explain how to connect without suggesting a change was made.

## Canvas languages

Keep the language switch in the format bar, as in the
[Webflow Designer](https://help.webflow.com/hc/en-us/articles/33961240676371-Localize-content-and-styles).
The language belongs to the canvas. Studio keeps its own language. Follow the
[Framer localization table](https://www.framer.com/academy/lessons/localization) for reviewing incomplete
translations and [Lokalise in Figma](https://docs.lokalise.com/en/articles/3732824-figma) for editing a
specific key in context. Count distinct keys once across frames. Mark each fallback with a dashed underline
and name the missing language for assistive technology. Keep the source visible while editing a draft.
Save only after confirmation and keep drafts available on failure. Show when translation has no host.

## Environments

Put Modes next to the server's connector catalogue. Scope edits to the selected environment as in
[GitLab variables](https://docs.gitlab.com/ci/variables/). Keep a percentage and its stable audience together
as in [LaunchDarkly rollouts](https://launchdarkly.com/docs/home/releases/percentage-rollouts).
Use [Railway variables](https://docs.railway.com/variables) as the reference for showing a service binding
by name. Display the vault reference and its state only. Entry of the secret belongs to the local vault tool.
Indicate whether saving updates a local preview. Choosing Production must never imply a deployment.

## Do's and Don'ts

Do:
- Do give `primary` to the single most important action of each screen.
- Do design every state of every control: rest, hover, visible focus, active, disabled, plus
  loading, empty and error for views.
- Do use real names, real copy and specific numbers in every mock and default.
- Do vary layout, card sizes and section spacing by the weight of the content.
- Do take every value from the tokens above.

Don't (anti-AI-slop ban list, after https://github.com/Laith0003/ux-skill/wiki/Anti-AI-slop-ban-list):
- Don't use the default purple/indigo gradient (`#667eea -> #764ba2` and its cousins), nor
  gradient backgrounds or gradient text as a default treatment.
- Don't put glow (`0 0 40px+` colored shadows, neon text-shadow) on cards, buttons or text;
  at most one accent element per screen.
- Don't use heavy drop shadows on cards that do not float, or glassmorphism on every panel.
- Don't use the same border-radius on everything (the 12px-everywhere look).
- Don't use Inter (or one sans) for both headings and body; don't put the display face under 24px.
- Don't Title Case running copy; no all-caps paragraphs; no letter-spacing on body text.
- Don't line up three identical cards in a row, or a grid of identical cards.
- Don't build the centered hero where logo, headline, subhead and two equal buttons stack in
  the middle; one CTA dominates, the other is secondary.
- Don't center everything; body text is left-aligned.
- Don't use round or fake numbers ("10,000+ users", "100% satisfaction"), Jane/John Doe,
  Acme/TechCorp, or lorem ipsum.
- Don't write filler verbs ("empower", "leverage", "unlock", "transform", "reimagine") or
  mission-statement and welcome throat-clearing.
- Don't use emoji as decoration or as icons; one icon set, one style, one stroke weight.
- Don't use linear or bouncy easing, 600ms animations on routine actions, fade-up-on-scroll on
  every element, or anything that loops without a state to show.
- Don't animate width, height or layout; animate transform and opacity.
- Don't ship a control without hover and visible focus states, or hover-only interactions.
- Don't wrap everything in a card, or put a divider between every element.
- Don't ship default library styling for charts, toasts, modals or spinners.
- Don't imply that a local check has scanned the project or saved its sources.

## Paired project workspace

When a trusted project is connected, let Kassina own the Spec area. Keep one Studio rail
and a horizontal row of Kassina tools. Preserve selection when changing modes. The preview
project must never replace a connected project in this area. Show loading, failure and retry
in the same slot. Without a local connection, identify the scope of the text checker.

At 1194 × 614 keep all mode switches reachable. Give Code its file list and editor width.
Keep Tests actions beside their result and give the server connector a visible state.
The compact inspector must have a keyboard-accessible toggle.

## Pages in local projects

Expose authored pages above the property groups in Layers. Search includes page names.
Keep page actions beside the name, above long lists of children. Selecting a page returns
the canvas to the heading. Keep a section selector for moving content with a keyboard.
When deletion would break a link, reveal that link and explain what must change.

References for this workflow include [Webflow Pages](https://help.webflow.com/hc/en-us/articles/33961360067987-Pages-panel-overview)
for independent duplication, [Budibase Navigation](https://docs.budibase.com/docs/navigation)
for links between screens and [FlutterFlow](https://docs.flutterflow.io/flutterflow-ui/toolbar)
for switching pages while editing.

## Nested layouts

Show disclosure controls with the number of direct children beside the group name.
Keep the immediate parent first in the section picker on narrow screens. Expand the
path when revealing a nested element from the canvas or Ribbit. Give keyboard users
a section selector and explicit grouping, ungrouping and movement controls.
Distinguish insertion inside a group from insertion before it.

Interaction references include the [Webflow Navigator](https://help.webflow.com/hc/en-us/articles/33961320786451-Navigator),
[WordPress Group block](https://wordpress.org/documentation/article/group-block/)
and [Penpot flexible layouts](https://help.penpot.app/user-guide/designing/flexible-layouts/).

## Export from a connected workspace

Keep Preview and Export adjacent. Describe the saved source requirement before
building. Separate the project module from the optional catalog. After success
show a direct preview link, the directory, size and an expandable checksum.
The dialog must support keyboard dismissal during compilation. Preserve the
last result when reopened. Collapse the toolbar label at narrow widths.
