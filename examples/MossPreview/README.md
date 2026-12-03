# MOSS browser preview

From the repository root, on macOS or Linux, create a fresh output directory and run the example:

```bash
OUT="$(mktemp -d)" &&
  dotnet run --project examples/MossPreview/MossPreview.csproj -p:UseAppHost=false -- "$OUT" &&
  open "$OUT/index.html"
```

On Linux, replace `open` with `xdg-open`. The browser opens only if the generation succeeds.

The generated page needs no Node, web server, JavaScript or external resources. The generator makes no network
requests, although the .NET build may restore packages.

## The output directory

- Use a trusted, dedicated directory that already exists and is empty. Any entry found at the initial check makes the
  example refuse.
- Each output file is created without replacing an existing entry, but the two-file operation is not atomic. If it
  fails, partial output may remain. No files are removed.
- Paths are not sandboxed: symlink ancestors may redirect the output. This local example is not suitable for untrusted
  inputs.

## What the page is

The page is **handcrafted semantic HTML**. Its external CSS is produced by the actual typed MOSS compiler and atomic
CSS emitter, from [`showcase.moss`](showcase.moss). The example attaches the emitter's mapping from named styles to
classes, including the responsive and the hover and keyboard-focus styles. Its visual design is example code that a
project opts into, not a framework theme.

It is not a LilyFrame-generated website:
- the static HTML emitter is not used by this demo;
- standard CSS preservation is a separate API, also unused here.
