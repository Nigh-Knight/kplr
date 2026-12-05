{
  description = "kplr isolated Rust and static-PWA development";
  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    rust-overlay.url = "github:oxalica/rust-overlay";
    rust-overlay.inputs.nixpkgs.follows = "nixpkgs";
  };
  outputs = { self, nixpkgs, rust-overlay }:
    let
      systems = [ "x86_64-linux" "aarch64-linux" ];
      eachSystem = nixpkgs.lib.genAttrs systems;
      packagesFor = system: import nixpkgs { inherit system; overlays = [ (import rust-overlay) ]; };
    in {
      devShells = eachSystem (system:
        let pkgs = packagesFor system;
            rust = pkgs.rust-bin.stable.latest.default.override { targets = [ "wasm32-unknown-unknown" ]; };
        in { default = pkgs.mkShell {
          packages = [ rust pkgs.wasm-bindgen-cli pkgs.nodejs pkgs.python3 pkgs.pkg-config pkgs.openssl pkgs.chromium pkgs.git ];
          PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH = "${pkgs.chromium}/bin/chromium";
          shellHook = ''
            export KPLR_DEV_CONFIG="$PWD/.dev/client.json"
            echo "kplr isolated development; legacy config is never selected."
          '';
        }; });
      packages = eachSystem (system:
        let pkgs = packagesFor system;
            rust = pkgs.rust-bin.stable.latest.default;
            platform = pkgs.makeRustPlatform { cargo = rust; rustc = rust; };
        in { default = platform.buildRustPackage {
          pname = "kplr";
          version = "0.1.0";
          src = pkgs.lib.cleanSource self;
          cargoLock.lockFile = ./Cargo.lock;
          cargoBuildFlags = [ "-p" "kplr-cli" ];
          cargoTestFlags = [ "-p" "kplr-core" "-p" "kplr-transport" "-p" "kplr-cli" ];
          nativeBuildInputs = [ pkgs.pkg-config ];
          buildInputs = [ pkgs.openssl ];
        }; });
    };
}
