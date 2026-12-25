{
  lib,
  pkgs,
  inputs,
  rust,
  source ? inputs.notediscovery or {},
  system,
  pythonVersion ? null,
  version ? null,
  ...
}: let
  inherit (pkgs.stdenv.hostPlatform) isLinux;
  inherit (lib.strings) fromJSON readFile resolveVersion toJSON;
  inherit (lib.filesystem) mkPath;

  # Fork patch suffix derives from workspace metadata (Cargo.toml is read at
  # nix evaluation, before the Rust build): a slug change bumps the VERSION
  # string and therefore busts browser and service-worker caches.
  slug = (builtins.fromTOML (builtins.readFile ../Cargo.toml)).workspace.metadata.application.slug;

  versions = {
    python = resolveVersion pythonVersion (mkPath source ".python-version") "3";
    notediscovery = resolveVersion version (mkPath source "VERSION") "0.36.0";
  };
  py = pkgs."python${versions.python}";

  assets = fromJSON (readFile ./notediscovery-assets.json);
  vendor =
    pkgs.runCommand "notediscovery-vendor" {
      nativeBuildInputs = [py];
      downloads = toJSON (map (asset: {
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
  base = py.override {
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
    version = versions.notediscovery;
    pyproject = true;
    src = source;
    build-system = with base.pkgs; [setuptools wheel];
    inherit dependencies;
    # The template-placement splice in postPatch is a perl one-liner;
    # stdenv's patchPhase PATH has awk but not perl.
    nativeBuildInputs = [pkgs.perl];

    postPatch = ''
      substituteInPlace backend/main.py \
        --replace-fail \
          'config_path = Path(__file__).parent.parent / "config.yaml"' \
          'config_path = Path(os.environ.get("NOTEDISCOVERY_CONFIG", Path(__file__).parent.parent / "config.yaml"))'

      block_count=$(awk '$0 == "                const targetFolder = this.inferredNewItemTargetFolder();" {stage=1; next} stage == 1 && $0 == "                " {stage=2; next} stage == 2 && $0 == "                // If we have a target folder, create note in that folder" {count++; stage=0; next} {stage=0} END {print count+0}' frontend/app.js)
      if [ "$block_count" != 1 ]; then
        printf '%s\n' 'expected exactly one NoteDiscovery template-placement patch site' >&2
        exit 1
      fi
      block=$(printf '                const targetFolder = this.inferredNewItemTargetFolder();\n                \n                // If we have a target folder, create note in that folder')
      replacement=$(printf "                const targetFolder = this.inferredNewItemTargetFolder() || 'memory';\n                \n                // If we have a target folder, create note in that folder")
      BLOCK="$block" REPLACEMENT="$replacement" perl -0777 -pi -e '
        my $i = index($_, $ENV{BLOCK});
        die "expected exactly one NoteDiscovery template-placement patch site\n" if $i < 0;
        substr($_, $i, length($ENV{BLOCK})) = $ENV{REPLACEMENT};
      ' frontend/app.js

    '';

    postInstall = let
      inherit (base) sitePackages;
    in ''
      install -d "$out/${sitePackages}"
      cp -R frontend themes locales "$out/${sitePackages}/"
      cp -R ${vendor} "$out/${sitePackages}/frontend/vendor"
      install -m 0444 config.yaml VERSION "$out/${sitePackages}/"
      chmod u+w "$out/${sitePackages}/VERSION"
      printf '%s\n' '${versions.notediscovery}+${slug}1' >"$out/${sitePackages}/VERSION"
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
    runtimeInputs =
      [rust python pkgs.stdenv.cc pkgs.bash pkgs.coreutils pkgs.gawk pkgs.git]
      ++ pkgs.lib.optionals isLinux [pkgs.procps pkgs.util-linux];
    text = ''
      export NOTEDISCOVERY_PYTHON="${python}/bin/python"
      export NOTEDISCOVERY_SRC="${package}/${base.sitePackages}"
      exec ${./notediscovery.sh} "$@"
    '';
  };
  app = {
    type = "app";
    program = "${launcher}/bin/notediscovery";
    meta.description = "Serve the public vault with NoteDiscovery";
  };
  placementCheck =
    pkgs.runCommand "notediscovery-template-placement-check" {
      nativeBuildInputs = [pkgs.nodejs];
    } ''
      node --input-type=module - ${package}/${base.sitePackages}/frontend/app.js ${package}/${base.sitePackages}/VERSION <<'NODE'
      import assert from "node:assert/strict";
      import { readFileSync } from "node:fs";

      const source = readFileSync(process.argv[2], "utf8");
      const version = readFileSync(process.argv[3], "utf8").trim();
      assert.equal(version, "${versions.notediscovery}+${slug}1", "local patch must invalidate browser and service-worker caches");

      const methodStart = source.indexOf("async createNoteFromTemplate() {");
      const methodEnd = source.indexOf("// Clear all tag filters", methodStart);
      assert.ok(methodStart >= 0 && methodEnd > methodStart, "template creation method must exist");
      const methodSource = source.slice(methodStart, source.lastIndexOf("},", methodEnd)) + "}";
      const createNoteFromTemplate = new Function(
        "return ({" + methodSource + "}).createNoteFromTemplate;",
      )();

      async function submittedPathFor(targetFolder) {
        let submittedPath;
        let loadedPath;
        const app = {
          selectedTemplate: "procedure",
          newTemplateNoteName: "Placement Test",
          inferredNewItemTargetFolder: () => targetFolder,
          notePathTaken: () => false,
          _optimisticAddNote: () => {},
          _rebuildTreeAfterMutation: () => {},
          expandedFolders: new Set(),
          toast: () => {},
          t: key => key,
          async loadNote(path) { loadedPath = path; },
          focusEditorForNewNote: () => {},
          loadTagsDebounced: () => {},
        };
        global.fetch = async (url, request) => {
          assert.equal(url, "/api/templates/create-note");
          assert.equal(request.method, "POST");
          submittedPath = JSON.parse(request.body).notePath;
          return { ok: true, async json() { return { path: submittedPath }; } };
        };
        global.localStorage = { setItem() {} };
        global.FilenameValidator = { validateFilename: () => ({ valid: true, sanitized: "Placement Test" }) };
        await createNoteFromTemplate.call(app);
        assert.equal(loadedPath, submittedPath, "the created note should open at its submitted path");
        return submittedPath;
      }

      assert.equal(await submittedPathFor(""), "memory/Placement Test.md");
      assert.equal(await submittedPathFor("memory/procedures"), "memory/procedures/Placement Test.md");
      assert.equal(await submittedPathFor("custom-folder"), "custom-folder/Placement Test.md");
      assert.equal(
        source.split("const targetFolder = this.inferredNewItemTargetFolder();").length - 1,
        1,
        "the unrelated drawing flow must retain its original folder logic",
      );
      NODE
      touch "$out"
    '';
in {
  inherit dependencies package python source;
  apps.notediscovery = app;
  checks.notediscovery-template-placement = placementCheck;
  version = versions.notediscovery;
}
