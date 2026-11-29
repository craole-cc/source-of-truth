{
  inputs,
  source ? inputs.topcoat-nixpkgs,
  version ? "0.12.1",
  system,
}: let
  input = (import source {inherit system;}).topcoat-cli;
  package =
    if input.version == version
    then input
    else throw "Expected topcoat-cli ${version}, got ${input.version}";
in {inherit package;}
