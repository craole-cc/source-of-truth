{
  basicMemorySource,
  lix,
  pkgs,
  pyprojectBuildSystems,
  pyprojectNix,
  uv2nix,
}: let
  inherit (lix) composeManyExtensions;

  workspace = uv2nix.lib.workspace.loadWorkspace {
    workspaceRoot = basicMemorySource;
  };
  python = pkgs.python313;
  pythonBase = pkgs.callPackage pyprojectNix.build.packages {inherit python;};
  uvOverlay = workspace.mkPyprojectOverlay {
    sourcePreference = "wheel";
  };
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
in
  pythonSet.mkVirtualEnv "basic-memory-1.0.0-prototype" workspace.deps.default
