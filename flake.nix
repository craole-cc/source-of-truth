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
    basic-memory = {
      url = "github:basicmachines-co/basic-memory/c9bd187b83baba549d5cd16bacc180f8023d51c8";
      flake = false;
    };
    fastembed-config = {
      url = "file+https://huggingface.co/qdrant/bge-small-en-v1.5-onnx-q/resolve/aa8f8b060edb00e03bfdd08813a2949946c8ba55/config.json";
      flake = false;
    };
    fastembed-model = {
      url = "file+https://huggingface.co/qdrant/bge-small-en-v1.5-onnx-q/resolve/aa8f8b060edb00e03bfdd08813a2949946c8ba55/model_optimized.onnx";
      flake = false;
    };
    fastembed-special-tokens = {
      url = "file+https://huggingface.co/qdrant/bge-small-en-v1.5-onnx-q/resolve/aa8f8b060edb00e03bfdd08813a2949946c8ba55/special_tokens_map.json";
      flake = false;
    };
    fastembed-tokenizer = {
      url = "file+https://huggingface.co/qdrant/bge-small-en-v1.5-onnx-q/resolve/aa8f8b060edb00e03bfdd08813a2949946c8ba55/tokenizer.json";
      flake = false;
    };
    fastembed-tokenizer-config = {
      url = "file+https://huggingface.co/qdrant/bge-small-en-v1.5-onnx-q/resolve/aa8f8b060edb00e03bfdd08813a2949946c8ba55/tokenizer_config.json";
      flake = false;
    };
    pyproject-nix = {
      url = "github:pyproject-nix/pyproject.nix/d43f0e74444c1f266c640fc49ce6ce6fb69d33c3";
      inputs.nixpkgs.follows = "nixpkgs";
    };
    pyproject-build-systems = {
      url = "github:pyproject-nix/build-system-pkgs/bdbc5f8dd2ad6136bb2ccecb14f6ec343965b194";
      inputs.nixpkgs.follows = "nixpkgs";
      inputs.pyproject-nix.follows = "pyproject-nix";
      inputs.uv2nix.follows = "uv2nix";
    };
    uv2nix = {
      url = "github:pyproject-nix/uv2nix/c361746c7d630d98b972378290547c8d35542a7a";
      inputs.nixpkgs.follows = "nixpkgs";
      inputs.pyproject-nix.follows = "pyproject-nix";
    };
  };

  outputs = inputs:
    inputs.utils.lib.eachDefaultSystem (system: let
      pkgs = import inputs.nixpkgs {inherit system;};
      lib = import ./build/lib.nix {inherit pkgs;};
      inherit (lib.lists) forLinux;
      python.contract = pkgs.python3.withPackages (pythonPackages:
        with pythonPackages; [
          ruamel-yaml
          tiktoken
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

      basicMemoryRuntimePrototype = import ./build/basic-memory-runtime-prototype.nix {
        inherit pkgs lib;
        basicMemorySource = inputs.basic-memory;
        pyprojectNix = inputs.pyproject-nix;
        pyprojectBuildSystems = inputs.pyproject-build-systems;
        inherit (inputs) uv2nix;
      };
      fastEmbedModelCachePrototype = import ./build/fastembed-model-cache.nix {
        inherit pkgs lib inputs;
      };
      model.seed = pkgs.runCommand "sot-fastembed-model-seed" {} ''
        mkdir -p "$out"
        cp -RL ${fastEmbedModelCachePrototype}/. "$out/"
      '';
      publicBroker.runtimeClosure = pkgs.closureInfo {
        rootPaths = [
          basicMemoryRuntimePrototype
          fastEmbedModelCachePrototype
          pkgs.bubblewrap
        ];
      };

      packages =
        {
          rust = tools.rust.package;
          notediscovery = tools.notediscovery.package;
          topcoat-cli = tools.rust.topcoat.package;
          public-mirror-contract-python = python.contract;
          inherit (pkgs) alejandra biome pkg-config rumdl shellcheck shfmt statix tombi treefmt typos uv;
        }
        // (
          if pkgs.stdenv.isLinux
          then {
            basic-memory-runtime-prototype = basicMemoryRuntimePrototype;
            fastembed-model-cache-prototype = fastEmbedModelCachePrototype;
            public-broker-runtime-closure = publicBroker.runtimeClosure;
          }
          else {}
        );

      devShells = let
        core = pkgs.mkShell {
          packages =
            tools.treefmt.packages
            ++ (with pkgs; [curl fd git gum ripgrep uv watchexec])
            ++ [python.contract]
            ++ forLinux ([basicMemoryRuntimePrototype] ++ (with pkgs; [bubblewrap procps util-linux xdg-utils]));
          shellHook = ''
            export TIKTOKEN_CACHE_DIR=${ruleTokenizerCache}
            case "''${SOT_MODEL_CACHE_SEED:-}" in
              ""|${fastEmbedModelCachePrototype}) export SOT_MODEL_CACHE_SEED=${model.seed} ;;
            esac
            ${
              lib.optionalString pkgs.stdenv.isLinux ''
                if [ -z "''${SOT_BWRAP:-}" ] && [ -x /usr/bin/bwrap ] &&
                   ! ${pkgs.bubblewrap}/bin/bwrap --ro-bind / / ${pkgs.coreutils}/bin/true >/dev/null 2>&1 &&
                   /usr/bin/bwrap --ro-bind / / ${pkgs.coreutils}/bin/true >/dev/null 2>&1; then
                  export SOT_BWRAP=/usr/bin/bwrap
                fi
              ''
            }
            if [ -f "$PWD/build/env.sh" ]; then
              . "$PWD/build/env.sh"
              if [ "''${SOT_DEV_INITIALIZED:-}" != "$PWD" ]; then
                export SOT_DEV_INITIALIZED="$PWD"
                if [ "''${SOT_DEV_SERVE:-1}" = 1 ]; then
                  sot_lock="''${PRJ_CACHE:-$PWD/.cache}/run/app.lock"
                  sot_running=0
                  if [ -f "$sot_lock" ] && [ ! -L "$sot_lock" ]; then
                    flock -n -E 42 "$sot_lock" true || {
                      [ "$?" -ne 42 ] || sot_running=1
                    }
                  fi
                  if [ "$sot_running" = 1 ]; then
                    gum style 'Source of Truth is already running for this checkout.'
                  elif [ ! -t 0 ] || gum confirm 'Start Source of Truth and prepare the selected vault?'; then
                    gum style --bold 'Starting Source of Truth'
                    if ! "$PRJ_SCRIPTS/web.sh" --headless --detach; then
                      gum style --foreground 1 'Startup failed. Run .serve to inspect the error or complete vault setup.' >&2
                    fi
                  else
                    gum style 'Startup skipped. Run .serve when you are ready.'
                  fi
                  unset sot_lock sot_running
                fi
              fi
            else
              printf '%s\n' 'Source of Truth startup skipped: enter nix develop from the checkout root.' >&2
            fi
          '';
        };
        rust = tools.rust.shell;
        default = rust;
      in {inherit core rust default;};
      checks =
        tools.treefmt.checks
        // {
          notediscovery-template-placement = tools.notediscovery.placementCheck;
        }
        // (
          if pkgs.stdenv.isLinux
          then {
            basic-memory-runtime-prototype = pkgs.runCommand "basic-memory-runtime-prototype-check" {} ''
              export HOME="$TMPDIR/home"
              export BASIC_MEMORY_CONFIG_DIR="$TMPDIR/config"
              export XDG_CONFIG_HOME="$TMPDIR/config"
              mkdir -p "$HOME" "$BASIC_MEMORY_CONFIG_DIR"
              ${basicMemoryRuntimePrototype}/bin/basic-memory --version > "$out"
              grep -F "1.0.0" "$out"
            '';
          }
          else {}
        )
        // (
          if pkgs.stdenv.hostPlatform.system == "x86_64-linux"
          then {
            fastembed-offline-model-prototype =
              pkgs.runCommand "fastembed-offline-model-prototype-check" {
                nativeBuildInputs = [pkgs.bubblewrap pkgs.python3];
              } ''
                ${pkgs.python3}/bin/python3 ${./tests/fastembed-offline-model-probe.py} \
                  --model-cache ${fastEmbedModelCachePrototype} \
                  --runtime-python ${basicMemoryRuntimePrototype}/bin/python \
                  --bubblewrap ${pkgs.bubblewrap}/bin/bwrap
                touch "$out"
              '';
            basic-memory-offline-mcp-prototype = pkgs.runCommand "basic-memory-offline-mcp-prototype-check" {} ''
              ${basicMemoryRuntimePrototype}/bin/python ${./tests/basic-memory-offline-mcp-probe.py} \
                --runtime-python ${basicMemoryRuntimePrototype}/bin/python \
                --bubblewrap ${pkgs.bubblewrap}/bin/bwrap \
                --model-cache ${fastEmbedModelCachePrototype}
              touch "$out"
            '';
            basic-memory-enumerated-closure-prototype = pkgs.runCommand "basic-memory-enumerated-closure-prototype-check" {} ''
              ${basicMemoryRuntimePrototype}/bin/python ${./tests/basic-memory-enumerated-closure-probe.py} \
                --runtime-python ${basicMemoryRuntimePrototype}/bin/python \
                --bubblewrap ${pkgs.bubblewrap}/bin/bwrap \
                --model-cache ${fastEmbedModelCachePrototype} \
                --closure-paths ${publicBroker.runtimeClosure}/store-paths \
                --required-root ${basicMemoryRuntimePrototype} \
                --required-root ${fastEmbedModelCachePrototype} \
                --required-root ${pkgs.bubblewrap}
              touch "$out"
            '';
          }
          else {}
        );
      apps = {
        notediscovery = tools.notediscovery.app;
      };
    in {
      inherit (tools.treefmt) formatter;
      inherit checks;
      inherit devShells packages apps;
    });
}
