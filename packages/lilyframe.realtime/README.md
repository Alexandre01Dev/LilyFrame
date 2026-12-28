# lilyframe.realtime

Owner-scoped server-sent events

Create `Topic(validSession)`, call `listen(app, "/events", authenticated)`, then `publish(owner, "update")`. A
connection is checked again before each delivery. Include live.js after the browser bridge and call
`send("lily-watch", "/events")` from the client. A lily-change event tells the page to refresh, including on
reconnection. These are transient notifications within one process. Keep authoritative data in the repository.

[Integration example](../../examples/LilyDataDemo/README.md)
