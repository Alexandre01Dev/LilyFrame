# lilyframe.ssr

Server HTML and typed hydration

Insert trusted markup at `<!--lily-body-->` with `renderPage`. Use `island<T>(id, value, encode, render)` to
emit a section carrying an escaped JSON snapshot. The render callback owns markup and must escape dynamic text
with `escape`. Use `lilyframe.ssr.client.hydrate<T>(id, read)` to restore data and attach handlers to the
existing elements. See the paired markup.flet and page.fletx example. Only include state the current user may
see.

[Integration example](../../examples/LilyDataDemo/README.md)
