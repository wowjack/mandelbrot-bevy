{
  description = "Interactive render of the mandelbrot set";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs = { self, nixpkgs }:
    let
      inherit (nixpkgs) lib;
      systems = [ "x86_64-linux" "aarch64-linux" ];
      forAllSystems = f: lib.genAttrs systems (system: f nixpkgs.legacyPackages.${system});

      # Linked at build time.
      buildLibs = pkgs: with pkgs; [ alsa-lib udev wayland ];

      # Opened with dlopen by winit and wgpu, so the linker never records them.
      runtimeLibs = pkgs: with pkgs; [
        libx11
        libxcursor
        libxi
        libxkbcommon
        libxrandr
        vulkan-loader
        wayland
      ];

      # Must be the same version as the wasm-bindgen crate. When that changes, update the version
      # and replace both hashes with `lib.fakeHash`; the build then prints the right ones.
      wasmBindgen = pkgs:
        let
          version = "0.2.131";
          crates = (lib.importTOML ./Cargo.lock).package;
          locked = (lib.findFirst (crate: crate.name == "wasm-bindgen") null crates).version;
          src = pkgs.fetchCrate {
            pname = "wasm-bindgen-cli";
            inherit version;
            hash = "sha256-Yd6yWYGO9K0GapVloCYjBDmGPNhjQ4GjwfguNRld5pI=";
          };
        in
        assert lib.assertMsg (version == locked)
          "flake.nix has wasm-bindgen ${version}, but Cargo.lock has ${locked}";
        (pkgs.buildWasmBindgenCli {
          inherit src;
          cargoDeps = pkgs.rustPlatform.fetchCargoVendor {
            inherit src;
            inherit (src) pname version;
            hash = "sha256-Loul5MW8UXz7aZ9CMRUAqIhjeqxedHDc4tMFcZFhZME=";
          };
        }).overrideAttrs (old: {
          # New in this version, and not yet in nixpkgs' list of libraries for it.
          buildInputs = old.buildInputs ++ [ pkgs.aws-lc ];
        });

      # Used by `just build-wasm`.
      webTools = pkgs: with pkgs; [ binaryen just lld (wasmBindgen pkgs) ];
    in
    {
      packages = forAllSystems (pkgs:
        let
          manifest = lib.importTOML ./Cargo.toml;
        in
        {
          # The wasm file and its JavaScript bindings.
          web = pkgs.rustPlatform.buildRustPackage {
            pname = "${manifest.package.name}-web";
            inherit (manifest.package) version;

            src = lib.fileset.toSource {
              root = ./.;
              fileset = lib.fileset.unions [ ./Cargo.toml ./Cargo.lock ./justfile ./src ];
            };
            cargoLock.lockFile = ./Cargo.lock;

            nativeBuildInputs = webTools pkgs;
            dontUseJustBuild = true;
            dontUseJustCheck = true;
            dontUseJustInstall = true;

            buildPhase = "just build-wasm";
            doCheck = false; # the tests run in the default package
            installPhase = "cp -r target/web $out";

            meta = {
              inherit (manifest.package) description;
              homepage = manifest.package.repository;
              license = lib.licenses.mit;
              platforms = systems;
            };
          };

          default = pkgs.rustPlatform.buildRustPackage {
            pname = manifest.package.name;
            inherit (manifest.package) version;

            src = lib.fileset.toSource {
              root = ./.;
              fileset = lib.fileset.unions [ ./Cargo.toml ./Cargo.lock ./src ];
            };
            cargoLock.lockFile = ./Cargo.lock;

            nativeBuildInputs = with pkgs; [ patchelf pkg-config ];
            buildInputs = buildLibs pkgs;

            postFixup = ''
              patchelf --add-rpath ${lib.makeLibraryPath (runtimeLibs pkgs)} \
                $out/bin/${manifest.package.name}
            '';

            meta = {
              inherit (manifest.package) description;
              homepage = manifest.package.repository;
              license = lib.licenses.mit;
              mainProgram = manifest.package.name;
              platforms = systems;
            };
          };
        });

      # `nix flake check` builds both packages, runs the tests, and lints for native and the web.
      checks = forAllSystems (pkgs:
        let
          inherit (self.packages.${pkgs.stdenv.hostPlatform.system}) default web;

          clippy = package: args: package.overrideAttrs (old: {
            pname = "${old.pname}-clippy";
            nativeBuildInputs = old.nativeBuildInputs ++ [ pkgs.clippy ];
            buildPhase = "cargo clippy --offline --all-targets ${args} -- --deny warnings";
            doCheck = false;
            installPhase = "touch $out";
            postFixup = "";
          });
        in
        {
          package = default;
          inherit web;
          clippy = clippy default "";
          clippy-web = clippy web "--target wasm32-unknown-unknown";
        });

      devShells = forAllSystems (pkgs: {
        default = pkgs.mkShell {
          packages = with pkgs; [
            cargo
            clippy
            miniserve # serves the web version for `just dev-wasm`
            pkg-config
            rust-analyzer
            rustc
            rustfmt
          ] ++ webTools pkgs;
          buildInputs = buildLibs pkgs;

          env = {
            LD_LIBRARY_PATH = lib.makeLibraryPath (runtimeLibs pkgs);
            RUST_SRC_PATH = "${pkgs.rustPlatform.rustLibSrc}";
          };
        };
      });
    };
}
