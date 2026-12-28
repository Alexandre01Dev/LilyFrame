# lilyframe.realtime

Owner-scoped server-sent events

Create `Topic(validSession)`, call `listen(app, "/events", authenticated)`, then `publish(owner, "update")`. A
connection is checked again before each delivery. Include live.js after the browser bridge and call
`send("lily-watch", "/events")` from the client. A lily-change event tells the page to refresh, including on
reconnection. These are transient notifications within one process. Keep authoritative data in the repository.

[Integration example](../../examples/LilyDataDemo/README.md)

## License

Choose AGPL-3.0-only, Community if eligible, or Enterprise by written agreement.
The bundled [licence](LICENSE) includes all three options and the exclusions (EXCLUSIONS.md).
