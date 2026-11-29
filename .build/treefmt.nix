{
  configFile ? src + "/.treefmt.toml",
  lib,
  packages ? {},
  pkgs,
  projectRootFile ? "flake.nix",
  source,
  src ? ../.,
  ...
}: let
  inherit (lib.attrsets) attrValues mapAttrs;
  inherit (lib.strings) readFile;

  statix = pkgs.writeShellScriptBin "statix-treefmt" ''
    for file in "$@"; do
      ${pkgs.statix}/bin/statix fix "$file" || exit $?
    done
  '';
  settings = let
    config = fromTOML (readFile configFile);
  in
    config
    // {
      formatter =
        mapAttrs (name: tool:
          tool
          // {
            command = "${packages.${name}}/bin/${
              if name == "rust"
              then "topcoat"
              else if name == "toml"
              then "tombi"
              else if name == "markdown"
              then "rumdl"
              else name
            }";
          })
        config.formatter
        // {
          statix = {
            command = "${statix}/bin/statix-treefmt";
            includes = ["*.nix"];
            priority = 2;
          };
        };
    };
  eval = source.lib.evalModule pkgs {inherit projectRootFile settings;};
in
  eval
  // (with eval.config.build; {
    packages =
      [statix wrapper]
      ++ (
        attrValues
        (mapAttrs (name: _: packages.${name})
          (removeAttrs settings.formatter ["statix"]))
      );
    formatter = wrapper;
    checks.formatting = check src;
  })
