# Interative Mandelbrot Render

Scroll to zoom. Up arrow key to increase maximum iterations (increase detail), down arrow key to decrease. \
Execute `$ nix run`

![image](./images/img.png)

Manipulates pixel data of an image and uses the rust bevy game engine to render it.

## Development

The toolchain and system libraries come from `flake.nix`, which needs [Nix](https://nixos.org/download/) with flakes enabled. Only Linux is supported by the flake.

| Action | Command |
| --- | --- |
| Run | `nix run` |
| Build to `./result` | `nix build` |
| Run all tests and lints | `nix flake check` |
| Enter the development shell | `nix develop` |
| Update nixpkgs and the toolchain | `nix flake update` |

Inside the development shell:

| Action | Command |
| --- | --- |
| Run | `cargo run --release` |
| Test | `cargo test` |
| Lint | `cargo clippy --all-targets -- --deny warnings` |
| Build for the web | `cargo build --release --target wasm32-unknown-unknown` |
| Clean | `cargo clean` |

The app needs a Vulkan driver. NixOS provides one through `hardware.graphics.enable`; on other distributions the Nix build may not find the host's driver without a wrapper such as [nixGL](https://github.com/nix-community/nixGL).

See [ARCHITECTURE.md](./ARCHITECTURE.md) for how the app works and [TESTING.md](./TESTING.md) for testing.
