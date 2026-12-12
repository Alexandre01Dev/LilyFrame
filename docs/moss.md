# MOSS — Modular Object Style Sheet

MOSS uses the **`.moss`** extension and has two deliberately separate modes. Typed MOSS is LilyFrame's historical
named-value style language. Standard CSS web mode preserves ordinary CSS as an external browser stylesheet. The host
must choose the mode explicitly; LilyFrame never guesses from the source text or mixes the syntaxes. A valid CSS custom
function named `style()` or `tokens()` is still CSS when the host selects standard CSS mode.

A page or component pairs Froglet structure and logic in `app.flet` with a selected style source. The L1 implementation
here is deliberately independent of Froglet and has no FrogEngine project reference.

## Typed MOSS design rules

- In typed mode, a `style` is a named value, not a selector. There is no cascade, specificity, or arbitrary CSS.
- `extends` is flattened during resolution. Declarations in the child override the parent's declarations for the same
  condition; duplicate declarations within one block are errors.
- States and breakpoints are explicit values attached to a style. MOSS never inspects runtime state or executes logic.
- The property registry is the single source for accepted properties, value kinds, inheritance, support tier, CSS
  mapping, native support, and conformance metadata.
- A property is inherited exactly when its CSS property inherits in browsers: `fontFamily`, `fontSize`,
  `fontWeight`, `lineHeight`, `letterSpacing`, `textAlign`, `color` and `cursor` (`PropertyRegistry.InheritedNames`).
  `ellipsis` is not inherited as a whole, but its `white-space` part is, as in CSS. Children inherit computed values
  (an `em` letter spacing as its length, a unitless line height as a factor).

## Syntax

```moss
// Optional; omitted files use compact 0px, medium 768px and wide 1200px.
breakpoints {
    compact: 0px
    medium: 768px
    wide: 1200px
}

tokens {
    color.text: #EDEDF2
    space.md: 16px
    ease: 140ms ease-out
}

style page {
    padding: space.md
    color: color.text
    font-family: Inter
    :hover { color: #FFFFFF }
    @medium {
        padding: 24px
        :focus { outline: 2px #4CC2FF }
    }
}

style card extends page {
    background: #16161B
    radius: 10px
}

@keyframes fade {
    from { opacity: 0 }
    to { opacity: 1 }
}
```

Top-level forms are `tokens {}` (and `tokens @dark {}`), `breakpoints {}`, `page {}`, `style name [extends parent] {}` and
`@keyframes name { from|to|percentage { ... } }`. Declarations are `property: value`, one per line or separated by
semicolons. `:hover`, `:focus`, `:active`, and `:disabled` may be nested directly in a style or breakpoint. Breakpoint
blocks may contain states; states may not contain breakpoints. A style may also declare typed variants and `when`
blocks ([Variants](#variants)). Comments use `//` or `/* ... */`.

### Platforms

A style can single out platforms as it singles out widths, with a block of its own. One stylesheet then serves every
platform, and an element shown on some only takes `display: none` elsewhere: no markup or style is written twice.

| Blocks | What they select | In CSS, on the root element |
|---|---|---|
| `@windows` `@macos` `@linux` `@android` `@ios` | the system | `[data-platform=windows] .c` … |
| `@mobile` `@tablet` `@desktop` | the form factor | `[data-form-factor=mobile] .c` … |
| `@web` | a browser | `[data-platform=web] .c` |
| `@native` | everything that is not a browser | `:where(:root):not([data-platform=web]) .c` |
| `@windows10` `@windows11` | a generation of Windows, natively | `[data-platform-version=windows11] .c` (see below) |

```moss
style toolbar {
    height: 40px
    @macos { height: 52px }
    @android { height: 56px }
    @mobile {
        height: 48px
        :hover { background: #F3F3F3 }
    }
}

// Shown on the web only.
style install { @native { display: none } }
```

A platform block holds declarations and states; it goes directly inside a style, a variant, an option or a `when`.
The platform names are reserved: no breakpoint may take one (LF1113). That includes the five names added with the
form factors and the mobile systems (`android`, `ios`, `mobile`, `tablet`, `desktop`): a sheet that had a breakpoint
called `mobile` or `desktop` must rename it.

**On the web the hosts name the platform, not the page.** Every host sets two attributes on the root element:
`data-platform` (`windows`, `macos`, `linux`, `android`, `ios`; `web` in a browser) and `data-form-factor` (`mobile`,
`tablet`, `desktop`); see [mobile.md](mobile.md) and [froglet-page-logic.md](froglet-page-logic.md). The emitted
rules select on those two attributes, and the page needs no script: the former `data-lily-platform` /
`data-lily-target` attributes and their inline `navigator.platform` script (`MossPlatforms.WebScript`) are gone, and
`StaticHtmlEmitter.EmitPage` writes no `<script>` for platform blocks. Consequences worth knowing:

- In a browser `data-platform` is `web`, whatever the system under it: `@windows` selects FrogLight on Windows, not
  a browser on Windows. Use `@web` for browsers and `@mobile` / `@tablet` / `@desktop` for their form factor.
- `@native` is "the root is not the web", so a root no host has marked counts as native. Its `:root` is wrapped in
  `:where()` so that the rule weighs exactly what every other platform rule weighs (a class and an attribute).
- `@windows10` and `@windows11` keep working natively, where the host names the generation. No host sets an
  attribute for it on the web, so their CSS rule is written under `[data-platform-version=windows11]`, an attribute
  reserved for that purpose which nothing sets today: the rule is inert in CSS until a host does. It is never
  widened to every Windows. The compiler says so with the informational diagnostic `LF1134`.

Natively the host names its platform in `NativeViewport.Platform`, as the names that apply, separated by spaces:
the system, the generation of Windows, the form factor and the target (`"windows windows11 desktop native"`,
`"android mobile native"`, `"web desktop"`). A block applies when its name is among them.

Precedence is the web's on both targets: a platform's base comes after the breakpoints and before the states it
ties with (a `:hover` wins over `@macos`), and a platform's states win over both. When two platform blocks apply
together and set the same property (`@android` and `@mobile`), the later name in this order wins: `windows`, `macos`,
`linux`, `android`, `ios`, `windows10`, `windows11`, `mobile`, `tablet`, `desktop`, `web`, `native`
(`MossPlatforms.Names`, which ends with the two themes, `reduced-motion` and `print`): a form factor over a
system, a target over both.

### Themes

`@dark { … }` and `@light { … }` are blocks of the same kind as platform blocks: declarations and states, directly
inside a style, a variant, an option or a `when`, in the layer of the part they belong to. The two names are
reserved like the platforms' (LF1113 for a breakpoint called `dark`).

```moss
style card {
    color: #111111
    background: #ffffff
    @dark {
        color: #eeeeee
        background: #000000
        :hover { color: #ffffff }
    }
}
```

`@dark` applies when the root element says `data-theme="dark"`, and also when the root has **no** `data-theme`
attribute and the system prefers dark; `@light` is the mirror. Each declaration is therefore emitted twice, under
the same class:

```css
:where(:root)[data-theme=dark] .lf-…{color:#eeeeee;}
@media (prefers-color-scheme:dark){:where(:root):not([data-theme]) .lf-…{color:#eeeeee;}}
```

A `data-theme` with another value selects neither. The `:root` is inside `:where()` so that a theme rule weighs
what a platform rule weighs (a class and an attribute), which gives themes the platforms' precedence: a theme's
declarations win over the same part's plain declarations and over its breakpoints; a plain state (`:hover`) wins
over a theme's base, and the theme's own states win over both, so a colour that must change under the pointer in
the dark theme is restated in `@dark { :hover { … } }`. Between a theme block and a platform block that set the same
property the **theme wins**: `light` and `dark` come after every platform in `MossPlatforms.Names`. This is a fixed
order, not the order of the blocks in the style: atoms are shared between styles, and one sheet cannot follow two
styles that write the two blocks in opposite orders.

Natively a block applies when the host names it: `@native` too (an unmarked root counts as native only in CSS). There is no system colour scheme to read: the theme is **light** unless the host puts `dark` among the
names of `NativeViewport.Platform` (`"macos dark native"`), and then `@dark` applies and `@light` does not
(`MossPlatforms.ActiveNames`).

Theme blocks change declarations, not tokens: a token still has one value. A sheet whose colours are all tokens
restates the themed properties in `@dark`.

Identifiers can contain dots for token names (`color.text`), inner hyphens, and camelCase property names. Both the
registry's camelCase name and its CSS-style kebab-case name are accepted for properties. Newlines and semicolons end
declarations. Parentheses, commas and arithmetic are parsed structurally, not passed through as arbitrary CSS.

## Variants

A style can declare typed inputs, its **variants**. The element that takes the style says which are on; the style
says what each one changes. There is still no selector and no cascade to reason about: the precedence is fixed by
the language (below), not by specificity or by the order of files.

```moss
style item {
    padding: 8px 12px
    :hover { background: #eee }

    variant selected {                       // a yes/no
        background: #dde
        :hover { background: #ccd }
    }

    variant size: small | medium | large {   // one choice among several
        small  { padding: 4px 8px }
        large  { padding: 12px 16px }
    }

    when selected and size.small {           // one precise combination
        font-weight: 600
    }
}
```

- **`variant name { … }`** is a yes/no variant. It is **off** unless the element turns it on.
- **`variant name: a | b | c { … }`** is a choice: exactly one option is active. The default is the **first**
  option, unless one option is marked: `variant size: small | default medium | large { … }`. The body holds one
  `option { … }` block per option that changes something; an option may have no block (it then adds nothing, like
  `medium` above). The list may continue on the next line after a `|`.
- **`when a and b.c { … }`** adds declarations for one precise combination. Terms are joined by `and`; a term is the
  name of a yes/no variant (it must be on) or `variant.option`. A `when` with one term is allowed: it says the same
  as the variant, with a combination's precedence.
- The body of a variant, of an option and of a `when` is a style's body without variants: declarations, states
  (`:hover` …), breakpoint blocks and platform blocks, with states inside those.
- Variants and `when` blocks go directly inside a style, in any order: a `when` may come before the variants it
  names.
- Names: a variant cannot be named like a style property (`padding`, `font-weight`, `fontWeight`) nor `variant`,
  `when`, `and`, `default`; an option cannot take one of those four words; neither contains a dot. Elsewhere those
  words stay ordinary names: `variant: …` is still a (wrong) declaration, not a variant.

### Precedence

For one element, from the weakest to the strongest:

1. the **base**: what the style says outside its variants, with its own conditions in their usual order;
2. each **active variant**, in declaration order: a variant declared later wins over an earlier one;
3. each **matching `when`**, in declaration order.

A level wins over the ones before it **whatever their conditions**: a variant's plain declaration wins over the
base's `:hover` or `@macos:hover` for the same property. That is why `selected` above restates its own `:hover`:
without it, the selected item would not change under the pointer. Inside one level the conditions keep their usual
order (base, breakpoint, platform, states, a breakpoint's states, a platform's states). The native resolver applies
the same order: `NativeStyleResolver.ActiveDeclarations(sheet, style, width, states, platform, variantValues)`.

### `extends`

A child style **inherits** its parent's variants and `when` blocks, before its own: in the child the parent's
variants are declared first (and so are weaker than the child's), and the parent's combinations come before the
child's. The child may add variants and may write a `when` on an inherited variant. It cannot declare a variant of
a name it inherits (`LF1126`) nor a `when` for a combination it inherits (`LF1133`): to change what an inherited
variant does, add a `when` with one more term or a variant of another name. As everywhere, the child's base wins
over the parent's base, and any variant, inherited or not, wins over the child's base.

### CSS: three cascade layers

A sheet in which **at least one style has a variant or a `when`**, or which has a `page` section, is emitted in cascade layers, declared once in
the first statement of the sheet:

```css
@layer lf-page,lf-elements,lf-base,lf-variants.v0,lf-variants.v1,lf-combos.c0;
:root{--lf-…}
@layer lf-base{…}
@layer lf-variants.v0{…}@layer lf-variants.v1{…}
@layer lf-combos.c0{…}
@keyframes …
```

- `lf-page` is for the page base and `lf-elements` for the sheet's own [page rules](#page-rules); both are below
  every class.
- `lf-base` holds every style's base, `lf-variants` what variants add, `lf-combos` what `when` blocks add. CSS ranks
  layers before specificity and before source order, which is what makes a variant win over the base and a
  combination over a variant whatever the order of rules, of sheets, or of `<link>` elements.
- Inside `lf-variants` there is one sub-layer per **position** of a variant in its style (`v0` for the first variant
  of any style, `v1` for the second …), and inside `lf-combos` one per position of a `when`. That is what makes
  "declared later wins" hold in every style at once while atoms stay shared: two styles can declare the same two
  declarations in opposite orders. The options of one choice share their variant's sub-layer; they are never active
  together.
- The statement names every layer the sheet uses, always in the same order, so several layered sheets agree
  whichever is loaded first; a sheet that uses fewer sub-layers names a prefix of the same list.
- The classes stay atomic and content-addressed. In a layered sheet an atom's address includes its layer, so the
  base of one sheet shares its class names with another's, and a variant's `padding: 4px 8px` is a different class
  from the base's.
- **A sheet with no variant at all is layered too** (since 2026-12-10), with the same statement and in the same
  layers: its styles in `lf-base`, its page rules in `lf-elements`. It used to be emitted without `@layer`, and its
  rules, outside every layer, then won over every layered sheet of the page whatever their specificity (the Studio's
  layout broke so). A sheet with variants is emitted byte for byte as before. Only an empty sheet emits nothing.
- **CSS outside every layer wins over all layered CSS**, whatever its specificity. This is the one thing to respect
  when a page mixes sources: everything in a layered sheet is in a layer (only the tokens' `:root` custom properties
  and the keyframes are outside, and they compete with nothing), and the page's own base rules must be in the layer
  MOSS reserves for them, `lf-page`, the lowest. `StaticHtmlEmitter.EmitPage` does it: with a layered sheet it writes
  `@layer lf-page{…PageBaseStylesheet…}`. A host that adds a reset or other global rules next to a layered MOSS sheet
  puts them in `@layer lf-page { … }` too. Do not put one style's classes from an unlayered sheet and another's from
  a layered sheet on the same element.
- `CssEmission.IsLayered` is true for every sheet but an empty one; `MossLayers` has the names.

### Classes

`CssEmission.Styles` gives, for each style, the classes of its base, of each yes/no variant, of each option and of
each `when` (`CssStyleClasses`). The `class` attribute of an element is their concatenation: the base's, then each
active variant's in declaration order, then each matching combination's;
`CssEmission.ClassesFor(styleName, variantValues)` does exactly that (a yes/no variant takes `"true"` or `"false"`, a
choice the name of an option, a variant left out its default; an unknown style, variant or value is an
`ArgumentException`). `ClassesFor(styleName)` and `ClassesByStyle` keep their meaning for existing callers: the
style with every variant at its default. `MossStyleComposer.Compose` (base-only composition) refuses a style with
variants (`LF1121`).

A class is named by its declaration (`lf-` and a hash of its layer, condition, property and value), so identical
declarations share it. A development build can ask for `MossClassNames.Stable` instead (`AtomicCssEmitter.Emit` and
`MossModuleDescriber.Describe` take it; frog's `--moss-classes stable` or `FROGLET_MOSS_CLASSES=stable`): a class is
then named by where its declaration is written (sheet, style, part, layer, condition, property), never by its value.
An edited value changes the style sheet alone, the page's code keeps its classes, and a page running under FrogLight's
`--watch` restyles instead of reloading (froglight.md, "Hot reload"). No class is shared between styles; the cascade
is the same. Since 2026-12-12.

## Conditions beyond the four states

Everything in this section exists so that a `.moss` file can say what a hand-written sheet says with selectors,
while a style stays a named value: there is still no selector to write and no specificity to reason about. A
condition is a block inside a style (or inside a variant, an option, a `when`, a page rule), and its precedence is
stated by the language.

### Structural conditions and the real focus

```moss
style segment {
    border: 0
    :not-first { border-left: 1px solid #e4e7ec }   // every one but the first: what `x + x` says of a row
    :last-child { :hover { opacity: 1 } }
    :focused { border-color: #3d63dd }               // CSS :focus
    :focus { outline: 2px #3d63dd }                  // CSS :focus-visible, as before
}
```

| Block | CSS |
|---|---|
| `:first-child` `:last-child` `:only-child` | the same pseudo-class |
| `:not-first` `:not-last` | `:not(:first-child)`, `:not(:last-child)` |
| `:empty` `:checked` `:focus-within` `:placeholder-shown` | the same pseudo-class |
| `:focused` | `:focus`: the element has the focus, however it got it. `:focus` stays `:focus-visible`. |

A structural block may hold declarations, states, attribute blocks and pseudo-elements; it goes outside states
(`:last-child { :hover { … } }`, not the reverse). The table is `MossSelectors.Structural`.

### Attribute conditions

`[name] { … }` and `[name=value] { … }` (a name, a number or a `"string"`) apply while the element has the
attribute: `[hidden] { display: none }`, `[readonly] { :focused { … } }`, `[aria-expanded=true] { … }`. They are for
what the document or a script sets on the element; what the page's own logic decides is better a variant.

### Pseudo-elements

```moss
style gutter {
    position: relative
    ::after { content: ""; position: absolute; left: 50%; width: 4px; opacity: 0 }
    :hover { ::after { opacity: 1 } }                 // the element's state, the pseudo-element's declarations
    variant dragging { ::after { opacity: 1 } }
}
style field { ::placeholder { color: #9aa2b2 } }
style list  { ::scrollbar { width: 10px } ::scrollbar-thumb { background: #c9ced8; :hover { background: #a3abba } } }
```

`::before`, `::after`, `::placeholder`, `::selection`, `::marker`, `::details-marker` (a `<summary>`'s triangle
in WebKit and Blink, emitted as `::-webkit-details-marker`; write it beside `::marker`, which the others use), and
the scrollbar's parts `::scrollbar`, `::scrollbar-thumb`, `::scrollbar-track`, `::scrollbar-corner`,
`::scrollbar-button` (emitted as `::-webkit-scrollbar…`). `content` is a property (a string). A state goes **outside** a pseudo-element; only the
scrollbar's parts take a state of their own, written inside. The atoms of a pseudo-element are classes of the
element like any other.

### Order inside one part

For the same property, inside one part of a style (its base, one variant, one `when`), later in this list wins:
the plain declarations; breakpoints; platform and theme blocks; states (`:hover`, `:focused`, `:focus`, `:active`,
`:disabled`); structural and attribute conditions; those with a state; a platform's or theme's states and
conditions. This is the order of the emitted rules, each of which weighs at least as much as the ones before.

### `when`: negative terms and ancestors

`when` takes three kinds of terms, joined by `and`:

```moss
style pill {
    variant live { }
    when not live { opacity: 0.6 }                              // the variant is off
    when not live and in app(slim) { display: none }            // … and an ancestor has style app, slim on
}
style shade {
    when in pane(focused) { opacity: 0.13 }                     // an ancestor's variant
    when in pane(size.narrow and not focused) { opacity: 0.2 }  // several terms, negation
    when in row:hover { opacity: 0.3 }                          // an ancestor's state
    when in menu[open] { opacity: 1 }                           // an ancestor's attribute
    when in pane(focused) and in row(sel) { opacity: 0.4 }      // two ancestors, outermost first
}
```

- **`not variant`**, **`not variant.option`**: the term holds while the toggle is off, or while the option is not
  the active one. A variant may be named several times only by negative terms (`not kind.a and not kind.b`).
- **`in style`**, **`in style(terms)`**, **`in style:state`**, **`in style[attribute]`**: the term holds while an
  **ancestor element** has that style, with those variants, in that state, with that attribute. The style is one of
  the same file; several `in` terms are nested ancestors, outermost first.
- How it works: each style, variant and option that an `in` term names gets a **marker class**
  (`lfm-pane-focused-1a2b3c`, `MossSelectors.Marker`), a class without a rule that elements carry with the style, with
  the variant on, with the option active. The `when`'s atoms are emitted under a descendant selector on the markers:
  `.lfm-pane-….lfm-pane-focused-… .lf-…{opacity:0.13;}`. Nothing changes for the consumer: the markers are in
  `BaseClasses` and in the variants' `Classes`, and a `when`'s classes are attached whenever its **own** terms hold
  (always, when it has none); the browser decides the ancestor terms. A style that `extends` a named style carries
  its markers too.
- Precedence: every `when` is in `lf-combos`, in declaration order, as before. So an ancestor's condition wins over
  the element's base and over its own variants, and a later `when` over an earlier one, whatever they weigh.
- A marker's name ends with a hash of the sheet's file name and of the names: two sheets with a style of the same
  name do not see each other's.

### Page rules

```moss
page {
    * { box-sizing: border-box; when in app(dragging) { user-select: none } }
    html, body { margin: 0; height: 100% }
    body { background: back; color: ink; font: 13px 1.4 Arial, sans-serif }
    button { font: inherit; color: inherit; :hover { opacity: 0.8 } }
    html { color-scheme: light; @dark { color-scheme: dark } }
    ::scrollbar { width: 10px; height: 10px }
    ::scrollbar-thumb { background: #c9ced8; :hover { background: #a3abba } }
}
```

A `page` section holds rules for **elements by their tag** (lower case), for every element (`*`) and for the page's
own pseudo-elements. A rule's body is a style's body without variants: declarations, states, structural and
attribute conditions, pseudo-elements, platform and theme blocks, and `when in style(…) { … }` (ancestor terms
only: an element rule has no variants of its own). They are emitted as they are written, in source order, in the
layer `lf-elements`: above the page base (`lf-page`), below every class. Their order among themselves is CSS's (the
later of two rules of the same weight wins), and any style wins over any page rule. A sheet with a `page` section
is a layered sheet. `style page { … }` is still a style: `page` opens a section only before a brace at top level.

A sheet that brings its own page rules to replace a hand-written sheet usually wants them instead of LilyFrame's
page base, not on top of it: load `Css` rather than `FullCss` (the base gives every element `position: relative`
and `box-sizing: content-box`, which a hand-written page does not assume).

### Themed tokens

```moss
tokens { ink: #1b2130; line: #e4e7ec; edge: 1px solid line }
tokens @dark { ink: #e6e9ef; line: #2d323c }

style card { color: ink; border: edge; :hover { color: line } }
```

`tokens @dark { … }` (and `tokens @light { … }`) restate tokens a plain `tokens { }` block declares. A declaration
that reads such a token, directly or through another token, then says a value for each theme: the compiler adds the
same declaration under the theme, exactly as if a `@dark { … }` block restated it, in the same part and under the
same state, condition or pseudo-element. So each value is stated once per theme, as with CSS custom properties, and
the result is still literal atoms (the theme's rules are selected by `data-theme` or, without it, by
`prefers-color-scheme`, see [Themes](#themes)). A theme block the style writes itself for the same property keeps
the last word; inside a theme block a token has that theme's value; a child's declaration replaces what its
parent's themed token said, themed or not. When the restated declaration is a whole (`border: 1px solid line`), the parts written
beside it in the same block (`border-bottom-width: 2px`) are restated under the theme with it: a rule under a theme
weighs more than a plain one, and the part must keep winning over its whole in every theme
(`examples/moss/themed-shorthand.moss`). Inside a breakpoint or a platform block a themed token cannot be
followed (`LF1142`): write the theme's value in a theme block. Keyframes and the exported `--lf-*` custom
properties keep the plain values.

### Reduced motion

`@reduced-motion { transition: none }` is a block of the platforms' kind, after the themes (it wins over every
platform and theme block; only `@print` comes after it). It is emitted under
`@media (prefers-reduced-motion:reduce)`; natively it applies when the host puts `reduced-motion` among the names of
`NativeViewport.Platform`.

### Print

```moss
style toolbar { @print { display: none } }
style article { background: #f5f6f8; @print { background: #ffffff; color: #000000 } }
page { body { @print { margin: 0 } } }
```

`@print { … }` is a block of the same kind as `@reduced-motion`: declarations and states, directly inside a style,
a variant, an option, a `when` or a page rule, in the layer of the part it belongs to. It is the last of the blocks
of its kind, so it wins over every platform, theme and reduced-motion block; like them, its base comes before the
states it ties with (a `:hover` still wins over it; restate it in `@print { :hover { … } }`). It is emitted under
`@media print`, as `@media print{:root .lf-…{display:none;}}` (`:root` gives the rule the weight of every other
block of its kind). The name is reserved: no breakpoint may be called `print` (LF1113).

**Natively it never applies**, whatever the host puts in `NativeViewport.Platform`: a native view is a screen, and
`MossPlatforms.ActiveNames` never returns `print`. Printing from a native host is not supported by this block.

### Run-time values

A value can be left to the browser:

- `var(name)` and `var(name, fallback)`: a custom property a script or another sheet sets (`border-color:
  var(tint)` emits `var(--tint)`; the name is written without its dashes);
- `env(name, fallback)`;
- `calc(…)`, `min(…)`, `max(…)`, `clamp(…)` when the content cannot be computed at build time (mixed units,
  `env()`, `var()`); what can be computed still is;
- the CSS-wide keywords `inherit`, `initial`, `unset` as a whole value.

Such a value skips the property's grammar and is emitted as written (tokens substituted). It works on every
property with a single CSS declaration; `ellipsis` and `line-clamp` refuse it and `animation` takes the keywords
only.

### Properties

The registry now has, beside the original properties, the per-side and longhand forms (`margin-top` …,
`padding-top` …, `border-top` …, `border-width`, `border-style`, `border-color`, the per-side widths, `row-gap`,
`column-gap`, `overflow-x`, `overflow-y`, `outline-offset`), positioning (`top`, `right`, `bottom`, `left`,
`z-index`, `transform-origin`), the `flex` and `font` shorthands, text (`white-space`, `text-overflow`,
`text-transform`, `font-style`, `font-variant-numeric`, `word-break`, `overflow-wrap`, `vertical-align`),
interaction (`pointer-events`, `user-select`, `app-region`; the last two also emit their `-webkit-` twin),
`box-sizing`, `background-clip`, `color-scheme`, `content`, `border-collapse`, and SVG painting (`fill`, `stroke`,
`fill-opacity`, `stroke-opacity`, `stroke-width`, `stroke-dasharray`, `paint-order`). They are Tier 2: web-only,
reported natively (`LF1201`). Their MOSS name is the CSS name (camelCase works too).

- SVG painting styles an `svg` element's shapes and text, in a page's sheet as in CSS (all seven inherit, as SVG's
  do): `fill` and `stroke` take a colour or `none`; `stroke-width` a non-negative length; `stroke-dasharray` `none`
  or dash and gap lengths, space-separated (`5 4`: a plain number is SVG's user unit, a CSS pixel);
  `paint-order` `normal`, or the one or two parts painted first (`stroke`, `markers fill`: the third follows), so a
  label stroked in the page's colour stays readable over the lines under it (`paint-order: stroke`).
- The window's frame (host options, tokens or root properties; FrogLight on Windows, see `docs/froglight.md`):
  `window-border`, `window-border-inactive` (colours) and `window-radius` (a length). **Off by default**: a page that
  gives none of them has the system's own window frame (standard title bar, border, corners and shadow, exactly as a
  native app with nothing configured). Only an app that writes them gets a custom border or rounding; each works alone.

- `font` has no slash, which is division in MOSS: `font: [style] [weight] size [line-height] family, family…`;
  `font: 600 13px 1.4 Inter, sans-serif` emits `font:600 13px/1.4 Inter, sans-serif`.
- A part written beside its whole in one block (`margin: 0` and `margin-top: 4px`) is allowed, and the part wins
  whatever the order they are written in. Across styles composed together it is still `LF1122`.
- Values accepted since: `border: 0`, named colours in borders, outlines and gradient stops, `background: none`,
  `transition: none`, `animation: none`, `display: inline-block | inline-flex | grid | inline | inline-grid |
  contents`, any whole `font-weight` from 1 to 1000, the full list of cursors, `max-content | min-content |
  fit-content` for sizes.

Added since, also Tier 2 (`examples/moss/properties.moss`):

| Property | Accepts | Emits |
|---|---|---|
| `list-style` | one keyword: `none`, `disc`, `circle`, `square`, `decimal`, `inside`, `outside` | `list-style:V` (the shorthand's other parts take their initial values) |
| `text-decoration` | `none`, `underline`, `line-through`, `overline` | `text-decoration:V` |
| `text-decoration-color` | a colour (themed tokens are followed, as on `color`); a part of `text-decoration`, so it wins beside it | `text-decoration-color:V` |
| `text-underline-offset` | a length (negative allowed) or `auto` | `text-underline-offset:V` |
| `clip` | `auto`, or `rect(top right bottom left)`: four lengths, no percentage, space- or comma-separated | `clip:rect(0 0 0 0)` (always space-separated; a zero stays `0`) |
| `line-clamp` | a whole number from 1, or `none`; no run-time value | `N`: `display:-webkit-box`, `-webkit-box-orient:vertical`, `-webkit-line-clamp:N`, `overflow:hidden`; `none`: `-webkit-line-clamp:none` |
| `order` | a whole number, negative allowed | `order:V` |
| `text-size-adjust` | `auto`, `none`, or a percentage that is not negative | `-webkit-text-size-adjust:V;text-size-adjust:V` |
| `font-smoothing` | `auto`, `none`, `antialiased`, `subpixel-antialiased` | `-webkit-font-smoothing:V` only |
| `scroll-padding-top` | a length that is not negative, or `auto` | `scroll-padding-top:V` |

`line-clamp` is a compound like `ellipsis`: it comes after `display` and `overflow` in the registry, so beside them
in one block its CSS wins; `overflow-x` and `overflow-y` are parts of it. Its write set holds `display` and
`overflow`, so beside either in a checked composition it is `LF1122` (`line-clamp: none` writes the clamp alone).
In the atomic CSS the four declarations are four classes, sorted by CSS name; a composition keeps the order above.
`list-style`, `text-underline-offset`, `text-size-adjust` and `font-smoothing` inherit in CSS
(`PropertyDefinition.InheritedInCss`); the browser applies that inheritance.

### Natively

The native resolver has one style per node and no document to evaluate selectors on. It does not throw on any of
these forms:

| Form | Natively |
|---|---|
| `:focused` | approximated: the same as `:focus` (there is one focus) |
| Themed tokens, `@dark`, `@light`, `@reduced-motion` | honoured when the host names the theme or `reduced-motion`; light otherwise |
| `@print` | never applies, even when the host names `print` (a native view is a screen) |
| Structural and attribute conditions, pseudo-elements, `when in …` | reported, `LF1207`; `ActiveDeclarations` leaves those blocks out |
| `page` rules | reported, `LF1207` |
| `when not …` | honoured (it is decided from the variants' values) |
| The Tier 2 properties | reported, `LF1201` |
| Run-time values, the new `display` and cursor keywords, intrinsic sizes | reported, `LF1204` |

## Examples

`examples/moss/` has one small sheet per form, each with the CSS it compiles to next to it (one rule per line);
`MossExamplesTests` compiles every sheet and compares, so the listings are always what the compiler emits.

| Example | Shows |
|---|---|
| `variants.moss`, `extends-variants.moss` | `variant`, `when`, defaults, inheritance, the three layers |
| `platforms.moss`, `themes.moss`, `reduced-motion.moss`, `print.moss` | platform, theme, reduced-motion and print blocks |
| `themed-tokens.moss`, `themed-shorthand.moss` | `tokens @dark { … }`; a themed shorthand beside one of its longhands |
| `list-tokens.moss` | a comma-separated token at the end of an item (`font: 11px mono`) |
| `structural.moss`, `attributes.moss`, `pseudo-elements.moss` | `:first-child`, `:not-first`, `:focused`, `[hidden]`, `::after`, the scrollbar |
| `when-not.moss`, `when-in.moss` | negative terms, ancestor terms and their marker classes |
| `page.moss` | a `page` section |
| `run-time-values.moss`, `properties.moss` | `var()`, `env()`, `calc()`, `inherit`; `flex`, `font`, per-side and positioning properties, lists, decorations, `line-clamp`, `clip` |

`tests/LilyFrame.Tests/Fixtures/moss-forms` is a larger one: a page, a hand-written sheet and the MOSS that replaces
it, compared in a browser by `tests/browser/moss-forms.mjs`.

## Values and resolution

The lexer recognizes unitless numbers, lengths (`px`, `%`, `em`, `rem`, `vw`, `vh`, `ch`, `fr`), times (`ms`, `s`),
angles (`deg`, `rad`, `turn`), hex colours, quoted strings, identifiers and the punctuation needed by MOSS (including `|` between the options of a choice). Length
properties accept unitless `0` only. Arithmetic is evaluated at build time: addition/subtraction require equal units;
multiplication/division require a unitless operand (division by zero is an error). Token references are expanded lazily,
so forward references work; unknown tokens and cycles are diagnosed. A token whose value is a comma-separated list
stands for the whole value, or for its items where it **ends** an item: its first item continues the item and the
others follow (`font: 11px mono` with `mono: "SF Mono", Menlo, monospace`; `font-family: Inter, mono`). Anywhere
else in an item it is refused (`LF1102`).

Supported typed values include CSS edge/radius shorthands, one/two-value gaps, lengths and `auto`/`none` where the
registry allows them, colours and `linear-gradient`, borders/outlines, shadow lists, transitions, font families and
weights, line-height, opacity, transforms/filters, animation shorthands, and grid-column track lists. Colour functions
`rgb`, `rgba`, `hsl`, and `hsla` are evaluated to canonical colours. Value functions are limited to the registry-backed
forms: `linear-gradient`, `cubic-bezier`, `steps`, transform/filter functions, `repeat`, `minmax`, and `rect`
(`clip`).

`breakpoints {}` widths must be non-negative, strictly increasing pixel widths; each named breakpoint covers its width
up to the next declaration. `extends` and token references are cycle-checked. Animations must refer to a declared
`@keyframes`; transition and animation properties are rejected inside keyframe blocks.

A value a browser would drop is a build error (`LF1102`), because a dropped declaration silently lets a lower one
apply on the web, which no native target can reproduce: `fr` outside grid tracks; negative paddings, gaps, sizes,
bases, radii, font sizes, stroke widths and shadow blurs (margins, letter spacing, shadow offsets and spreads, outline
offsets and gradient stops may be negative); percentages in stroke widths, outline offsets, shadows and letter
spacing. The registry records the per-property part of this (`PropertyDefinition.NegativeLengths`,
`PercentLengths`).

## Resolution and CSS output

`MossCompiler.Compile(text, filePath)` runs lexer, parser, and resolver and returns a `MossCompilation` with recovered
syntax, a typed `ResolvedStyleSheet`, and structured diagnostics. Errors are values, not exceptions. Tier 2 declarations
produce informational `LF1118` diagnostics because the native 0.1 renderer does not guarantee their behaviour.

`AtomicCssEmitter.Emit(sheet)` returns deterministic CSS and a sorted style-name-to-class map. Each class represents a
content-addressed property atom under one condition; identical atoms under the same condition are shared. Selected token
exports become `--lf-*` custom properties under the export contract below; states become pseudo-class selectors,
breakpoints become media queries, and keyframes are
emitted in stable order. Call `CssEmission.ClassesFor(styleName)` to get the legacy class tokens for **one** named
style (with variants, the style at their defaults; see [Variants](#variants) for the layered output and the
per-variant classes). Unknown names still return an empty array for compatibility. `max-width`/`max-height: auto` is emitted as
`none` (CSS has no `auto` maximum). One CSS declaration can come from two registry properties (`overflow: hidden` from
`overflow` and from `ellipsis: true`); within a condition the shared atom is ordered by the later registry property, so
`ellipsis` wins over `overflow` in the same block whichever style registered the atom first. The existing preview uses
one named style per node. Successful simple emission keeps its historical class names, CSS ordering and two-argument `CssEmission`
constructor/deconstruction. Serialization defects and invalid assets are not compatibility guarantees:

- Check **both** `MossCompilation.IsSuccess` and `CssEmission.IsSuccess`. The latter reports emission checks through
  `CssEmission.Diagnostics`; it does not reconstruct all parse/resolution errors from a recovered sheet. Emission
  errors leave both CSS and the style-to-class map empty. Do not ignore them or render a recovered partial result.
- Token CSS names keep the legacy dot-to-hyphen mapping (`color.accent` → `--lf-color-accent`). Resolution now reports
  **`LF1124`** if two declared names collide after normalization (for example `color.accent` and `color-accent`), even
  across token blocks or when tokens are unused. Rename one token and its references. Distinct noncolliding names,
  including case-distinct CSS custom properties, remain valid. The emitter repeats this check on resolved token
  arrays, so passing a recovered or hand-built sheet cannot emit two colliding custom properties.
- Keyframe write sets are checked **per emitted normalized offset**, across all blocks and all selectors of a
  multi-selector block (`LF1122` / `LF1123`). `from` and `0%` select the same offset, as do `to` and `100%`; numeric
  offsets that become equal after the existing four-decimal CSS formatting also share a write set. Two different
  MOSS properties with overlapping effects (for example `overflow` and `ellipsis: true`) at that offset are rejected,
  even across blocks, with equal CSS values, or in unused/conditional assets. Distinct offsets are independent.
- Repetition of the **same canonical MOSS property** at one offset is allowed, whether values agree or differ. Its
  emitted declarations retain normal CSS keyframe-block cascade; omitted compound fragments are not reset or
  reconstructed. The emitter retains its historical stable ascending-first-offset order (ties retain input order),
  including multi-selector blocks. Audit does not split, merge, deduplicate or reorder those emitted blocks. It
  invokes each approved mapping only once, reusing that output for every selected offset and final serialization.
  This is not a complete animation/native conformance audit or a change to the historical frame ordering policy.
- Keyframe names use one injective **CSS identifier** serializer in both declarations and animation references,
  not CSS string quoting or dot-to-hyphen replacement. Simple published names stay identical (`fade-in` →
  `lf-kf-fade-in`, `fade_in` → `lf-kf-fade_in`); `fade.in` becomes `lf-kf-fade\2e in`, a single identifier whose
  decoded CSSOM name is `lf-kf-fade.in`. It cannot collide with the hyphen/underscore names. The existing lexer only
  allows ASCII identifier letters/digits/underscore plus inner dots/hyphens; Unicode syntax is not added here.
  Valid Unicode scalar names supplied through the trusted public model can be serialized. Empty names, NUL or
  unpaired surrogates in public keyframe names and missing/nonfinite/out-of-range offsets fail with `LF1116`.
- Declared tokens retain their existing name-lookup priority. Otherwise a declared keyframe name is recognized as
  a keyword even when dotted, including in an animation shorthand stored in a token. Unknown dotted references
  still report `LF1103`. If a token shadows a keyframe name, rename the token to reference that keyframe directly.

### Untyped tokens and explicit CSS export views

A MOSS token is an **untyped atom sequence**, not a CSS property value with a known target. It can be a fragment or be
reused in different typed properties. MOSS expands it first, then the receiving property's grammar/mapping supplies
its meaning. The emitter cannot infer the meaning of arbitrary external `var(--lf-name)` uses, including uses in
another stylesheet. It must not globally replace every matching word with a namespaced animation name.

The existing `Emit(sheet)` and `Compose(compilation, names)` signatures remain. Their default is historical **literal**
token-sequence export, not a promise that an exported value is equivalent to every property-specific MOSS conversion.
Lengths, colours and ordinary literal fragments keep their previous serialization. For property-equivalent CSS
interop, choose a complete property view explicitly. Known namespace-dependent ambiguities now **fail with `LF1125`**:
any exported literal keyword or string exactly matching a declared keyframe name, including in nested function
arguments, requires a view or explicit omission. Substrings and function names themselves are not rewritten or treated
as animation references. This conservative rule applies even to unused tokens and simple names such as `fade`, not
only dotted names. Compilation and typed MOSS expansion remain valid; default emission no longer exports a silently
wrong namespaced animation value.

For example, with `tokens { motion: fade.in 1s }` and declared `@keyframes fade.in`, export one animation view:

```csharp
CssTokenExports exports = CssTokenExports.None.WithProperty("motion", "animation");
CssEmission atomic = AtomicCssEmitter.Emit(compilation.Styles, exports);
MossComposition composed = MossStyleComposer.Compose(compilation, node.Styles, exports);
// Check compilation.IsSuccess and the selected emission result's IsSuccess/Diagnostics before rendering.
```

This produces `--lf-motion:lf-kf-fade\2e in 1000ms ease 0ms 1 normal none`, referencing the **same** keyframe identifier
as the generated class. An external stylesheet can then use `animation:var(--lf-motion)`. The unmodified two-argument
composition and one-argument emission APIs would instead return `LF1125` and empty output for this untyped export.

`CssTokenExports` is immutable. `None` omits all unspecified custom properties; `Default` includes unspecified literal
exports. `WithProperty(tokenName, propertyName)` adds/replaces one CSS export view using an exact token name and a
registry property name (canonical or MOSS alias). Use `Default.WithProperty(...)` if other literal exports are desired.
Unknown token names are `LF1103`; unknown property contexts or unsupported views are `LF1125`. The policy is host
configuration, not new MOSS syntax; errors without a token source span point to the source start.

Limits and compatibility are deliberate:

- A view parses the **whole resolved token** with the existing property grammar, then uses that registry mapping.
  The value must emit exactly one CSS declaration. Compound mappings such as `ellipsis`, offset-bearing `outline`
  and vendor-paired `backdropFilter` are rejected (`LF1125`), not flattened by dropping effects. Invalid property
  values retain their normal grammar diagnostics. Fragment tokens such as a keyframe name without its duration are
  not complete animation views; omit their export and export a complete shorthand token instead.
- One custom property has one view. It is not safe to reuse an animation view as a font-family value. The host chooses
  which external CSS meaning to expose; the emitter does not parse or type-check external CSS consumers. A font-family
  view of a token containing `fade.in` exports the literal family `"fade.in"`, **not** `lf-kf-fade.in`. If a value needs
  multiple incompatible CSS views, provide separately named tokens or omit the shared token's CSS export. Choose one
  consistent export policy for shared root variables on a page; different policies for the same custom property still
  participate in the ordinary CSS cascade, not per-node scoping.
- Export views never alter token expansion or class contents in typed MOSS. The same token can still be reused by an
  animation style and a font-family style. `CssTokenExports.None` preserves that typed-only path with no custom
  properties; callers must not expect omitted variables to exist. Internal/alias tokens may also be ambiguous when
  exported, so `None.WithProperty(...)` is the narrowest policy for exporting only complete intended values.
- Raw literal export remains literal data, not a universal typed-to-CSS converter or a guarantee about implicit CSS
  defaults in every consumer. Choose an explicit whole-property view when property-level fidelity is required.
  No arbitrary identifier occurrence is guessed to be an animation, and no global token typing is inferred.
- Every export error leaves CSS/classes empty, including in composition. Normalized token-name collisions (`LF1124`)
  remain errors even if exports are omitted. Stable simple-token output and class identities are otherwise preserved.
  Empty composition requests retain their empty-output contract; use `AtomicCssEmitter.Emit` for an assets/variables-only
  stylesheet rather than relying on a composition with no declarations.

The real `var(...)` probe is `tests/LilyFrame.Tests/Fixtures/token-export.html`, alongside its source, generated CSS,
and `token-export-consumer.css`. Its CSS is snapshot-tested with explicit animation/font-family views. The consumer
has **no generated MOSS class** and uses external `animation:var(--lf-motion)`; browser checks verify the computed name,
actual `CSSAnimation` creation against the emitted keyframes, and the unchanged literal font/length values. Serve it
like the keyframe probe below. It is a manual browser test, not a claimed headless result.

### Public-model and host integration boundaries

Both emission paths check the **reference identity** of each `PropertyDefinition` against `PropertyRegistry` before
invoking its emission delegate. An unapproved definition, including a cloned record with a replacement delegate,
produces `LF1123`; that delegate is never called, and no partial CSS/class map is returned. Public-model clients must
use the actual instances returned by `PropertyRegistry`, not copies. The legacy emitter still treats standard style
declarations as independent atoms: this guard does not turn it into an ordered composition engine or reject its
historically valid overlapping style atoms. Keyframe and composer write-set checks remain stricter as described above.
Every emitted `AnimationValue`, including an explicit token export view, must also name keyframes present in that
resolved sheet (`LF1115`). This checks the actual resolved model directly and uses its existing source spans; it does
not recompile synthetic MOSS text to infer missing references. Other model data remains trusted as described below.

Default immutable arrays for sheet collections and nested blocks/declarations/frames are treated as empty at emission.
Required frame lists/selectors still fail with `LF1116` when empty; an unknown breakpoint in a public style fails with
`LF1112`. `IsSuccess` treats default diagnostic arrays as empty for `CssEmission`, `MossComposition` and
`MossCompilation`. These are targeted boundary checks, **not full validation or sandboxing of arbitrary public
models**. Other model data and `StyleValue` implementations remain trusted application code; reference checks do not
make deserialized/malicious models or untrusted MOSS generally safe.

**Emission failures fail closed in both callers.** A sheet can compile and still fail CSS emission (LF1122
overlapping keyframe effects, LF1123 an unreviewed mapping, LF1125 an ambiguous token export); its CSS and classes are
then empty. `examples/MossPreview/Program.cs` renders every `emission.Diagnostics` entry and stops on
`!emission.IsSuccess` before `RenderHtml` and before creating any file (it only ever writes into an empty directory).
`StaticHtmlEmitter.EmitPage` returns the emission diagnostics with no HTML and no CSS instead of a page whose nodes
have no classes. Checking compilation alone is insufficient; `MossPreviewTests` and `StaticHtmlPageTests` cover both
callers with an LF1122 and an LF1125 sheet.

A manual CSSOM regression probe is supplied at `tests/LilyFrame.Tests/Fixtures/keyframe-contract.html`, with its
external `.css` and source `.moss` next to it. An xUnit test compares that CSS byte-for-byte with actual compiler/emitter
output. Serve this directory on localhost and open the HTML in an explicitly authorized browser; it reports `ok` and
individual assertions for decoded keyframe names, parsed animation references, and retained multi-selector blocks.
For example, from the worktree run `python3 -m http.server 8765 --bind 127.0.0.1 --directory tests/LilyFrame.Tests/Fixtures`
and visit `http://127.0.0.1:8765/keyframe-contract.html`. This fixture is not an automatically executed browser test;
when headless Chromium cannot start, browser verification remains pending rather than counted as a passing test.

### CSS string serialization and delivery boundaries

Decoded font-family strings and token string atoms share one **CSS Syntax string serializer**, used by both emitters
and by keyframe emission. It quotes the value, escapes backslash and double quote, and uses terminated hexadecimal
escapes for controls (including CR, LF and FF). Every hexadecimal escape has a whitespace terminator, so a following
hexadecimal digit or a real space cannot change the decoded value. Unicode scalars, emoji, combining marks and trailing
backslashes round-trip. As required by CSS Syntax, NUL and lone UTF-16 surrogates become U+FFFD: CSS cannot represent
those original code units. Empty and numeric font names are quoted rather than emitted as invalid bare identifiers.
Simple names such as `Inter` and generic families such as `sans-serif` retain their existing output.

This is **CSS escaping, not HTML or JSON escaping**, and is not a claim that arbitrary untrusted MOSS is safe.
Deliver emitted CSS as an external stylesheet; never insert it into an HTML `<style>` element or a style attribute
without a separate, context-correct embedding strategy. In particular a literal `</style>` inside a valid CSS string
still terminates an HTML raw-text element. The MOSS formatter serializes MOSS source, not CSS strings, and deliberately
uses the MOSS escape grammar instead. Standard CSS pass-through below remains unchanged and is not a sanitizer.

### Checked ordered composition (base-only)

**Do not concatenate `ClassesFor(a)` and `ClassesFor(b)` to implement `Node.Styles`.** HTML class order does not
participate in the CSS cascade. The legacy emitter sorts shared atoms by property and value, so `a` with red text and
`b` with blue text can render red for *both* application orders. States add specificity as well: a global `:hover`
atom can beat a later breakpoint's base atom. Sorting the class attribute or merely reordering emitted atoms cannot
provide a general composition contract. Legacy conditional emission is retained, not certified as model precedence.

Hosts that apply ordered named styles must use the explicit checked API:

```csharp
MossCompilation compilation = MossCompiler.Compile(source, "page.moss");
MossComposition composed = MossStyleComposer.Compose(compilation, node.Styles);
if (!composed.IsSuccess)
{
    // Report composed.Diagnostics and stop this emission; never fall back to ClassesFor concatenation.
    return;
}
// Add composed.Css to the page's external stylesheet.
// Attach only composed.Classes to this node (HTML-escape attribute values as usual).
```

Its contract is deliberately restricted and fail-closed:

- Inputs are an **ordered list from one compilation**, not a list of independently emitted classes. Names are
  case-sensitive; an unknown name is `LF1120`, not a silently empty style. Compilation errors also prevent emission.
  Unknown-name locations point to the source start because this API has names, not node-reference source spans.
- `extends` is already flattened by the resolver. Base declarations are merged by canonical registry property name,
  with later styles winning. CamelCase/kebab-case aliases identify the same property. Repeating a style is allowed.
- Replacement is whole-property, before CSS emission. For example, later `padding` replaces the whole earlier edge
  shorthand; `ellipsis: false` removes the earlier `ellipsis: true` group's `overflow: hidden`; an `outline` without
  an offset does not retain an earlier group's `outline-offset`. Other properties survive unchanged.
- The remaining CSS write sets are checked, including shorthand longhands and compound mappings. Two **different**
  MOSS properties with overlapping effects (currently `overflow` and `ellipsis: true`) produce `LF1122`, even within
  one style, through `extends`, or when values happen to agree. No between-property precedence is invented. Border
  and corner radius are independent, as are outline and its separately emitted offset within the same property group.
  Unreviewed/custom registry mappings or unknown CSS output names produce `LF1123` instead of assuming independence.
  The audit also covers **all emitted keyframe blocks**, not just declarations of selected styles. Invalid assets
  fail even for empty style lists; tokens are checked for CSS-name collisions and export ambiguity (`LF1124`/`LF1125`).
  These asset
  diagnostics propagate from the historical emitter. This is a closed typed-registry audit, not a general CSS
  shorthand parser or a CSS-native conformance claim.
- **Any nonempty conditional block is unsupported (`LF1121`)**, including inherited blocks, a single requested style,
  unrelated conditional properties, and mutually exclusive breakpoints. This API does not silently drop them or
  evaluate a guessed runtime context. A future conditional contract must settle cross-style base/state/breakpoint
  precedence, simultaneous states, and shallow replacement of nested values (`spec.md` §4.5); simply merging
  condition dictionaries or relying on browser specificity is not a solution. Existing syntax remains valid for
  compilation and legacy single-style emission. This API does not implement Froglet `merge` or runtime style updates.
- On **any error**, both `Css` and `Classes` are empty. Empty valid style lists/styles succeed with empty output.
  Successful nonempty output has **one content-addressed class** for the complete winning declaration group. Only
  that class is attached: losing atoms and compound fragments cannot leak through the cascade.
- Output is deterministic. Compositions from the **same compilation and CSS token export policy** can coexist in
  either stylesheet order; hosts may deduplicate identical results. Root custom properties are global assets: do not
  combine contradictory export views for the same token name and expect stylesheet-order independence. When a node's style list changes, replace its old composition class rather than
  accumulating classes. Do not mix composition classes and legacy atoms on the same node. Tokens and simple keyframe
  names retain legacy spelling; cross-compilation namespace isolation is not supplied. Arbitrary external CSS, inline
  styles, animations and browser defaults retain normal CSS behavior; this is not CSS encapsulation from them.

`MossComposition.Diagnostics` includes the original compilation diagnostics as well as composition diagnostics.
No automatic host/HTML integration is supplied here; future renderers must check `IsSuccess` and use this contract
(or implement and test a fuller one), not treat the legacy class map as an ordered composition engine.

## Describing a module for typed code

A program that turns a `.moss` file into typed functions (the Froglet module provider) needs the file's shape, not
its syntax tree. `MossModuleDescriber.Describe(text, filePath)` compiles and emits in one call and returns a
`MossModuleDescription`:

- `IsSuccess`, and `Diagnostics`: code, message, `Start` offset and `Length` in UTF-16 code units, severity, 1-based
  line and column, help. Information (`LF1118`, `LF1134`) does not fail a module; any error does, including an
  emission error, and then `Css` is empty and `Styles` and `Tokens` are empty: nothing partial is described.
- `Css`, the stylesheet text, and `IsLayered`.
- `Styles`, **in declaration order**: for each its `Name`, `BaseClasses`, its `Variants` in declaration order
  (`Name`; `Kind`, `Toggle` or `Choice`; `Options` in order, each with the `Classes` it adds; `DefaultOption`; the
  `Classes` a toggle adds when on) and its `Combinations` (`Terms`, each a variant and an option or null for a
  toggle, and the `Classes` added). A term has `Negated` for `not …`; a combination has `Within`, the ancestor terms as
  written, for information: they are in the CSS, and the classes are attached whenever the own `Terms` hold (always,
  when there are none). `BaseClasses` and the variants' `Classes` include the marker classes ancestor terms select
  on. An extended style lists the variants it inherits first.
- `Tokens`: name, resolved CSS text, and the custom property the CSS exports it as.

- `PageCss`: the CSS a page that uses the sheet loads **before** it, `PageBaseStylesheet.Css(new PageDefaults())`,
  which gives elements the defaults MOSS assumes (each element's display, no margins, inherited fonts …). It can
  never win over a MOSS class: its selectors are `:where()` (zero specificity), and when the sheet is layered it is
  wrapped in `@layer lf-page{…}`, the lowest layer, since unlayered CSS would win over every layered class.
- `FullCss`: `PageCss` and `Css` as one valid file. With a layered sheet the `@layer` order statement stays the
  first rule, followed by the page's layer, then the sheet's rules. Loading `PageCss` and `Css` as two files, in
  either order, means the same.

`ClassesFor(styleName, variantValues)` computes the class tokens of any assignment, and `ClassAttributeFor` the
attribute's value. A consumer may also do it itself, since the rule is only a concatenation: `BaseClasses`, then for
each variant in order the classes of its active value, then the classes of each combination whose terms all hold.

```csharp
MossModuleDescription module = MossModuleDescriber.Describe(File.ReadAllText(path), path);
if (!module.IsSuccess)
{
    foreach (MossModuleDiagnostic d in module.Diagnostics) { Report(d.Code, d.Message, d.Start, d.Length); }
    return;
}
WriteStylesheet(module.Css);
foreach (MossStyleDescription style in module.Styles) { GenerateFunction(style); }   // one function per style
string attribute = module.ClassAttributeFor("item",
    new Dictionary<string, string> { ["selected"] = "true", ["size"] = "large" });
```

## Native target and styled pages

The same typed source also has a native meaning. `LilyFrame.Style.Native` resolves each node's style, at a viewport
width and a set of states, to the `LayoutStyle` that `LayoutEngine` and the Rust core lay out and to the paint a host
draws, applying declarations in the order the browser applies the atomic CSS and inheriting exactly what CSS
inherits, as computed values. Lengths resolve as CSS computes them: `em` against the node's font size (the
parent's in `font-size`), `rem` against `PageDefaults.FontSize`, `vw`/`vh` against the viewport, `%` against the
containing block in layout and against the font in `font-size` and `line-height`, `ch` through host font metrics.
On the web,
`StaticHtmlEmitter.EmitPage` writes the node tree with each node's classes and links one external stylesheet whose
base rules (`PageBaseStylesheet`) give every element the defaults the native resolver starts from. Declarations
without an equal native meaning are `LF12xx` errors, never dropped. The mapping, its rules, its diagnostics and the
browser evidence are in [moss-native.md](moss-native.md).

## Standard CSS web mode — first slice

Choose `MossCssWebCompiler.Preserve(sourceText, assetPath)` explicitly for standard CSS intended for browser delivery.
It returns a `MossCssWebDocument` whose `Css` is the exact input text and whose `Processing` provenance is
`PassThrough`. `GetCssForEmission(assetPath)` returns that text only for the same asset path; a changed output path
throws rather than pretending relative URLs still work. If the path must change, the host must explicitly use an
asset-aware rebasing/build step.

This mode does not parse or validate CSS, and does not normalize whitespace, reorder, inline, scope, escape, remove, or
rewrite anything. It preserves comments, Unicode, unknown/future directives, `@import` placement and order, `@layer`,
selectors, cascade, custom properties, media/container/supports rules, keyframes, URLs and Tailwind-generated CSS. It
adds no bytes before the source (in particular, nothing before an `@import`). Browser support and behavior can still
differ across browser versions. Do not treat successful preservation as proof that the CSS is valid or supported.

The stylesheet is an external asset. Treat the output exclusively as an external CSS file, referenced with a
`<link rel="stylesheet" href="...">`; do not inject it into a `<style>` element or inline style attribute. An unescaped
`</style>` can terminate an HTML style element, and CSP must allow the stylesheet source. Keep its output path stable:
CSS `url(...)` and `@import` references are resolved relative to the stylesheet, and moving it can break or change those
references. Do not rebase URLs by naive text replacement. Selectors are not scoped and can affect any matching page
element, so the host must account for stylesheet isolation and security.

For frameworks, already-generated Tailwind CSS can be passed through unchanged. An entry such as
`@import "tailwindcss";` is not automatically usable by a browser: it normally needs the project's Tailwind build step
(e.g. Vite/PostCSS) to resolve the package and generate CSS. LilyFrame does not run that build, add imports, inline
assets, provide a CLI, or connect this mode to LilyFrame Studio or `.flet` components yet. End-to-end external CSS and
framework integration in projects and Studio remains future work; this API is only the preservation primitive. Any
future build plugin or script execution must be explicitly consented to by the project owner; it must not be silently run
as part of pass-through.

This first slice supplies browser pass-through only; it is not a product decision to make standard CSS permanently
web-only. Standard external CSS and Tailwind support in FrogLight native is a requested future goal. It is not
implemented or guaranteed here: without a WebView, native support will require CSS parsing and per-property/rule work
for selectors, cascade, variables, media, layout and composition, compared with browser behavior. Future native rendering
must give an explicit diagnostic for rules the selected target cannot render rather than silently dropping them. An
optional WebView fallback may be evaluated; it is not required or delivered by this slice. No arbitrary-CSS/native parity
is claimed.

`MossFormatter.Format(source)` formats valid typed MOSS input canonically while preserving comments and blank lines. If
parsing finds errors it returns the original source unchanged rather than dropping malformed text. Formatting is
idempotent.

## Public API

- `LilyFrame.Style.Moss.Syntax.MossLexer`, `MossToken`, and `MossTokenKind`
- `LilyFrame.Style.Moss.Syntax.MossParser` and the immutable `MossFile` syntax tree
- `LilyFrame.Style.Moss.MossCompiler`, `MossCompilation`, and `MossFormatter` for typed MOSS
- `LilyFrame.Style.Moss.MossCssWebCompiler`, `MossCssWebDocument`, and `MossCssWebProcessing` for explicit CSS
  pass-through
- `LilyFrame.Style.Moss.Semantics.MossResolver`, `ResolvedStyleSheet`, `ResolvedStyle`, and typed values
- `LilyFrame.Style.Moss.AtomicCssEmitter` and `CssEmission` for typed MOSS emission, with `CssStyleClasses`,
  `CssVariantClasses`, `CssCombinationClasses` and `MossLayers` for variants
- `LilyFrame.Style.Moss.MossModuleDescriber` and `MossModuleDescription` (with `MossStyleDescription`,
  `MossVariantDescription`, `MossCombinationDescription`, `MossTokenDescription`, `MossModuleDiagnostic`) for
  module providers
- `LilyFrame.Style.Moss.Semantics.ResolvedVariant`, `ResolvedVariantOption`, `ResolvedCombination` and
  `MossPlatforms`
- `LilyFrame.Style.Moss.MossStyleComposer` and `MossComposition` for checked base-only ordered composition
- `LilyFrame.Style.Moss.CssTokenExports` for explicit whole-property CSS token views or omission of exports
- `LilyFrame.Style.Page.PageDefaults`, `NodeRoles`, and `PageBaseStylesheet`, shared by both targets
- `LilyFrame.Style.Native.NativeStyleResolver`, `NativeStyleTree`, `NativeNode`, `NativeStyle`, `NativeLayoutTree`,
  and `NativePropertyMap` (project `LilyFrame.Style.Native`, see [moss-native.md](moss-native.md))

A10's source-module mechanism remains extension-generic. The later Froglet hook must register `.moss`; L1 does not add
that Froglet integration or editor syntax highlighting.

## Diagnostics

Every diagnostic is an `LfDiagnostic` with a stable code, source span, explanation, optional help, and fixes where
mechanical. The catalogue lives in `MossDiagnostics.All` and each code has a unit test.

| Code | Meaning |
|---|---|
| `LF1001`–`LF1006` | Unexpected character, unterminated string/comment, invalid hex colour/unit, number out of range |
| `LF1010`–`LF1014` | Expected token (also a malformed `variant` or `when` header), unexpected top-level form, missing value, invalid nesting (also a variant or a `when` that is not directly in a style), unknown state |
| `LF1101`–`LF1119` | Unknown property, wrong value type, unknown/cyclic token, unit/arithmetic errors, unknown/duplicate style or token, invalid extends/breakpoints/keyframes, duplicate property, unknown function/breakpoint, non-animatable property |
| `LF1120` | Unknown applied style in checked composition |
| `LF1121` | Conditional input in base-only composition |
| `LF1122` | Different MOSS properties have overlapping CSS write sets in a composition or emitted keyframe block |
| `LF1123` | Custom/unreviewed registry mapping or unknown CSS output in styles, composition or keyframes |
| `LF1124` | Token names collide after normalization to CSS custom property names |
| `LF1125` | Ambiguous keyframe-name token export, unknown property context or unsupported multi-declaration export |
| `LF1126` | Duplicate variant: declared twice in a style, or again in a style that inherits it |
| `LF1127` | Invalid variant or option name: a style property, one of `variant` `when` `and` `default`, or dotted |
| `LF1128` | Duplicate option: listed twice in a choice, or given two blocks |
| `LF1129` | Unknown option: an option block or a `variant.option` term the choice's header does not list |
| `LF1130` | Unknown variant in a `when` |
| `LF1131` | Invalid `when` term: an option on a yes/no variant, a choice without an option, or a variant named twice (two options of one choice are never active together) |
| `LF1132` | More than one option marked `default` |
| `LF1133` | Duplicate combination: two `when` blocks for the same set of terms, in a style or with one it inherits |
| `LF1134` | Information: `@windows10` / `@windows11` apply natively only; no host sets their attribute on the web |
| `LF1140` | Unknown style in an ancestor term (`when in name`) |
| `LF1141` | Invalid page rule: not an element name, or a `when` with a variant term in it |
| `LF1142` | Invalid themed token: restated without being declared, under something other than `@dark` / `@light`, or read inside a breakpoint or platform block |
| `LF1143` | Unknown pseudo-element |
| `LF1207` | Native: a condition or a page rule that only a browser evaluates (`NativeStyleDiagnostics`) |
| `LF1201`–`LF1205` | Native mapping (`NativeStyleDiagnostics.All`): web-only property, property on an inline run, flex text node, value without a native equivalent, `ch` without font metrics (`LF1206`, block margins that would collapse, is retired: both native engines now collapse them as CSS does) |

## Current scope

L1 supplies the model, registry, typed MOSS syntax/semantics, formatter, typed atomic CSS output, and this explicit CSS
web pass-through API. The native mapping and styled static pages (see [moss-native.md](moss-native.md)) give typed
MOSS one meaning on both targets, checked against Chromium layout and an independent CSS cascade model; they do not
emit JS, connect styles to Froglet A10 or `.flet` components, or provide CLI or Studio integration, and text shaping
and painting remain the host's. Tier 2 typed properties are represented in the shared registry but remain web-first. The supported typed `grid` value is currently a grid column track list (`grid-template-columns`), not
the full CSS Grid specification. Standard CSS support in FrogLight native remains a future goal and must be assessed
property/rule by property/rule. Unsupported rules must produce an explicit diagnostic in that future implementation,
not be silently discarded. The intended native integration reuses FrogEngine's custom renderer; FrogLight and that
integration are not implemented by this slice, which adds no SkiaSharp dependency.
