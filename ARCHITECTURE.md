# Architecture

A single Bevy app in `src/main.rs`. It computes the Mandelbrot set on the CPU, writes it to an image, and shows that image as a sprite filling the window.

## Components

- **State**: `MandelbrotRender`, a component on the sprite entity. It holds the image handle, maximum iterations (`depth`), complex-plane units per pixel (`scale`), and the point at the center of the image (`center`).
- **Input**: `handle_scroll` zooms around the cursor. `handle_keys` changes `depth` (up/down arrows) and pans (WASD). `window_resized` resizes the image to match the window. `handle_drag` is not registered, so dragging does nothing.
- **Rendering**: `handle_redraw` calls `draw_image`, which colors each pixel using `get_color`. Points in the set are black; the rest get a palette color from a fractional escape count, which avoids visible bands and does not depend on the maximum iterations. Pixels are computed in parallel with rayon on native targets and sequentially on wasm.
- **Overlay**: `update_cursor_text` and `update_depth_text` update the text at the top of the window. Bevy's `FpsOverlayPlugin` shows the frame rate.

## Data flow

Input systems change `MandelbrotRender` and trigger `RedrawEvent`. The `handle_redraw` observer then recomputes the whole image, and Bevy uploads it to the GPU. Nothing is recomputed when there is no input.

A resize must replace the image handle instead of resizing the image in place. Resizing allocates a new GPU texture, and Bevy's sprite material only binds the texture when the material is created.

## Environment

`flake.nix` defines the package, the checks, and the development shell. Libraries that are opened at runtime (Vulkan, Wayland, X11) are added to the binary's rpath in the package and to `LD_LIBRARY_PATH` in the shell. `rust-toolchain.toml` only affects rustup users; Nix ignores it.

## Testing

See [TESTING.md](./TESTING.md).
