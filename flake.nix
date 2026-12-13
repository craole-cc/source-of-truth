{
  description = "Source of Truth development environment";

  inputs = {
    nixpkgs = {
      type = "github";
      owner = "nixos";
      repo = "nixpkgs";
      ref = "nixos-unstable";
    };
    notediscovery = {
      type = "github";
      owner = "gamosoft";
      repo = "NoteDiscovery";
      ref = "v0.36.0";
      flake = false;
    };
    rust = {
      type = "github";
      owner = "oxalica";
      repo = "rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
    topcoat = {
      type = "github";
      owner = "nixos";
      repo = "nixpkgs";
      ref = "2786a2a72088ecf32aea5b3ec52099e6a7cff78f";
    };
    treefmt = {
      type = "github";
      owner = "numtide";
      repo = "treefmt-nix";
      inputs.nixpkgs.follows = "nixpkgs";
    };
    utils = {
      type = "github";
      owner = "numtide";
      repo = "flake-utils";
    };
    basic-memory = {
      type = "github";
      owner = "basicmachines-co";
      repo = "basic-memory";
      ref = "c9bd187b83baba549d5cd16bacc180f8023d51c8";
      flake = false;
    };
    fastembed-config = {
      type = "file";
      url = "https://huggingface.co/qdrant/bge-small-en-v1.5-onnx-q/resolve/aa8f8b060edb00e03bfdd08813a2949946c8ba55/config.json";
      flake = false;
    };
    fastembed-model = {
      type = "file";
      url = "https://huggingface.co/qdrant/bge-small-en-v1.5-onnx-q/resolve/aa8f8b060edb00e03bfdd08813a2949946c8ba55/model_optimized.onnx";
      flake = false;
    };
    fastembed-special-tokens = {
      type = "file";
      url = "https://huggingface.co/qdrant/bge-small-en-v1.5-onnx-q/resolve/aa8f8b060edb00e03bfdd08813a2949946c8ba55/special_tokens_map.json";
      flake = false;
    };
    fastembed-tokenizer = {
      type = "file";
      url = "https://huggingface.co/qdrant/bge-small-en-v1.5-onnx-q/resolve/aa8f8b060edb00e03bfdd08813a2949946c8ba55/tokenizer.json";
      flake = false;
    };
    fastembed-tokenizer-config = {
      type = "file";
      url = "https://huggingface.co/qdrant/bge-small-en-v1.5-onnx-q/resolve/aa8f8b060edb00e03bfdd08813a2949946c8ba55/tokenizer_config.json";
      flake = false;
    };
    pyproject-nix = {
      type = "github";
      owner = "pyproject-nix";
      repo = "pyproject.nix";
      ref = "d43f0e74444c1f266c640fc49ce6ce6fb69d33c3";
      inputs.nixpkgs.follows = "nixpkgs";
    };
    pyproject-build-systems = {
      type = "github";
      owner = "pyproject-nix";
      repo = "build-system-pkgs";
      ref = "bdbc5f8dd2ad6136bb2ccecb14f6ec343965b194";
      inputs = {
        nixpkgs.follows = "nixpkgs";
        pyproject-nix.follows = "pyproject-nix";
        uv2nix.follows = "uv2nix";
      };
    };
    uv2nix = {
      type = "github";
      owner = "pyproject-nix";
      repo = "uv2nix";
      ref = "c361746c7d630d98b972378290547c8d35542a7a";
      inputs = {
        nixpkgs.follows = "nixpkgs";
        pyproject-nix.follows = "pyproject-nix";
      };
    };
  };

  outputs = inputs:
    inputs.utils.lib.eachDefaultSystem (system: let
      pkgs = import inputs.nixpkgs {inherit system;};
      lib = import ./build/lib.nix {inherit pkgs;};
      inherit (lib.attrsets) collectAttrs optionalAttrs;
      inherit (pkgs.stdenv.hostPlatform) isLinux;
      inherit (pkgs) fetchurl runCommand;

      python.contract = pkgs.python3.withPackages (pythonPackages:
        with pythonPackages; [
          ruamel-yaml
          tiktoken
        ]);
      ruleTokenizerData = fetchurl {
        url = "https://openaipublic.blob.core.windows.net/encodings/o200k_base.tiktoken";
        hash = "sha256-RGqVOMtsNI41FhINfAiwn1fDZJXirP/+WaW/iwz7Gi0=";
      };
      ruleTokenizerCache = runCommand "sot-rule-tokenizer-cache" {} ''
        mkdir -p "$out"
        ln -s ${ruleTokenizerData} "$out/fb374d419588a4632f3f557e76b4b70aebbca790"
      '';

      tools = {
        basic-memory = import ./build/basic-memory-runtime-prototype.nix {
          inherit pkgs lib;
          basicMemorySource = inputs.basic-memory;
          fastembed = tools.fastembed.package;
          pyprojectNix = inputs.pyproject-nix;
          pyprojectBuildSystems = inputs.pyproject-build-systems;
          inherit (inputs) uv2nix;
        };

        fastembed = import ./build/fastembed-model-cache.nix {
          inherit pkgs lib inputs;
          basicMemory = tools.basic-memory.package;
        };

        notediscovery = import ./build/notediscovery.nix {
          inherit lib pkgs system inputs;
          rust = tools.rust.package;
        };

        rust = import ./build/rust.nix {
          inherit inputs lib system;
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
      bins = {
        bubblewrap = "${pkgs.bubblewrap}/bin/bwrap";
        true = "${pkgs.coreutils}/bin/true";
      };
    in {
      inherit (tools.treefmt) formatter;

      apps = collectAttrs "apps" tools;
      checks = collectAttrs "checks" tools;

      devShells = let
        core = import ./build/dev-shell.nix {
          inherit bins isLinux lib pkgs python ruleTokenizerCache tools;
        };
        rust = pkgs.mkShell {
          inputsFrom = [core tools.rust.shell];
          env = core.env // tools.rust.env;
        };
        default = rust;
      in {inherit core default rust;};

      packages = with tools; let
        mk = tool: tool.package;
      in
        {
          rust = mk rust;
          notediscovery = mk notediscovery;
          topcoat-cli = mk rust.topcoat;
          public-mirror-contract-python = python.contract;
          inherit (pkgs) alejandra biome pkg-config rumdl shellcheck shfmt statix tombi treefmt typos uv;
        }
        // optionalAttrs isLinux {
          basic-memory-runtime-prototype = mk basic-memory;
          fastembed-model-cache-prototype = mk fastembed;
          public-broker-runtime-closure = basic-memory.runtimeClosure;
        };
    });
}
