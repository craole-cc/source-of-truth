{
  basicMemory,
  lib,
  pkgs,
  inputs,
}: let
  inherit (lib.generators) toJSON;
  inherit (lib.strings) concatStringsSep;
  inherit (lib.attrsets) mapAttrsToList;

  cacheRepository = "models--qdrant--bge-small-en-v1.5-onnx-q";
  modelRevision = "aa8f8b060edb00e03bfdd08813a2949946c8ba55";
  modelFiles = with inputs; {
    "config.json" = fastembed-config;
    "model_optimized.onnx" = fastembed-model;
    "special_tokens_map.json" = fastembed-special-tokens;
    "tokenizer.json" = fastembed-tokenizer;
    "tokenizer_config.json" = fastembed-tokenizer-config;
  };

  treeCache = pkgs.writeText "fastembed-model-tree-cache.json" (
    toJSON {} {
      format_version = 1;
      files = {
        ".gitattributes" = {
          size = 1519;
          blob_id = "a6344aac8c09253b3b630fb776ae94478aa0275b";
        };
        "README.md" = {
          size = 900;
          blob_id = "7cb06d09a9326eb4f63654b255d4889895b90db9";
        };
        "config.json" = {
          size = 706;
          blob_id = "0d7726d0cdccb62ee17c03bd1595cff07199b8f8";
        };
        "model_optimized.onnx" = {
          size = 66465124;
          blob_id = "94f6925f5e2ad78878198fa757195c25f74d6bc2";
          lfs_sha256 = "51f1bd0addd6e859e42c2c8021a5e5461385bb676a649f4b269aa445449f2431";
          lfs_size = 66465124;
        };
        "ort_config.json" = {
          size = 1272;
          blob_id = "ca62fa095648efcf2709136afcd942d98744eb3f";
        };
        "special_tokens_map.json" = {
          size = 695;
          blob_id = "9bbecc17cabbcbd3112c14d6982b51403b264bfa";
        };
        "tokenizer.json" = {
          size = 711396;
          blob_id = "688882a79f44442ddc1f60d70334a7ff5df0fb47";
        };
        "tokenizer_config.json" = {
          size = 1242;
          blob_id = "75305659f7795d4549f0e23688b52fa20a32f925";
        };
        "vocab.txt" = {
          size = 231508;
          blob_id = "fb140275c155a9c7c5a3b3e0e77a9e839594a938";
        };
      };
    }
  );
  package = pkgs.runCommand "fastembed-bge-small-en-v1.5-cache" {} ''
    repository="$out/${cacheRepository}"
    snapshot="$repository/snapshots/${modelRevision}"
    mkdir -p "$snapshot" "$repository/refs" "$repository/trees"
    ${concatStringsSep "\n" (
      mapAttrsToList
      (filename: source: ''
        ln -s ${source} "$snapshot/${filename}"
      '')
      modelFiles
    )}
    printf '%s' '${modelRevision}' > "$repository/refs/main"
    cp ${treeCache} "$repository/trees/${modelRevision}.json"
  '';
  offlineProbe = pkgs.writeShellScript "fastembed-offline-model-probe" ''
    exec ${pkgs.python3}/bin/python3 ${../tests/fastembed-offline-model-probe.py} \
      --model-cache ${package} \
      --runtime-python ${basicMemory}/bin/python \
      --bubblewrap ${pkgs.bubblewrap}/bin/bwrap
  '';
in {
  inherit package;
  seed = pkgs.runCommand "sot-fastembed-model-seed" {env.model_cache = package;} ''
    mkdir -p "$out"
    cp -RL "$model_cache/." "$out/"
  '';
  apps = lib.optionalAttrs pkgs.stdenv.hostPlatform.isLinux {
    fastembed-offline-model-prototype = {
      type = "app";
      program = "${offlineProbe}";
    };
  };
  checks = lib.optionalAttrs pkgs.stdenv.hostPlatform.isLinux {
    fastembed-offline-model-prototype = pkgs.runCommand "fastembed-offline-model-prototype-check" {} ''
      ${offlineProbe}
      touch "$out"
    '';
  };
}
