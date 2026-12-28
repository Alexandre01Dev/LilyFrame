# lilyframe.backend

Optional C ABI for the selected Go drivers

The consuming app declares `capabilities ffi, net` and the target-specific `native lilykit` path.
`adapter(operation, key, payload)` returns UTF-8 data or throws a typed LilyFrame error. Pointers stay on the
native side. Build only the modules you use. For example, from LilyDataDemo run `bash
../../packages/lilyframe.backend/build.sh build orm http`. The builder includes database for orm/auth, and
auth and deploy for storage/websocket. Rebuild Froglet in the final directory whenever the library moves. The
Go module is assembled in a scratch directory with the selected sibling sources. Use Go 1.26.12, cgo, Clang
and the bundled SQLite sources from go-sqlite3.

[Integration example](../../examples/LilyDataDemo/README.md)

## License

Choose AGPL-3.0-only, Community if eligible, or Enterprise by written agreement.
The bundled [licence](LICENSE) includes all three options and the exclusions (EXCLUSIONS.md).
