# Round-trip a typed route and query

[Package guide](index.md) · [Setup](setup.md) · [Function reference](reference.md)

Use the pure path module to test an address before mounting a router. A note id belongs to the path, while the selected tab belongs to the query.

## Prepare the project

Use the [local manifest](examples/project.pad) and [advanced program](examples/advanced.flet) from the same directory. Follow the [setup instructions](setup.md) to install the dependencies, then check this entry point explicitly.

```sh
frog check --no-fix advanced.flet
```

## Walkthrough

Compile an integer pattern and reject syntax errors before matching. Split the query, capture the id in a fresh parameter list and reconstruct the path. Read the tab from a separate query map.

```froglet
import lily.router.paths.{compile, noParams, matches, splitAddress, parseQuery, fill, get};

const pattern = compile("/notes/{id:int}");
if (pattern.error != "") { throw Error("PATTERN", pattern.error); }
const address = splitAddress("/notes/42?tab=edit+history");
const captured = noParams();
if (matches(pattern, address.path, captured)) {
    print(fill(pattern.source, captured));
    print(get(parseQuery(address.query), "tab") ?? "overview");
}
print(matches(pattern, "/notes/draft", noParams()));
```

## Run the exercise

```sh
frog run advanced.flet
```

## Expected behavior and recovery

Expect /notes/42, then "edit history", then false for /notes/draft. A valid pattern can still miss a particular address. Keep malformed patterns distinct from valid routes that did not match.

## Extend the exercise

Add a static /notes/new pattern. Compare rank for candidates only after matches succeeds, and allocate a fresh capture object per candidate.

[Review the API and failure cases](reference.md) · [Return to the guide](index.md)
