#![feature(proc_macro_tracked_path)]
#![doc = include_str!("module_definition/README.md")]

mod hierarchy;
mod module_definition;
mod tree;

mod __internal {
  pub mod prelude {
    pub use {
      crate::module_definition::prelude::*,
      heck::{
        ToShoutySnakeCase,
        ToSnakeCase,
        ToUpperCamelCase,
      },
      proc_macro::TokenStream,
      quote::quote,
      std::{
        env,
        fs,
        mem::take,
        path::{
          Path,
          PathBuf,
        },
      },
      syn::{
        Attribute,
        Ident,
        Item,
        ItemMod,
        Token,
        Visibility,
        ext::IdentExt,
        parse::{
          Parse,
          ParseStream,
        },
        parse_macro_input,
        punctuated::Punctuated,
      },
    };
  }
}

use __internal::prelude::*;

/// Add an internal prelude and a descriptive prelude to an inline module.
///
/// Public constants, named structs and enums, functions, type aliases, and
/// private imports are supported directly. Public imports and other forms
/// whose item kind is unclear must be listed in `exports(Source as Alias)`.
/// Explicit export aliases are used verbatim and are not affected by affixes.
#[proc_macro_attribute]
pub fn prelude(attribute: TokenStream, item: TokenStream) -> TokenStream {
  let options = parse_macro_input!(attribute as Options);
  let module = parse_macro_input!(item as ItemMod);
  match expand_prelude(&options, module) {
    Ok(tokens) => tokens.into(),
    Err(error) => error.into_compile_error().into(),
  }
}

/// Generate hierarchical preludes for an inline module tree.
#[proc_macro_attribute]
pub fn exports(attribute: TokenStream, item: TokenStream) -> TokenStream {
  let options = parse_macro_input!(attribute as Options);
  let module = parse_macro_input!(item as ItemMod);
  match hierarchy::expand(module, options) {
    Ok(tokens) => tokens.into(),
    Err(error) => error.into_compile_error().into(),
  }
}

/// Generate module preludes from one crate-level hierarchy declaration.
#[proc_macro]
pub fn export_tree(input: TokenStream) -> TokenStream {
  let config = parse_macro_input!(input as tree::Config);
  match tree::expand(config) {
    Ok(output) => output.into(),
    Err(error) => error.into_compile_error().into(),
  }
}
