# lilyframe.forms

Collect independent validation errors and manage forward and back navigation by cursor.

## Validate a field and advance a cursor

```froglet
import lilyframe.forms.{Fields, Pages};

const fields = Fields();
fields.check("title", false, "Enter a title.");
print(fields.message("title"));
const pages = Pages(10);
pages.next = 12;
pages.forward();
print(pages.current());
```

Run check for each field. Show message next to its input. Assign the latest response's next cursor before calling forward. Use back to return to the previous cursor.

[Set up the project](setup.md) · [Read the example](examples/main.flet)

[Function reference and errors](reference.md) · [Advanced tutorial](advanced.md)
