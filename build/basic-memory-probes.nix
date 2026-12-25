{
  pkgs,
  rust,
}: let
  # Rust ports of the former Python probes
  # (tests/basic-memory-offline-mcp-probe.py and
  # tests/basic-memory-enumerated-closure-probe.py). Built here rather
  # than by host cargo because the enumerated-closure probe re-execs
  # itself inside its sandbox, so the binary — and its loader — must be
  # enumerated Nix store objects.
  package = pkgs.stdenv.mkDerivation {
    pname = "basic-memory-probes";
    version = "0.1.0"; # tracks xtask/Cargo.toml
    src = ../.;
    nativeBuildInputs = [rust pkgs.rustPlatform.cargoSetupHook];
    # TODO: pin from the first host build (the mismatch error prints the
    # correct hash to substitute for lib.fakeHash here).
    cargoHash = pkgs.lib.fakeHash;
    buildPhase = ''
      runHook preBuild
      cargo build --locked --offline --release -p xtask \
        --bin basic-memory-offline-mcp-probe \
        --bin basic-memory-enumerated-closure-probe
      runHook postBuild
    '';
    installPhase = ''
      runHook preInstall
      mkdir -p $out/bin
      cp target/release/basic-memory-offline-mcp-probe \
        target/release/basic-memory-enumerated-closure-probe $out/bin/
      runHook postInstall
    '';
  };
in {inherit package;}
