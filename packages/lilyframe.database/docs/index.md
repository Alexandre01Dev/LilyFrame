# lilyframe.database

Read an application-controlled query through SQLite, PostgreSQL or MySQL. The driver returns a JSON array.

## Bind a query parameter

```froglet
role server
import lilyframe.database.{Database, Statement};

const db = Database();
const sql = if (db.driver == "postgres") "SELECT CAST(\$1 AS TEXT) AS label" else "SELECT ? AS label";
print(db.query(Statement(sql: sql, values: ["field notes"])));
db.close();
```

Open one Database per process. LILY_DRIVER defaults to sqlite3. The other accepted values are postgres and mysql. Set LILY_DSN in the service environment. A migration records its name in lily_versions. Serialize releases and account for implicit DDL commits in MySQL.

[Set up the project](setup.md) · [Read the example](examples/main.flet)

[Function reference and errors](reference.md) · [Advanced tutorial](advanced.md)
