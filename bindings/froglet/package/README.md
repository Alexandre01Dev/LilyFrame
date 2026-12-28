# lilyframe.embed

Use `lilyframe.embed` to display a LilyFrame page inside a Froglet program. The host needs
the `ffi` capability and the native `lilyframe_embed` library.

Import `View` and `Picture` from `lilyframe.embed`. Open a page with `View.open`, pass input
to the view and call `update()` each frame. When `pixels(picture)` returns true, draw the new image.

## License

Choose AGPL-3.0-only, Community if eligible, or Enterprise by written agreement.
The bundled [licence](LICENSE) includes all three options and the exclusions (EXCLUSIONS.md).
