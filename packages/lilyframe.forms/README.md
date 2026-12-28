# lilyframe.forms

Validation and pagination state

Use `Fields()`, call check for each field and render message(key) alongside each control. Check valid() before
submission, and also validate on the server. `Pages(size)` holds a cursor stack. Set next from each result,
then call forward() or back() and pass current() to the next page request.

[Integration example](../../examples/LilyDataDemo/README.md)

## License

Choose AGPL-3.0-only, Community if eligible, or Enterprise by written agreement.
The bundled [licence](LICENSE) includes all three options and the exclusions (EXCLUSIONS.md).
