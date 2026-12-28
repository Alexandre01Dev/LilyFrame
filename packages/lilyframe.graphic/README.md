# lilyframe.graphic

WebGL2 for a page, with little to write: shapes, textures, shaders in `.dew` files, pictures to draw into, effects, and
a frame loop that stops when nobody looks. The whole of WebGL2 stays there under it (`gl.web`).

Use it for your own renderer: particles, a background, a chart, a 2D game. For a 3D scene with lights and models, use
[Willow](../lilyframe.willow/README.md), which is built on it.

It works in every browser with WebGL2, and in a `.flet` page of LilyFrame's browser.

## Install

```froglet project.pad
project glow {
    include std
    startup = "main.flet"
    dependencies {
        lilyframe.graphic { path = "../LilyFrame/packages/lilyframe.graphic" }
    }
}
```

There is nothing else to build and nothing to allow.

## Example

A square of light that moves. Three files.

```dew glow.dew
/// A soft light that turns around the middle.
export shader Glow(time: Float, tone: Color = #58c26a) {
    pixel {
        const place = uv - vec2(0.5) + vec2(cos(time), sin(time)) * 0.1
        color = mix(#101820, tone, 1.0 - smoothstep(0.1, 0.45, length(place)))
    }
}
```

```html index.html
<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>Glow</title>
<style>canvas { width: 400px; height: 400px }</style>
</head>
<body>
<canvas id="screen">A soft green light</canvas>
</body>
</html>
```

```froglet main.flet
include std.dom;
include "index.html" as page;
include lilyframe.graphic;
import glow.{Glow};

fun start() {
    const gl: Graphic? = openGl(document.getElementById("screen"));
    if (gl == null) {
        return;                                  // no WebGL2: what stands in the canvas is shown
    }
    const square = gl.geometry();
    square.floats("position", [-1.0, -1.0, 0.0, 1.0, -1.0, 0.0, 1.0, 1.0, 0.0, -1.0, 1.0, 0.0]);
    square.floats("uv", [0.0, 1.0, 1.0, 1.0, 1.0, 0.0, 0.0, 0.0], size: 2);
    square.indices([0, 1, 2, 0, 2, 3]);
    const glow = Glow(time: 0.0);
    gl.loop(fun(dt: Float) {
        glow.time += dt;
        gl.clear(0.0, 0.0, 0.0);
        gl.draw(square, glow);
    });
}

start();
```

```sh
frog build --target web main.flet -o site     # then serve the folder `site`
```

`examples/particles` is a larger one: 20,000 particles in one call, into a picture, softened on the way to the canvas.

## What it gives

| | |
|---|---|
| `openGl(canvas)` | the drawing of a canvas, or null without WebGL2. `own: true` gives it a context of its own |
| `gl.geometry()` | `floats(name, numbers, size, each)`, `indices`, `update`, `free` |
| `gl.texture(address)`, `gl.image(element)`, `gl.pixels(...)` | pictures a shader reads |
| `gl.target(scale, depth)` | a picture to draw into, that follows the size of the canvas; `side: 1024` for a square |
| `gl.draw(shape, shader, instances, blend, depth, cull)` | one draw |
| `gl.pass(effect, picture)` | an `effect` of a `.dew` file, over the whole picture |
| `gl.together(draws)` | many draws, cheaper: what is set already is not set again. No call of `gl.web` in it |
| `gl.into(target)`, `gl.clear(...)`, `gl.readPixels(...)` | where the draws go, and what is there |
| `gl.loop(step)`, `gl.still(step)` | a picture at each frame, or only when something changed |

The language of `.dew` files is in Froglet's `Docs/froglet/shader.md`.

## Good to know

- All the canvases of a page share one WebGL context, because a browser allows few of them. A page with one large canvas
  that always moves is faster with `own: true`.
- `loop` rests while the canvas is out of sight. For who asks their system for less motion, it draws one picture.
- A shader is compiled aside: the first pictures may miss it, and the page never stops for it.

## License

Choose AGPL-3.0-only, Community if eligible, or Enterprise by written agreement.
The bundled [licence](LICENSE) includes all three options and the exclusions (EXCLUSIONS.md).
