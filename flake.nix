{
  description = "Source of Truth development environment";

  inputs = {
    nixpkgs = {
      url = "github:nixos/nixpkgs/nixos-unstable";
    };
    rust = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
    treefmt = {
      url = "github:numtide/treefmt-nix";
      inputs.nixpkgs.follows = "nixpkgs";
    };
    utils = {
      url = "github:numtide/flake-utils";
    };
  };

  outputs = inputs:
    inputs.utils.lib.eachDefaultSystem (system: let
      pkgs = import inputs.nixpkgs {
        inherit system;
        overlays = [(import inputs.rust)];
      };

      inherit (pkgs) lib mkShell;
      inherit (lib.attrsets) attrValues mapAttrs;
      inherit (lib.strings) concatStringsSep readFile;

      rust' = rec {
        manifest = fromTOML (readFile ./Cargo.toml);

        inherit (manifest.workspace.metadata) application toolchain;
        inherit (manifest) workspace;
        inherit (toolchain) channel components targets;

        package = pkgs.rust-bin.fromRustupToolchain {
          inherit channel components targets;
        };
      };

      packages = {
        rust = rust'.package;
        inherit
          (pkgs)
          alejandra
          pkg-config
          rumdl
          shellcheck
          shfmt
          statix
          tombi
          treefmt
          typos
          ;
      };

      treefmt' = let
        eval = inputs.treefmt.lib.evalModule pkgs {
          projectRootFile = "flake.nix";
          settings = let
            config = fromTOML (readFile ./.treefmt.toml);
            formatters = with packages; {
              inherit alejandra shfmt shellcheck rust typos;
              markdown = rumdl;
              toml = tombi;
            };
          in
            config
            // {
              formatter = mapAttrs (name: tool:
                tool
                // {
                  command = "${formatters.${name}}/bin/${
                    if name == "rust"
                    then "rustfmt"
                    else if name == "toml"
                    then "tombi"
                    else if name == "markdown"
                    then "rumdl"
                    else name
                  }";
                })
              config.formatter;
            };
        };
      in
        eval
        // (with eval.config.build; {
          formatter = wrapper;
          checks.formatting = check ./.;
        });
        
      devShells =
        {
          rust = let
            mkPath = stem: concatStringsSep "/" ([packages.rust] ++ stem);
          in
            mkShell {
              packages = attrValues packages;
              env = {
                PRJ_TITLE = rust'.application.name;
                PRJ_VERSION = rust'.workspace.package.version;
                PRJ_VERSION_RUST = rust'.channel;
                RUSTC = mkPath ["bin" "rustc"];
                RUSTDOC = mkPath ["bin" "rustdoc"];
                RUSTUP_TOOLCHAIN = mkPath [];
                RUST_SRC_PATH = mkPath ["lib" "rustlib" "src" "rust" "library"];
              };
            };
        }
        // {default = devShells.rust;};
    in {
      inherit (treefmt') formatter checks;
      inherit devShells;
    });
}
