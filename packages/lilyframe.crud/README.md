# lilyframe.crud

Bind guarded REST routes to a repository

Use `collection(app, "/notes", repo, authenticated, readDraft, writeNote, changed)`. A guard sets the owner
before any read or write. The change callback runs after commit. Keep notification handlers non-throwing. Use
`lilyframe.crud.client` with `client<NoteDraft, Note, NotePage>` for browser calls. Revision conflicts return
409. Unknown or differently owned rows return 404. See the [request
table](../../examples/LilyDataDemo/README.md#requests).

[Integration example](../../examples/LilyDataDemo/README.md)

## License

Choose AGPL-3.0-only, Community if eligible, or Enterprise by written agreement.
The bundled [licence](LICENSE) includes all three options and the exclusions (EXCLUSIONS.md).
