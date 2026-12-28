# lilyframe.forms

Validation and pagination state

Use `Fields()`, call check for each field and render message(key) alongside each control. Check valid() before
submission, and also validate on the server. `Pages(size)` holds a cursor stack. Set next from each result,
then call forward() or back() and pass current() to the next page request.

[Integration example](../../examples/LilyDataDemo/README.md)
