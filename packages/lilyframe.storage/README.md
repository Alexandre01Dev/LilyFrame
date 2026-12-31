# lilyframe.storage

Stream private binary attachments

After `accounts(app)` and before `serve(app)`, call `attachments("data/files", 8388608)`. POST an
application/octet-stream body to /files/ and retain the returned id and byte count. GET, HEAD and DELETE use
/files/{id}, and GET /files/ lists the person's own: `{"files": [{"id": "…", "bytes": 5120, "at": 1798761600}], "most": 1000}`, the last one
first. Downloads support byte ranges. Files belong to the authenticated principal. The example uses
local disk. A person keeps 1,000 files at most, the third argument: one more gets 507, also while another one that is still coming holds the last
place. Configure both bounds and a retention
policy for the application.

An application that already keeps more than a thousand files for one person must give its own `maxFiles` when it takes this version:
`attachments("data/files", 8388608, 20000)`.

[Integration example](../../examples/LilyDataDemo/README.md)

## License

Choose AGPL-3.0-only, Community if eligible, or Enterprise by written agreement.
The bundled [licence](LICENSE) includes all three options and the exclusions (EXCLUSIONS.md).
