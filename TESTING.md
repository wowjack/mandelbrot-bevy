# Testing

## Running

In the development shell (`nix develop`), `just check` checks the formatting, runs clippy for native and the web with warnings denied, and runs the tests.

`nix flake check` runs clippy and the tests, and also builds the native and web packages. It builds Bevy in release mode, so the first run is slow.

## Adding tests

Tests are in a `tests` module at the bottom of each source file.

- **Renderer**: draw with a `Canvas` and compare it to `reference_color` using `assert_shows`. `for_each_kernel_and_view` runs a test with every kernel the CPU supports, so AVX2 and AVX-512 are only tested on CPUs that have them.
- **App**: test systems with `test_app`, which needs no window or GPU.

## Manual checks

The tests do not cover what reaches the screen, and only run natively. After updating Bevy, run the app with `just run`, and in a browser with `just dev-wasm`, and check that:

1. Scrolling zooms around the cursor.
2. Dragging moves the image with the cursor, at any zoom level.
3. The image fills the window after resizing it, and still responds to scrolling.
4. The arrow keys change the detail and WASD pans, smoothly while held.
5. The window is up to date after starting and resizing without any other input.
