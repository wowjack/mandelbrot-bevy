wasm_target := "wasm32-unknown-unknown"
web_dir := "target/web"
web_dev_dir := "target/web-dev"

# List the commands
default:
    @just --list

# Run a debug build of the app
dev:
    cargo run

# Build the web version and serve it in a minimal page at http://localhost:8080
dev-wasm: (bundle-wasm "release" web_dev_dir)
    cp web/index.html {{ web_dev_dir }}/
    miniserve --interfaces 127.0.0.1 --port 8080 --index index.html {{ web_dev_dir }}

# Build the optimized native app and web version
build: build-wasm
    cargo build --locked --release

# Build the optimized wasm file and its JavaScript bindings to target/web
build-wasm: (bundle-wasm "wasm-release" web_dir)
    wasm-opt -O3 {{ web_dir }}/mandelbrot_bevy_bg.wasm --output {{ web_dir }}/mandelbrot_bevy_bg.wasm

[private]
bundle-wasm profile out_dir:
    cargo build --locked --profile {{ profile }} --target {{ wasm_target }}
    wasm-bindgen --target web --no-typescript --out-dir {{ out_dir }} target/{{ wasm_target }}/{{ profile }}/mandelbrot_bevy.wasm

# Run the optimized app
run:
    cargo run --locked --release

# Format the code
fmt:
    cargo fmt

[private]
fmt-check:
    cargo fmt --check

# Run clippy for native and the web
lint:
    cargo clippy --locked --all-targets -- --deny warnings
    cargo clippy --locked --all-targets --target {{ wasm_target }} -- --deny warnings

# Run the tests
test:
    cargo test --locked

# Run all checks (formatting, lints and tests)
check: fmt-check lint test

# Delete everything that was built
clean:
    cargo clean
    rm -f result
