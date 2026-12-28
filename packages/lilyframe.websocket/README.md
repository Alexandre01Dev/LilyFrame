# lilyframe.websocket

WebSocket notifications

Call `sockets()` after registering accounts and before `serve(app)`. Subscribe to /socket on the same origin.
On a committed change call `notify(owner, "update")`. Subscribers receive ready and subsequent events. The
server checks the session on delivery and periodically while idle. Slow consumers are disconnected. Reconnect
and reread the resource after an interruption. This channel is read-only and local to the process.

[Integration example](../../examples/LilyDataDemo/README.md)
