# lilyframe.http

Named native HTTP transports

Call `connect("catalog", "https://api.example.org")` once with a trusted origin. The returned function takes
method, relative path and JSON body, and returns Future<Answer>. It accepts GET, POST, PUT, PATCH and DELETE.
Plain HTTP is allowed for loopback IPs. The adapter refuses redirects and caps a response at 4 MiB with a
12-second timeout. Calls are synchronous in the native host. Avoid calling the same event loop from a request
handler. Add service-specific credentials through your own server transport.

[Integration example](../../examples/LilyDataDemo/README.md)

## License

Choose AGPL-3.0-only, Community if eligible, or Enterprise by written agreement.
The bundled [licence](LICENSE) includes all three options and the exclusions (EXCLUSIONS.md).
