{
  bins,
  isLinux,
  lib,
  pkgs,
  python,
  ruleTokenizerCache,
  tools,
}: let
  inherit (lib.lists) forLinux;
  inherit (lib.strings) optionalString;
  env = {
    TIKTOKEN_CACHE_DIR = ruleTokenizerCache;
    sot_dev_model_cache = tools.fastembed.package;
    sot_dev_model_seed = tools.fastembed.seed;
    sot_dev_bwrap = optionalString isLinux bins.bubblewrap;
    sot_dev_true = bins.true;
  };
in
  pkgs.mkShell {
    packages =
      tools.treefmt.packages
      ++ (with pkgs; [curl fd git gum ripgrep uv watchexec])
      ++ [python.contract]
      ++ forLinux ([tools.basic-memory.package]
        ++ (with pkgs; [
          bubblewrap
          procps
          util-linux
          xdg-utils
        ]));
    inherit env;
    passthru = {inherit env;};
    shellHook = ''
      . ${./dev-shell.sh}
      unset sot_dev_model_cache sot_dev_model_seed sot_dev_bwrap sot_dev_true
    '';
  }
