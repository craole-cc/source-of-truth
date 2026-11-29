{ lib, pkgs, fetchFromGitHub, python312 }:

let
  version = "0.36.0";

  basePython = python312.override {
    packageOverrides = finalPackages: previousPackages: {
      fastapi = previousPackages.fastapi.overridePythonAttrs (oldAttributes: {
        # FastAPI's check closure pulls unrelated SciPy tests, one of which fails in nixpkgs.
        doCheck = false;
      });
    };
  };

  pythonPackages = basePython.pkgs;

  source = fetchFromGitHub {
    owner = "gamosoft";
    repo = "NoteDiscovery";
    rev = "v${version}";
    hash = "sha256-jcCCXBLJ0vYLRVkrPPtIgoxyuofdAr3E/wheJXGyOAA=";
  };

  dependencies = with pythonPackages; [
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

  package = pythonPackages.buildPythonApplication {
    pname = "notediscovery";
    inherit version;
    pyproject = true;
    src = source;
    build-system = with pythonPackages; [setuptools wheel];
    inherit dependencies;

    postPatch = ''
      substituteInPlace backend/main.py \
        --replace-fail \
          'config_path = Path(__file__).parent.parent / "config.yaml"' \
          'config_path = Path(os.environ.get("NOTEDISCOVERY_CONFIG", Path(__file__).parent.parent / "config.yaml"))'
    '';

    postInstall = ''
      install -d "$out/${basePython.sitePackages}"
      cp -R frontend themes locales "$out/${basePython.sitePackages}/"
      install -m 0444 config.yaml VERSION "$out/${basePython.sitePackages}/"
    '';

    pythonImportsCheck = ["backend"];
    meta = {
      description = "Self-hosted Markdown notes browser";
      license = lib.licenses.mit;
      platforms = lib.platforms.linux;
    };
  };

  python = basePython.withPackages (runtimePackages:
    dependencies
    ++ [
      package
      runtimePackages.uvicorn
    ]);

in {
  inherit package python basePython source version dependencies;
}