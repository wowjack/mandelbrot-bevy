# Interative Mandelbrot Render

Scroll to zoom, and click and drag to move. Up arrow key to increase maximum iterations (increase detail), down arrow key to decrease. \
Execute `$ nix run`

![image](./images/img.png)

Manipulates pixel data of an image and uses the rust bevy game engine to render it.

It also runs in browsers with WebGL2. The web version uses a single thread, so it is slower than the native one, especially with many iterations.

## Development

The toolchain and system libraries come from `flake.nix`, which needs [Nix](https://nixos.org/download/) with flakes enabled. Only Linux is supported by the flake.

Enter the development shell with `nix develop`, or automatically with [direnv](https://direnv.net/). Inside it:

| Action | Command |
| --- | --- |
| Run a debug build | `just dev` |
| Run the web version in a test page at <http://localhost:8080> | `just dev-wasm` |
| Build the optimized native app and web version | `just build` |
| Build only the wasm file and its bindings, to `target/web` | `just build-wasm` |
| Run the optimized app | `just run` |
| Format | `just fmt` |
| Lint, for native and the web | `just lint` |
| Test | `just test` |
| Check formatting, lint, and test | `just check` |
| Clean | `just clean` |

Without entering the shell:

| Action | Command |
| --- | --- |
| Run | `nix run` |
| Build to `./result` | `nix build` |
| Build the wasm file and its bindings to `./result` | `nix build .#web` |
| Build everything, test, and lint | `nix flake check` |
| Update nixpkgs and the toolchain | `nix flake update` |

### Adding it to a web page

Put `mandelbrot_bevy.js` and `mandelbrot_bevy_bg.wasm` in the same folder on the server, and load them from any page:

```html
<script type="module">
  import init from "./mandelbrot_bevy.js";
  init();
</script>
```

The app adds its own canvas to the end of the body, 1280 by 720 pixels. To change the size, use CSS with `!important`, as the canvas has the default size in its `style` attribute:

```css
canvas {
  width: 100% !important;
  height: 600px !important;
}
```

The native app needs a Vulkan driver. NixOS provides one through `hardware.graphics.enable`; on other distributions the Nix build may not find the host's driver without a wrapper such as [nixGL](https://github.com/nix-community/nixGL).

See [ARCHITECTURE.md](./ARCHITECTURE.md) for how the app works and [TESTING.md](./TESTING.md) for testing.
