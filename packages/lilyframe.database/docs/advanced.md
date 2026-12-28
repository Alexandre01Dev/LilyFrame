# Prove a transaction rolls back

[Package guide](index.md) · [Setup](setup.md) · [Function reference](reference.md)

Use a fresh in-memory SQLite database. This experiment deliberately writes a duplicate primary key inside one batch so the second statement fails after the first has succeeded.

## Prepare the project

Use the [local manifest](examples/project.pad) and [advanced program](examples/advanced.flet) from the same directory. Follow the [setup instructions](setup.md) to install the dependencies, then check this entry point explicitly.

```sh
frog check --no-fix --role server advanced.flet
```

For execution, build the selected native adapter from the example project directory. This uses the Go toolchain and a C compiler. Check that the library path in the manifest matches your target.

```sh
bash ../../packages/lilyframe.backend/build.sh build database
```

## Walkthrough

Create a ledger with a named migration. Run both inserts on one transaction and keep the query outside the catch block. The query checks persisted state independently of the reported failure.

```froglet
role server
import lilyframe.database.{Database, Statement};

const db = Database();
const schema = Statement(sql: "CREATE TABLE ledger (id INTEGER PRIMARY KEY, label TEXT)", values: List<String>());
db.migrate("ledgerV1", [schema]);
const first = Statement(sql: "INSERT INTO ledger VALUES (1, ?)", values: ["credit"]);
const duplicate = Statement(sql: "INSERT INTO ledger VALUES (1, ?)", values: ["debit"]);
try {
    db.transaction([first, duplicate]);
} catch (fault: Error) {
    if (fault.code != "LILY_BACKEND") { db.close(); throw fault; }
    print(fault.code);
}
print(db.query(Statement(sql: "SELECT label FROM ledger ORDER BY id", values: List<String>())));
db.close();
```

## Run the exercise

```sh
LILY_DRIVER=sqlite3 LILY_DSN=':memory:' frog run --role server advanced.flet
```

## Expected behavior and recovery

Expect LILY_BACKEND and an empty array. A row would indicate that the inserts were not atomic. Rerunning the migration with the same version skips the schema change. Close the pool when the exercise ends.

## Extend the exercise

Change the second id to 2 and expect two rows. When adapting this to PostgreSQL, use numbered placeholders and test migrations separately from business transactions.

[Review the API and failure cases](reference.md) · [Return to the guide](index.md)
