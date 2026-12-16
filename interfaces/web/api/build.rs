fn main() {
  println!("cargo:rustc-env=SOT_STYLES_DIR={}", configuration::resolved::STYLES_DIR);
}
