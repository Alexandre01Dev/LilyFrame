# lilyframe function reference

[Package guide](index.md) · [Setup](setup.md) · [Advanced tutorial](advanced.md)

Each call below is a fragment. Import the function or its owning type from the indicated module. Supply the named instances, callbacks and data from your application. Use `await` inside an async function. The [first example](index.md) and [advanced program](examples/advanced.flet) include the imports and declarations for complete examples.

Fletx entries are listed here alongside the generated Froglet API. Use a page host for DOM operations.

## `lilyframe`

Module `lilyframe` · `lilyframe.flet`

### `lilyframe.actionPath`

An action has a literal, same-origin path. A request can never choose a function name.

**Signature**

```froglet
fun actionPath(path: String): String
```

**Example**

```froglet
actionPath("/actions/save");
```

**Failure behavior**

LILY_PATH rejects empty segments, trailing slashes, root alone and characters outside letters, digits, underscore, slash and hyphen.

### `lilyframe.restSegment`

Use one URI-safe segment. The default transport intentionally accepts a narrow path alphabet.

**Signature**

```froglet
fun restSegment(value: String): String
```

**Example**

```froglet
restSegment("item-42");
```

**Failure behavior**

LILY_PATH rejects empty values, slashes and unsupported characters. Encode query data separately.

### `lilyframe.checkedAnswer`

Return a successful transport response body or throw the corresponding client error.

**Signature**

```froglet
fun checkedAnswer(reply: Answer): String
```

**Example**

```froglet
checkedAnswer(Answer(status: 200, body: "ok"));
```

**Failure behavior**

Status zero raises LILY_NETWORK. A status outside 200–299 raises LILY_HTTP_ followed by the status number.

## `lilyframe.Action`

Module `lilyframe` · `lilyframe.flet`

### `lilyframe.Action.encodeInput`

Serialize the typed request body with the contract's codec.

**Signature**

```froglet
encodeInput: fun(Input): String
```

**Example**

```froglet
spec.encodeInput(draft);
```

**Failure behavior**

Validation and serialization errors propagate before the request starts.

### `lilyframe.Action.decodeInput`

Parse the wire request into the handler's input type.

**Signature**

```froglet
decodeInput: fun(String): Input
```

**Example**

```froglet
spec.decodeInput(ctx.body);
```

**Failure behavior**

A decoder exception becomes HTTP 400 when invoked by exposeChecked.

### `lilyframe.Action.encodeOutput`

Convert a successful result to its response body.

**Signature**

```froglet
encodeOutput: fun(Output): String
```

**Example**

```froglet
spec.encodeOutput(saved);
```

**Failure behavior**

An encoder exception reaches the server failure handler after the operation runs.

### `lilyframe.Action.decodeOutput`

Read a typed response from its encoded body.

**Signature**

```froglet
decodeOutput: fun(String): Output
```

**Example**

```froglet
spec.decodeOutput(body);
```

**Failure behavior**

A mismatched response schema can cause the contract decoder to throw.

## `lilyframe.Loader`

Module `lilyframe` · `lilyframe.flet`

### `lilyframe.Loader.encodeOutput`

Serialize the snapshot produced by a read handler.

**Signature**

```froglet
encodeOutput: fun(Output): String
```

**Example**

```froglet
loader.encodeOutput(summary);
```

**Failure behavior**

An encoding failure propagates through the route's failure handler.

### `lilyframe.Loader.decodeOutput`

Restore a snapshot from a successful read response.

**Signature**

```froglet
decodeOutput: fun(String): Output
```

**Example**

```froglet
loader.decodeOutput(body);
```

**Failure behavior**

Incompatible JSON may fail in the application's decoder.

## `lilyframe.browser`

Module `lilyframe.browser` · `lilyframe/browser.flet` · `role client`

### `lilyframe.browser.browserPost`

Submit a same-origin action through the browser bridge.

**Signature**

```froglet
fun browserPost(path: String, body: String): Future<Answer>
```

**Example**

```froglet
await browserPost("/actions/save", body);
```

**Failure behavior**

Invalid paths raise LILY_PATH. Timeout or transport failure yields status zero.

### `lilyframe.browser.browserGet`

Read a same-origin loader through the browser bridge.

**Signature**

```froglet
fun browserGet(path: String): Future<Answer>
```

**Example**

```froglet
await browserGet("/data/summary");
```

**Failure behavior**

An invalid loader path raises LILY_PATH. No answer within 16 seconds becomes status zero.

### `lilyframe.browser.browserRest`

Use the current origin unless an explicit named service was registered by the host.

**Signature**

```froglet
fun browserRest(method: String, path: String, body: String): Future<Answer>
```

**Example**

```froglet
await browserRest("GET", "/notes?limit=5", "");
```

**Failure behavior**

Malformed paths can raise LILY_PATH. Unsupported requests or a missing bridge end with status zero. Check non-2xx answers explicitly.

### `lilyframe.browser.remoteRest`

Create a browser transport bound to one named external service.

**Signature**

```froglet
fun remoteRest(service: String): fun(String, String, String): Future<Answer>
```

**Example**

```froglet
remoteRest("catalog");
```

**Failure behavior**

The returned transport produces status zero for an unknown service or failed browser request. Register its HTTPS origin first.

## `lilyframe.client`

Module `lilyframe.client` · `lilyframe/client.flet` · `role client`

### `lilyframe.client.invoke`

A transport is an ordinary function. A native app or a test can supply its own.

**Signature**

```froglet
async fun invoke<I, O>(spec: Action<I, O>, input: I, post: fun(String, String): Future<Answer>): O
```

**Example**

```froglet
await invoke(save, draft, browserPost);
```

**Failure behavior**

A bad route raises LILY_PATH. Missing or unsuccessful responses raise LILY_NETWORK or LILY_HTTP_<status>. Contract codec failures propagate.

### `lilyframe.client.load`

Read a typed loader with an injected GET transport.

**Signature**

```froglet
async fun load<O>(spec: Loader<O>, get: fun(String): Future<Answer>): O
```

**Example**

```froglet
await load(summary, browserGet);
```

**Failure behavior**

An invalid path, failed transport or incompatible response fails the returned future.

## `lilyframe.server`

Module `lilyframe.server` · `lilyframe/server.flet` · `role server`

### `lilyframe.server.textReply`

Create a UTF-8 plain text reply.

**Signature**

```froglet
fun textReply(text: String, status: Int = 200): Reply
```

**Example**

```froglet
textReply("ready", 200);
```

**Failure behavior**

Construction does not validate status codes. Use a valid HTTP status before writing.

### `lilyframe.server.htmlReply`

Wrap trusted HTML in a UTF-8 response.

**Signature**

```froglet
fun htmlReply(markup: String, status: Int = 200): Reply
```

**Example**

```froglet
htmlReply("<h1>Notes</h1>");
```

**Failure behavior**

The helper passes markup through unchanged. Escape dynamic text before interpolation.

### `lilyframe.server.jsonReply`

Wrap already encoded JSON in a response.

**Signature**

```froglet
fun jsonReply(encoded: String, status: Int = 200): Reply
```

**Example**

```froglet
jsonReply("{\"ok\":true}", 201);
```

**Failure behavior**

The helper does not parse the supplied JSON. Encode typed data before passing it in.

### `lilyframe.server.problem`

Only application-chosen public codes go into responses. Runtime exceptions remain private.

**Signature**

```froglet
fun problem(status: Int, code: String): Reply
```

**Example**

```froglet
problem(404, "not_found");
```

**Failure behavior**

The code is JSON-quoted. The caller chooses the HTTP error status and public identifier.

### `lilyframe.server.publicAccess`

Make public access an explicit decision at each registration.

**Signature**

```froglet
fun publicAccess(ctx: Context): Reply?
```

**Example**

```froglet
publicAccess(ctx);
```

**Failure behavior**

Always returns null and performs no identity check. Use only on deliberately public routes.

### `lilyframe.server.jsonType`

Check for application/json while ignoring case and media parameters.

**Signature**

```froglet
fun jsonType(value: String): Bool
```

**Example**

```froglet
jsonType("application/json; charset=utf-8");
```

**Failure behavior**

Unsupported media types return false. This checks the media type only, not the body.

### `lilyframe.server.expose`

Register an action only here. Decode errors are input errors. Exceptions from the application are server errors.

**Signature**

```froglet
fun expose<I, O>(service: LilyServer, spec: Action<I, O>, guard: fun(Context): Reply?, handle: fun(Context, I): O)
```

**Example**

```froglet
expose(app, save, authenticated, saveNote);
```

**Failure behavior**

Invalid routes fail at registration. Unsupported request media returns 415. Decode failures return 400.

### `lilyframe.server.exposeChecked`

The first guard runs before the body is decoded. The second can authorize the specific resource in the typed input.

**Signature**

```froglet
fun exposeChecked<I, O>(service: LilyServer, spec: Action<I, O>, guard: fun(Context): Reply?, checkInput: fun(Context, I): Reply?, handle: fun(Context, I): O)
```

**Example**

```froglet
exposeChecked(app, save, authenticated, checkDraft, saveNote);
```

**Failure behavior**

A decoder failure returns 400. A non-null validation reply ends the request. Handler errors reach the server error hook.

### `lilyframe.server.asset`

Serve one explicitly chosen text asset. No path supplied by a visitor ever reaches the filesystem.

**Signature**

```froglet
fun asset(service: LilyServer, path: String, mediaType: String, content: String)
```

**Example**

```froglet
asset(app, "/about", "text/plain", "Field notes");
```

**Failure behavior**

Conflicting GET paths raise LILY_DUPLICATE. Supply the intended public content and MIME type.

### `lilyframe.server.htmlText`

Escape untrusted text before interpolating it into server-rendered HTML.

**Signature**

```froglet
fun htmlText(value: String): String
```

**Example**

```froglet
htmlText("Tea & toast");
```

**Failure behavior**

Empty strings remain empty. The result is intended for HTML text context.

### `lilyframe.server.provide`

Read a typed snapshot. Like an action, a loader needs its own explicit access decision.

**Signature**

```froglet
fun provide<O>(service: LilyServer, spec: Loader<O>, guard: fun(Context): Reply?, read: fun(Context): O)
```

**Example**

```froglet
provide(app, summary, authenticated, readSummary);
```

**Failure behavior**

Invalid loader paths raise LILY_PATH. Duplicate paths raise LILY_DUPLICATE. A read or encoder error reaches the server failure hook.

### `lilyframe.server.restInt`

Decode an integer whose decimal representation must round-trip exactly.

**Signature**

```froglet
fun restInt(value: String): Int
```

**Example**

```froglet
restInt("42");
```

**Failure behavior**

Malformed numbers can fail during JSON decoding. A noncanonical representation raises LILY_INVALID_INPUT.

## `lilyframe.server.Context`

Module `lilyframe.server` · `lilyframe/server.flet` · `role server`

### `lilyframe.server.Context.init`

New for each request. Middleware can attach the authenticated identity or other application data.

**Signature**

```froglet
Context(request: HttpRequest)
```

**Example**

```froglet
Context(request);
```

**Failure behavior**

This wraps an incoming HTTP request. Validate untrusted input before using it.

### `lilyframe.server.Context.header`

Look up a request header by its lowercase name.

**Signature**

```froglet
fun header(name: String): String?
```

**Example**

```froglet
ctx.header("Content-Type");
```

**Failure behavior**

An absent header returns null. Use a default only where absence is allowed.

## `lilyframe.server.LilyServer`

Module `lilyframe.server` · `lilyframe/server.flet` · `role server`

### `lilyframe.server.LilyServer.onFailure`

Report an exception caught while serving a request.

**Signature**

```froglet
var onFailure: fun(Context, Error): Void
```

**Example**

```froglet
app.onFailure(ctx, fault);
```

**Failure behavior**

Keep the callback non-throwing. The server has already prepared an internal error response.

### `lilyframe.server.LilyServer.missing`

Build the fallback reply for an unmatched request.

**Signature**

```froglet
var missing: fun(Context): Reply
```

**Example**

```froglet
app.missing(ctx);
```

**Failure behavior**

The default handler returns a not-found reply. A custom handler can throw.

### `lilyframe.server.LilyServer.init`

HTTP route registry with middleware, observers and request limits.

**Signature**

```froglet
LilyServer(origin: String = "", bodyLimit: Int = 65536)
```

**Example**

```froglet
LilyServer("", 4096);
```

**Failure behavior**

A nonpositive body limit raises LILY_LIMIT. Binding a port is a separate operation.

### `lilyframe.server.LilyServer.names`

Say by which names the server may be called. Localhost and addresses always pass.

**Signature**

```froglet
fun names(list: List<String>)
```

**Example**

```froglet
app.names(["notes.example.com"]);
```

**Failure behavior**

A request by another name gives 403 name_denied, before the filters. An address with a scheme or a path raises LILY_NAME. Without a call to names, every name passes and the first one that is not of this machine is printed once.

### `lilyframe.server.LilyServer.before`

Append a request filter in registration order.

**Signature**

```froglet
fun before(filter: fun(Context): Reply?)
```

**Example**

```froglet
app.before(requireSession);
```

**Failure behavior**

A filter that returns a reply ends dispatch before the guard and route handler.

### `lilyframe.server.LilyServer.after`

Append a response observer that runs before the reply is written.

**Signature**

```froglet
fun after(observe: fun(Context, Reply): Void)
```

**Example**

```froglet
app.after(addHeaders);
```

**Failure behavior**

An exception from an observer takes the failure path. Keep observers predictable.

### `lilyframe.server.LilyServer.dispatch`

Run name, body and origin checks, request filters, the guard and finally the handler.

**Signature**

```froglet
fun dispatch(ctx: Context, guard: fun(Context): Reply?, handle: fun(Context): Reply): Reply
```

**Example**

```froglet
app.dispatch(ctx, publicAccess, health);
```

**Failure behavior**

A name that is not in the list given to names gives 403. An oversized body gives 413. A nonmatching supplied origin on a mutation gives 403. Filters and guards may also return early.

### `lilyframe.server.LilyServer.serve`

Dispatch a native HTTP request, notify observers and write the response.

**Signature**

```froglet
fun serve(request: HttpRequest, response: HttpResponse, guard: fun(Context): Reply?, handle: fun(Context): Reply)
```

**Example**

```froglet
app.serve(request, response, publicAccess, health);
```

**Failure behavior**

Exceptions are converted to a 500 internal_error reply and reported to onFailure.

### `lilyframe.server.LilyServer.route`

The route language and path parameter decoding belong to std.http.

**Signature**

```froglet
fun route(method: String, path: String, guard: fun(Context): Reply?, handle: fun(Context): Reply)
```

**Example**

```froglet
app.route("PATCH", "/tasks/{id}", authenticated, patchTask);
```

**Failure behavior**

Invalid methods or paths raise LILY_ROUTE. Reusing the method and path shape raises LILY_DUPLICATE even if parameter names differ.

### `lilyframe.server.LilyServer.get`

Register a guarded GET route.

**Signature**

```froglet
fun get(path: String, guard: fun(Context): Reply?, handle: fun(Context): Reply)
```

**Example**

```froglet
app.get("/health", publicAccess, health);
```

**Failure behavior**

A malformed path raises LILY_ROUTE and a duplicate GET shape raises LILY_DUPLICATE.

### `lilyframe.server.LilyServer.post`

Register a guarded POST route.

**Signature**

```froglet
fun post(path: String, guard: fun(Context): Reply?, handle: fun(Context): Reply)
```

**Example**

```froglet
app.post("/notes", authenticated, createNote);
```

**Failure behavior**

A malformed path raises LILY_ROUTE and a duplicate POST shape raises LILY_DUPLICATE.

### `lilyframe.server.LilyServer.listen`

Install the fallback handler and bind to loopback by default. Port zero selects a free port.

**Signature**

```froglet
fun listen(port: Int, address: String = "127.0.0.1")
```

**Example**

```froglet
app.listen(0);
```

**Failure behavior**

Address, permission and port binding failures come from std.http. Read http.url after a successful bind.

### `lilyframe.server.LilyServer.stop`

Ask the underlying HTTP listener to stop.

**Signature**

```froglet
fun stop()
```

**Example**

```froglet
app.stop();
```

**Failure behavior**

The HTTP host controls shutdown. Stop accepting requests before closing storage.

## `lilyframe.server.Reply`

Module `lilyframe.server` · `lilyframe/server.flet` · `role server`

### `lilyframe.server.Reply.init`

The body is already encoded. The adapter writes it once, after all filters have returned.

**Signature**

```froglet
Reply(status: Int, type: String, body: String)
```

**Example**

```froglet
Reply(200, "text/plain", "Ready");
```

**Failure behavior**

Choose a status, media type and body that agree. Transport errors can occur when the reply is sent.

### `lilyframe.server.Reply.header`

Set a response header and return the same reply for chaining.

**Signature**

```froglet
fun header(name: String, value: String): Reply
```

**Example**

```froglet
reply.header("Cache-Control", "no-store");
```

**Failure behavior**

A repeated map key replaces its earlier value. The transport validates outgoing headers when written.

## `lilyframe.views`

Module `lilyframe.views` · `lilyframe/views.fletx`

### `lilyframe.views.resource`

Fetch immediately. A later refresh supersedes the earlier one even if the earlier response arrives last.

**Signature**

```froglet
fun resource<T>(fetch: fun(): Future<T>): Resource<T>
```

**Example**

```froglet
resource<List<Note>>(fetchNotes);
```

**Failure behavior**

The first request starts immediately. Inspect error() on failure and close the resource on teardown.

### `lilyframe.views.formAction`

Read a typed draft once, block duplicate submissions and report the result to this form only.

**Signature**

```froglet
fun formAction<I, O>(read: fun(): I, send: fun(I): Future<O>, saved: fun(I, O): String, failed: fun(Error): String, initial: String, working: String): FormAction
```

**Example**

```froglet
formAction<Draft, Note>(readDraft, save, saved, failed, "Ready", "Saving");
```

**Failure behavior**

Read, send and completion errors go to failed while the form is open. Keep that formatter free of side effects.

### `lilyframe.views.textAction`

A single-field form clears only a successfully saved value that the user has not edited in the meantime.

**Signature**

```froglet
fun textAction<O>(id: String, send: fun(String): Future<O>, saved: fun(O): String, failed: fun(Error): String, refresh: fun(): Void, initial: String = "", working: String = "Saving…"): FormAction
```

**Example**

```froglet
textAction<Note>("title", saveTitle, savedTitle, failed, notes.refresh);
```

**Failure behavior**

Ensure the field exists until completion. A failed save keeps the input. A newer edit survives a successful save.

### `lilyframe.views.SubmitButton`

Build a submit button with a busy label.

**Signature**

```froglet
fun SubmitButton(action: FormAction, label: String, working: String = "Saving…"): Node
```

**Example**

```froglet
SubmitButton(action, "Publish");
```

**Failure behavior**

A pending action disables the button. Server errors must be shown separately.

### `lilyframe.views.ActionStatus`

Render the form message in a live status region.

**Signature**

```froglet
fun ActionStatus(action: FormAction): Node
```

**Example**

```froglet
ActionStatus(action);
```

**Failure behavior**

The initial message can be empty. Use a user-facing failed callback instead of returning raw exceptions.

## `lilyframe.views.FormAction`

Module `lilyframe.views` · `lilyframe/views.fletx`

### `lilyframe.views.FormAction.submit`

Start one submission with a DOM event.

**Signature**

```froglet
submit: fun(Event): Void
```

**Example**

```froglet
action.submit(event);
```

**Failure behavior**

Always prevents default. Busy or closed forms ignore the submission. Handle failures in the failed callback.

### `lilyframe.views.FormAction.pending`

Check if the form is submitting.

**Signature**

```froglet
pending: fun(): Bool
```

**Example**

```froglet
action.pending();
```

**Failure behavior**

False also covers a closed form. This flag alone cannot confirm a successful save.

### `lilyframe.views.FormAction.message`

Read the current status for display.

**Signature**

```froglet
message: fun(): String
```

**Example**

```froglet
action.message();
```

**Failure behavior**

Both failed and successful submissions set a message. Do not treat nonempty text as success.

### `lilyframe.views.FormAction.close`

Stop listening for form results when leaving the view.

**Signature**

```froglet
close: fun(): Void
```

**Example**

```froglet
action.close();
```

**Failure behavior**

The server may still finish an active write. Closing prevents future UI updates and submissions.

## `lilyframe.views.Resource`

Module `lilyframe.views` · `lilyframe/views.fletx`

### `lilyframe.views.Resource.value`

Read the last successful response.

**Signature**

```froglet
value: fun(): T?
```

**Example**

```froglet
notes.value();
```

**Failure behavior**

Null before the first success. A failed refresh can leave an earlier value visible.

### `lilyframe.views.Resource.pending`

Check whether the latest fetch is active.

**Signature**

```froglet
pending: fun(): Bool
```

**Example**

```froglet
notes.pending();
```

**Failure behavior**

Closing clears the busy state even if the request is still in flight.

### `lilyframe.views.Resource.error`

Inspect the most recent fetch failure.

**Signature**

```froglet
error: fun(): Error?
```

**Example**

```froglet
notes.error();
```

**Failure behavior**

Null means no recorded error for the latest attempt. Refresh clears previous errors.

### `lilyframe.views.Resource.refresh`

Begin another fetch and supersede any older attempt.

**Signature**

```froglet
refresh: fun(): Void
```

**Example**

```froglet
notes.refresh();
```

**Failure behavior**

Ignored after close. Older completions are discarded, and the latest failure goes to error().

### `lilyframe.views.Resource.close`

Ignore pending results and stop future refreshes.

**Signature**

```froglet
close: fun(): Void
```

**Example**

```froglet
notes.close();
```

**Failure behavior**

Outstanding work may continue. Its result cannot update this resource.

[Advanced tutorial](advanced.md) · [Return to the guide](index.md)
