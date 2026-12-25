{
  basicMemorySource,
  fastembed,
  lib,
  pkgs,
  probePackage,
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
  # The enumerated probe re-execs itself inside the sandbox to report
  # namespace inodes, the visible store listing, and environment keys,
  # so its own derivation joins the enumerated set (and its loader's
  # closure comes with it). The exported runtimeClosure above stays
  # probe-free: it describes the broker runtime, not the test harness.
  enumeratedClosure = pkgs.closureInfo {
    rootPaths = [package fastembed pkgs.bubblewrap probePackage];
  };
  offlineMcpProbe = pkgs.writeShellScript "basic-memory-offline-mcp-probe" ''
    exec ${probePackage}/bin/basic-memory-offline-mcp-probe \
      --runtime-python ${package}/bin/python \
      --bubblewrap ${pkgs.bubblewrap}/bin/bwrap \
      --model-cache ${fastembed}
  '';
  enumeratedClosureProbe = pkgs.writeShellScript "basic-memory-enumerated-closure-probe" ''
    exec ${probePackage}/bin/basic-memory-enumerated-closure-probe \
      --runtime-python ${package}/bin/python \
      --bubblewrap ${pkgs.bubblewrap}/bin/bwrap \
      --model-cache ${fastembed} \
      --closure-paths ${enumeratedClosure}/store-paths \
      --required-root ${package} \
      --required-root ${fastembed} \
      --required-root ${pkgs.bubblewrap}
  '';
in {
  inherit package runtimeClosure;
  apps = lib.optionalAttrs pkgs.stdenv.hostPlatform.isLinux {
    basic-memory-offline-mcp-prototype = {
      type = "app";
      program = "${offlineMcpProbe}";
    };
    basic-memory-enumerated-closure-prototype = {
      type = "app";
      program = "${enumeratedClosureProbe}";
    };
  };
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
    basic-memory-offline-mcp-prototype = pkgs.runCommand "basic-memory-offline-mcp-prototype-check" {} ''
      ${offlineMcpProbe}
      touch "$out"
    '';
    basic-memory-enumerated-closure-prototype = pkgs.runCommand "basic-memory-enumerated-closure-prototype-check" {} ''
      ${enumeratedClosureProbe}
      touch "$out"
    '';
  };
}
