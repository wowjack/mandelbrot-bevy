wasm_target := "wasm32-unknown-unknown"
web_dir := "target/web"
web_dev_dir := "target/web-dev"

# List the commands
default:
    @just --list

# Run the app
dev:
    cargo run --release

# Build the web version and serve it in a minimal page at http://localhost:8080
dev-wasm: (bundle-wasm web_dev_dir)
    cp web/index.html {{ web_dev_dir }}/
    miniserve --interfaces 127.0.0.1 --port 8080 --index index.html {{ web_dev_dir }}

# Build the optimized wasm file and its JavaScript bindings to target/web
build-wasm: (bundle-wasm web_dir)
    wasm-opt -O3 {{ web_dir }}/mandelbrot_bevy_bg.wasm --output {{ web_dir }}/mandelbrot_bevy_bg.wasm

[private]
bundle-wasm out_dir:
    cargo build --locked --release --target {{ wasm_target }}
    wasm-bindgen --target web --no-typescript --out-dir {{ out_dir }} target/{{ wasm_target }}/release/mandelbrot_bevy.wasm

# Format the code
fmt:
    cargo fmt

# Check formatting, and run clippy for native and the web
lint:
    cargo fmt --check
    cargo clippy --locked --all-targets -- --deny warnings
    cargo clippy --locked --all-targets --target {{ wasm_target }} -- --deny warnings

# Run the tests
test:
    cargo test --locked

# Run all checks
check: lint test

# Delete everything that was built
clean:
    cargo clean
