<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset=".github/readme/banner-dark.svg">
    <img src=".github/readme/banner-light.svg" width="100%" alt="LilyFrame. The Web, compiled. A pink water lily on a quiet pond.">
  </picture>
</p>

<h3 align="center">LilyFrame renders HTML, CSS and JavaScript with its own engine written in Rust.<br>Its studio and packages are written in Froglet.</h3>

<p align="center">
  <a href="#your-first-page-in-five-steps">Try it</a> ·
  <a href="https://lilyframe.dev/home/">Website</a> ·
  <a href="docs/README.md">Documentation</a> ·
  <a href="#license">License</a>
</p>

<p align="center">
  <img src=".github/readme/apps.webp" width="100%" alt="Six small apps standing on a pond at night, each with its reflection: a drawing notebook, a thermostat, a chat, a run, a car's speed and a charging station.">
  <br>
  <sub>Six small apps from the LilyFrame site, captured in a web browser. The picture in step 4 is drawn by LilyFrame itself.</sub>
</p>

## Your first page, in five steps

### <img src=".github/readme/step-1.svg" width="56" align="absmiddle" alt="1."> What you need

[Rust](https://rustup.rs) and Git. To check that both are there:

```bash
cargo --version && git --version
```

### <img src=".github/readme/step-2.svg" width="56" align="absmiddle" alt="2."> Get LilyFrame

Clone this repository with the green **Code** button, then open a terminal in its folder.

### <img src=".github/readme/step-3.svg" width="56" align="absmiddle" alt="3."> Write a page

Make a folder named `hello` there, and save this in it as `index.html`:

```html
<!doctype html>
<style>
  body   { background: #F78BB6; color: #2B0918; text-align: center; font: 20px system-ui }
  h1     { font-size: 72px; margin: 60px 0 20px }
  button { background: #3B0B22; color: white; font: inherit;
           padding: 14px 24px; border: 0; border-radius: 12px }
</style>

<h1>Hello</h1>
<button onclick="this.innerText = 'Thank you!'">Say hello</button>
```

### <img src=".github/readme/step-4.svg" width="56" align="absmiddle" alt="4."> Compile it

```bash
cargo run --release --manifest-path native/lilyframe-compiler/Cargo.toml \
  --example compile_site "$PWD/hello"
```

The first time takes about three minutes. Then you read a line like this one:

```text
…/hello: 12 nodes in 39.0 ms, 0 unsupported, 0 warnings
```

LilyFrame has read your HTML and CSS and turned them into 12 pieces, ready to be drawn. Here they are, drawn by LilyFrame
on our Mac:

<p align="center">
  <img src=".github/readme/hello.webp" width="100%" alt="The page from step 3 as LilyFrame draws it: the word Hello and a dark button, Say hello, on pink. Here it floats on the pond.">
</p>

### <img src=".github/readme/step-5.svg" width="56" align="absmiddle" alt="5."> Go further

Opening that page in a window on your own computer has to wait a little: it needs one small library that is not public yet.
[The commands are ready](docs/repository.md#draw-a-page-and-open-a-window) for the day it is. Until then:

- [Change a page on the site](https://lilyframe.dev/home/#start), with nothing to install.
- [See how a page goes into your own program](bindings/README.md), in Python, Rust, C++, C#, Swift, Java, Node and others.
- [Read the documentation](docs/README.md), or [see how the repository is laid out](docs/repository.md).

## What lives in this pond

- **[The engine and FrogLight](docs/froglight.md)**: the engine draws the page, FrogLight opens it as an app in its own window.
- **[Studio](studio/README.md)**: an editor that opens a LilyFrame project and changes its source files.
- **[Unbound](docs/unbound.md)**: runs apps made for Electron without their Chromium, with adapters for Tauri, CEF and WebView2.
- **[Scalpel](docs/scalpel-cli.md)**: shows what the memory of a running Mac app is made of.

## Where it stands today

LilyFrame is young and experimental, and there is no release here yet. We ran the steps above on a Mac with Apple
silicon. FrogLight and the library that puts a page in your program wait for the library of step 5, and FrogLight also
needs the FrogEngine graphics library, which is not in this repository. Unbound's adapters are each at their own stage:
[its page](docs/unbound.md) says which.

**Open only pages and apps you trust.** Pages do not run in a sandbox of the system yet, and Unbound's Electron adapter does not
keep a page apart from its preload script. [What is not protected](docs/electron-compat.md) is written down.

On the CSS part of the web platform tests, LilyFrame puts every box within half a pixel of Chromium's on 97.2% of
30,822 pages. [How it is measured, and what it does not say](docs/browser-tests.md#web-platform-tests).

## Help it grow

A page drawn wrong, an idea, an app you made: <a href="../../issues">open an issue</a>. The code does not take outside changes for
now, so please send an issue rather than a pull request. [How to help](CONTRIBUTING.md) says more.

## License

[LICENSE](LICENSE) covers this version of LilyFrame, FrogLight, Embed and all first-party subprojects, including Unbound, Unbound Web, Unbound Browser and Scalpel. New modules follow the same rules unless listed in [LICENSES/EXCLUSIONS.md](LICENSES/EXCLUSIONS.md).

You get the same engine with all three options:

- **[GNU AGPLv3 only](LICENSES/AGPL-3.0-only.txt)**: Use, modify and sell software at any revenue level under the AGPL. Follow the source and notice requirements when distributing covered work. If people interact remotely with your modified version over a network, prominently offer them its corresponding source free of charge under section 13.
- **[Community](LICENSES/Community.md)**: Build and ship your own closed application with the necessary runtime. Testing outside production is free for everyone. Production requires group revenue strictly below EUR 1 million in the last completed financial year. Once you pass it, you have 90 days to choose another option.
- **[Enterprise](LICENSES/Enterprise.md)**: Agree on proprietary rights, deployment terms or support in writing. Available to organisations of any size.

The revenue limit applies only to Community. Earlier grants remain in effect for the versions they cover. [LilyFrame Studio](studio/README.md#license) follows the same three options. Nano, third-party material and other exceptions have separate terms.

See also [how to help](CONTRIBUTING.md), [CLA 2.2](CLA.md), the [corporate schedule](LICENSES/Corporate-CLA.md) and the [release checklist](LICENSES/Review.md).

<br>

<p align="center">
  <a href="../../stargazers"><img src=".github/readme/star.svg" width="360" alt="A gold star over the pond at night, with its light on the water."></a>
  <br>
  Did LilyFrame make you curious? <a href="../../stargazers">Leave a star</a>, it lights up the pond.
</p>
