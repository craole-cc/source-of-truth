{
  lib,
  pkgs,
  inputs,
  source ? inputs.notediscovery or {},
  system,
  pythonVersion ? "3",
  version ? "0.36.0",
  ...
}: let
  python = let
    base = pkgs."python${pythonVersion}".override {
      packageOverrides = finalPackages: previousPackages: {
        fastapi = previousPackages.fastapi.overridePythonAttrs (oldAttributes: {
          #? FastAPI's check closure pulls unrelated SciPy tests, one of which fails in nixpkgs.
          doCheck = false;
        });
      };
    };

    eval = base.withPackages (
      runtimePackages: dependencies ++ [package runtimePackages.uvicorn]
    );
  in
    {inherit base;} // eval;

  dependencies = with python.pkgs; [
    aiofiles
    bcrypt
    colorama
    cryptography
    fastapi
    httptools
    itsdangerous
    markdown
    pydantic
    python-dotenv
    python-multipart
    pyyaml
    slowapi
    uvicorn
    uvloop
    watchfiles
    websockets
  ];

  package = python.pkgs.buildPythonApplication {
    pname = "notediscovery";
    inherit version;
    pyproject = true;
    src = source;
    build-system = with python.pkgs; [setuptools wheel];
    inherit dependencies;

    postPatch = ''
      substituteInPlace backend/main.py \
        --replace-fail \
          'config_path = Path(__file__).parent.parent / "config.yaml"' \
          'config_path = Path(os.environ.get("NOTEDISCOVERY_CONFIG", Path(__file__).parent.parent / "config.yaml"))'
    '';

    postInstall = let
      inherit (python.base) sitePackages;
    in ''
      install -d "$out/${sitePackages}"
      cp -R frontend themes locales "$out/${sitePackages}/"
      install -m 0444 config.yaml VERSION "$out/${sitePackages}/"
    '';

    pythonImportsCheck = ["backend"];
    meta = {
      description = "Self-hosted Markdown notes browser";
      license = lib.licenses.mit;
      platforms = [system];
    };
  };

  app = pkgs.writeShellApplication {
    name = "notediscovery";
    runtimeInputs = [pkgs.coreutils];
    text = ''
      export NOTEDISCOVERY_PYTHON="${python}/bin/python"
      export NOTEDISCOVERY_SRC="${source}"
      exec ${./scripts/notediscovery.sh} "$@"
    '';
  };
in {inherit app dependencies package python source version;}
