{
  inputs,
  system,
  devShells ? {},
  src ? ../.,
  configFile ? src + "/Cargo.toml",
  lib ? pkgs.lib,
  pkgs ?
    import (inputs.nixpkgs or {}) {
      inherit system;
      overlays = [(import (inputs.rust or {}))];
    },
}: let
  inherit (lib.strings) concatStringsSep readFile;

  config = fromTOML (readFile configFile);
  inherit (config) workspace;
  inherit (workspace.metadata.toolchain) channel components targets;

  package = pkgs.rust-bin.fromRustupToolchain {
    inherit channel components targets;
  };

  topcoat = import ./topcoat.nix {
    inherit inputs system;
    inherit (workspace.dependencies.topcoat) version;
  };

  shell = pkgs.mkShell {
    inputsFrom = [devShells];
    packages =
      [package]
      ++ map (name:
        if name == "topcoat-cli"
        then topcoat.package
        else pkgs.${name})
      workspace.metadata.build.tools;
    env = let
      mkPath = stem: concatStringsSep "/" ([package] ++ stem);
    in {
      TAILWIND_CLI = "${pkgs.tailwindcss_4}/bin/tailwindcss";
      PRJ_TITLE = workspace.metadata.application.name;
      PRJ_VERSION = workspace.package.version;
      PRJ_VERSION_RUST = channel;
      RUSTC = mkPath ["bin" "rustc"];
      RUSTDOC = mkPath ["bin" "rustdoc"];
      RUSTUP_TOOLCHAIN = mkPath [];
      RUST_SRC_PATH = mkPath ["lib" "rustlib" "src" "rust" "library"];
    };
  };
in {
  inherit config package shell topcoat;

  formatter = pkgs.writeShellScriptBin "topcoat" ''
    export PATH="${package}/bin:$PATH"
    exec ${topcoat.package}/bin/topcoat "$@"
  '';
}
