# lilyframe.orm

Map Froglet records to SQL tables

Call `repository<Draft, Item>(db, "items", fields, writeDraft, readItem)`. Each row has an owner, id and
revision. Fields are required String, Int, Bool or Float values. Register the parent first to use
`field("parentId", "Int", "parents")`. A composite foreign key keeps children within the parent's owner. The
methods are create, get, update, remove and page. Writes check the last revision. Item reads use a
per-repository cache of 128 entries for 5 seconds by default. Local changes invalidate the item. Set ttl to
zero for immediate visibility of external writes. Use explicit migrations for schema changes. The mapper
creates missing tables, with physical names like lily_e_items and f_title.

[Integration example](../../examples/LilyDataDemo/README.md)

## License

Choose AGPL-3.0-only, Community if eligible, or Enterprise by written agreement.
The bundled [licence](LICENSE) includes all three options and the exclusions (EXCLUSIONS.md).
