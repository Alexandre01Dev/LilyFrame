# lilyframe.forms function reference

[Package guide](index.md) · [Setup](setup.md) · [Advanced tutorial](advanced.md)

Each call below is a fragment. Import the function or its owning type from the indicated module. Supply the named instances, callbacks and data from your application. Use `await` inside an async function. The [first example](index.md) and [advanced program](examples/advanced.flet) include the imports and declarations for complete examples.

## `lilyframe.forms.Fields`

Module `lilyframe.forms` · `forms.flet`

### `lilyframe.forms.Fields.check`

Set or clear a validation error for one field.

**Signature**

```froglet
fun check(key: String, valid: Bool, message: String)
```

**Example**

```froglet
fields.check("title", title.trim() != "", "Enter a title.");
```

**Failure behavior**

A false condition records the message. A successful recheck removes it. No validation exception is thrown.

### `lilyframe.forms.Fields.message`

Read a field's current validation message.

**Signature**

```froglet
fun message(key: String): String
```

**Example**

```froglet
fields.message("title");
```

**Failure behavior**

Returns an empty string when the key has no error.

### `lilyframe.forms.Fields.valid`

Test whether the error map is empty.

**Signature**

```froglet
fun valid(): Bool
```

**Example**

```froglet
fields.valid();
```

**Failure behavior**

Returns false while any key has an error. Fields that have never been checked do not affect the result.

## `lilyframe.forms.Pages`

Module `lilyframe.forms` · `forms.flet`

### `lilyframe.forms.Pages.init`

Cursor history for navigating a paginated collection.

**Signature**

```froglet
Pages(limit: Int)
```

**Example**

```froglet
Pages(20);
```

**Failure behavior**

Choose a positive size within the server limit. The cursor tracker does not enforce that limit.

### `lilyframe.forms.Pages.current`

Read the cursor for the selected page.

**Signature**

```froglet
fun current(): Int
```

**Example**

```froglet
pages.current();
```

**Failure behavior**

Starts at zero. Keep the initial cursor in the stack when maintaining custom navigation state.

### `lilyframe.forms.Pages.forward`

Push the next server cursor and reset next until a response arrives.

**Signature**

```froglet
fun forward()
```

**Example**

```froglet
pages.forward();
```

**Failure behavior**

A zero or non-increasing next cursor leaves the current page unchanged.

### `lilyframe.forms.Pages.back`

Pop the current cursor and reset next for the previous page.

**Signature**

```froglet
fun back()
```

**Example**

```froglet
pages.back();
```

**Failure behavior**

At the first page this does nothing.

[Advanced tutorial](advanced.md) · [Return to the guide](index.md)
