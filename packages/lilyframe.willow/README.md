# Willow: `lilyframe.willow` and `graphic.willow`

A 3D scene in a page, written as tags. A box, a light and a camera are three lines. Willow finds what is out of sight,
sorts what is transparent, reads `.glb` models, makes the shadows of a sun, and says what is under the pointer.

- `lilyframe.willow` is the page side: the tags, the canvas, the mouse, the files.
- `graphic.willow` is the scene alone. It knows no page: a game can use it and draw its list itself.

For your own renderer without a scene, use [`lilyframe.graphic`](../lilyframe.graphic/README.md).

## Install

```froglet project.pad
project boxes {
    include std
    startup = "main.fletx"
    dependencies {
        graphic.willow { path = "../LilyFrame/packages/graphic.willow" }
        lilyframe.graphic { path = "../LilyFrame/packages/lilyframe.graphic" }
        lilyframe.willow { path = "../LilyFrame/packages/lilyframe.willow" }
    }
}
```

There is nothing else to build and nothing to allow.

## Example

A box that turns on a floor, in the sun. Drag to turn around it, and click it to change its color.

```froglet main.fletx
include std.dom;
import graphic.shader.{Color};
import graphic.willow.paint.{Paint};
import lilyframe.willow.{Box, Camera, Light, Plane, Scene};

const orange = Paint(color: Color(0.95, 0.5, 0.2), roughness: 0.4);
const green = Paint(color: Color(0.35, 0.7, 0.3), roughness: 0.4);
const floor = Paint(color: Color(0.8, 0.82, 0.78), roughness: 0.9);

export fun App(): Node {
    state turned = 0.0;
    state isGreen = false;
    return <Scene className="scene" label="A box on a floor, in the sun" onFrame={fun(dt: Float) { turned += dt * 0.5; }}>
        <Camera at={[2.5, 2.0, 4.0]} look={[0.0, 0.4, 0.0]} orbit={true} lowest={0.05}/>
        <Light at={[3.0, 6.0, 2.0]} strength={2.5} shadow={3.0}/>
        <Plane size={8.0} material={floor}/>
        <Box at={[0.0, 0.5, 0.0]} turn={[0.0, turned, 0.0]} material={if (isGreen) green else orange} onClick={fun(hit: Any) { isGreen = !isGreen; }}/>
    </Scene>;
}
```

```sh
frog build --target web main.fletx -o site     # then serve the folder `site`
```

Give `.scene` a size in your style sheet.

`examples/frog` is a whole scene: a model from a file, a sun and a lamp, shadows, a material written as a `.dew` shader,
and the same screen as a `.flet` page. `examples/gallery` shows every tag.

## In a `.flet` page

A browser that reads `.flet` gives a page no package, because it trusts none. The folder of the page holds a copy of the
three it needs, then you open the address of `page.flet`:

```sh
mkdir graphic lilyframe
cp -R ../LilyFrame/packages/graphic.willow/willow* graphic/
cp -R ../LilyFrame/packages/lilyframe.willow/willow* lilyframe/
cp ../LilyFrame/packages/lilyframe.graphic/graphic.flet lilyframe/
```

The page's first file exports `start`: `export fun start() { document.body.append(App()); }`. The address of a folder
opens its `index.html`, which names that file: `<script type="application/froglet" src="page.flet"></script>`.

## The tags

| Tag | |
|---|---|
| `Scene` | the canvas. `onFrame`, `ambient`, `label`, `fallback`, `onDraw` |
| `Camera` | `at`, `look`, `angle`; `orbit` lets the mouse, a finger, the wheel and the arrows turn it |
| `Light` | `kind`: `sun` or `lamp`; `color`, `strength`, `reach`; `shadow`, for one sun |
| `Box`, `Sphere`, `Plane`, `Mesh`, `Points` | a shape, with a `material` or a `shader` |
| `Model` | a `.glb` file |
| `Group` | what it holds moves with it. `thing={...}` for what moves at each picture |
| `Effect` | an `effect` of a `.dew` file, over the whole picture |

`onClick`, `onHover` and `onDrag` work on shapes, models and groups.

## Shadows

`shadow` is how far around what the camera looks at the sun makes shadows. The smaller it is, the sharper they are: they
are drawn from a picture of 1,024 by 1,024 points. What is transparent makes none, and neither do instances. A shape
moved by its shader makes the shadow it had before. `material.casts = false` takes a thing out.

A shader of your own gets the lights and the shadows in `lit(lights)`: `examples/frog/main.fletx` and `water.dew` show
how.

## Good to know

- For what moves at each picture, change a `Thing` in `onFrame` and give it to a `Group`: no tag is made again. The state
  of the example above is simpler, and good for a few shapes.
- A `.glb` file is read as a file that may be hostile: 64 MiB at most, every place checked, no address in it followed.
  Animations and skins are left out, and the console says so.
- For who asks their system for less motion, a scene with `onFrame` draws one picture, and again when the mouse turns it.

## License

Choose AGPL-3.0-only, Community if eligible, or Enterprise by written agreement.
The bundled [licence](LICENSE) includes all three options and the exclusions (EXCLUSIONS.md).
