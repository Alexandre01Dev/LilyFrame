# Field notes

A private notebook in one Froglet project. The browser, native service and macOS window share record types.
The [package index](../../packages/lilyframe/README.md#optional-full-stack-packages) links to the API of each package.

## Run

From this directory, set FROG to the absolute path of a self-hosted frog supporting roles,
package-defined modifiers, HttpEvents and byte responses. Use the checked-in project.pad and frog.lock.
The full build uses Go 1.26.12 with cgo and Clang. No Node service is required.
If the native driver is already present in build, use `bash build.sh --prebuilt` instead.

```sh
bash build.sh
bash run.sh
```

Open http://127.0.0.1:8787 and create a local account with a new password of at least 12 characters.
The local launcher enables registration. Restart with `LILY_SIGNUP=0 bash run.sh` to close it.
The default SQLite file and attachments stay in data/. Keep this directory private.
Specify LILY_DRIVER and LILY_DSN to use a separate PostgreSQL or MySQL database.
Use a dedicated database with schema creation rights on initial setup. Keep credentials out of source control.

On macOS arm64, `bash desktop.sh` also builds two WebKit apps. Use `--prebuilt` for the supplied drivers.
Open build/FieldNotes.app to start a local service on a dynamic port in the same process. Its separate
store lives in `~/Library/Application Support/local.lilyframe.FieldNotes/data`. A new window uses a
fresh cookie store. To share the browser's database, launch run.sh and open build/FieldNotesClient.app
instead. The client also accepts an HTTPS URL as its first command-line argument.
Build in the final directory. The native file grant binds its absolute path. Rebuild after moving the kit.

## Follow one edit

1. [project.pad](project.pad) chooses server or client entry points and the dev/prod variant.
   [model.flet](src/model.flet) holds the shared codecs. `role server` excludes the service from the client.
2. [service.flet](src/service.flet) registers a repository, sessions, the CRUD routes and the contract.
   A role alone publishes nothing. `authenticated` derives the owner from the cookie on every request.
3. [markup.flet](src/markup.flet) renders the first page with an escaped state snapshot. The build
   embeds the web files into generated src/assets.flet. Run build.sh before checking the server in isolation.
4. [page.fletx](src/page.fletx) hydrates the existing rows. It sends a typed draft with the revision.
   A commit invalidates the item cache. A change event tells each connected view of that owner to reload.

```froglet
const fields = [field("text", "String"), field("done", "Bool")];
const notes = repository<NoteDraft, Note>(db, "notes", fields, writeDraft, readNote);
spec.collection("Note", "/notes", fields);
collection(app, "/notes", notes, authenticated, readDraft, writeNote, changed);
```

## Requests

| Path | Methods | Behavior |
| --- | --- | --- |
| /session/new, /session/login | POST | JSON name and password. Returns a session cookie. |
| /session, /session/logout | GET, POST respectively | Read identity or revoke the current ticket. |
| /notes | GET, POST | Cursor page or create a draft. GET accepts after, limit, field and value. |
| /notes/{id} | GET, PUT, DELETE | PUT and DELETE require ?revision=N. Stale writes return 409. |
| /files/ | POST | Authenticated binary body. Returns the attachment id. |
| /files/ | GET | The person's own attachments: id, size and time. |
| /files/{id} | GET, HEAD, DELETE | Private file with range reads. |
| /events, /socket | GET, WebSocket upgrade | Change notifications for this account. |
| /openapi.json, /health | GET | Public notes contract and service status. |

Filter with `/notes?field=done&value=true`. The comparison value is a URL-encoded JSON scalar.
A page returns items and the last id to resume from. A zero next value marks the end.
The default maximum is 100 rows per page. Override it with LILY_PAGE_LIMIT.

## Verification

Run `frog test --role server tests/components_test.flet` for six focused checks on cache expiration, forms,
query encoding, shared validation, server-rendered state and the API contract. Each test also runs in check.sh.
From the repository root, `python3 scripts/check-frogpkg.py` verifies every package guide and its sample.
To retain the staged documentation, pass `--output` with a new directory outside the packages tree.

Run `bash tests/check.sh` with Python 3, or add `--prebuilt` to reuse the native kit.
The two expected backend failure logs exercise a rollback and a rejected cross-owner reference.
Set PYTHON to an interpreter containing openapi-spec-validator and websockets (sync client with proxy support)
and set LILY_EXTRA_TESTS=1 to run those optional checks. The HTTP tests always use temporary SQLite
when called through check.sh. Only point tests/http.py directly at a disposable test database.
The exported JSON and regenerated client are available under build/open. Use `bash tests/desktop.sh` for WebKit.

## Local releases

Run these commands after building. Keep the release root private. The stage script compiles into
a versioned folder, checks /health against scratch storage and switches the current link.
It expects the local packages and examples layout in this repository. It requires Python 3.

```sh
release=../../packages/lilyframe.deploy
bash "$release/release.sh" stage "$PWD/build/deployment" "$PWD"
LILY_DEV_HTTP=1 LILY_SIGNUP=1 bash "$release/release.sh" run "$PWD/build/deployment"
```

Stop the old process when switching. After two stages, choose the previous binary with
`bash "$release/release.sh" rollback "$PWD/build/deployment"` and start it again.
State stays in build/deployment/state. Always plan compatible database migrations.

For offline SQLite backup, stop writes and use fresh destinations. Protect the backup like the live database.

```sh
python3 -I "$release/snapshot.py" backup data build/backup
python3 -I "$release/snapshot.py" restore build/backup build/restored
```

The restore checks integrity and revokes sessions. Verify the restored folder before using it.
For public hosting configure [TLS](../../packages/lilyframe.deploy/README.md), monitoring,
access controls, service supervision and a database-specific backup plan. Cache, throttling and events
are process-local. Multiple server replicas need shared invalidation and coordinated rate limiting.
