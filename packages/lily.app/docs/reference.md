# lily.app function reference

[Package guide](index.md) · [Setup](setup.md) · [Advanced tutorial](advanced.md)

Each call below is a fragment. Import the function or its owning type from the indicated module. Supply the named instances, callbacks and data from your application. Use `await` inside an async function. The [first example](index.md) and [advanced program](examples/advanced.flet) include the imports and declarations for complete examples.

Fletx entries are listed here alongside the generated Froglet API. Use a page host for DOM operations.

## `lily.app`

Module `lily.app` · `app.flet`

### `lily.app.version`

Read the version of the Lily app tool.

**Signature**

```froglet
fun version(): String
```

**Example**

```froglet
version();
```

**Failure behavior**

The value is compiled into the tool. No filesystem lookup is performed.

### `lily.app.main`

Run the lily check or generation command and return its process status.

**Signature**

```froglet
fun main(args: List<String>): Int
```

**Example**

```froglet
main(["check"]);
```

**Failure behavior**

Returns 2 on usage errors, 1 for reported validation errors and 0 on success. File operations also require the project filesystem grant.

## `lily.app.access`

Module `lily.app.access` · `app/access.flet`

### `lily.app.access.access`

Create an access context for a user, roles and optional subject.

**Signature**

```froglet
fun access(user: String, roles: List<String>, subject: String = ""): Access
```

**Example**

```froglet
access("ada", ["editor"], "doc-42");
```

**Failure behavior**

The values are copied into an identity record without verifying credentials.

### `lily.app.access.nobody`

Nobody signed in.

**Signature**

```froglet
fun nobody(): Access
```

**Example**

```froglet
nobody();
```

**Failure behavior**

The anonymous context has no roles. A rule allowing everyone can still pass.

### `lily.app.access.about`

The same person and roles, asked about another object.

**Signature**

```froglet
fun about(a: Access, subject: String): Access
```

**Example**

```froglet
about(viewer, "doc-99");
```

**Failure behavior**

An empty subject clears the object context. The caller must supply a meaningful id.

### `lily.app.access.hasRole`

Test for an exact role name in the current context.

**Signature**

```froglet
fun hasRole(a: Access, name: String): Bool
```

**Example**

```froglet
hasRole(viewer, "editor");
```

**Failure behavior**

Missing or differently cased roles return false.

### `lily.app.access.everyone`

The rule everyone passes (a window or a section with no `requires`).

**Signature**

```froglet
fun everyone(): Rule
```

**Example**

```froglet
everyone();
```

**Failure behavior**

Always allows access, including for anonymous contexts.

### `lily.app.access.role`

Passes the people who have the role.

**Signature**

```froglet
fun role(name: String): Rule
```

**Example**

```froglet
role("editor");
```

**Failure behavior**

An unknown role simply fails membership when evaluated.

### `lily.app.access.check`

Passes when the predicate says so; `name` is how `describe` shows it.

**Signature**

```froglet
fun check(predicate: fun(Access): Bool, name: String): Rule
```

**Example**

```froglet
check(ownsDocument, "ownsDocument");
```

**Failure behavior**

The supplied callback runs during evaluation. Its errors propagate.

### `lily.app.access.allOf`

Combine two rules that must both allow the operation.

**Signature**

```froglet
fun allOf(a: Rule, b: Rule): Rule
```

**Example**

```froglet
allOf(role("editor"), owns);
```

**Failure behavior**

Returns false if a required child rule fails.

### `lily.app.access.anyOf`

Permit either of two authorization rules.

**Signature**

```froglet
fun anyOf(a: Rule, b: Rule): Rule
```

**Example**

```froglet
anyOf(role("admin"), owns);
```

**Failure behavior**

Returns false when neither child allows the operation.

### `lily.app.access.not`

Negate the result of a rule.

**Signature**

```froglet
fun not(inner: Rule): Rule
```

**Example**

```froglet
not(role("guest"));
```

**Failure behavior**

Inverting membership also matches users without roles. Add a positive requirement where needed.

### `lily.app.access.allows`

Whether `a` passes `rule`.

**Signature**

```froglet
fun allows(rule: Rule, a: Access): Bool
```

**Example**

```froglet
allows(rule, viewer);
```

**Failure behavior**

A denied rule returns false. Errors from custom predicates propagate.

### `lily.app.access.describe`

The rule as an app file writes it: `admin && isOwner(project)`, `!(guest || banned)`.

**Signature**

```froglet
fun describe(rule: Rule): String
```

**Example**

```froglet
describe(rule);
```

**Failure behavior**

This describes the rule tree without evaluating a user or calling its predicates.

## `lily.app.access.Rule`

Module `lily.app.access` · `app/access.flet`

### `lily.app.access.Rule.predicate`

Evaluate the predicate callback stored in a rule.

**Signature**

```froglet
predicate: fun(Access): Bool
```

**Example**

```froglet
rule.predicate(viewer);
```

**Failure behavior**

Application predicate failures propagate. Call allows to interpret composite and role rules.

## `lily.app.bridge`

Module `lily.app.bridge` · `app/bridge.flet`

### `lily.app.bridge.newHub`

A hub nobody listens to yet.

**Signature**

```froglet
fun newHub(): Hub
```

**Example**

```froglet
newHub();
```

**Failure behavior**

A fresh hub has no listeners and no deliveries.

### `lily.app.bridge.listen`

The module `module` hears what the host sends it, and what it broadcasts.

**Signature**

```froglet
fun listen(hub: Hub, module: String, receive: fun(HostMessage): Void)
```

**Example**

```froglet
listen(hub, "outline", receive);
```

**Failure behavior**

Registration appends a listener. Repeated registration may deliver more than once.

### `lily.app.bridge.deliver`

A message to one module (`to`), or to every one the app carries (`to` empty): how many modules it was for. A
module the app does not carry receives nothing, so a message never reaches code the app did not declare.

**Signature**

```froglet
fun deliver(hub: Hub, plugins: List<PluginInfo>, to: String, message: HostMessage): Int
```

**Example**

```froglet
deliver(hub, plugins, "outline", HostMessage.Focus("title"));
```

**Failure behavior**

An undeclared target gets zero deliveries. Exceptions from listeners propagate. The count measures matching modules.

### `lily.app.bridge.request`

A module's `RequestOverlay`, through the stack: the window's rule decides. Fine, or why it was not opened.

**Signature**

```froglet
fun request(stack: Stack, from: PluginInfo, message: ModuleMessage, focus: String): AppError
```

**Example**

```froglet
request(stack, plugin, message, "sidebar");
```

**Failure behavior**

Returns an AppError for a rejected overlay. Messages other than RequestOverlay return Fine without a stack change.

### `lily.app.bridge.moduleMessageName`

The message's name, as the host's log or a module over a wire (wasm, process) writes it.

**Signature**

```froglet
fun moduleMessageName(message: ModuleMessage): String
```

**Example**

```froglet
moduleMessageName(ModuleMessage.OpenFile("notes.flet"));
```

**Failure behavior**

The typed variant determines the name. The payload is not validated here.

### `lily.app.bridge.hostMessageName`

Return the protocol name for a host message.

**Signature**

```froglet
fun hostMessageName(message: HostMessage): String
```

**Example**

```froglet
hostMessageName(HostMessage.Locale("en"));
```

**Failure behavior**

Each declared variant has a wire name. No transport operation occurs.

### `lily.app.bridge.moduleMessage`

A module's message read from the wire: its name and its arguments; null when the name is unknown.

**Signature**

```froglet
fun moduleMessage(name: String, first: String, second: String): ModuleMessage?
```

**Example**

```froglet
moduleMessage("request-overlay", "Settings", "Theme");
```

**Failure behavior**

An unknown message name returns null. Check the target when handling the message.

### `lily.app.bridge.hostWire`

A host message as it travels to a module that is a page of its own, in an iframe of the host's page (a Froglet
page: the host routes the module's channel `frame:<the iframe's id>`, the module answers by `post`), the same text
on the web and natively (LilyFrame's FrogLight): `{"lily":1,"type":"theme","value":"dark"}`.

**Signature**

```froglet
fun hostWire(message: HostMessage): String
```

**Example**

```froglet
hostWire(HostMessage.Select("node-7"));
```

**Failure behavior**

Encoding supplies a versioned JSON envelope. The receiver must still recognize that version.

### `lily.app.bridge.moduleWire`

A module's message from the wire, `{"lily":1,"type":"selection-changed","value":"n3"}` (a `request-overlay` with
its `"section"` too), as `moduleMessage` reads it; null when it is not JSON, not of this wire, or of no known type.

**Signature**

```froglet
fun moduleWire(payload: String): ModuleMessage?
```

**Example**

```froglet
moduleWire("{\"lily\":1,\"type\":\"open-file\",\"value\":\"notes.flet\"}");
```

**Failure behavior**

Returns null on invalid JSON, an incompatible envelope or an unknown message type.

## `lily.app.bridge.Listener`

Module `lily.app.bridge` · `app/bridge.flet`

### `lily.app.bridge.Listener.receive`

Deliver one host event to this listener.

**Signature**

```froglet
receive: fun(HostMessage): Void
```

**Example**

```froglet
listener.receive(HostMessage.Theme("dark"));
```

**Failure behavior**

Callback errors propagate to the sender.

## `lily.app.check`

Module `lily.app.check` · `app/check.flet`

### `lily.app.check.hickLimit`

More entries than this in one menu is LF7001 (Hick's law: the time to choose grows with the number of choices).

**Signature**

```froglet
fun hickLimit(): Int
```

**Example**

```froglet
hickLimit();
```

**Failure behavior**

The threshold is a lint policy. Reaching it does not prevent rendering.

### `lily.app.check.predicates`

The predicates a rule calls (kind 2, or a bare name that is not a role), each once.

**Signature**

```froglet
fun predicates(app: AppDecl): List<String>
```

**Example**

```froglet
predicates(app);
```

**Failure behavior**

A declaration with no custom conditions can yield an empty list. Resolve names against actual imports separately.

### `lily.app.check.check`

The diagnostics of an app's declaration, after it was read.

**Signature**

```froglet
fun check(app: AppDecl, diags: List<Diag>)
```

**Example**

```froglet
check(app, diagnostics);
```

**Failure behavior**

Appends diagnostics in place. Inspect their severity before generating files.

## `lily.app.color`

Module `lily.app.color` · `app/color.flet`

### `lily.app.color.fixed`

`value` with `places` decimals, without trailing zeros past the first.

**Signature**

```froglet
fun fixed(value: Float, places: Int): String
```

**Example**

```froglet
fixed(0.625, 3);
```

**Failure behavior**

Use a nonnegative precision. Shorter precision rounds the displayed value.

### `lily.app.color.parseHex`

"#rgb" or "#rrggbb"; null for anything else.

**Signature**

```froglet
fun parseHex(text: String): Rgb?
```

**Example**

```froglet
parseHex("#206747");
```

**Failure behavior**

A missing hash, invalid digit or length other than three or six hex digits after the hash gives null.

### `lily.app.color.toOklch`

sRGB to OKLCH (Björn Ottosson's OKLab, in polar form).

**Signature**

```froglet
fun toOklch(rgb: Rgb): Oklch
```

**Example**

```froglet
toOklch(rgb);
```

**Failure behavior**

Hue is not significant for a neutral color. Supply normalized sRGB channels.

### `lily.app.color.toRgb`

OKLCH to sRGB, possibly outside the gamut (see `fit`).

**Signature**

```froglet
fun toRgb(color: Oklch): Rgb
```

**Example**

```froglet
toRgb(accent);
```

**Failure behavior**

The result can be outside the sRGB gamut. Check inGamut before displaying it.

### `lily.app.color.fit`

The colour in the sRGB gamut closest in look: same lightness and hue, chroma lowered until it fits.

**Signature**

```froglet
fun fit(color: Oklch): Rgb
```

**Example**

```froglet
fit(accent);
```

**Failure behavior**

Very saturated inputs can lose chroma when mapped into gamut.

### `lily.app.color.luminance`

The relative luminance of WCAG 2.

**Signature**

```froglet
fun luminance(rgb: Rgb): Float
```

**Example**

```froglet
luminance(rgb);
```

**Failure behavior**

Use an in-gamut RGB value. The computation does not correct invalid inputs.

### `lily.app.color.contrast`

WCAG 2's contrast ratio, 1 to 21, of two colours as they are shown (after rounding to 8 bits).

**Signature**

```froglet
fun contrast(a: Rgb, b: Rgb): Float
```

**Example**

```froglet
contrast(ink, paper);
```

**Failure behavior**

Identical luminance yields a ratio of one. Compare the result against the application's target.

### `lily.app.color.parseColor`

Reads a theme's base colour: "#rrggbb" or "oklch(L C H)"; null when it is neither.

**Signature**

```froglet
fun parseColor(text: String): Oklch?
```

**Example**

```froglet
parseColor("oklch(0.6 0.1 150)");
```

**Failure behavior**

Unsupported or malformed color notation yields null.

### `lily.app.color.parseNumber`

"0.62", "265", "12.5" (a percentage is not read).

**Signature**

```froglet
fun parseNumber(text: String): Float?
```

**Example**

```froglet
parseNumber("0.625");
```

**Failure behavior**

Malformed decimal text yields null. A missing number is distinct from zero.

### `lily.app.color.tokenNames`

The names of a theme's colour tokens, as `theme { dark { … } }` may write them.

**Signature**

```froglet
fun tokenNames(): List<String>
```

**Example**

```froglet
tokenNames();
```

**Failure behavior**

Returns the built-in vocabulary. Application-defined names require separate bookkeeping.

### `lily.app.color.derive`

The light and dark palettes of a base colour.

**Signature**

```froglet
fun derive(base: Oklch): List<Palette>
```

**Example**

```froglet
derive(accent);
```

**Failure behavior**

Use a parsed base color. Out-of-gamut colors can be adjusted as the palettes are built.

### `lily.app.color.lightOf`

The light palette of a base colour, before the contrast pass (`settle`).

**Signature**

```froglet
fun lightOf(base: Oklch): Palette
```

**Example**

```froglet
lightOf(accent);
```

**Failure behavior**

Colors may shift during gamut fitting. Verify contrast after overriding individual tokens.

### `lily.app.color.darkOf`

The dark palette of a base colour — the light one's, or a base of its own — before the contrast pass.

**Signature**

```froglet
fun darkOf(base: Oklch): Palette
```

**Example**

```froglet
darkOf(accent);
```

**Failure behavior**

Custom overrides can change contrast. Recheck the palette after changing swatches.

### `lily.app.color.settle`

The contrast pass: every pair a person reads reaches WCAG AA, by moving the derived swatch of the pair (a pinned
one stays, and a pair it cannot reach is a failure).

**Signature**

```froglet
fun settle(palette: Palette)
```

**Example**

```froglet
settle(palette);
```

**Failure behavior**

Pinned colors may leave a target unmet. Inspect the palette's contrast pairs after settling.

## `lily.app.color.Oklch`

Module `lily.app.color` · `app/color.flet`

### `lily.app.color.Oklch.init`

A colour in OKLCH: lightness 0..1, chroma 0..~0.4, hue in degrees.

**Signature**

```froglet
Oklch(l: Float, c: Float, h: Float)
```

**Example**

```froglet
Oklch(0.7, 0.12, 240.0);
```

**Failure behavior**

A valid color can lie outside the display gamut. Check the converted color before choosing a contrast pair.

### `lily.app.color.Oklch.withL`

Return a new color with a different lightness.

**Signature**

```froglet
fun withL(l: Float): Oklch
```

**Example**

```froglet
accent.withL(0.7);
```

**Failure behavior**

The requested lightness may be outside the display gamut. Use fit before display.

### `lily.app.color.Oklch.withC`

Keep lightness and hue while replacing chroma.

**Signature**

```froglet
fun withC(c: Float): Oklch
```

**Example**

```froglet
accent.withC(0.12);
```

**Failure behavior**

High chroma can fall outside sRGB. Fit the resulting color before display.

### `lily.app.color.Oklch.text`

Format the coordinates as an OKLCH color string.

**Signature**

```froglet
fun text(): String
```

**Example**

```froglet
accent.text();
```

**Failure behavior**

Formatting rounds coordinates. Keep the original value for calculations.

## `lily.app.color.Pair`

Module `lily.app.color` · `app/color.flet`

### `lily.app.color.Pair.init`

A pair that must be legible: the colour in front, the one behind, and the ratio it needs.

**Signature**

```froglet
Pair(front: String, back: String, need: Float)
```

**Example**

```froglet
Pair("ink", "paper", 4.5);
```

**Failure behavior**

The constructor names the two tokens. Validate both names against the palette before interpreting the ratio.

## `lily.app.color.Palette`

Module `lily.app.color` · `app/color.flet`

### `lily.app.color.Palette.init`

One theme: its swatches, and the pairs measured once they are final.

**Signature**

```froglet
Palette(mode: String)
```

**Example**

```froglet
Palette("dark");
```

**Failure behavior**

A new palette has no contrast pairs until you register them.

### `lily.app.color.Palette.put`

Store a swatch under a palette token name.

**Signature**

```froglet
fun put(name: String, color: Oklch)
```

**Example**

```froglet
palette.put("primary", accent);
```

**Failure behavior**

An existing name is replaced. Use pin to preserve a user override during adjustment.

### `lily.app.color.Palette.pin`

A swatch the app file wrote: it replaces the derived one, and the contrast pass does not move it.

**Signature**

```froglet
fun pin(name: String, color: Oklch)
```

**Example**

```froglet
palette.pin("primary", accent);
```

**Failure behavior**

A pinned color may prevent automatic contrast adjustment. Inspect final ratios.

### `lily.app.color.Palette.get`

Look up the swatch for a token.

**Signature**

```froglet
fun get(name: String): Swatch
```

**Example**

```froglet
palette.get("primary");
```

**Failure behavior**

A missing name produces a black fallback swatch. Check tokenNames when validating input.

### `lily.app.color.Palette.ensure`

Moves `front`'s lightness, away from `back`, by small steps until the pair reaches `need`; records the pair.

**Signature**

```froglet
fun ensure(front: String, back: String, need: Float)
```

**Example**

```froglet
palette.ensure("ink", "paper", 4.5);
```

**Failure behavior**

Pinned colors or gamut limits can constrain adjustment. Inspect the recorded ratio.

### `lily.app.color.Palette.ensurePrimary`

The primary colour moves until its label (onPrimary) reaches 4.5:1 on it.

**Signature**

```froglet
fun ensurePrimary()
```

**Example**

```froglet
palette.ensurePrimary();
```

**Failure behavior**

Pinned primary colors may limit adjustment. Inspect the resulting pairs.

### `lily.app.color.Palette.ensureBehind`

Moves the colour behind (`back`), away from `front`, until the pair reaches `need`.

**Signature**

```froglet
fun ensureBehind(back: String, front: String, need: Float)
```

**Example**

```froglet
palette.ensureBehind("paper", "ink", 4.5);
```

**Failure behavior**

Use existing swatches and verify the resulting ratio when colors are pinned.

## `lily.app.color.Rgb`

Module `lily.app.color` · `app/color.flet`

### `lily.app.color.Rgb.init`

A colour in sRGB, each channel 0..1.

**Signature**

```froglet
Rgb(r: Float, g: Float, b: Float)
```

**Example**

```froglet
Rgb(0.1, 0.2, 0.3);
```

**Failure behavior**

Use consistent normalized channel values for contrast calculations.

### `lily.app.color.Rgb.inGamut`

Check whether the converted channels fit in sRGB.

**Signature**

```froglet
fun inGamut(): Bool
```

**Example**

```froglet
rgb.inGamut();
```

**Failure behavior**

Out-of-range channels yield false. This test leaves the color unchanged.

### `lily.app.color.Rgb.hex`

"#rrggbb", each channel rounded and clamped.

**Signature**

```froglet
fun hex(): String
```

**Example**

```froglet
rgb.hex();
```

**Failure behavior**

Channel rounding loses precision. Fit colors before exporting them.

## `lily.app.color.Swatch`

Module `lily.app.color` · `app/color.flet`

### `lily.app.color.Swatch.init`

A named colour of a theme.

**Signature**

```froglet
Swatch(name: String, color: Oklch)
```

**Example**

```froglet
Swatch("ink", ink);
```

**Failure behavior**

Use an unambiguous token name within each palette.

## `lily.app.generate`

Module `lily.app.generate` · `app/generate.flet`

### `lily.app.generate.capitalized`

"admin" -> "Admin".

**Signature**

```froglet
fun capitalized(name: String): String
```

**Example**

```froglet
capitalized("editor");
```

**Failure behavior**

An empty name stays empty. This helper does not validate identifiers.

### `lily.app.generate.lowered`

"Settings" -> "settings".

**Signature**

```froglet
fun lowered(name: String): String
```

**Example**

```froglet
lowered("Settings");
```

**Failure behavior**

An empty name stays empty. Handle name collisions separately.

### `lily.app.generate.importedNames`

The names an import line brings: `import a.b.{X, Y};` -> [X, Y].

**Signature**

```froglet
fun importedNames(line: String): List<String>
```

**Example**

```froglet
importedNames("import access.{owns, edits};");
```

**Failure behavior**

Only recognized import syntax contributes names. Check unresolved references after generation.

### `lily.app.generate.emitModel`

model.fletx.

**Signature**

```froglet
fun emitModel(app: AppDecl, predicateImports: List<String>, from: String, module: String, plugins: List<PluginDecl>): String
```

**Example**

```froglet
emitModel(app, imports, "app.flet", "gen", plugins);
```

**Failure behavior**

Check declaration and plugin diagnostics first. Invalid references can fail in the generated program.

### `lily.app.generate.emitView`

view.fletx.

**Signature**

```froglet
fun emitView(app: AppDecl, viewImports: List<String>, from: String, module: String, plugins: List<PluginDecl>): String
```

**Example**

```froglet
emitView(app, imports, "app.flet", "gen", plugins);
```

**Failure behavior**

Missing component imports can surface when compiling the generated view. The emitter does not load the components.

### `lily.app.generate.emitTheme`

Render the generated theme stylesheet from palettes, base color and frame overrides.

**Signature**

```froglet
fun emitTheme(palettes: List<Palette>, base: String, from: String, frame: List<ThemeToken>): String
```

**Example**

```froglet
emitTheme(palettes, "#206747", "app.flet", frame);
```

**Failure behavior**

Supply validated theme values. The emitter returns text and does not check the resulting stylesheet.

## `lily.app.host`

Module `lily.app.host` · `app/host.fletx`

### `lily.app.host.focusedId`

The id of the element that has the focus, giving it one if it has none ("" for none).

**Signature**

```froglet
fun focusedId(): String
```

**Example**

```froglet
focusedId();
```

**Failure behavior**

No focused element gives an empty string. Store it before changing focus.

### `lily.app.host.windowId`

Generate the DOM id for an overlay window.

**Signature**

```froglet
fun windowId(name: String): String
```

**Example**

```froglet
windowId("Settings");
```

**Failure behavior**

Names must be unique within the layer to avoid duplicate DOM ids.

### `lily.app.host.refresh`

Tells the views that the stack changed, and the browser's history when `installHistory` runs.

**Signature**

```froglet
fun refresh(stack: Stack)
```

**Example**

```froglet
refresh(stack);
```

**Failure behavior**

Refresh does not validate overlay definitions. Check the stack operation first.

### `lily.app.host.installHistory`

Ties the stack to the browser's history: the page's fragment is the stack's address (demo.html#/parametres/facturation, which any static server serves and a reload keeps), a link to one opens its windows, and Back closes the window on top. Only in a browser (`platform.isWeb()`): LilyFrame's host keeps no history yet (its windows close with Escape, ✕ and the scrim, as before).

**Signature**

```froglet
fun installHistory(stack: Stack)
```

**Example**

```froglet
installHistory(stack);
```

**Failure behavior**

Use in a browser host with history support. Invalid addresses can fail restoration.

### `lily.app.host.opened`

After a window opened (or failed to): draws it and focuses it. What failed is logged, and false is returned.

**Signature**

```froglet
fun opened(stack: Stack, result: AppError): Bool
```

**Example**

```froglet
opened(stack, result);
```

**Failure behavior**

On a stack error this logs the problem and returns false. Skip success effects.

### `lily.app.host.close`

Closes the window on top with `result`, and gives the focus back.

**Signature**

```froglet
fun close(stack: Stack, result: String)
```

**Example**

```froglet
close(stack, "cancel");
```

**Failure behavior**

An empty stack is ignored. A removed trigger may no longer be focusable.

### `lily.app.host.select`

Moves the sheet on top to another of its sections, and keeps the focus on its entry in the menu.

**Signature**

```froglet
fun select(stack: Stack, section: String)
```

**Example**

```froglet
select(stack, "Account");
```

**Failure behavior**

Invalid section changes are logged. Focus moves only on success.

### `lily.app.host.follow`

Rebuilds the stack from an address: a link opened, a step of the history come back to.

**Signature**

```froglet
fun follow(stack: Stack, path: String): Bool
```

**Example**

```froglet
follow(stack, "/settings/account");
```

**Failure behavior**

Returns false and logs a restore failure. The layer is refreshed even after an error.

### `lily.app.host.matches`

"Ctrl+K", "Meta+K", "Ctrl+Shift+P": whether the key event is that shortcut. Ctrl also matches ⌘ on a Mac.

**Signature**

```froglet
fun matches(e: Event, shortcut: String): Bool
```

**Example**

```froglet
matches(event, "Ctrl+K");
```

**Failure behavior**

A different key or modifier combination gives false.

### `lily.app.host.installKeys`

Listens to the keyboard: Escape, Tab, the palette's shortcut and its arrows.

**Signature**

```froglet
fun installKeys(stack: Stack, views: Views, palette: String, shortcut: String)
```

**Example**

```froglet
installKeys(stack, views, "Search", "Ctrl+K");
```

**Failure behavior**

Register once per host. A missing palette cannot be opened by the shortcut.

### `lily.app.host.commands`

What the person may open, filtered by `query` (every word must appear, case aside).

**Signature**

```froglet
fun commands(stack: Stack, views: Views, query: String): List<Command>
```

**Example**

```froglet
commands(stack, views, "account");
```

**Failure behavior**

An unmatched query or insufficient access can leave the list empty.

### `lily.app.host.Layer`

The layer that holds the windows; put it once, last, in the app's root.

**Signature**

```froglet
fun Layer(stack: Stack, views: Views): Node
```

**Example**

```froglet
Layer(stack, views);
```

**Failure behavior**

Render inside a DOM host. Failures in app style and content callbacks propagate.

## `lily.app.host.Views`

Module `lily.app.host` · `app/host.fletx`

### `lily.app.host.Views.style`

Look up the host style for a slot and its variants.

**Signature**

```froglet
style: fun(String, Bool, String): Style
```

**Example**

```froglet
views.style("layer", false, "");
```

**Failure behavior**

Choose a slot defined by the active theme. A missing mapping is handled by the supplied callback.

### `lily.app.host.Views.section`

Render one named sheet section.

**Signature**

```froglet
section: fun(String, String): Node
```

**Example**

```froglet
views.section("Settings", "Account");
```

**Failure behavior**

Check access before rendering. Unknown names depend on the generated dispatcher.

### `lily.app.host.Views.content`

Build the body of a dialog or drawer.

**Signature**

```froglet
content: fun(String): Node
```

**Example**

```froglet
views.content("Confirm");
```

**Failure behavior**

An unknown overlay is handled by the application renderer.

### `lily.app.host.Views.text`

Translate a key for the current locale.

**Signature**

```froglet
text: fun(String): String
```

**Example**

```froglet
views.text("settings.title");
```

**Failure behavior**

Fallbacks for missing keys belong to the locale resolver.

### `lily.app.host.Views.openByName`

Dispatch a palette selection to the app.

**Signature**

```froglet
openByName: fun(String, String): Bool
```

**Example**

```froglet
views.openByName("Settings", "Account");
```

**Failure behavior**

Check the returned Boolean before updating selection. Access checks can deny the request.

## `lily.app.hoststyle`

Module `lily.app.hoststyle` · `app/hoststyle.flet`

### `lily.app.hoststyle.hostStyles`

The styles of the shell and the windows, written after the app's tokens in its theme.moss.

**Signature**

```froglet
fun hostStyles(): String
```

**Example**

```froglet
hostStyles();
```

**Failure behavior**

The host must include the returned stylesheet. No style is installed by calling this function.

## `lily.app.lint`

Module `lily.app.lint` · `app/lint.flet`

### `lily.app.lint.lines`

The lines of a text, without their line ends.

**Signature**

```froglet
fun lines(text: String): List<String>
```

**Example**

```froglet
lines("header\nbody");
```

**Failure behavior**

An empty line is still a source location. Keep indices aligned with the original input.

### `lily.app.lint.pixels`

"24px" -> 24, "2.5px" -> 2; -1 for anything else (percentages, auto, var()).

**Signature**

```froglet
fun pixels(value: String): Int
```

**Example**

```froglet
pixels("24px");
```

**Failure behavior**

Unrecognized units or malformed pixel counts return -1.

### `lily.app.lint.lintMoss`

Fitts's law over a `.moss` file.

**Signature**

```froglet
fun lintMoss(file: String, text: String, diags: List<Diag>)
```

**Example**

```froglet
lintMoss("page.moss", sheet, diagnostics);
```

**Failure behavior**

Findings are appended to diagnostics. Review their severity and source locations.

### `lily.app.lint.lintFletx`

Von Restorff over a `.fletx` file: more than one primary button in a component.

**Signature**

```froglet
fun lintFletx(file: String, text: String, diags: List<Diag>)
```

**Example**

```froglet
lintFletx("page.fletx", page, diagnostics);
```

**Failure behavior**

Findings are accumulated rather than thrown. Full semantic checks still require compilation.

## `lily.app.lower`

Module `lily.app.lower` · `app/lower.flet`

### `lily.app.lower.lowered`

The Froglet of `app Name { … }` (`text`, from its keyword to its closing brace; `file`, the name of its file), or,
when it is wrong, one line per error: `!line:column: LF2503: message`, counted from 1 in `text`.

**Signature**

```froglet
fun lowered(text: String, file: String): String
```

**Example**

```froglet
lowered("app Demo { }", "app.flet");
```

**Failure behavior**

Validation failures return diagnostic lines beginning with an exclamation mark. Do not write those lines as a generated model.

## `lily.app.lowering`

Compiler hook in `lowering.flet`. The package manifest registers this entry point. In an application, enable `features { lily.app = [lowering-code] }` and write `use lily.app;` before the app declaration.

### `lily.app.lowering.lowerApp`

Compiler entry point for the app construct. Pass just the construct and its source filename. Application code can call lily.app.lower.lowered directly.

**Signature**

```froglet
fun lowerApp(text: String, file: String): String
```

**Example**

```froglet
lowerApp("app Notes { roles { editor } }", "notes.flet");
```

**Failure behavior**

Invalid declarations return diagnostics beginning with ! and one-based source positions. Check the returned text before treating it as generated Froglet. Projects must allow the lowering-code feature.

## `lily.app.overlays`

Module `lily.app.overlays` · `app/overlays.flet`

### `lily.app.overlays.describeError`

Render the result of an overlay operation for a person.

**Signature**

```froglet
fun describeError(error: AppError): String
```

**Example**

```froglet
describeError(result);
```

**Failure behavior**

The Fine variant represents success. Use isFine for branching instead of comparing text.

### `lily.app.overlays.kindName`

Convert an overlay kind to its declaration spelling.

**Signature**

```froglet
fun kindName(kind: OverlayKind): String
```

**Example**

```froglet
kindName(OverlayKind.Sheet);
```

**Failure behavior**

The enum determines the name. Parse external values before constructing it.

### `lily.app.overlays.section`

Describe a named overlay section and its access rule.

**Signature**

```froglet
fun section(name: String, slug: String, titleKey: String, rule: Rule): SectionDef
```

**Example**

```froglet
section("Account", "account", "settings.account", everyone());
```

**Failure behavior**

Construction does not check uniqueness. Validate section names and slugs before declaration.

### `lily.app.overlays.overlay`

Build an overlay definition before adding sections or registering it.

**Signature**

```froglet
fun overlay(name: String, kind: OverlayKind, address: String, titleKey: String, rule: Rule): OverlayDef
```

**Example**

```froglet
overlay("Settings", OverlayKind.Sheet, "/settings", "settings.title", everyone());
```

**Failure behavior**

Address and name conflicts belong to declaration validation. This creates a definition only.

### `lily.app.overlays.newStack`

Create an overlay stack for the supplied identity.

**Signature**

```froglet
fun newStack(who: Access): Stack
```

**Example**

```froglet
newStack(nobody());
```

**Failure behavior**

The initial stack has no windows. Check isEmpty before top.

### `lily.app.overlays.declare`

Declares a window.

**Signature**

```froglet
fun declare(stack: Stack, def: OverlayDef)
```

**Example**

```froglet
declare(stack, settings);
```

**Failure behavior**

Ensure names and addresses are unique before registering definitions.

### `lily.app.overlays.who`

Read the active access context from a stack.

**Signature**

```froglet
fun who(stack: Stack): Access
```

**Example**

```froglet
who(stack);
```

**Failure behavior**

An anonymous stack returns the anonymous Access value, not a missing value.

### `lily.app.overlays.signIn`

Another person signs in: every window closes (what they may see is not what the last one could).

**Signature**

```froglet
fun signIn(stack: Stack, person: Access)
```

**Example**

```froglet
signIn(stack, access("ada", ["editor"]));
```

**Failure behavior**

Existing windows close as the identity changes. Their result callbacks can run.

### `lily.app.overlays.version`

Bumped at each change, for a view that redraws when it moves.

**Signature**

```froglet
fun version(stack: Stack): Int
```

**Example**

```froglet
version(stack);
```

**Failure behavior**

The number tracks mutations within this stack only. Do not compare versions across independent stacks.

### `lily.app.overlays.isEmpty`

Check whether there is a top entry to read.

**Signature**

```froglet
fun isEmpty(stack: Stack): Bool
```

**Example**

```froglet
isEmpty(stack);
```

**Failure behavior**

Returns true for a new stack or after all windows close.

### `lily.app.overlays.depth`

Count currently open windows.

**Signature**

```froglet
fun depth(stack: Stack): Int
```

**Example**

```froglet
depth(stack);
```

**Failure behavior**

An empty stack has depth zero.

### `lily.app.overlays.top`

The window on top; check `isEmpty` first.

**Signature**

```froglet
fun top(stack: Stack): Entry
```

**Example**

```froglet
top(stack);
```

**Failure behavior**

Reading an empty stack can cause an index error. Check isEmpty first.

### `lily.app.overlays.isFine`

Check whether a window operation succeeded.

**Signature**

```froglet
fun isFine(error: AppError): Bool
```

**Example**

```froglet
isFine(openWindow(stack, "Settings", "", "toolbar"));
```

**Failure behavior**

Any error variant yields false. Keep the result if you need to explain the rejection.

### `lily.app.overlays.find`

The place of the window named `name` among the declared ones, -1 when there is none.

**Signature**

```froglet
fun find(stack: Stack, name: String): Int
```

**Example**

```froglet
find(stack, "Settings");
```

**Failure behavior**

An unknown overlay returns -1. Check before indexing the definitions.

### `lily.app.overlays.sectionIndex`

Locate a section by name in a definition.

**Signature**

```froglet
fun sectionIndex(def: OverlayDef, name: String): Int
```

**Example**

```froglet
sectionIndex(settings, "Account");
```

**Failure behavior**

An unknown section returns -1.

### `lily.app.overlays.visibleSections`

The sections of `def` the person may see, in their declared order: the window's menu.

**Signature**

```froglet
fun visibleSections(stack: Stack, def: OverlayDef): List<SectionDef>
```

**Example**

```froglet
visibleSections(stack, settings);
```

**Failure behavior**

No permitted sections produces an empty list. Custom predicate errors propagate.

### `lily.app.overlays.mayOpen`

Whether the person may open the window.

**Signature**

```froglet
fun mayOpen(stack: Stack, def: OverlayDef): Bool
```

**Example**

```froglet
mayOpen(stack, settings);
```

**Failure behavior**

Returns false when the applicable rules prevent opening. A custom access predicate may throw.

### `lily.app.overlays.openWindow`

Opens `name` on top, at `section` ("" for its first visible one), remembering the focused element.

**Signature**

```froglet
fun openWindow(stack: Stack, name: String, section: String, returnFocus: String): AppError
```

**Example**

```froglet
openWindow(stack, "Settings", "Account", "toolbar");
```

**Failure behavior**

Check the AppError for UnknownOverlay, UnknownSection or Denied. Reopening an existing window moves it to the top.

### `lily.app.overlays.askWindow`

Opens a dialog with its message; `onClose` receives the value it closes with ("" when dismissed).

**Signature**

```froglet
fun askWindow(stack: Stack, name: String, payload: String, returnFocus: String, onClose: fun(String): Void): AppError
```

**Example**

```froglet
askWindow(stack, "Confirm", "Remove note?", "delete", receive);
```

**Failure behavior**

Check the opening result before waiting for a callback. An unknown or denied window cannot provide a new result.

### `lily.app.overlays.selectSection`

Moves the top window to another of its sections.

**Signature**

```froglet
fun selectSection(stack: Stack, section: String): AppError
```

**Example**

```froglet
selectSection(stack, "Account");
```

**Failure behavior**

Unknown or denied sections produce an AppError. With no open window the result is Fine.

### `lily.app.overlays.closeTop`

Closes the top window with `result` (what a dialog gives back): its `onClose` runs, and the id of the element to
focus again is returned ("" when nothing was open).

**Signature**

```froglet
fun closeTop(stack: Stack, result: String): String
```

**Example**

```froglet
closeTop(stack, "accepted");
```

**Failure behavior**

An empty stack returns an empty focus id. Closing can run application callbacks.

### `lily.app.overlays.closeAll`

Closes every window, top first; the element to focus again.

**Signature**

```froglet
fun closeAll(stack: Stack): String
```

**Example**

```froglet
closeAll(stack);
```

**Failure behavior**

An empty stack needs no work. A result handler can still throw during a close.

### `lily.app.overlays.address`

The address of the highest addressed window, with its section's segment; the base when none has one.

**Signature**

```froglet
fun address(stack: Stack): String
```

**Example**

```froglet
address(stack);
```

**Failure behavior**

Falls back to the stack's base when no visible entry has an address.

### `lily.app.overlays.restore`

Rebuilds the stack from an address (a link opened, Back): the windows above go, and the addressed window opens
at the section the address names. The base closes everything.

**Signature**

```froglet
fun restore(stack: Stack, path: String): AppError
```

**Example**

```froglet
restore(stack, "/settings/account");
```

**Failure behavior**

Check the returned AppError for an unknown path, unrecognized section or permission denial.

### `lily.app.overlays.describeStack`

The stack as text, bottom first: "Settings/Billing > Confirm".

**Signature**

```froglet
fun describeStack(stack: Stack): String
```

**Example**

```froglet
describeStack(stack);
```

**Failure behavior**

Treat this diagnostic text as a display value. Persist the address instead.

### `lily.app.overlays.nextFocus`

The element Tab (or Shift+Tab with `backwards`) moves the focus to inside a window whose focusable elements are
`ids`, in order: the focus wraps around and never leaves. From an element outside the window it goes to the first
(the last backwards).

**Signature**

```froglet
fun nextFocus(ids: List<String>, current: String, backwards: Bool): String
```

**Example**

```froglet
nextFocus(["save", "cancel"], "save", false);
```

**Failure behavior**

An empty focus list returns an empty string.

## `lily.app.overlays.Entry`

Module `lily.app.overlays` · `app/overlays.flet`

### `lily.app.overlays.Entry.onClose`

Deliver the result to the code that opened this window.

**Signature**

```froglet
onClose: fun(String): Void
```

**Example**

```froglet
entry.onClose("accepted");
```

**Failure behavior**

A callback may throw. Normally closeTop invokes it exactly once for the removed entry.

## `lily.app.plugins`

Module `lily.app.plugins` · `app/plugins.flet`

### `lily.app.plugins.typeNameOf`

"kassina.reglages" -> "KassinaReglages"; "Notes" stays. Parts are split at '.', '-' and '_'.

**Signature**

```froglet
fun typeNameOf(id: String): String
```

**Example**

```froglet
typeNameOf("editor.outline");
```

**Failure behavior**

Distinct ids may normalize to similar names. Validate generated identifiers for collisions.

### `lily.app.plugins.readPlugin`

Reads one lily.plugin.toml.

**Signature**

```froglet
fun readPlugin(text: String, file: String, folder: String, diags: List<Diag>): PluginDecl
```

**Example**

```froglet
readPlugin(text, "plugin.toml", "outline", diagnostics);
```

**Failure behavior**

Malformed or unsupported metadata appends diagnostics. Check them before using the declaration.

### `lily.app.plugins.merge`

Checks each plugin against the app and the others, then adds its windows and sections to the app, so that
lily.app.check sees one app. What is wrong is reported in the plugin's file.

**Signature**

```froglet
fun merge(app: AppDecl, plugins: List<PluginDecl>, diags: List<Diag>)
```

**Example**

```froglet
merge(app, plugins, diagnostics);
```

**Failure behavior**

Inspect diagnostics for conflicting declarations before emitting an application model.

## `lily.app.plural`

Module `lily.app.plural` · `app/plural.flet`

### `lily.app.plural.category`

"zero", "one", "two", "few", "many" or "other".

**Signature**

```froglet
fun category(locale: String, n: Int): String
```

**Example**

```froglet
category("en", 2);
```

**Failure behavior**

An unrecognized locale falls back to the default plural rule.

### `lily.app.plural.categories`

The categories a language uses, "other" last: what a plural message of that language must cover.

**Signature**

```froglet
fun categories(locale: String): List<String>
```

**Example**

```froglet
categories("en");
```

**Failure behavior**

An unrecognized locale uses the default one and other categories.

## `lily.app.strings`

Module `lily.app.strings` · `app/strings.flet`

### `lily.app.strings.parseMessage`

Parse literals, argument references and branching message clauses.

**Signature**

```froglet
fun parseMessage(text: String): Message
```

**Example**

```froglet
parseMessage("Hello {name}");
```

**Failure behavior**

Check the returned message's error field before using its parsed parts.

### `lily.app.strings.argsOf`

The arguments of a message, in order of first use; a plural's argument is an Int.

**Signature**

```froglet
fun argsOf(parts: List<Part>, out: List<Arg>)
```

**Example**

```froglet
argsOf(message.parts, arguments);
```

**Failure behavior**

Supply an output list for accumulation. Inspect the message error before walking its parts.

### `lily.app.strings.functionName`

"Settings.Billing" -> "settingsBilling"; "lily.close" -> "lilyClose".

**Signature**

```froglet
fun functionName(key: String): String
```

**Example**

```froglet
functionName("notes.title");
```

**Failure behavior**

Check generated names for collisions when several keys normalize similarly.

### `lily.app.strings.literal`

A Froglet string literal of `text`.

**Signature**

```froglet
fun literal(text: String): String
```

**Example**

```froglet
literal("Tea & toast");
```

**Failure behavior**

The result is a Froglet source literal. Use a separate encoder for other output formats.

### `lily.app.strings.checkStrings`

Checks the locales against each other and against the keys the app needs.

**Signature**

```froglet
fun checkStrings(files: List<LocaleFile>, required: List<String>, diags: List<Diag>): Strings
```

**Example**

```froglet
checkStrings(locales, ["notes.title"], diagnostics);
```

**Failure behavior**

Missing translations and inconsistent message arguments are reported through diagnostics.

### `lily.app.strings.emitStrings`

strings.fletx: the current locale as shared state, one function per key, and `text(key)` for the host.

**Signature**

```froglet
fun emitStrings(strings: Strings, generatedFrom: String): String
```

**Example**

```froglet
emitStrings(strings, "locales");
```

**Failure behavior**

Resolve errors from checkStrings first. This emitter does not run the generated functions.

## `lily.app.strings.Arg`

Module `lily.app.strings` · `app/strings.flet`

### `lily.app.strings.Arg.init`

An argument of a key: its name and its type in Froglet (String or Int).

**Signature**

```froglet
Arg(name: String, type: String)
```

**Example**

```froglet
Arg("count", "Int");
```

**Failure behavior**

Check type and spelling across locales before generating calls.

## `lily.app.strings.Case`

Module `lily.app.strings` · `app/strings.flet`

### `lily.app.strings.Case.init`

A selector and the nested message to render for it.

**Signature**

```froglet
Case(selector: String)
```

**Example**

```froglet
Case("other");
```

**Failure behavior**

An empty branch renders no fragments. Add a fallback for unmatched values.

## `lily.app.strings.LocaleFile`

Module `lily.app.strings` · `app/strings.flet`

### `lily.app.strings.LocaleFile.init`

A locale's file, as read: its keys and messages in order, and where it is.

**Signature**

```froglet
LocaleFile(locale: String, file: String)
```

**Example**

```froglet
LocaleFile("en", "en.toml");
```

**Failure behavior**

Construction stores metadata. Report file and parse errors when loading translations.

### `lily.app.strings.LocaleFile.message`

Read the localized message associated with a key.

**Signature**

```froglet
fun message(key: String): String?
```

**Example**

```froglet
locale.message("notes.title");
```

**Failure behavior**

A missing key returns null.

## `lily.app.strings.Part`

Module `lily.app.strings` · `app/strings.flet`

### `lily.app.strings.Part.init`

0 text, 1 an argument, 2 a plural, 3 a select, 4 the number of the plural around (#).

**Signature**

```froglet
Part(kind: Int, text: String)
```

**Example**

```froglet
Part(partKind, "Hello");
```

**Failure behavior**

Use the parser's fragment kind. A mismatched kind changes how this part is rendered.

## `lily.app.syntax`

Module `lily.app.syntax` · `app/syntax.flet`

### `lily.app.syntax.quote`

`text` as a JSON string literal.

**Signature**

```froglet
fun quote(text: String): String
```

**Example**

```froglet
quote("Notes");
```

**Failure behavior**

Quotes and escapes text for its target representation. Do not use the result as an identifier.

### `lily.app.syntax.titleOf`

The text key of a window's title: its own, else its name.

**Signature**

```froglet
fun titleOf(overlay: OverlayDecl): String
```

**Example**

```froglet
titleOf(settings);
```

**Failure behavior**

A computed key still needs a corresponding locale entry.

### `lily.app.syntax.sectionTitleOf`

The text key of a section's title: its own, else "Window.Section".

**Signature**

```froglet
fun sectionTitleOf(overlay: OverlayDecl, section: SectionDecl): String
```

**Example**

```froglet
sectionTitleOf(settings, account);
```

**Failure behavior**

Check the returned key against the selected locale before display.

### `lily.app.syntax.hasSections`

A sheet with sections (an enum of them in the code); a sheet without is one content, like a drawer.

**Signature**

```froglet
fun hasSections(overlay: OverlayDecl): Bool
```

**Example**

```froglet
hasSections(settings);
```

**Failure behavior**

A definition without sections yields false.

### `lily.app.syntax.tokenize`

The tokens of `text`; what cannot be read becomes a diagnostic.

**Signature**

```froglet
fun tokenize(text: String, diags: List<Diag>): List<Token>
```

**Example**

```froglet
tokenize("app Demo { }", diagnostics);
```

**Failure behavior**

Lexical errors are appended to diagnostics. Retain the terminal token when constructing a parser.

### `lily.app.syntax.slugOf`

"NotificationSettings" -> "notification-settings": a section's default address segment. An acronym stays one
word: "LoisUX" -> "lois-ux", "HTTPServeur" -> "http-serveur".

**Signature**

```froglet
fun slugOf(name: String): String
```

**Example**

```froglet
slugOf("AccountSettings");
```

**Failure behavior**

Check uniqueness after conversion, especially for similarly spelled names.

### `lily.app.syntax.parse`

Reads an app file's text.

**Signature**

```froglet
fun parse(text: String, file: String, diags: List<Diag>): AppDecl
```

**Example**

```froglet
parse(source, "app.flet", diagnostics);
```

**Failure behavior**

Inspect diagnostics even when an AppDecl is returned. Semantic validation is a separate step.

## `lily.app.syntax.Allow`

Module `lily.app.syntax` · `app/syntax.flet`

### `lily.app.syntax.Allow.init`

A waiver written before a declaration: `@allow(ux.hick, reason: "…")`.

**Signature**

```froglet
Allow(code: String, reason: String, line: Int)
```

**Example**

```froglet
Allow("APP01", "External declaration", 3);
```

**Failure behavior**

Only a matching diagnostic can be covered. Check that the reason is meaningful.

## `lily.app.syntax.Diag`

Module `lily.app.syntax` · `app/syntax.flet`

### `lily.app.syntax.Diag.init`

A diagnostic: what, why, how to fix it, and where.

**Signature**

```froglet
Diag(code: String, message: String, why: String, help: String, line: Int, column: Int)
```

**Example**

```froglet
Diag("APP01", "Unknown name", "Missing declaration", "Declare the name", 2, 5);
```

**Failure behavior**

Creating a diagnostic does not stop parsing. Add it to the diagnostic list before returning.

### `lily.app.syntax.Diag.render`

As a compiler writes it: `app.flet:12:5: error LF2503: …`, then `why:` and `help:` lines.

**Signature**

```froglet
fun render(): String
```

**Example**

```froglet
diagnostic.render();
```

**Failure behavior**

Rendering preserves the diagnostic. Check severity to decide whether generation can continue.

### `lily.app.syntax.Diag.json`

The versioned JSON form (D17), one object.

**Signature**

```froglet
fun json(): String
```

**Example**

```froglet
diagnostic.json();
```

**Failure behavior**

The result already contains JSON. Encoding it again would produce a quoted string.

## `lily.app.syntax.OverlayDecl`

Module `lily.app.syntax` · `app/syntax.flet`

### `lily.app.syntax.OverlayDecl.init`

Window definition before lowering to host code.

**Signature**

```froglet
OverlayDecl(name: String, kind: String, rule: RuleExpr, line: Int, column: Int)
```

**Example**

```froglet
OverlayDecl("Settings", "sheet", rule, 7, 1);
```

**Failure behavior**

A constructed declaration still needs validation of its address and sections.

## `lily.app.syntax.Param`

Module `lily.app.syntax` · `app/syntax.flet`

### `lily.app.syntax.Param.init`

A named parameter and its source type.

**Signature**

```froglet
Param(name: String, type: String)
```

**Example**

```froglet
Param("count", "Int");
```

**Failure behavior**

Type resolution is deferred. Report unknown names during validation.

## `lily.app.syntax.Parser`

Module `lily.app.syntax` · `app/syntax.flet`

### `lily.app.syntax.Parser.init`

Token cursor and diagnostic state shared by the grammar.

**Signature**

```froglet
Parser(tokens: List<Token>, diags: List<Diag>)
```

**Example**

```froglet
Parser(tokens, diagnostics);
```

**Failure behavior**

Use the complete lexer output and inspect diagnostics before generating code.

### `lily.app.syntax.Parser.peek`

Return the current token without consuming it.

**Signature**

```froglet
fun peek(): Token
```

**Example**

```froglet
parser.peek();
```

**Failure behavior**

Provide the token stream returned by tokenize, including its end marker.

### `lily.app.syntax.Parser.peekAt`

Inspect a token relative to the cursor.

**Signature**

```froglet
fun peekAt(offset: Int): Token
```

**Example**

```froglet
parser.peekAt(1);
```

**Failure behavior**

Lookahead beyond the stream returns the final token. Use nonnegative offsets.

### `lily.app.syntax.Parser.next`

Consume one token unless already at end of input.

**Signature**

```froglet
fun next(): Token
```

**Example**

```froglet
parser.next();
```

**Failure behavior**

At the terminal marker the cursor stops advancing.

### `lily.app.syntax.Parser.isPunct`

Test the current punctuation without advancing.

**Signature**

```froglet
fun isPunct(text: String): Bool
```

**Example**

```froglet
parser.isPunct("{");
```

**Failure behavior**

A different token returns false and leaves the cursor unchanged.

### `lily.app.syntax.Parser.isWord`

Test the current token against a declaration keyword.

**Signature**

```froglet
fun isWord(text: String): Bool
```

**Example**

```froglet
parser.isWord("theme");
```

**Failure behavior**

A nonmatching word returns false without consuming input.

### `lily.app.syntax.Parser.error`

Append a located error with its explanation and suggested fix.

**Signature**

```froglet
fun error(code: String, message: String, why: String, help: String, token: Token)
```

**Example**

```froglet
parser.error("LF2502", "Expected a color", "A theme needs a color", "Supply a hex value", parser.peek());
```

**Failure behavior**

This records a diagnostic. Call recover separately when the current construct cannot continue.

### `lily.app.syntax.Parser.describe`

Format a token for inclusion in a parser diagnostic.

**Signature**

```froglet
fun describe(token: Token): String
```

**Example**

```froglet
parser.describe(parser.peek());
```

**Failure behavior**

The end marker is described separately from ordinary tokens.

### `lily.app.syntax.Parser.expect`

Expects the punctuation `text`; on anything else, reports and does not move.

**Signature**

```froglet
fun expect(text: String, what: String): Bool
```

**Example**

```froglet
parser.expect("{", "after the app name");
```

**Failure behavior**

A mismatch records a diagnostic and returns false.

### `lily.app.syntax.Parser.expectName`

Consume an identifier in a named grammar position.

**Signature**

```froglet
fun expectName(what: String): Token
```

**Example**

```froglet
parser.expectName("overlay name");
```

**Failure behavior**

A missing name records a diagnostic and returns a token with empty text.

### `lily.app.syntax.Parser.colour`

A colour: "#rrggbb" or oklch(L C H), as written; "" after reporting anything else.

**Signature**

```froglet
fun colour(): String
```

**Example**

```froglet
parser.colour();
```

**Failure behavior**

An invalid color records LF2502. Inspect diagnostics before emitting the theme.

### `lily.app.syntax.Parser.themeVariants`

`theme { light = "#…"; dark { base = "#…"; bg = "#…"; } }`, after its `{`: each variant a base colour, or a
block of a base and tokens written by hand.

**Signature**

```froglet
fun themeVariants(app: AppDecl)
```

**Example**

```froglet
parser.themeVariants(app);
```

**Failure behavior**

Malformed entries add diagnostics. The partial declaration may still contain earlier values.

### `lily.app.syntax.Parser.themeFrame`

`window { radius = 24; background = "radial-gradient(…)"; blur = 6; title = 18; }`, or `palette { radius;
background }`, after its name.

**Signature**

```froglet
fun themeFrame(app: AppDecl, part: String)
```

**Example**

```froglet
parser.themeFrame(app, "sheet");
```

**Failure behavior**

Unexpected keys and invalid values append theme diagnostics.

### `lily.app.syntax.Parser.setBase`

Assign a base color to one theme variant.

**Signature**

```froglet
fun setBase(app: AppDecl, mode: String, value: String)
```

**Example**

```froglet
parser.setBase(app, "light", "#206747");
```

**Failure behavior**

Use a validated light or dark mode. The helper assumes mode validation has already occurred.

### `lily.app.syntax.Parser.end`

An optional `;`.

**Signature**

```froglet
fun end()
```

**Example**

```froglet
parser.end();
```

**Failure behavior**

A missing optional terminator leaves the next token untouched.

### `lily.app.syntax.Parser.recover`

Skips to the next `;` or `}` of this level after an error, so one mistake gives one diagnostic.

**Signature**

```froglet
fun recover()
```

**Example**

```froglet
parser.recover();
```

**Failure behavior**

Recovery can stop at the end marker. It does not remove existing diagnostics.

### `lily.app.syntax.Parser.allows`

`@allow(code, reason: "…")` lines before a declaration.

**Signature**

```froglet
fun allows(): List<Allow>
```

**Example**

```froglet
parser.allows();
```

**Failure behavior**

Malformed allowances are diagnosed. A declaration with no allowances yields an empty list.

### `lily.app.syntax.Parser.rule`

Parse the disjunction level of a permission expression.

**Signature**

```froglet
fun rule(): RuleExpr
```

**Example**

```froglet
parser.rule();
```

**Failure behavior**

Incomplete operands append diagnostics. Resolve predicate names during semantic checking.

### `lily.app.syntax.Parser.ruleAnd`

Parse a chain of conjunctions before disjunctions.

**Signature**

```froglet
fun ruleAnd(): RuleExpr
```

**Example**

```froglet
parser.ruleAnd();
```

**Failure behavior**

Check diagnostics for a missing operand after a conjunction.

### `lily.app.syntax.Parser.ruleUnary`

Parse negation, grouping and individual rule terms.

**Signature**

```froglet
fun ruleUnary(): RuleExpr
```

**Example**

```froglet
parser.ruleUnary();
```

**Failure behavior**

Malformed predicates or missing parentheses add diagnostics.

### `lily.app.syntax.Parser.section`

Parse a section with its attached allowances.

**Signature**

```froglet
fun section(allows: List<Allow>): SectionDecl
```

**Example**

```froglet
parser.section(allowances);
```

**Failure behavior**

A partial declaration can be returned with diagnostics for missing or invalid fields.

### `lily.app.syntax.Parser.overlay`

Parse one overlay declaration into the app model.

**Signature**

```froglet
fun overlay(allows: List<Allow>): OverlayDecl
```

**Example**

```froglet
parser.overlay(allowances);
```

**Failure behavior**

Check diagnostics for malformed parameters, sections and permissions.

### `lily.app.syntax.Parser.app`

Read a complete application declaration from the current token stream.

**Signature**

```froglet
fun app(file: String): AppDecl
```

**Example**

```froglet
parser.app("app.flet");
```

**Failure behavior**

The parser can return a partial app after a syntax error. Inspect diagnostics before generation.

## `lily.app.syntax.RuleExpr`

Module `lily.app.syntax` · `app/syntax.flet`

### `lily.app.syntax.RuleExpr.init`

A rule as written: 1 a name (a role, or a predicate without arguments), 2 a call, 3 `&&`, 4 `||`, 5 `!`.

**Signature**

```froglet
RuleExpr(kind: Int, name: String, line: Int, column: Int)
```

**Example**

```froglet
RuleExpr(ruleKind, "editor", 4, 9);
```

**Failure behavior**

Unknown names still need validation in the app's role environment.

### `lily.app.syntax.RuleExpr.text`

Describe an access expression as readable text.

**Signature**

```froglet
fun text(): String
```

**Example**

```froglet
rule.text();
```

**Failure behavior**

Formatting does not evaluate the rule or resolve predicate names.

## `lily.app.syntax.SectionDecl`

Module `lily.app.syntax` · `app/syntax.flet`

### `lily.app.syntax.SectionDecl.init`

Section declaration read from an app file.

**Signature**

```froglet
SectionDecl(name: String, rule: RuleExpr, line: Int, column: Int)
```

**Example**

```froglet
SectionDecl("Account", rule, 8, 3);
```

**Failure behavior**

Check the section name and slug for collisions in its sheet.

## `lily.app.syntax.Slot`

Module `lily.app.syntax` · `app/syntax.flet`

### `lily.app.syntax.Slot.init`

A part of the workspace: header, sidebar, main, aside or footer, and the component that fills it.

**Signature**

```froglet
Slot(slot: String, component: String, line: Int)
```

**Example**

```froglet
Slot("header", "Title", 5);
```

**Failure behavior**

Resolve the named component and check that the shell provides the slot.

## `lily.app.syntax.ThemeToken`

Module `lily.app.syntax` · `app/syntax.flet`

### `lily.app.syntax.ThemeToken.init`

1 a name, 2 a string, 3 a number, 4 punctuation, 0 the end.
One colour token of a theme variant, written in the app file: `dark { bg = "#171717"; }`.

**Signature**

```froglet
ThemeToken(mode: String, name: String, value: String, line: Int, column: Int)
```

**Example**

```froglet
ThemeToken("dark", "ink", "#ffffff", 2, 1);
```

**Failure behavior**

Store source coordinates so a malformed value can be reported during theme checking.

## `lily.app.syntax.Token`

Module `lily.app.syntax` · `app/syntax.flet`

### `lily.app.syntax.Token.init`

A lexical item with its original location.

**Signature**

```froglet
Token(kind: Int, text: String, line: Int, column: Int)
```

**Example**

```froglet
Token(tokenKind, "Settings", 7, 1);
```

**Failure behavior**

Match the lexical kind to the spelling. Manually assembled streams must use the parser's end marker.

## `lily.app.toml`

Module `lily.app.toml` · `app/toml.flet`

### `lily.app.toml.read`

Reads a TOML text.

**Signature**

```froglet
fun read(text: String, file: String, diags: List<Diag>): Document
```

**Example**

```froglet
read(text, "plugin.toml", diagnostics);
```

**Failure behavior**

Unsupported syntax adds diagnostics. Only use the parsed document after checking them.

## `lily.app.toml.Document`

Module `lily.app.toml` · `app/toml.flet`

### `lily.app.toml.Document.get`

The entry `key` of table `table` (its `index`-th when repeated), or null.

**Signature**

```froglet
fun get(table: String, index: Int, key: String): TomlEntry?
```

**Example**

```froglet
doc.get("plugin", 0, "name");
```

**Failure behavior**

A missing table, index or key yields null.

### `lily.app.toml.Document.count`

How many `[[table]]` the file opened (1 for a plain `[table]` it opened, 0 when absent).

**Signature**

```froglet
fun count(table: String): Int
```

**Example**

```froglet
doc.count("commands");
```

**Failure behavior**

A missing table yields zero.

### `lily.app.toml.Document.string`

Read a string from one table instance.

**Signature**

```froglet
fun string(table: String, index: Int, key: String): String
```

**Example**

```froglet
doc.string("plugin", 0, "name");
```

**Failure behavior**

An absent entry returns an empty string. Use get to distinguish it from an explicit empty value.

### `lily.app.toml.Document.strings`

Read the list of string values stored at a table key.

**Signature**

```froglet
fun strings(table: String, index: Int, key: String): List<String>
```

**Example**

```froglet
doc.strings("plugin", 0, "roles");
```

**Failure behavior**

A missing entry yields an empty list.

### `lily.app.toml.Document.line`

Find the source line for a table entry to place a diagnostic.

**Signature**

```froglet
fun line(table: String, index: Int, key: String): Int
```

**Example**

```froglet
doc.line("plugin", 0, "name");
```

**Failure behavior**

The fallback line is 1 when no entry matches.

[Advanced tutorial](advanced.md) · [Return to the guide](index.md)
