{
  inputs,
  pkgs,
  lib,
}: let
  inherit (lib) hashString;
  inherit (lib.strings) fromJSON readFile;
  inherit (pkgs) python3 runCommand;

  flakeLock = fromJSON (readFile ../flake.lock);
  ruleTokenizer.url =
    flakeLock.nodes.${
      flakeLock.nodes.root.inputs.rule-tokenizer
    }.original.url;
in {
  contract = python3.withPackages (pythonPackages:
    with pythonPackages; [
      ruamel-yaml
      tiktoken
    ]);
    
  ruleTokenizerCache = runCommand "sot-rule-tokenizer-cache" {} ''
    mkdir -p "$out"
    ln -s ${inputs.rule-tokenizer} "$out/${
      hashString "sha1" ruleTokenizer.url
    }"
  '';
}
