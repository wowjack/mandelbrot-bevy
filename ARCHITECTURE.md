# Architecture

A Bevy app that computes the Mandelbrot set on the CPU, writes it to an image, and shows that image as a sprite filling the window.

## Components

- **App** (`src/main.rs`): the window, input, and text.
  - `MandelbrotRender` holds what to draw: the image handle, maximum iterations (`depth`), complex-plane units per pixel (`scale`), and the point at the center of the image (`center`).
  - `handle_scroll` zooms around the cursor. `handle_keys` changes `depth` (up/down arrows) and pans (WASD). `window_resized` resizes the image to match the window. `handle_press` remembers the point that was clicked, and `handle_drag` keeps it under the pointer, moving the image by whole pixels so that the renderer can reuse it.
  - `update_cursor_text` and `update_depth_text` update the text at the top of the window. Bevy's `FpsOverlayPlugin` shows the frame rate.
- **Renderer** (`src/mandelbrot/mod.rs`): draws a `View` to RGBA pixels. It knows nothing about the app.
- **Kernel** (`src/mandelbrot/kernel.rs`): the inner loop, which iterates 32 points at once. There are versions for AVX-512, AVX2, and any other CPU, including wasm. The fastest supported one is picked at startup, and they all give identical results. All `unsafe` code is in this file, and the lints in `Cargo.toml` deny it everywhere else.
- **Test page** (`web/index.html`): the smallest page that loads the web build. Only `just dev-wasm` uses it.

## Data flow

Input systems change `MandelbrotRender`. If it changed, `redraw` then draws the image, so there is at most one redraw per frame however many input events there were.

The app only renders frames when there is input. `keep_rendering` requests more for a short time after the view changes, as a new image can take a few frames to reach the screen. This means the FPS overlay is only meaningful while the view is changing.

A resize must replace the image handle instead of resizing the image in place. Resizing allocates a new GPU texture, and Bevy's sprite material only binds the texture when the material is created.

## Reusing the previous image

The renderer keeps the value of z for every black pixel, which takes 16 bytes per pixel. It uses this to do as little as possible:

- **Panning by whole pixels** moves the image and the z values, and only draws the pixels that come into view.
- **Increasing the maximum iterations** continues iterating the black pixels from where they stopped. The color of the others can't change, as it only depends on how quickly they escape.
- **Anything else** draws the whole image.

Pixels keep the exact same point when panning, as only a whole number of pixels is added to the coordinates. If rounding of the center puts the image more than a tenth of a pixel off, it is drawn again.

Points in the two largest regions of the set are found with a formula instead of iterating.

## Web build

`just build-wasm` compiles for `wasm32-unknown-unknown`, generates the JavaScript that loads it with `wasm-bindgen`, and optimizes it with `wasm-opt`. `nix build .#web` runs the same recipe. The result is only the wasm file and its bindings, which work in any page: the app doesn't look for a canvas, but adds its own.

To keep the download small, `Cargo.toml` only enables the Bevy features that the app uses, for native as well. Using another part of Bevy may need its feature added there. The server should also compress the wasm file.

The `wasm-release` profile optimizes for speed, with link-time optimization across all crates. It is slow to build, so `just dev-wasm` uses the normal `release` profile. Optimizing Bevy for size (`opt-level = "z"`) makes the file much smaller, but the app runs noticeably worse.

It renders with WebGL2, which the `default_platform` feature enables.

The code is the same as the native app, except that the renderer draws rows one after another instead of in parallel, using the kernel without vector instructions. Threads would need a nightly toolchain and a server that sends cross-origin isolation headers.

The `wasm-bindgen` tool must be the same version as the crate in `Cargo.lock`. `flake.nix` builds that version, and fails with a message if they differ.

## Environment

`flake.nix` defines the native and web packages, the checks, and the development shell. Libraries that are opened at runtime (Vulkan, Wayland, X11) are added to the binary's rpath in the package and to `LD_LIBRARY_PATH` in the shell. `rust-toolchain.toml` only affects rustup users; Nix ignores it.

## Testing

See [TESTING.md](./TESTING.md).
