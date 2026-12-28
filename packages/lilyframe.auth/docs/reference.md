# lilyframe.auth function reference

[Package guide](index.md) · [Setup](setup.md) · [Advanced tutorial](advanced.md)

Each call below is a fragment. Import the function or its owning type from the indicated module. Supply the named instances, callbacks and data from your application. Use `await` inside an async function. The [first example](index.md) and [advanced program](examples/advanced.flet) include the imports and declarations for complete examples.

## `lilyframe.auth`

Module `lilyframe.auth` · `auth.flet` · `role server`

### `lilyframe.auth.authenticated`

Read the session cookie and set ctx.state["user"] on success. A null result allows the request.

**Signature**

```froglet
fun authenticated(ctx: Context): Reply?
```

**Example**

```froglet
authenticated(ctx);
```

**Failure behavior**

Returns a 401 reply for a denied session. Other adapter failures propagate to the server error handler.

### `lilyframe.auth.accounts`

Register the session table migration, signup, login, logout and current-user routes.

**Signature**

```froglet
fun accounts(service: LilyServer)
```

**Example**

```froglet
accounts(app);
```

**Failure behavior**

Open the database first. Registration can fail on a migration or duplicate route. Requests can return 400, 401, 403, 409, 415 or 429 depending on input and policy.

### `lilyframe.auth.validSession`

Recheck the current identity before delivering a private event.

**Signature**

```froglet
fun validSession(owner: String, cookie: String): Bool
```

**Example**

```froglet
validSession("ada", cookieHeader);
```

**Failure behavior**

Returns false for a missing, expired or mismatched session and for a lookup error.

[Advanced tutorial](advanced.md) · [Return to the guide](index.md)
