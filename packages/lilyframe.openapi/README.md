# lilyframe.openapi

Export CRUD schemas and generate typed clients

Register the same columns with `Description.collection("Note", "/notes", fields)` and the repository. Serve
encode() as JSON to expose the guarded collection contract. The importer takes an OpenAPI 3 JSON document in
input.json and writes client.flet. It supports named object schemas, local references, lists, optional fields,
scalar path and query arguments, required JSON bodies and one JSON success response. Provide operationId and a
transport. Use manual adapters for unions, composition, multipart bodies and custom auth. The importer does
not fetch remote schemas. Run it in an isolated folder as shown in tests/check.sh.

[Integration example](../../examples/LilyDataDemo/README.md)

## License

Choose AGPL-3.0-only, Community if eligible, or Enterprise by written agreement.
The bundled [licence](LICENSE) includes all three options and the exclusions (EXCLUSIONS.md).
