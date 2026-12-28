# lilyframe.rest

Encode request query parameters

Create a `RequestPath("/notes")`, add each name and value using query(name, value), then call url(). The
builder uses lily.router.paths.percentEncode. Pass raw query values and a validated relative path. The native
or browser transport checks the destination. Generated OpenAPI clients use this module.

[Integration example](../../examples/LilyDataDemo/README.md)

## License

Choose AGPL-3.0-only, Community if eligible, or Enterprise by written agreement.
The bundled [licence](LICENSE) includes all three options and the exclusions (EXCLUSIONS.md).
