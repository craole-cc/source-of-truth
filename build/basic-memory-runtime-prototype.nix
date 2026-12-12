{
  basicMemorySource,
  fastembed,
  lib,
  pkgs,
  pyprojectBuildSystems,
  pyprojectNix,
  uv2nix,
}: let
  inherit (lib) composeManyExtensions;

  workspace = uv2nix.lib.workspace.loadWorkspace {
    workspaceRoot = basicMemorySource;
  };
  python = pkgs.python313;
  pythonBase = pkgs.callPackage pyprojectNix.build.packages {inherit python;};
  uvOverlay = workspace.mkPyprojectOverlay {sourcePreference = "wheel";};
  buildFixups = final: previous: {
    basic-memory = previous.basic-memory.overrideAttrs (oldAttrs: {
      postPatch =
        (oldAttrs.postPatch or "")
        + ''
          substituteInPlace pyproject.toml \
            --replace-fail 'fallback-version = "0.0.0"' 'fallback-version = "1.0.0"'
        '';
    });
    pymeta3 = previous.pymeta3.overrideAttrs (oldAttrs: {
      nativeBuildInputs = (oldAttrs.nativeBuildInputs or []) ++ [final.setuptools];
    });
    pybars3 = previous.pybars3.overrideAttrs (oldAttrs: {
      nativeBuildInputs = (oldAttrs.nativeBuildInputs or []) ++ [final.setuptools];
    });
  };
  pythonSet = pythonBase.overrideScope (
    composeManyExtensions [
      pyprojectBuildSystems.overlays.wheel
      uvOverlay
      buildFixups
    ]
  );
  package = pythonSet.mkVirtualEnv "basic-memory-1.0.0-prototype" workspace.deps.default;
  runtimeClosure = pkgs.closureInfo {
    rootPaths = [package fastembed pkgs.bubblewrap];
  };
  env = {
    runtime_python = "${package}/bin/python";
    bubblewrap = "${pkgs.bubblewrap}/bin/bwrap";
    model_cache = fastembed;
  };
in {
  inherit package runtimeClosure;
  checks = lib.optionalAttrs pkgs.stdenv.hostPlatform.isLinux {
    basic-memory-runtime-prototype =
      pkgs.runCommand "basic-memory-runtime-prototype-check" {
        env.basic_memory = "${package}/bin/basic-memory";
      } ''
        export HOME="$TMPDIR/home"
        export BASIC_MEMORY_CONFIG_DIR="$TMPDIR/config"
        export XDG_CONFIG_HOME="$TMPDIR/config"
        mkdir -p "$HOME" "$BASIC_MEMORY_CONFIG_DIR"
        "$basic_memory" --version > "$out"
        grep -F "1.0.0" "$out"
      '';
    basic-memory-offline-mcp-prototype = pkgs.runCommand "basic-memory-offline-mcp-prototype-check" {inherit env;} ''
      "$runtime_python" ${../tests/basic-memory-offline-mcp-probe.py} \
        --runtime-python "$runtime_python" \
        --bubblewrap "$bubblewrap" \
        --model-cache "$model_cache"
      touch "$out"
    '';
    basic-memory-enumerated-closure-prototype =
      pkgs.runCommand "basic-memory-enumerated-closure-prototype-check" {
        env =
          env
          // {
            closure_paths = "${runtimeClosure}/store-paths";
            runtime_root = package;
            bubblewrap_root = pkgs.bubblewrap;
          };
      } ''
        "$runtime_python" ${../tests/basic-memory-enumerated-closure-probe.py} \
          --runtime-python "$runtime_python" \
          --bubblewrap "$bubblewrap" \
          --model-cache "$model_cache" \
          --closure-paths "$closure_paths" \
          --required-root "$runtime_root" \
          --required-root "$model_cache" \
          --required-root "$bubblewrap_root"
        touch "$out"
      '';
  };
}
