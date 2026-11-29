{
  description = "Source of Truth development environment";

  inputs = {
    nixpkgs = {
      url = "github:nixos/nixpkgs/nixos-unstable";
    };
    topcoat-nixpkgs = {
      url = "github:NixOS/nixpkgs/2786a2a72088ecf32aea5b3ec52099e6a7cff78f";
    };
    rust = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
    treefmt = {
      url = "github:numtide/treefmt-nix";
      inputs.nixpkgs.follows = "nixpkgs";
    };
    utils = {
      url = "github:numtide/flake-utils";
    };
  };

  outputs = inputs:
    inputs.utils.lib.eachDefaultSystem (system: let
      pkgs = import inputs.nixpkgs {
        inherit system;
        overlays = [(import inputs.rust)];
      };

      inherit (pkgs) lib mkShell;
      inherit (lib.attrsets) attrValues mapAttrs;
      inherit (lib.strings) concatStringsSep readFile;

      rust' = rec {
        manifest = fromTOML (readFile ./Cargo.toml);

        inherit (manifest.workspace.metadata) application toolchain;
        inherit (manifest) workspace;
        inherit (toolchain) channel components targets;

        package = pkgs.rust-bin.fromRustupToolchain {
          inherit channel components targets;
        };
      };

      toolPackages = import inputs.topcoat-nixpkgs {inherit system;};

      packages = {
        rust = rust'.package;
        inherit
          (pkgs)
          alejandra
          biome
          pkg-config
          rumdl
          shellcheck
          shfmt
          statix
          tombi
          treefmt
          typos
          uv
          ;
      };

      treefmt' = let
        eval = inputs.treefmt.lib.evalModule pkgs {
          projectRootFile = "flake.nix";
          settings = let
            config = fromTOML (readFile ./.treefmt.toml);
            formatters = with packages; {
              inherit alejandra biome shfmt shellcheck typos;
              rust = pkgs.writeShellScriptBin "topcoat" ''
                export PATH="${rust'.package}/bin:$PATH"
                exec ${toolPackages.topcoat-cli}/bin/topcoat "$@"
              '';
              markdown = rumdl;
              toml = tombi;
            };
          in
            config
            // {
              formatter = mapAttrs (name: tool:
                tool
                // {
                  command = "${formatters.${name}}/bin/${
                    if name == "rust"
                    then "topcoat"
                    else if name == "toml"
                    then "tombi"
                    else if name == "markdown"
                    then "rumdl"
                    else name
                  }";
                })
              config.formatter;
            };
        };
      in
        eval
        // (with eval.config.build; {
          formatter = wrapper;
          checks.formatting = check ./.;
        });

      notediscovery = rec {
        version = "0.36.0";
        port = 8000;
        basePython = pkgs.python312.override {
          packageOverrides = finalPackages: previousPackages: {
            fastapi = previousPackages.fastapi.overridePythonAttrs (oldAttributes: {
              # FastAPI's check closure pulls unrelated SciPy tests, one of which fails in nixpkgs.
              doCheck = false;
            });
          };
        };
        pythonPackages = basePython.pkgs;
        source = pkgs.fetchFromGitHub {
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
        runner = pkgs.writeShellApplication {
          name = "notediscovery";
          runtimeInputs = [pkgs.coreutils];
          text = ''
            fail() {
              printf 'notediscovery: %s\n' "$*" >&2
              exit 1
            }

            : "''${PRJ_ROOT:?PRJ_ROOT must point to the SOT repository root}"
            repo_root="$(realpath -e -- "$PRJ_ROOT")" || fail "cannot resolve PRJ_ROOT"
            expected_notes_dir="$repo_root/library/public"
            notes_dir="$(realpath -e -- "$expected_notes_dir")" || fail "public notes directory does not exist"
            [[ "$notes_dir" == "$expected_notes_dir" ]] || fail "notes directory must resolve exactly to $expected_notes_dir"

            umask 077
            state_dir="''${SOT_STATE_DIR:-$HOME/.local/state/sot/notediscovery}"
            mkdir -p -- "$state_dir"
            state_dir="$(realpath -e -- "$state_dir")" || fail "cannot resolve SOT_STATE_DIR"
            case "$state_dir/" in
              "$repo_root/"*) fail "SOT_STATE_DIR must be outside the repository" ;;
            esac
            chmod 700 "$state_dir"

            plugins_dir="$state_dir/plugins"
            mkdir -p -- "$plugins_dir"
            plugins_dir="$(realpath -e -- "$plugins_dir")" || fail "cannot resolve plugins directory"
            case "$plugins_dir/" in
              "$repo_root/"*) fail "plugins directory must be outside the repository" ;;
            esac
            chmod 700 "$plugins_dir"

            environment_file="$state_dir/notediscovery.env"
            [[ ! -L "$environment_file" ]] || fail "refusing symlinked environment file: $environment_file"
            if [[ -f "$environment_file" ]]; then
              chmod 600 "$environment_file"
              set -a
              # shellcheck disable=SC1090
              source "$environment_file"
              set +a
            fi

            bind_host="''${HOST:-127.0.0.1}"
            [[ "$bind_host" =~ ^[A-Za-z0-9._:-]+$ ]] || fail "HOST contains unsupported characters"
            port="''${PORT:-${toString port}}"
            [[ "$port" =~ ^[0-9]+$ ]] || fail "PORT must be an integer from 1 through 65535"
            port_number=$((10#$port))
            (( port_number >= 1 && port_number <= 65535 )) || fail "PORT must be an integer from 1 through 65535"

            case "''${bind_host,,}" in
              127.0.0.1|localhost|::1) local_bind=true ;;
              *) local_bind=false ;;
            esac
            auth_request="''${AUTHENTICATION_ENABLED:-false}"
            case "''${auth_request,,}" in
              1|true|yes) auth_enabled=true ;;
              *) auth_enabled=false ;;
            esac
            if [[ "$local_bind" == false ]]; then
              auth_enabled=true
            fi
            if [[ "$auth_enabled" == true && -z "''${AUTHENTICATION_PASSWORD:-}" ]]; then
              fail "set AUTHENTICATION_PASSWORD in $environment_file or the environment before enabling authentication"
            fi

            if [[ -z "''${AUTHENTICATION_SECRET_KEY:-}" ]]; then
              AUTHENTICATION_SECRET_KEY="$("${notediscovery.python}/bin/python" -c 'import secrets; print(secrets.token_hex(32))')"
              printf '\nAUTHENTICATION_SECRET_KEY=%s\n' "$AUTHENTICATION_SECRET_KEY" >> "$environment_file"
              chmod 600 "$environment_file"
            fi

            config_file="$state_dir/config.yaml"
            [[ ! -L "$config_file" ]] || fail "refusing symlinked config file: $config_file"
            "${notediscovery.python}/bin/python" - "$config_file" "$notes_dir" "$plugins_dir" "$bind_host" "$port_number" "$auth_enabled" <<'PY'
            import os
            import sys

            import yaml

            config_path, notes_path, plugins_path, host, port, auth_enabled = sys.argv[1:]
            config = {
                "app": {"name": "NoteDiscovery"},
                "server": {
                    "host": host,
                    "port": int(port),
                    "reload": False,
                    "allowed_origins": ["*"],
                    "debug": False,
                    "share_public_origin": "",
                },
                "storage": {"notes_dir": notes_path, "plugins_dir": plugins_path},
                "search": {"enabled": True},
                "ui": {"default_theme": "light", "autosave_delay_ms": 1000},
                "authentication": {
                    "enabled": auth_enabled == "true",
                    "password": "",
                    "secret_key": "",
                    "session_max_age": 604800,
                    "api_key": "",
                },
                "mcp": {"enabled": False},
            }
            with open(config_path, "w", encoding="utf-8") as config_file:
                yaml.safe_dump(config, config_file, sort_keys=False)
            os.chmod(config_path, 0o600)
            PY

            export PRJ_ROOT="$repo_root"
            export SOT_STATE_DIR="$state_dir"
            export NOTEDISCOVERY_CONFIG="$config_file"
            export NOTES_DIR="$notes_dir"
            export PLUGINS_DIR="$plugins_dir"
            export AUTHENTICATION_ENABLED="$auth_enabled"
            export PYTHONPATH="${notediscovery.package}/${notediscovery.basePython.sitePackages}''${PYTHONPATH:+:$PYTHONPATH}"

            exec "${notediscovery.python}/bin/python" -m uvicorn backend.main:app \
              --host "$bind_host" \
              --port "$port_number" \
              --timeout-graceful-shutdown 2
          '';
        };
      };

      devShells =
        {
          rust = let
            mkPath = stem: concatStringsSep "/" ([rust'.package] ++ stem);
          in
            mkShell {
              packages =
                attrValues packages
                ++ map (name:
                  if name == "topcoat-cli"
                  then toolPackages.${name}
                  else pkgs.${name})
                rust'.workspace.metadata.build.tools;
              env = {
                TAILWIND_CLI = "${pkgs.tailwindcss_4}/bin/tailwindcss";
                PRJ_TITLE = rust'.application.name;
                PRJ_VERSION = rust'.workspace.package.version;
                PRJ_VERSION_RUST = rust'.channel;
                RUSTC = mkPath ["bin" "rustc"];
                RUSTDOC = mkPath ["bin" "rustdoc"];
                RUSTUP_TOOLCHAIN = mkPath [];
                RUST_SRC_PATH = mkPath ["lib" "rustlib" "src" "rust" "library"];
              };
            };
        }
        // {default = devShells.rust;};
    in {
      inherit (treefmt') formatter checks;
      inherit devShells;
      packages = {
        notediscovery = notediscovery.package;
      };
      apps = {
        notediscovery = {
          type = "app";
          program = "${notediscovery.runner}/bin/notediscovery";
          meta.description = "Serve the SOT public vault with NoteDiscovery";
        };
      };
    });
}
