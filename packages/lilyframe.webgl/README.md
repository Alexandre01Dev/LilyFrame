# lilyframe.webgl

WebGL 1 and 2 in a native Froglet program, without a window and without a page: you draw into memory and read the pixels
back. Use it to make pictures on a server or in a tool, or to test what a page draws.

Each call goes through the same checks as a page's in LilyFrame's own browser: sizes, places in a buffer, types, memory.
A wrong call gives an error and draws nothing.

To draw in a page, use [`lilyframe.graphic`](../lilyframe.graphic/README.md) instead. It has the browser's own WebGL2.

## Install

The package holds Froglet code only. You build two small libraries into your own project:

```sh
sh ../LilyFrame/packages/graphic.angle/build-native.sh "$PWD"      # native/libgraphic_angle.dylib
sh ../LilyFrame/packages/lilyframe.webgl/build-native.sh "$PWD"    # native/liblilyframe_webgl.dylib
```

```froglet project.pad
project triangle {
    include std
    startup = "main.flet"
    dependencies {
        graphic.angle { path = "../LilyFrame/packages/graphic.angle" }
        lilyframe.webgl { path = "../LilyFrame/packages/lilyframe.webgl" }
    }
    native graphic_angle {
        osx-arm64 = "native/libgraphic_angle.dylib"
    }
    native lilyframe_webgl {
        osx-arm64 = "native/liblilyframe_webgl.dylib"
    }
}
```

Then allow it. A package that calls native code can do all that your program can, so `frog` never allows it by itself:

```sh
frog install --allow-capability ffi
```

## Example

A triangle of 16 by 8 pixels, printed as letters.

```froglet main.flet
import lilyframe.webgl.{Gl, call, callWith, close, openContext, readPixels};

fun shader(gl: Gl, id: Int, kind: Int, text: String) {
    call(gl, "createObject ${kind}");                 // 6: a vertex shader, 7: a pixel shader
    call(gl, "shaderSource ${id} \"${text}\"");
    call(gl, "compileShader ${id}");
}

fun draw(gl: Gl) {
    call(gl, "createObject 1");                       // object 1, a buffer
    call(gl, "bindBuffer 0x8892 1");
    callWith(gl, "bufferData 0x8892 0 0x88E4 @f32 1 0 0", [-1.0, -1.0, 1.0, -1.0, 0.0, 1.0]);
    shader(gl, 2, 6, "attribute vec2 place; void main() { gl_Position = vec4(place, 0.0, 1.0); }");
    shader(gl, 3, 7, "precision mediump float; void main() { gl_FragColor = vec4(0.2, 0.8, 0.4, 1.0); }");
    call(gl, "createObject 5");                       // object 4, a program
    call(gl, "attachShader 4 2");
    call(gl, "attachShader 4 3");
    call(gl, "linkProgram 4");
    call(gl, "useProgram 4");
    call(gl, "attribArray 0 1");
    call(gl, "vertexAttribPointer 0 2 0x1406 0 0 0 0");
    call(gl, "drawArrays 4 0 3 -1");
    print("error:", call(gl, "getError"));
}

fun main() {
    const gl = openContext(16, 8, 1);
    if (gl == null) {
        print("this machine has no ANGLE");
        return;
    }
    draw(gl);
    const pixels = readPixels(gl, 0, 0, 16, 8);
    // The bottom row comes first.
    for (row in 0..8) {
        List<String> line = [];
        for (x in 0..16) {
            line.add(if (pixels[((7 - row) * 16 + x) * 4 + 1] > 100) "#" else ".");
        }
        print(line.join(""));
    }
    close(gl);
}

main();
```

```sh
frog build --native main.flet -o triangle && ./triangle
```

```text
error: {"ret":0}
.......#........
......###.......
.....#####......
....#######.....
...#########....
..###########...
.#############..
###############.
```

## What it gives

| Name | Gives |
|---|---|
| `openContext(width, height, version)` | a context of WebGL `version`, or null. `depth: true` gives it a depth buffer |
| `call(gl, request)` | one call: its name, then its arguments. The answer is JSON: `{"ret":...}` or `{"error":...}` |
| `callWith(gl, request, numbers)` | the same, with the numbers of `@f32`, `@u16`, `@u8`... |
| `readPixels(gl, x, y, width, height)` | four numbers from 0 to 255 for each pixel, the bottom row first |
| `close(gl)` | gives its memory back. A call after that answers `{"error":"the context is closed"}` |

The names of the calls and the order of their arguments are those of LilyFrame's page bridge: the list is `ops!` in
`native/lilyframe-webgl/src/front.rs`.

## Limits

- Built and tested on macOS with Apple silicon only.
- One context holds 256 MB at most.
- There is no scene and no shader language here. `frog dew file.dew Name -o folder` writes the GLSL of a `.dew` shader.

## License

Choose AGPL-3.0-only, Community if eligible, or Enterprise by written agreement.
The bundled [licence](LICENSE) includes all three options and the exclusions (EXCLUSIONS.md).
