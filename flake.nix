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
      python.contract = pkgs.python3.withPackages (pythonPackages: [
        pythonPackages.ruamel-yaml
        pythonPackages.tiktoken
      ]);
      ruleTokenizerData = pkgs.fetchurl {
        url = "https://openaipublic.blob.core.windows.net/encodings/o200k_base.tiktoken";
        hash = "sha256-RGqVOMtsNI41FhINfAiwn1fDZJXirP/+WaW/iwz7Gi0=";
      };
      ruleTokenizerCache = pkgs.runCommand "sot-rule-tokenizer-cache" {} ''
        mkdir -p "$out"
        ln -s ${ruleTokenizerData} "$out/fb374d419588a4632f3f557e76b4b70aebbca790"
      '';

      tools = {
        notediscovery = import ./build/notediscovery.nix {
          inherit lib pkgs system inputs;
          rust = tools.rust.package;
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
        public-mirror-contract-python = python.contract;
        inherit (pkgs) alejandra biome pkg-config rumdl shellcheck shfmt statix tombi treefmt typos uv;
      };

      devShells = let
        core = pkgs.mkShell {
          packages =
            tools.treefmt.packages
            ++ (with pkgs; [curl fd git ripgrep uv watchexec])
            ++ [python.contract]
            ++ forLinux (with pkgs; [bubblewrap procps util-linux xdg-utils]);
          shellHook = ''
            export TIKTOKEN_CACHE_DIR=${ruleTokenizerCache}
          '';
        };
        rust = tools.rust.shell;
        default = rust;
      in {inherit core rust default;};
      checks =
        tools.treefmt.checks
        // {
          notediscovery-template-placement = tools.notediscovery.placementCheck;
        };
      apps = {
        notediscovery = tools.notediscovery.app;
      };
    in {
      inherit (tools.treefmt) formatter;
      inherit checks;
      inherit devShells packages apps;
    });
}
