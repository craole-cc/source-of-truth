{
  isLinux,
  lib,
  pkgs,
  tools,
}: let
  inherit (lib.lists) forLinux;
  inherit (lib.strings) optionalString;
  inherit (pkgs) bubblewrap coreutils curl fd git gum mkShell procps ripgrep util-linux uv watchexec xdg-utils;

  env = {
    TIKTOKEN_CACHE_DIR = tools.python.ruleTokenizerCache;
    prj_dev_model_cache = tools.fastembed.package;
    prj_dev_model_seed = tools.fastembed.seed;
    prj_dev_bwrap = optionalString isLinux "${bubblewrap}/bin/bwrap";
    prj_dev_true = "${coreutils}/bin/true";
  };
  passthru = {inherit env;};

  packages =
    tools.treefmt.packages
    ++ [coreutils curl fd git gum ripgrep uv watchexec]
    ++ [tools.python.contract]
    ++ forLinux (
      [tools.basic-memory.package]
      ++ [bubblewrap procps util-linux xdg-utils]
    );

  shellHook = ''
    . ${./dev-shell.sh}
    unset \
      prj_dev_model_cache \
      prj_dev_model_seed \
      prj_dev_bwrap \
      prj_dev_true
  '';
in
  mkShell {inherit env packages passthru shellHook;}
