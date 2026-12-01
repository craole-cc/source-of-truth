{pkgs}: let
  inherit (pkgs) lib;
  inherit (pkgs.stdenv) isLinux;
  inherit (lib.attrsets) recursiveUpdate;
  inherit (lib.strings) concatStringsSep readFile trim;
  inherit (lib.lists) optionals toList;
  inherit (lib.trivial) pathExists;

  linuxList = list: optionals isLinux list;

  /**
  Joins path-like values into a slash-separated string.

  # Inputs

  - `root`
    : The base path or list of path-like values.

  - `stem`
    : The path or list of path-like values to append.

  # Examples

  > mkPath "/workspace" "project"
  > "/workspace/project"

  > mkPath [ "/workspace" "project" ] [ "src" "main.nix" ]
  > "/workspace/project/src/main.nix"
  */
  mkPath = root: stem:
    concatStringsSep "/" (
      (toList root) ++ (toList stem)
    );

  /**
  Converts a list of package name strings into actual Nix package derivations from pkgs.

  # Inputs

  - `pkgs`
    : The package set (usually `pkgs` or `pkgsLegacy` etc.)

  - `names`
    : List of package attribute name strings.

  # Examples

  > mkPkgs pkgs [ "pkg-config" "zlib" ]
  > mkPkgs { inherit pkgs; names = [ "pkg-config" "zlib" ]; }
  */
  mkPkgs = arg:
    if arg ? names
    then map (name: arg.pkgs.${name}) arg.names
    else names: map (name: arg.${name}) names;

  resolveVersion = explicit: file: fallback:
    if explicit != null
    then explicit
    else let
      value =
        if pathExists file
        then trim (readFile file)
        else "";
    in
      if value == ""
      then fallback
      else value;
in
  recursiveUpdate lib {
    inherit linuxList mkPath mkPkgs resolveVersion;
    derivations = {inherit mkPkgs;};
    filesystem = {inherit mkPath;};
    lists = {forLinux = linuxList;};
    strings = {inherit resolveVersion;};
  }
