# Testing

## Running

`nix flake check` builds the package, runs the tests, and runs clippy with warnings denied. It builds Bevy in release mode, so the first run is slow.

For faster iteration, enter the development shell with `nix develop` and run:

- `cargo test`
- `cargo clippy --all-targets -- --deny warnings`
- `cargo check --target wasm32-unknown-unknown`, as the flake check does not cover wasm

## Adding tests

Tests are in the `tests` module at the bottom of `src/main.rs`. Test the math by calling functions directly. Test systems by adding only the ones needed to an empty `App`, as in `resizing_the_window_replaces_and_redraws_the_image`. This needs no window or GPU.

## Manual checks

The tests do not cover what reaches the screen. After updating Bevy, run the app and check that:

1. Scrolling zooms around the cursor.
2. The image fills the window after resizing it, and still responds to scrolling.
3. The arrow keys change the detail and WASD pans.
