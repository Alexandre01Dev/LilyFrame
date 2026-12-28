# lilyframe.storage

Stream private binary attachments

After `accounts(app)` and before `serve(app)`, call `attachments("data/files", 8388608)`. POST an
application/octet-stream body to /files/ and retain the returned id and byte count. GET, HEAD and DELETE use
/files/{id}. Downloads support byte ranges. Files belong to the authenticated principal. The example uses
local disk. Configure the size bound and a retention policy for the application.

[Integration example](../../examples/LilyDataDemo/README.md)
