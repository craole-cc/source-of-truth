fn main() {
  println!("cargo:rustc-env=APP_STYLES_DIR={}", configuration::STYLES_DIR);
}
