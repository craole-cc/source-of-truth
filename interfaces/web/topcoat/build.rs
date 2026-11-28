fn main() {
  println!("cargo:rerun-if-changed=../shared/styles/tailwind.css");
  println!("cargo:rerun-if-changed=src");
  println!("cargo:rerun-if-changed=build.rs");
  topcoat::tailwind::BuildConfig::new()
    .executable("tailwindcss")
    .input("../shared/styles/tailwind.css")
    .render()
    .expect("Tailwind CSS generation failed; enter the Nix development shell");
}
