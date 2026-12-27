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
    in
    {
      packages = forAllSystems (pkgs:
        let
          manifest = lib.importTOML ./Cargo.toml;
        in
        {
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

      # `nix flake check` builds the package, which runs the tests, and lints it.
      checks = forAllSystems (pkgs:
        let
          package = self.packages.${pkgs.stdenv.hostPlatform.system}.default;
        in
        {
          inherit package;

          clippy = package.overrideAttrs (old: {
            pname = "${old.pname}-clippy";
            nativeBuildInputs = old.nativeBuildInputs ++ [ pkgs.clippy ];
            buildPhase = "cargo clippy --offline --all-targets -- --deny warnings";
            doCheck = false;
            installPhase = "touch $out";
            postFixup = "";
          });
        });

      devShells = forAllSystems (pkgs: {
        default = pkgs.mkShell {
          packages = with pkgs; [
            cargo
            clippy
            lld # links the wasm32-unknown-unknown target
            pkg-config
            rust-analyzer
            rustc
            rustfmt
          ];
          buildInputs = buildLibs pkgs;

          env = {
            LD_LIBRARY_PATH = lib.makeLibraryPath (runtimeLibs pkgs);
            RUST_SRC_PATH = "${pkgs.rustPlatform.rustLibSrc}";
          };
        };
      });
    };
}
