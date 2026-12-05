{
  lix,
  pkgs,
}: let
  modelRepository = "qdrant/bge-small-en-v1.5-onnx-q";
  modelRevision = "aa8f8b060edb00e03bfdd08813a2949946c8ba55";
  cacheRepository = "models--qdrant--bge-small-en-v1.5-onnx-q";

  fetchModelFile = filename: hash:
    pkgs.fetchurl {
      name = filename;
      url = "https://huggingface.co/${modelRepository}/resolve/${modelRevision}/${filename}?download=true";
      inherit hash;
    };

  modelFiles = {
    "config.json" = fetchModelFile "config.json" "sha256-E1grzy7/yFt789P1Uy5oa8HJzoa7AJ0Q8Owzy+kimd0=";
    "model_optimized.onnx" = fetchModelFile "model_optimized.onnx" "sha256-UfG9Ct3W6FnkLCyAIaXlRhOFu2dqZJ9LJpqkRUSfJDE=";
    "special_tokens_map.json" = fetchModelFile "special_tokens_map.json" "sha256-XVtmLkIeqfrAdRdLsGiO4NlDFpmQC5BmKs1EsqNQUDo=";
    "tokenizer.json" = fetchModelFile "tokenizer.json" "sha256-0kGmDV6PBMwbKz6e96SSGye/Um2fYFCrkPkmeh+eXGY=";
    "tokenizer_config.json" = fetchModelFile "tokenizer_config.json" "sha256-CynHv8iJ5Ts22d0+aG3UMA9lJREOqpjHal2vzrICn1M=";
  };

  treeCache = pkgs.writeText "fastembed-model-tree-cache.json" (
    lix.generators.toJSON {} {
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
in
  pkgs.runCommand "fastembed-bge-small-en-v1.5-cache" {} ''
    repository="$out/${cacheRepository}"
    snapshot="$repository/snapshots/${modelRevision}"
    mkdir -p "$snapshot" "$repository/refs" "$repository/trees"
    ${lix.strings.concatStringsSep "\n" (
      lix.attrsets.mapAttrsToList
      (filename: source: ''
        ln -s ${source} "$snapshot/${filename}"
      '')
      modelFiles
    )}
    printf '%s' '${modelRevision}' > "$repository/refs/main"
    cp ${treeCache} "$repository/trees/${modelRevision}.json"
  ''
