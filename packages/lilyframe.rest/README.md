# lilyframe.rest

Encode request query parameters

Create a `RequestPath("/notes")`, add each name and value using query(name, value), then call url(). The
builder uses lily.router.paths.percentEncode. Pass raw query values and a validated relative path. The native
or browser transport checks the destination. Generated OpenAPI clients use this module.

[Integration example](../../examples/LilyDataDemo/README.md)
