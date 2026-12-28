fn main() {
  println!("cargo:rustc-env=APP_STYLES_DIR={}", configuration::STYLES_DIR);
  // Brand values for compile-time string composition in content: concat!()
  // accepts only literals, and env!() expands to one, so homepage copy
  // derives its brand mentions from workspace.metadata.application instead
  // of hardcoding them (enforced by check-brand).
  println!("cargo:rustc-env=CFG_BRAND_NAME={}", configuration::APP_NAME);
  println!("cargo:rustc-env=CFG_BRAND_SHORT={}", configuration::APP_SHORT);
  println!("cargo:rustc-env=CFG_BRAND_SLUG={}", configuration::APP_SLUG);
  println!("cargo:rustc-env=CFG_REPOSITORY_URL={}", configuration::REPOSITORY_URL);
}
