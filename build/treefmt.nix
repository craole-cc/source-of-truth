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

  statix = pkgs.writeShellScriptBin "statix-treefmt" ''
    for file in "$@"; do
      ${pkgs.statix}/bin/statix fix "$file" || exit $?
    done
  '';
  settings = let
    config = lib.importTOML configFile;
    bins = {
      rust = "topcoat";
      toml = "tombi";
      markdown = "rumdl";
    };
    formatters = {
      common =
        mapAttrs
        (name: tool: tool // {command = "${packages.${name}}/bin/${bins.${name} or name}";})
        config.formatter;
      custom = {
        statix = {
          command = "${statix}/bin/statix-treefmt";
          includes = ["*.nix"];
          priority = 2;
        };
      };
    };
  in
    config // {formatter = formatters.common // formatters.custom;};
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
