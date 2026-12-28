# LilyFrame server and client

A LilyFrame app can ship two programs from one Froglet project. The programs share record types, codecs and validation rules. The client calls a named action over HTTP. The server chooses which handlers to publish.

The [notes example](../../examples/LilyServerDemo/README.md) runs locally. It uses a native Froglet HTTP server and a reactive `.fletx` page. It needs a self-hosted Froglet with project roles.

## Declare the programs

From an app in `examples/`, use a direct folder dependency and import the catalogue in `project.pad`.

```froglet
project notes {
    include std
    dependencies {
        lilyframe { path = "../../packages/lilyframe" }
    }
    import std.platforms
    import lilyframe.roles
    variant dev
    variant prod
    sources = "src"
    entrypoints {
        server = "src/service.flet"
        client = "src/page.fletx"
    }
    capability net "127.0.0.1"
}
```

The catalogue supplies two roles, two shorthands and the library bindings. `include lilyframe;` brings in the common module and the public names of `lilyframe.server` or `lilyframe.client` for the chosen role. A named import such as `import lilyframe.{Action};` asks the common module directly. Import `lilyframe.browser` only in a client with a DOM. An application can add its own `role worker` and `family backend = [server, worker]`. Use `role backend` on code the two programs share. The included HTTP adapter is explicitly server-only.

A role header governs a whole source file. In a shared file, put `@server` or `@client` on the line before a declaration or import. They mean `@role(server)` and `@role(client)`. The compiler removes the other role's declarations and imports before resolving them. A server-only module cannot be imported transitively into the client. A function marked `@server` remains private to that compilation unless registered for HTTP.

## Share a contract

Define a record and its JSON codecs together in one common module. Froglet's typed JSON functions need concrete record names in the file that declares them. See [contract.flet](../../examples/LilyServerDemo/src/contract.flet) for the complete example.

| Contract | Registration | Client | Transport |
| --- | --- | --- | --- |
| `Action<I, O>` | `expose(api, spec, guard, handle)` | `invoke(spec, input, post)` | POST JSON |
| `Action<I, O>` with a resource check | `exposeChecked(api, spec, guard, checkInput, handle)` | `invoke(spec, input, post)` | POST JSON |
| `Loader<O>` | `provide(api, spec, guard, read)` | `load(spec, get)` | GET JSON |

An action's input decoder can reject a value by throwing an error. Each action and loader uses a fixed local path made of letters, digits, underscores, hyphens and slash-separated segments. The endpoint calls only the function registered at that path. The following lines come from the same application module, [notes.flet](../../examples/LilyServerDemo/src/notes.flet).

```froglet
@client
export fun submitNote(text: String): Future<Note> {
    return invoke(saveNote(), NoteInput(text: text), browserPost);
}

@server
fun save(ctx: Context, input: NoteInput): Note {
    return notes.add(input);
}
```

Publish the action in the server setup with `expose(service, saveNote(), publicAccess, save);`. The caller awaits `submitNote(text)`. A successful mutation can refresh the relevant loaders. The example uses a sequence number to ignore stale refreshes, prevents double submission and retains edits made while saving.

## Handle an HTTP request

`LilyServer(origin, bodyLimit)` binds to `127.0.0.1` by default when `listen(port)` runs. Supply the precise browser origin, including its scheme and port. The default origin refuses writes that carry an Origin header. Requests without that header still need an access decision. The limit defaults to 65,536 Froglet string units and applies after the HTTP runtime has read its bounded input.

1. Register `before` filters for shared checks. A filter may return a `Reply` to stop processing or null to continue. `ctx.state` is a fresh string map per request. A filter can put the identity verified by the application there.
2. Pass an explicit guard on every route. Use `publicAccess` only for intentionally public handlers. A guard sees the method, path, query, path parameters, headers, body and state. A denial returns immediately, before an action decodes input. Use `exposeChecked` for a second decision on the decoded record, such as ownership of the requested object.
3. Return a typed output from a loader or action. For ordinary HTTP handlers use `get`, `post` or `route` and return `textReply`, `htmlReply`, `jsonReply`, `problem` or `Reply(status, mediaType, body)`. `jsonReply` accepts already encoded JSON. Escape visitor text with `htmlText` in HTML text nodes. `asset` serves explicitly supplied text content, so filenames come from the app.
4. An `after` observer sees normal replies and early denials. Use `result.header(name, value)` to add headers. Responses default to `Cache-Control: no-store`. Override `missing` for unmatched paths. The HTTP runtime owns method mismatches and failures before routing.
5. Unexpected handler failures return a generic 500 response. `onFailure(ctx, error)` is a server-side hook for private diagnostics. `stop()` closes the listener.

The adapter uses the route order of `std.http`. Register fixed paths before broad parameters. The library refuses duplicate verb and path shapes. It checks the origin on writes, rejects oversized bodies with 413, non-JSON action bodies with 415 and decoding failures with 400. These checks complement the app's authentication, permission and session policies. No identity provider, database, TLS terminator or distributed store is bundled.

## Connect a client

Load [browser.js](browser.js) before the Froglet page and import `lilyframe.browser.{browserGet, browserPost}`. The bridge preserves other host message channels, limits fetches to the same origin, rejects redirects, correlates concurrent replies and aborts requests after 15 seconds or on page hide. It never automatically retries writes. Call `globalThis.froglet.lilyActions.cancelAll()` to cancel outstanding calls. The Froglet adapter also expires a callback if the host never answers.

A transport returns `Future<Answer>` where `Answer` has an HTTP status and a string body. A browser transport is provided. A native UI can pass its own functions with the same signatures. `LILY_NETWORK` signals no HTTP response, `LILY_HTTP_409` an HTTP 409, and similarly for other unsuccessful statuses. Output decoding is performed by the shared contract. A failed connection may occur after a mutation was applied. A production app that retries writes needs an application-level deduplication policy.

The current server runs synchronous handlers on Froglet's native `std.http` runtime. The example renders a read-only page at `/recent` and serves a separate interactive page at `/`. It does not implement component streaming or hydration.
