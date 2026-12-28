# One notes project, three desktop builds

Use a self-hosted Froglet with project roles, role modifiers and native page continuations. Set `FROG` to an
absolute path if needed. The scripts use Node 22 or later. No npm installation is required.

## Run in a browser

```sh
bash build.sh dev
./build/notes
```

Open [the notes page](http://127.0.0.1:8787/) at that exact origin. Stop the process with Ctrl+C.
Use `bash build.sh prod` to select production. This development server reads files from the `web/`
folder beside it. Move the `build` folder as a whole. All data is public to callers on loopback and lives in memory.
No accounts, persistence or synchronization are included.

## Package for macOS

Use the Apple command line tools. The desktop builds bundle their assets and run from another directory.
These examples are local development builds without distribution signing or notarization.

| Build command | Run | How the app reaches its data |
| --- | --- | --- |
| `bash desktop.sh direct` | `open build/NotesLocal.app` | FrogLight loads native Froglet logic in its process. No port, WebKit or JSON round trip. |
| `bash desktop.sh embedded` | `open build/Notes.app` | A WebKit window and native HTTP service share one executable. The OS assigns the port on loopback. Closing the window ends the service. |
| `bash desktop.sh split` | `./build/NotesServer` then `open build/NotesClient.app` | Independent server and WebKit client. A browser can use the same local address. |

The direct build needs `FROGLIGHT` pointing to a recent macOS `froglight` beside `Engine.dylib`. Use
`bash desktop.sh all` for all three builds. For the embedded option, `build/embedded/Notes` is the complete
executable. The split client defaults to loopback port 8787. Run `./build/NotesClient https://example.org/`
to open an explicitly chosen HTTPS deployment serving this page. Set `PORT` when building the split server
to choose another local port. A zero value requests a free port, printed on startup. Supply the printed
address to the client. A remote deployment needs its own authentication, trusted origin and transport setup.

## Follow the binding

- [project.pad](project.pad) activates the syntax package, roles, families and entry points.
- [notes.lily](notes.lily) generates [records](src/api.flet), a [client](src/apiClient.flet) and
  [server bindings](src/apiServer.flet). See the [REST guide](../../packages/lilyframe/rest/README.md).
- [notes.flet](src/notes.flet) has the typed client calls, direct implementation and server registrations.
  [domain.flet](src/domain.flet) and the validation in [contract.flet](src/contract.flet) run on device and server.
- [screen.fletx](src/screen.fletx) renders the same form in the browser and the direct application.
- [application.flet](src/application.flet) sets up routes. [service.flet](src/service.flet) supplies the dev assets.

`GET /health` checks the process. `GET /data/summary` gives the count. `POST /actions/notes` takes a JSON
object with a text field. `GET /notes/1` reads the first note. `GET /recent` renders HTML without JavaScript.

## Check

`bash tests/check.sh` builds the service and client, exercises generated and handwritten handlers on ephemeral
loopback ports, checks access decisions, types and role isolation, and runs an imported OpenAPI client with a
test transport. The test scope header exists only in the fixture. The tests never contact a third-party service.

For an interactive regression test, evaluate [tests/views.js](tests/views.js) in the console of a freshly
started empty local demo. It creates two notes, delays one write and one read, tests duplicate submissions,
preserves a newer draft, and verifies that the last count and the validation message win.

After building all desktop modes, run `cd build && python3 ../tests/desktop.py` with the default port free.
It reports five sequential launches with the first health response and the server RSS, checks the WebKit
windows through rendering the count, and saves a native screenshot for visual inspection.
