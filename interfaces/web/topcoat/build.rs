use {
  configuration::TAILWIND_STYLESHEET,
  std::{
    env,
    path::PathBuf,
  },
};

fn main() {
  println!("cargo:rerun-if-changed={TAILWIND_STYLESHEET}");
  println!("cargo:rerun-if-changed=src");
  println!("cargo:rerun-if-changed=build.rs");
  println!("cargo:rerun-if-env-changed=TAILWIND_CLI");
  println!("cargo:rerun-if-env-changed=PATH");

  let cli = configuration::external_os("TAILWIND_CLI")
    .map(PathBuf::from)
    .or_else(|| {
      configuration::external_os("PATH").and_then(|path| {
        env::split_paths(&path)
          .map(|directory| {
            directory.join(if cfg!(windows) {
              "tailwindcss.exe"
            } else {
              "tailwindcss"
            })
          })
          .find(|candidate| candidate.is_file())
      })
    });
  let config = topcoat::tailwind::BuildConfig::new().input(TAILWIND_STYLESHEET);
  let config = match cli {
    Some(path) => config.executable(path),
    None => config,
  };
  config.render().expect("Tailwind CSS generation failed");
}
