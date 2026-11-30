fn main() {
  println!("cargo:rustc-env=SOT_STYLES_DIR={}", sot_configuration::STYLES_DIR);
}
