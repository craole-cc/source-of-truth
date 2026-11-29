{
  lib,
  pkgs,
  inputs,
  source ? inputs.notediscovery or {},
  system,
  python-version ? "3",
  version ? lib.strings.trim (builtins.readFile "${source}/VERSION"),
  ...
}: let
  assets = builtins.fromJSON (builtins.readFile ./notediscovery-assets.json);
  vendor =
    pkgs.runCommand "notediscovery-vendor" {
      nativeBuildInputs = [pkgs.python3];
      downloads = builtins.toJSON (map (asset: {
          inherit (asset) url;
          path = pkgs.fetchurl {inherit (asset) url sha256;};
        })
        assets);
    } ''
      export VENDOR_SCRIPT=${source}/scripts/vendor_assets.py
      python3 - <<'PY'
      import importlib.util
      import json
      import os
      from pathlib import Path
      import sys

      spec = importlib.util.spec_from_file_location("vendor_assets", os.environ["VENDOR_SCRIPT"])
      vendor = importlib.util.module_from_spec(spec)
      spec.loader.exec_module(vendor)
      downloads = {item["url"]: Path(item["path"]) for item in json.loads(os.environ["downloads"])}
      vendor.fetch = lambda url, attempts=3: downloads[url].read_bytes()
      sys.argv = ["vendor_assets.py", "--dest", os.environ["out"]]
      sys.exit(vendor.main())
      PY
    '';
  base = pkgs."python${python-version}".override {
    packageOverrides = __: previous: {
      fastapi = previous.fastapi.overridePythonAttrs (__: {
        #? FastAPI's check closure pulls unrelated SciPy tests, one of which fails in nixpkgs.
        doCheck = false;
      });
    };
  };

  python = base.withPackages (__: dependencies ++ [package]);

  dependencies = with base.pkgs; [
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

  package = base.pkgs.buildPythonApplication {
    pname = "notediscovery";
    inherit version;
    pyproject = true;
    src = source;
    build-system = with base.pkgs; [setuptools wheel];
    inherit dependencies;

    postPatch = ''
      substituteInPlace backend/main.py \
        --replace-fail \
          'config_path = Path(__file__).parent.parent / "config.yaml"' \
          'config_path = Path(os.environ.get("NOTEDISCOVERY_CONFIG", Path(__file__).parent.parent / "config.yaml"))'
    '';

    postInstall = let
      inherit (base) sitePackages;
    in ''
      install -d "$out/${sitePackages}"
      cp -R frontend themes locales "$out/${sitePackages}/"
      cp -R ${vendor} "$out/${sitePackages}/frontend/vendor"
      install -m 0444 config.yaml VERSION "$out/${sitePackages}/"
    '';

    pythonImportsCheck = ["backend"];
    meta = {
      description = "Self-hosted Markdown notes browser";
      license = lib.licenses.mit;
      platforms = [system];
    };
  };

  launcher = pkgs.writeShellApplication {
    name = "notediscovery";
    runtimeInputs = [pkgs.coreutils pkgs.git];
    text = ''
      export NOTEDISCOVERY_PYTHON="${python}/bin/python"
      export NOTEDISCOVERY_SRC="${package}/${base.sitePackages}"
      exec ${../scripts/notediscovery.sh} "$@"
    '';
  };
  app = {
    type = "app";
    program = "${launcher}/bin/notediscovery";
    meta.description = "Serve the SOT public vault with NoteDiscovery";
  };
in {inherit app dependencies package python source version;}
