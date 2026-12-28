# lilyframe.deploy

Local releases, HTTPS and snapshots

Call `serve(app)` last. The gateway forwards to a local std.http server. HTTP listens on loopback only. For
TLS set LILY_CERT and LILY_KEY to certificate chain and key files. Use LILY_PUBLIC_ORIGIN for the exact
external HTTPS origin. A reverse proxy must preserve the public Host, forward socket upgrades and stream SSE.
Keep the upstream private. See [deployment commands](../../examples/LilyDataDemo/README.md#local-releases).
The release script tests a temporary SQLite store before switching current. Rollback switches application code
only. Stop the service before copying data with snapshot.py.

[Integration example](../../examples/LilyDataDemo/README.md)

## License

Choose AGPL-3.0-only, Community if eligible, or Enterprise by written agreement.
The bundled [licence](LICENSE) includes all three options and the exclusions (EXCLUSIONS.md).
