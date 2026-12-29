# Interative Mandelbrot Render

Scroll to zoom. Up arrow key to increase maximum iterations (increase detail), down arrow key to decrease. \
Execute `$ nix run`

![image](./images/img.png)

Manipulates pixel data of an image and uses the rust bevy game engine to render it.

It also runs in browsers with WebGL2. The web version uses a single thread, so it is slower than the native one, especially with many iterations.

## Development

The toolchain and system libraries come from `flake.nix`, which needs [Nix](https://nixos.org/download/) with flakes enabled. Only Linux is supported by the flake.

Enter the development shell with `nix develop`, or automatically with [direnv](https://direnv.net/). Inside it:

| Action | Command |
| --- | --- |
| Run | `just dev` |
| Run the web version at <http://localhost:8080> | `just dev-web` |
| Build the web version to `target/web` | `just build-web` |
| Format | `just fmt` |
| Lint, for native and the web | `just lint` |
| Test | `just test` |
| Lint and test | `just check` |
| Clean | `just clean` |

Without entering the shell:

| Action | Command |
| --- | --- |
| Run | `nix run` |
| Build to `./result` | `nix build` |
| Build the web version to `./result` | `nix build .#web` |
| Build everything, test, and lint | `nix flake check` |
| Update nixpkgs and the toolchain | `nix flake update` |

The web version is a folder of static files that any web server can host. Opening `index.html` directly from disk does not work.

The native app needs a Vulkan driver. NixOS provides one through `hardware.graphics.enable`; on other distributions the Nix build may not find the host's driver without a wrapper such as [nixGL](https://github.com/nix-community/nixGL).

See [ARCHITECTURE.md](./ARCHITECTURE.md) for how the app works and [TESTING.md](./TESTING.md) for testing.
