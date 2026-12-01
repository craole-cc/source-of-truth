{
  inputs,
  system,
  devShells ? {},
  notediscovery,
  src ? ../.,
  cargoToml ? src + "/Cargo.toml",
  lib ? import ./lib.nix {inherit (pkgs) lib;},
  pkgs ?
    import (inputs.nixpkgs or {}) {
      inherit system;
      overlays = [(import (inputs.rust or {}))];
    },
}: let
  inherit (lib.filesystem) mkPath;
  inherit (lib.trivial) importTOML;

  config = let
    cargo = importTOML cargoToml;
    inherit (cargo) workspace;
    metadata = workspace.metadata or {};
    dependencies = workspace.dependencies or {};
    toolchain = metadata.toolchain or {};
  in {
    inherit cargo workspace metadata dependencies toolchain;
    inherit (metadata) application;
    channel = toolchain.channel or "nightly-2026-11-25";
    components = toolchain.components or ["rust-src" "rust-analyzer" "clippy" "rustfmt"];
    targets = toolchain.targets or [];
    package = workspace.package or (throw "Cargo.toml must have a [package] section");
  };

  package = pkgs.rust-bin.fromRustupToolchain {
    inherit (config) channel components targets;
  };

  topcoat = import ./topcoat.nix {
    inherit inputs system;
    inherit (config.dependencies.topcoat) version;
  };

  formatter = pkgs.writeShellScriptBin "topcoat" ''
    export PATH="${package}/bin:$PATH"
    exec ${topcoat.package}/bin/topcoat "$@"
  '';

  shell = pkgs.mkShell {
    inputsFrom = [devShells];
    packages =
      [package]
      ++ map (name:
        if name == "topcoat-cli"
        then topcoat.package
        else pkgs.${name})
      config.metadata.build.tools;
    env = let
      mk = stem: mkPath package stem;
    in {
      TAILWIND_CLI = "${pkgs.tailwindcss_4}/bin/tailwindcss";
      PRJ_TITLE = config.application.name;
      PRJ_NAME = config.application.slug;
      PRJ_PREFIX = config.application.env_prefix;
      PRJ_DESCRIPTION = config.package.description;
      PRJ_REPOSITORY = config.package.repository;
      NOTEDISCOVERY_PYTHON = "${notediscovery.python}/bin/python";
      NOTEDISCOVERY_SRC = "${notediscovery.package}/${notediscovery.python.sitePackages}";
      PRJ_VERSION = config.package.version;
      PRJ_VERSION_RUST = config.channel;
      RUSTC = mk ["bin" "rustc"];
      RUSTDOC = mk ["bin" "rustdoc"];
      RUSTUP_TOOLCHAIN = mk [];
      RUST_SRC_PATH = mk ["lib" "rustlib" "src" "rust" "library"];
    };
  };
in {inherit config formatter package shell topcoat;}
