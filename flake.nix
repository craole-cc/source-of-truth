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
      lix = pkgs.lib;
      inherit (pkgs) mkShell;
      inherit (lix.attrsets) attrValues mapAttrs;
      inherit (lix.strings) concatStringsSep;
      inherit (builtins) fromTOML readFile;
      manifest = fromTOML (readFile ./Cargo.toml);
      inherit (manifest.workspace) metadata;

      packages = with pkgs; {
        rust = rust-bin.fromRustupToolchain {
          inherit (metadata.toolchain) channel components targets;
        };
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
          ;
      };

      treefmt = inputs.treefmt.lib.evalModule pkgs {
        projectRootFile = "flake.nix";
        settings = let
          config = fromTOML (readFile ./.treefmt.toml);
          formatters = with packages; {
            inherit alejandra shfmt shellcheck rust;
            markdown = rumdl;
            toml = tombi;
          };
          eval =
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
        in
          eval;
      };

      devShells = rec {
        rust = let
          mkPath = stem: concatStringsSep "/" ([packages.rust] ++ stem);
        in
          mkShell {
            packages = attrValues packages;
            env = {
              PRJ_TITLE = metadata.application.name;
              PRJ_VERSION = manifest.workspace.package.version;
              PRJ_VERSION_RUST = metadata.toolchain.channel;
              RUSTC = mkPath ["bin" "rustc"];
              RUSTDOC = mkPath ["bin" "rustdoc"];
              RUSTUP_TOOLCHAIN = mkPath [];
              RUST_SRC_PATH = mkPath ["lib" "rustlib" "src" "rust" "library"];
            };
          };
        default = rust;
      };
    in {
      formatter = treefmt.config.build.wrapper;
      checks.formatting = treefmt.config.build.check ./.;
      inherit devShells;
    });
}
