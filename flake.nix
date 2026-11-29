{
  description = "Source of Truth development environment";

  inputs = {
    nixpkgs = {
      url = "github:nixos/nixpkgs/nixos-unstable";
    };
    topcoat = {
      url = "github:NixOS/nixpkgs/2786a2a72088ecf32aea5b3ec52099e6a7cff78f";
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

      inherit (pkgs) lib mkShell writeShellApplication writeShellScriptBin;
      inherit (lib.attrsets) attrValues mapAttrs;
      inherit (lib.strings) concatStringsSep readFile;

      tools = {
        notediscovery = let
          package = import ./nix/notediscovery.nix {
            inherit lib pkgs;
            inherit (pkgs) fetchFromGitHub python312;
          };

          app = writeShellApplication {
            name = "notediscovery";
            runtimeInputs = [pkgs.coreutils];
            text = ''
              export NOTEDISCOVERY_PYTHON="${package.python}/bin/python"
              export NOTEDISCOVERY_SRC="${package.source}"
              exec ${./scripts/notediscovery.sh} "$@"
            '';
          };
        in {inherit package app;};

        rust = rec {
          manifest = fromTOML (readFile ./Cargo.toml);
          inherit (manifest.workspace) metadata;
          inherit (metadata.toolchain) channel components targets;
          inherit (manifest) workspace;
          package = pkgs.rust-bin.fromRustupToolchain {
            inherit channel components targets;
          };
        };

        topcoat = {
          package = import inputs.topcoat {inherit system;};
        };
      };

      packages = {
        rust = tools.rust.package;
        notediscovery = tools.notediscovery.package;
        inherit
          (pkgs)
          alejandra
          biome
          pkg-config
          rumdl
          shellcheck
          shfmt
          statix
          tombi
          treefmt
          typos
          uv
          ;
      };

      treefmt' = let
        eval = inputs.treefmt.lib.evalModule pkgs {
          projectRootFile = "flake.nix";
          settings = let
            config = fromTOML (readFile ./.treefmt.toml);
            formatters = with packages; {
              inherit alejandra biome shfmt shellcheck typos;
              rust = writeShellScriptBin "topcoat" ''
                export PATH="${rust'.package}/bin:$PATH"
                exec ${toolPackages.topcoat-cli}/bin/topcoat "$@"
              '';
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
                    then "topcoat"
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
            inherit (tools.rust) package application workspace channel;
            mkPath = stem: concatStringsSep "/" ([package] ++ stem);
          in
            mkShell {
              packages =
                attrValues packages
                ++ map (name:
                  if name == "topcoat-cli"
                  then tools.topcoat.package.${name}
                  else pkgs.${name})
                workspace.metadata.build.tools;
              env = {
                TAILWIND_CLI = "${pkgs.tailwindcss_4}/bin/tailwindcss";
                PRJ_TITLE = application.name;
                PRJ_VERSION = workspace.package.version;
                PRJ_VERSION_RUST = channel;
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
      packages = {
        # TODO: Should we just bring in all the packages here not just notedirectory?
        inherit (packages) notediscovery;
      };
      apps = {
        notediscovery = {
          type = "app";
          program = "${tools.notediscovery.app}/bin/notediscovery";
          meta.description = "Serve the SOT public vault with NoteDiscovery";
        };
      };
    });
}
