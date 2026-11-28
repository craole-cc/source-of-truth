use std::{
  env,
  fs,
  path::PathBuf,
};

fn main() {
  println!("cargo:rerun-if-changed=../Cargo.toml");
  let manifest = fs::read_to_string("../Cargo.toml").expect("read workspace manifest");
  let manifest: toml::Value = toml::from_str(&manifest).expect("parse workspace manifest");
  let metadata = &manifest["workspace"]["metadata"];
  let name = metadata["application"]["name"].as_str().expect("application name");
  let prefix = metadata["application"]["env_prefix"]
    .as_str()
    .expect("environment prefix");
  let root = metadata["vault"]["root"].as_str().expect("vault root");
  let port = metadata["server"]["port"].as_integer().expect("server port");
  let output = format!(
    "pub const APP_NAME: &str = {name:?};\npub const ENV_PREFIX: &str = {prefix:?};\npub const DEFAULT_VAULT_ROOT: &str = {root:?};\npub const DEFAULT_SERVER_PORT: u16 = {port};\n"
  );
  fs::write(
    PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR")).join("metadata.rs"),
    output,
  )
  .expect("write metadata");
}
