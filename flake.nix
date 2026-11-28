{
  description = "Source of Truth development environment";

  inputs = {
    nixpkgs.url = "github:nixos/nixpkgs/nixos-unstable";
    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
    flake-utils.url = "github:numtide/flake-utils";
    treefmt-nix = {
      url = "github:numtide/treefmt-nix";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs = inputs:
    inputs.flake-utils.lib.eachDefaultSystem (system: let
      pkgs = import inputs.nixpkgs {
        inherit system;
        overlays = [(import inputs.rust-overlay)];
      };
      lix = pkgs.lib;
      inherit (lix.attrsets) mapAttrs;
      inherit (inputs.treefmt-nix.lib) evalModule;
      manifest = builtins.fromTOML (builtins.readFile ./Cargo.toml);
      metadata = manifest.workspace.metadata;
      rust = pkgs.rust-bin.fromRustupToolchain {
        inherit (metadata.toolchain) channel components targets;
      };
      formatters = {
        inherit (pkgs) alejandra shfmt;
        markdown = pkgs.rumdl;
        rust = rust;
        toml = pkgs.tombi;
      };
      formatting = builtins.fromTOML (builtins.readFile ./.treefmt.toml);
      treefmt = evalModule pkgs {
        projectRootFile = "flake.nix";
        settings =
          formatting
          // {
            formatter = mapAttrs (name: formatter:
              formatter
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
            formatting.formatter;
          };
      };
    in {
      formatter = treefmt.config.build.wrapper;
      checks.formatting = treefmt.config.build.check ./.;
      devShells.default = pkgs.mkShell {
        packages = [rust pkgs.treefmt pkgs.alejandra pkgs.tombi pkgs.shfmt pkgs.rumdl pkgs.pkg-config];
        RUST_SRC_PATH = "${rust}/lib/rustlib/src/rust/library";
        PRJ_TITLE = metadata.application.name;
        PRJ_VERSION = manifest.workspace.package.version;
        PRJ_VERSION_RUST = metadata.toolchain.channel;
        shellHook = ''
          export RUSTC="${rust}/bin/rustc"
          export RUSTDOC="${rust}/bin/rustdoc"
          export RUSTUP_TOOLCHAIN="${rust}"
          export PATH="${rust}/bin:$PATH"
        '';
      };
    });
}
