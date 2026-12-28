# lily.router function reference

[Package guide](index.md) · [Setup](setup.md) · [Advanced tutorial](advanced.md)

Each call below is a fragment. Import the function or its owning type from the indicated module. Supply the named instances, callbacks and data from your application. Use `await` inside an async function. The [first example](index.md) and [advanced program](examples/advanced.flet) include the imports and declarations for complete examples.

Fletx entries are listed here alongside the generated Froglet API. Use a page host for DOM operations.

## `lily.router`

Module `lily.router` · `router.fletx`

### `lily.router.route`

A route for `pattern`, shown by `view`.

**Signature**

```froglet
fun route(pattern: String, view: fun(Match): Node): Route
```

**Example**

```froglet
route("/notes/{id:int}", showNote);
```

**Failure behavior**

Pattern checking happens when the route is registered.

### `lily.router.maxRedirects`

The most redirects one navigation follows.

**Signature**

```froglet
fun maxRedirects(): Int
```

**Example**

```froglet
maxRedirects();
```

**Failure behavior**

The current bound is eight. A further redirect yields Outcome.Loop.

### `lily.router.table`

Create an independent empty routing table.

**Signature**

```froglet
fun table(): Table
```

**Example**

```froglet
table();
```

**Failure behavior**

With no patterns, every address resolves to NotFound.

### `lily.router.addPattern`

Adds a route's pattern; answers why it cannot be read ("" when it can). A pattern that cannot be read keeps its place (the routes after it keep their index) and matches nothing.

**Signature**

```froglet
fun addPattern(t: Table, source: String): String
```

**Example**

```froglet
addPattern(routes, "/notes/{id:int}");
```

**Failure behavior**

Check the returned string. An invalid pattern reserves its index but cannot match.

### `lily.router.addGuard`

Adds a guard, asked after those added before it.

**Signature**

```froglet
fun addGuard(t: Table, guard: fun(Match): Decision)
```

**Example**

```froglet
addGuard(routes, requireLogin);
```

**Failure behavior**

Earlier guards can prevent this callback from running. A thrown error propagates.

### `lily.router.find`

The route that fits `address` best, with what it takes; `route` is -1 when none fits.

**Signature**

```froglet
fun find(t: Table, address: String): Match
```

**Example**

```froglet
find(routes, "/notes/7?tab=history");
```

**Failure behavior**

A miss sets route to -1. Check it before indexing a list of views.

### `lily.router.ask`

The first answer of the guards that is not `Allow`, or `Allow`.

**Signature**

```froglet
fun ask(t: Table, m: Match): Decision
```

**Example**

```froglet
ask(routes, destination);
```

**Failure behavior**

Handle Block and Redirect explicitly. This call does not follow redirects.

### `lily.router.resolve`

Where a navigation to `address` comes to, the guards asked and their redirects followed.

**Signature**

```froglet
fun resolve(t: Table, address: String): Outcome
```

**Example**

```froglet
resolve(routes, "/private");
```

**Failure behavior**

Handle NotFound, Blocked and Loop as distinct outcomes. Guard exceptions propagate.

### `lily.router.describe`

An outcome in a line, for tests and logs: "show /reservations/{id:int} /reservations/42", "not found /nope", "blocked", "loop /login".

**Signature**

```froglet
fun describe(o: Outcome): String
```

**Example**

```froglet
describe(resolve(routes, "/notes/7"));
```

**Failure behavior**

Use the actual outcome to branch. The label is for diagnostics.

### `lily.router.param`

The value `name` took in the path ("" when the route has no such parameter).

**Signature**

```froglet
fun param(m: Match, name: String): String
```

**Example**

```froglet
param(destination, "slug");
```

**Failure behavior**

A missing parameter returns an empty string.

### `lily.router.intParam`

The number `name` took in the path (a `{name:int}` parameter); 0 when it is not a number.

**Signature**

```froglet
fun intParam(m: Match, name: String): Int
```

**Example**

```froglet
intParam(destination, "id");
```

**Failure behavior**

Missing or malformed values become zero. Match an integer segment first.

### `lily.router.query`

The first value of `name` in the address's query, or null.

**Signature**

```froglet
fun query(m: Match, name: String): String?
```

**Example**

```froglet
query(destination, "tab");
```

**Failure behavior**

A missing key returns null. A present key may have an empty value.

### `lily.router.pathFor`

The address a pattern gives with these values, each encoded: pathFor("/reservations/{id:int}", ["id"], ["42"]).

**Signature**

```froglet
fun pathFor(pattern: String, names: List<String>, values: List<String>): String
```

**Example**

```froglet
pathFor("/notes/{id}", ["id"], ["7"]);
```

**Failure behavior**

Supply paired names and values. Missing substitutions produce empty segments. Invalid patterns pass through unchanged.

### `lily.router.routerMode`

Where the next `startRouter` keeps the address: `Mode.Hash` unless this says otherwise.

**Signature**

```froglet
fun routerMode(mode: Mode)
```

**Example**

```froglet
routerMode(Mode.Memory);
```

**Failure behavior**

Choose a mode before startup. Path mode requires the host to serve deep links.

### `lily.router.startRouter`

Starts the router on these routes and shows the route of the current address. The mode is `routerMode`'s (`Hash` by default); guards added before stay. A pattern that cannot be read is reported on the console and matches nothing.

**Signature**

```froglet
fun startRouter(routes: List<Route>)
```

**Example**

```froglet
startRouter([route("/", home), route("/notes/{id:int}", showNote)]);
```

**Failure behavior**

Malformed patterns are logged and cannot match. Register initial guards before startup.

### `lily.router.guard`

Adds a guard, asked before every navigation after those added before it.

**Signature**

```froglet
fun guard(check: fun(Match): Decision)
```

**Example**

```froglet
guard(requireLogin);
```

**Failure behavior**

The first decision other than Allow wins. Cyclic redirects are bounded.

### `lily.router.onNavigated`

Calls `listener` after each navigation, with where it went (a route of -1 when no route has the address).

**Signature**

```froglet
fun onNavigated(listener: fun(Match): Void)
```

**Example**

```froglet
onNavigated(updateTitle);
```

**Failure behavior**

Listeners can receive a match with route -1. Register once to avoid duplicate updates.

### `lily.router.go`

Goes to `address` ("/reservations/42?tab=lines"), as a new step of the history.

**Signature**

```froglet
fun go(address: String)
```

**Example**

```froglet
go("/notes/7");
```

**Failure behavior**

Guards can block or redirect navigation. A missing route goes to the fallback view.

### `lily.router.replace`

Goes to `address` in place of the current step of the history.

**Signature**

```froglet
fun replace(address: String)
```

**Example**

```froglet
replace("/login");
```

**Failure behavior**

Guards still apply. The previous address at this step is replaced on success.

### `lily.router.back`

Goes back one step, as the browser's Back.

**Signature**

```froglet
fun back()
```

**Example**

```froglet
back();
```

**Failure behavior**

At the first memory entry this has no effect. Browser history can leave the app.

### `lily.router.current`

Where the router is: the current match, or null before `startRouter`. A hole or an effect that reads it follows the navigations.

**Signature**

```froglet
fun current(): Match?
```

**Example**

```froglet
current();
```

**Failure behavior**

Before startup there may be no match. Check for null before reading it.

### `lily.router.currentPath`

The current path ("/" before `startRouter`); followed as `current` is.

**Signature**

```froglet
fun currentPath(): String
```

**Example**

```froglet
currentPath();
```

**Failure behavior**

With no current match this returns "/". Use current to distinguish that state.

### `lily.router.hrefOf`

What a link to `address` writes in its `href`: "#/x" in `Hash` and `Memory` modes, "/x" in `Path` mode.

**Signature**

```froglet
fun hrefOf(address: String): String
```

**Example**

```froglet
hrefOf("/notes/7");
```

**Failure behavior**

This formats the address without resolving it. The resulting link can lead to a missing route.

### `lily.router.RouterView`

The current route's view; `notFound` when no route has the address.

**Signature**

```froglet
fun RouterView(notFound: fun(): Node): Node
```

**Example**

```froglet
RouterView(notFound);
```

**Failure behavior**

Provide a fallback that can render before the first match and on unknown paths.

### `lily.router.RouteLink`

A link to `to` that navigates without reloading the page; with Ctrl, Cmd, Shift, Alt or another button than the main one, it is left to the browser (a new tab). It carries aria-current="page" while its address is the current path, for styles.

**Signature**

```froglet
fun RouteLink(to: String, children: List<Node>): Node
```

**Example**

```froglet
RouteLink("/notes/7", children);
```

**Failure behavior**

The target is resolved on navigation. Its guards may block or redirect the click.

## `lily.router.Route`

Module `lily.router` · `router.fletx`

### `lily.router.Route.view`

A route: an address pattern and what to show there.

**Signature**

```froglet
view: fun(Match): Node
```

**Example**

```froglet
noteRoute.view(destination);
```

**Failure behavior**

Call only on a matching destination. The renderer is application code and can throw.

## `lily.router.paths`

Module `lily.router.paths` · `router/paths.flet`

### `lily.router.paths.params`

Associate parallel lists of parameter names and values.

**Signature**

```froglet
fun params(names: List<String>, values: List<String>): Params
```

**Example**

```froglet
params(["id"], ["42"]);
```

**Failure behavior**

The constructor keeps the supplied lists. Keep their lengths equal to avoid indexed lookup failures.

### `lily.router.paths.noParams`

Params with nothing in them.

**Signature**

```froglet
fun noParams(): Params
```

**Example**

```froglet
noParams();
```

**Failure behavior**

Always returns a fresh empty pair of lists.

### `lily.router.paths.get`

The first value given to `name`, or null.

**Signature**

```froglet
fun get(p: Params, name: String): String?
```

**Example**

```froglet
get(values, "id");
```

**Failure behavior**

An absent key returns null. A duplicate key resolves to the first value.

### `lily.router.paths.segmentsOf`

The segments of a path, without the empty ones: "/a//b/" gives `a`, `b`; "/" and "" give none.

**Signature**

```froglet
fun segmentsOf(path: String): List<String>
```

**Example**

```froglet
segmentsOf("/docs//setup/");
```

**Failure behavior**

Empty segments are skipped. The root path gives an empty list.

### `lily.router.paths.normalize`

The path as the router compares it: one leading slash, no empty segment, no trailing slash ("" is "/").

**Signature**

```froglet
fun normalize(path: String): String
```

**Example**

```froglet
normalize("docs//setup/");
```

**Failure behavior**

An empty path becomes a slash. This does not resolve relative filesystem paths.

### `lily.router.paths.splitAddress`

"/a/b?x=1#top" -> path "/a/b", query "x=1".

**Signature**

```froglet
fun splitAddress(address: String): Address
```

**Example**

```froglet
splitAddress("/notes?limit=5");
```

**Failure behavior**

An absent query yields an empty query string.

### `lily.router.paths.compile`

Reads a pattern. A pattern that cannot be read says why in `error` and matches nothing.

**Signature**

```froglet
fun compile(source: String): Pattern
```

**Example**

```froglet
compile("/notes/{id:int}");
```

**Failure behavior**

Check the returned pattern's error string before matching. Malformed patterns carry a diagnostic.

### `lily.router.paths.matches`

Whether `path` fits `p`; when it does, the parameters it takes are added to `out`, and when it does not, `out` is
left as it was.

**Signature**

```froglet
fun matches(p: Pattern, path: String, out: Params): Bool
```

**Example**

```froglet
matches(pattern, "/notes/42", captures);
```

**Failure behavior**

A bad pattern, segment mismatch or failed integer constraint returns false. Use fresh captures for each match.

### `lily.router.paths.rank`

How precise a pattern is: higher wins when several fit one path. Segment by segment from the left, a literal
beats `{id:int}`, which beats `{id}`, which beats the end of the path, which beats `{*rest}`. The first twenty
segments count.

**Signature**

```froglet
fun rank(p: Pattern): Int
```

**Example**

```froglet
rank(compile("/notes/{id:int}"));
```

**Failure behavior**

Check pattern.error separately. Ranking is meaningful for valid patterns.

### `lily.router.paths.fill`

The path a pattern gives with these values, each encoded; `{*rest}` keeps its slashes. A name without a value
leaves its segment empty. A pattern that cannot be read comes back as written.

**Signature**

```froglet
fun fill(pattern: String, values: Params): String
```

**Example**

```froglet
fill("/notes/{id}", params(["id"], ["42"]));
```

**Failure behavior**

A missing value leaves its segment empty. A malformed pattern is returned unchanged.

### `lily.router.paths.parseQuery`

The parameters of a query (`tab=lines&name=caf%C3%A9+noir&flag`), decoded, `+` read as a space.

**Signature**

```froglet
fun parseQuery(query: String): Params
```

**Example**

```froglet
parseQuery("tag=red+tea&flag");
```

**Failure behavior**

Empty pairs are skipped. A bare name has an empty value. Use get to distinguish it from an absent key.

### `lily.router.paths.isInt`

Whether `text` is a whole number: digits, a leading `-` allowed.

**Signature**

```froglet
fun isInt(text: String): Bool
```

**Example**

```froglet
isInt("-42");
```

**Failure behavior**

Empty input, a lone minus sign and nondecimal characters return false.

### `lily.router.paths.toInt`

The number `text` writes, or 0 when it is not one (`isInt`).

**Signature**

```froglet
fun toInt(text: String): Int
```

**Example**

```froglet
toInt("-42");
```

**Failure behavior**

Malformed text gives zero. Use isInt first to distinguish invalid input from a real zero.

### `lily.router.paths.percentEncode`

`text` as a URL segment or query value: letters, digits and `-._~` stay, the other ASCII characters become `%XX`.
The characters beyond ASCII stay as they are: browsers take them in an address and encode them when they send it.

**Signature**

```froglet
fun percentEncode(text: String): String
```

**Example**

```froglet
percentEncode("tea & milk");
```

**Failure behavior**

Encoding an already escaped value escapes the percent signs again.

### `lily.router.paths.percentDecode`

`%XX` decoded as UTF-8 (and `+` as a space when `plusIsSpace`, as in a query); a `%` without two hex digits, or
bytes that are not UTF-8, are kept as written.

**Signature**

```froglet
fun percentDecode(text: String, plusIsSpace: Bool = false): String
```

**Example**

```froglet
percentDecode("red+tea", true);
```

**Failure behavior**

A plus is preserved unless plusIsSpace is enabled. Pass complete UTF-8 escape sequences.

[Advanced tutorial](advanced.md) · [Return to the guide](index.md)
