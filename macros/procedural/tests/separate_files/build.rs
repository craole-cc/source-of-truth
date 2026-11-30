use std::{
  env,
  fs,
  path::PathBuf,
};

fn main() {
  let source = "src/content/app.rs";
  println!("cargo:rerun-if-changed={source}");
  let contents = fs::read_to_string(source).expect("read app source");
  let file = syn::parse_file(&contents).expect("parse app source");
  let mut names = Vec::new();
  for item in file.items {
    if let syn::Item::Const(item) = item {
      if matches!(item.vis, syn::Visibility::Public(_)) {
        names.push(item.ident.to_string());
      }
    }
  }
  let out = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR"));
  let mut app = String::from("pub mod __internal { pub mod prelude {\n");
  for name in &names {
    app.push_str(&format!("pub use super::super::{name};\n"));
  }
  app.push_str("} }\npub mod prelude {\n");
  for name in &names {
    app.push_str(&format!(
      "pub use super::__internal::prelude::{name} as APP_{name}_COPY;\n"
    ));
  }
  app.push_str("}\npub use self::__internal::prelude::*;\n");
  fs::write(out.join("app.rs"), app).expect("write app exports");
  let mut content = String::from(
    "pub mod __internal { pub mod prelude { pub use super::super::app::prelude::*; } }\npub use self::__internal::prelude::*;\npub mod prelude {\n",
  );
  for name in &names {
    content.push_str(&format!(
      "pub use super::__internal::prelude::APP_{name}_COPY as CONTENT_APP_{name}_COPY;\n"
    ));
  }
  content.push_str("}\n");
  fs::write(out.join("content.rs"), content).expect("write content exports");
  let mut root =
    String::from("pub mod __internal { pub mod prelude { pub use crate::content::prelude::*; } }\npub mod prelude {\n");
  for name in &names {
    root.push_str(&format!(
      "pub use crate::__internal::prelude::CONTENT_APP_{name}_COPY as WEB_CONTENT_APP_{name}_COPY;\n"
    ));
  }
  root.push_str("}\npub use prelude::*;\n");
  fs::write(out.join("root.rs"), root).expect("write root exports");
}
