{
  description = "Source of Truth development environment";

  inputs = {
    nixpkgs = {
      url = "github:nixos/nixpkgs/nixos-unstable";
    };
    notediscovery = {
      url = "github:gamosoft/NoteDiscovery/v0.36.0";
      flake = false;
    };
    rust = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
    topcoat = {
      url = "github:NixOS/nixpkgs/2786a2a72088ecf32aea5b3ec52099e6a7cff78f";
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
      pkgs = import inputs.nixpkgs {inherit system;};
      lib = import ./build/lib.nix {inherit pkgs;};
      inherit (lib.lists) forLinux;

      tools = {
        notediscovery = import ./build/notediscovery.nix {
          inherit lib pkgs system inputs;
        };

        rust = import ./build/rust.nix {
          inherit inputs lib system;
          devShells = devShells.core;
          inherit (tools) notediscovery;
        };

        treefmt = import ./build/treefmt.nix {
          source = inputs.treefmt;
          inherit lib pkgs;
          packages = with pkgs; {
            inherit alejandra biome shfmt shellcheck typos;
            rust = tools.rust.formatter;
            markdown = rumdl;
            toml = tombi;
          };
        };
      };

      packages = {
        rust = tools.rust.package;
        notediscovery = tools.notediscovery.package;
        topcoat-cli = tools.rust.topcoat.package;
        inherit (pkgs) alejandra biome pkg-config rumdl shellcheck shfmt statix tombi treefmt typos uv;
      };

      devShells = let
        core = pkgs.mkShell {
          packages =
            tools.treefmt.packages
            ++ (with pkgs; [curl fd git python3 ripgrep uv watchexec])
            ++ forLinux (with pkgs; [bubblewrap procps util-linux xdg-utils]);
        };
        rust = tools.rust.shell;
        default = rust;
      in {inherit core rust default;};
      apps = {
        notediscovery = tools.notediscovery.app;
      };
    in {
      inherit (tools.treefmt) formatter checks;
      inherit devShells packages apps;
    });
}
