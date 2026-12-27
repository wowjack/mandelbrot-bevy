# Testing

## Running

`nix flake check` builds the package, runs the tests, and runs clippy with warnings denied. It builds Bevy in release mode, so the first run is slow.

For faster iteration, enter the development shell with `nix develop` and run:

- `cargo test`
- `cargo clippy --all-targets -- --deny warnings`
- `cargo check --target wasm32-unknown-unknown`, as the flake check does not cover wasm

## Adding tests

Tests are in a `tests` module at the bottom of each source file.

- **Renderer**: draw with a `Canvas` and compare it to `reference_color` using `assert_shows`. `for_each_kernel_and_view` runs a test with every kernel the CPU supports, so AVX2 and AVX-512 are only tested on CPUs that have them.
- **App**: test systems with `test_app`, which needs no window or GPU.

## Manual checks

The tests do not cover what reaches the screen. After updating Bevy, run the app and check that:

1. Scrolling zooms around the cursor.
2. The image fills the window after resizing it, and still responds to scrolling.
3. The arrow keys change the detail and WASD pans, smoothly while held.
4. The window is up to date after starting and resizing without any other input.
