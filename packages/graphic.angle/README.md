# graphic.angle

It gives a Froglet program a graphics card without a window. It finds **ANGLE**, the library that browsers draw with,
opens it, and says what it is. It draws nothing itself: [`lilyframe.webgl`](../lilyframe.webgl/README.md) does, with the
ANGLE this package found. There is one ANGLE in a program, whatever the number of libraries that use it.

Use it alone to know, before you draw, whether this machine can, and with which card.

For a native program on a Mac (Apple silicon). A page does not need it: it has the browser's own WebGL2.

## Install

The package holds Froglet code only. The small library that opens ANGLE is built by you, into your own project:

```sh
sh ../LilyFrame/packages/graphic.angle/build-native.sh "$PWD"     # writes native/libgraphic_angle.dylib
```

`project.pad` says where the package is, and where that library is:

```froglet project.pad
project card {
    include std
    startup = "main.flet"
    dependencies {
        graphic.angle { path = "../LilyFrame/packages/graphic.angle" }
    }
    native graphic_angle {
        osx-arm64 = "native/libgraphic_angle.dylib"
    }
}
```

Then allow it. A package that calls native code can do all that your program can, so `frog` never allows it by itself:

```sh
frog install --allow-capability ffi
```

## Example

```froglet main.flet
import graphic.angle.{open, renderer};

match (open()) {
    Ok(what) => {
        print("found:", what);
        print("draws with:", renderer(3));
    },
    Err(why) => { print("this machine cannot draw without a window:", why); }
}
```

```sh
frog build --native main.flet -o card && ./card
```

```text
found: ANGLE ...
draws with: ANGLE ...
```

## What it gives

| Name | Gives |
|---|---|
| `open()` | `Ok` with the version and where it was found, or `Err` with the reason |
| `openAt(path)` | the same, but looks first at the absolute path you give |
| `renderer(major)` | the name of the card, for a context of OpenGL ES 2 or 3; `""` without ANGLE |
| `owner()` | the ANGLE of the program, for another library that draws |

Places are looked at in this order: the path given to `openAt`, the folder of the program, then the copy that macOS
keeps in WebKit. The current folder is never looked at. That last copy is Apple's: a new macOS may change it, so its
version and all its functions are checked before the first call.

## Limits

- Built and tested on macOS with Apple silicon only.
- The first `open` counts. A later one answers the same, even with another path.

## License

Choose AGPL-3.0-only, Community if eligible, or Enterprise by written agreement.
The bundled [licence](LICENSE) includes all three options and the exclusions (EXCLUSIONS.md).
