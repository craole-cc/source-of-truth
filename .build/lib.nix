{lib}: let
  inherit (lib.attrsets) recursiveUpdate;
  inherit (lib.lists) toList;
  inherit (lib.strings) concatStringsSep hasSuffix removeSuffix;

  /**
  Join strings or derivations into a path string. Each argument may be a
  single value or a flat list. Trailing slashes are removed from components.
  Do not use path literals: converting them to strings can copy them to the store.

  # Examples

  > fs.mkPath "/workspace/" "project"
  > "/workspace/project"

  > fs.mkPath [ "/workspace" "project" ] [ "src" "main.nix" ]
  > "/workspace/project/src/main.nix"
  */
  mkPath = root: stem: let
    trim = value:
      if hasSuffix "/" value && value != ""
      then trim (removeSuffix "/" value)
      else value;
    parts = map (value: trim (toString value)) (toList root ++ toList stem);
    joined = concatStringsSep "/" parts;
  in
    if joined == "" && parts != [] && toString root == "/"
    then "/"
    else joined;

  /**
  Resolve package attribute names in a package set.

  # Example

  > pkgs.mkPkgs pkgs [ "pkg-config" "zlib" ]
  */
  mkPkgs = pkgs: names: map (name: pkgs.${name}) names;
in
  recursiveUpdate lib {
    fs = {inherit mkPath;};
    pkgs = {inherit mkPkgs;};
  }
