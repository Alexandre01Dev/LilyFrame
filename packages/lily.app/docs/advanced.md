# Compose ownership and role rules

[Package guide](index.md) · [Setup](setup.md) · [Function reference](reference.md)

A note owner with editing rights can update their own record. A moderator can review any record. Express the two paths as one predicate and test a change of subject.

## Prepare the project

Use the [local manifest](examples/project.pad) and [advanced program](examples/advanced.flet) from the same directory. Follow the [setup instructions](setup.md) to install the dependencies, then check this entry point explicitly.

```sh
frog check --no-fix advanced.flet
```

## Walkthrough

Construct the predicate once. Use about to change the resource under review while retaining the viewer's identity. Require a nonempty identity so an anonymous viewer cannot match an empty subject.

```froglet
import lily.app.access.{Access, access, about, check, role, allOf, anyOf, allows};

fun owner(person: Access): Bool {
    return person.user != "" && person.user == person.subject;
}
const editOwn = allOf(role("editor"), check(owner, "owner"));
const edit = anyOf(editOwn, role("moderator"));
const viewer = access("ada", ["editor"], "ada");
print(allows(edit, viewer));
print(allows(edit, about(viewer, "bea")));
print(allows(edit, access("cy", ["moderator"], "bea")));
```

## Run the exercise

```sh
frog run advanced.flet
```

## Expected behavior and recovery

Expect true for the editor's own item, false for another owner's item and true for a moderator. An unknown role simply fails membership. Apply the same decision to protected writes on the server.

## Extend the exercise

Add a read-only viewer and a suspended account to the matrix. Decide explicitly whether suspension takes precedence over moderator access and test both branches.

[Review the API and failure cases](reference.md) · [Return to the guide](index.md)
