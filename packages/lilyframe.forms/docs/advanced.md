# Keep validation and page history in sync

[Package guide](index.md) · [Setup](setup.md) · [Function reference](reference.md)

A search form can leave stale page cursors behind when a user edits its filter. Keep the existing results while the draft is invalid and reset the cursor history only after validation.

## Prepare the project

Use the [local manifest](examples/project.pad) and [advanced program](examples/advanced.flet) from the same directory. Follow the [setup instructions](setup.md) to install the dependencies, then check this entry point explicitly.

```sh
frog check --no-fix advanced.flet
```

## Walkthrough

Simulate the second page of an existing search. Validate two fields independently. Correct the invalid value, check the combined result, then create a fresh history for the new query at the same page size.

```froglet
import lilyframe.forms.{Fields, Pages};

const fields = Fields();
var history = Pages(20);
history.next = 42;
history.forward();
fields.check("search", false, "Enter a search term.");
fields.check("limit", history.limit <= 100, "Reduce the page size.");
print(fields.message("search"));
print(history.current());
fields.check("search", "tea".trim() != "", "Enter a search term.");
if (fields.valid()) { history = Pages(history.limit); }
print(history.current());
```

## Run the exercise

```sh
frog run advanced.flet
```

## Expected behavior and recovery

Expect "Enter a search term.", 42 and 0. A successful check removes only its own message. A next cursor of zero denotes the end, and forward ignores non-increasing cursors.

## Extend the exercise

Tag each request with the current filter and cursor. Discard a late response from an earlier search so it cannot change the active next cursor.

[Review the API and failure cases](reference.md) · [Return to the guide](index.md)
