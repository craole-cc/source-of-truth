mod content;
mod metadata;
mod utilities;

mod __internal {
  pub mod prelude {
    pub use {
      super::super::utilities::{
        Constant,
        integer,
        number,
        string,
        text,
      },
      std::{
        env::var_os,
        fmt::Write as _,
        fs::{
          read_dir,
          read_to_string,
          write,
        },
        path::{
          Path,
          PathBuf,
        },
      },
      toml::{
        self,
        Value as Toml,
      },
    };
  }
}

use __internal::prelude::*;

fn main() {
  println!("cargo:rerun-if-changed=../Cargo.toml");
  let manifest = read_to_string("../Cargo.toml").expect("read workspace manifest");
  let manifest: Toml = toml::from_str(&manifest).expect("parse workspace manifest");

  let constants = metadata::generated_constants(&manifest);

  let out_dir = PathBuf::from(var_os("OUT_DIR").expect("OUT_DIR"));
  write(out_dir.join("metadata.rs"), metadata::render(&constants)).expect("write metadata");

  let mut rendered = String::new();
  content::emit(&mut rendered);
  write(out_dir.join("content.rs"), rendered).expect("write content");
}
