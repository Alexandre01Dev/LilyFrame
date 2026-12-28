# LilyFrame notes

Use a self-hosted Froglet with `--role`. Set `FROG` to its absolute path if needed. From this folder, run

```sh
bash build.sh dev
./build/notes
```

Open [the notes page](http://127.0.0.1:8787/) using that exact origin. Stop the server with Ctrl+C. Build both programs with `bash build.sh prod` to select the production variant. Both use a local, public, in-memory note list. Stopping the process clears it. The example grants read access only to `web/`, relative to the project. Build again if you move the project.

- [project.pad](project.pad) imports the roles and selects the two entries.
- [contract.flet](src/contract.flet) defines records, codecs and the validation rule for a note.
- [notes.flet](src/notes.flet) combines client functions with a server-only class and its HTTP registrations.
- [page.fletx](src/page.fletx) renders a form, handles pending and error states, and refreshes the count after a write.
- [service.flet](src/service.flet) starts the server and serves only the chosen text assets.

`GET /health` checks the process. `GET /data/summary` gives the count. `POST /actions/notes` takes a JSON object with a `text` field. `GET /notes/1` reads the first note. `GET /recent` shows an HTML list that works with JavaScript disabled.

Run `bash tests/check.sh` with Node 22 or later. It builds both programs, starts a separate fixture on an ephemeral loopback port, tests middleware and typed actions, checks the browser transport, and verifies role isolation. The fixture's artificial scope header exists only for those tests. See [the package guide](../../packages/lilyframe/README.md) for access control, transport and deployment details.
