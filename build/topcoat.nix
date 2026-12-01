{
  inputs,
  source ? inputs.topcoat or {},
  version ? "0.12.1",
  system,
}: let
  input = (import source {inherit system;}).topcoat-cli;
  package =
    if input ? version
    then
      if input.version == version
      then input
      else throw "Expected topcoat-cli ${version}, got ${input.version}"
    else throw "topcoat-cli package did not expose a version";
in {inherit package;}
