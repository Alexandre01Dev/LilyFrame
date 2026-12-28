# lilyframe.database

SQL, migrations and transactions

Open one `Database()` per process. Choose `LILY_DRIVER=sqlite3` (default), `postgres` or `mysql` and pass the
vendor DSN via `LILY_DSN`. The SQLite default is data/app.sqlite. `query(Statement(sql: sql, values: values))`
returns JSON. Use application-owned SQL, string parameters and driver placeholders (`$1` for PostgreSQL, `?`
for SQLite/MySQL). `transaction(steps)` commits the list together. `migrate("addNotesV2", steps)` records
completed versions in lily_versions. Serialize releases. MySQL may commit DDL implicitly. Apply compatible
changes before mapping a changed table. See [the data test](../../examples/LilyDataDemo/tests/data.flet).

[Integration example](../../examples/LilyDataDemo/README.md)

## License

Choose AGPL-3.0-only, Community if eligible, or Enterprise by written agreement.
The bundled [licence](LICENSE) includes all three options and the exclusions (EXCLUSIONS.md).
