wasm_target := "wasm32-unknown-unknown"
web_dir := "target/web"

# List the commands
default:
    @just --list

# Run the app
dev:
    cargo run --release

# Build the web version and serve it at http://localhost:8080
dev-web: bundle-web
    miniserve --interfaces 127.0.0.1 --port 8080 --index index.html {{ web_dir }}

# Build the optimized web version to target/web
build-web: bundle-web
    wasm-opt -O3 {{ web_dir }}/mandelbrot_bevy_bg.wasm --output {{ web_dir }}/mandelbrot_bevy_bg.wasm

[private]
bundle-web:
    cargo build --locked --release --target {{ wasm_target }}
    wasm-bindgen --target web --no-typescript --out-dir {{ web_dir }} target/{{ wasm_target }}/release/mandelbrot_bevy.wasm
    cp web/index.html {{ web_dir }}/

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
