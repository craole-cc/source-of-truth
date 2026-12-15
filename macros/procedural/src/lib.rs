#![feature(proc_macro_tracked_path)]
#![doc = include_str!("module_definition/README.md")]

mod error;
mod module_definition;
mod tree;

mod __internal {
  pub mod prelude {
    pub use {
      crate::{
        error::{
          Error,
          ParseResult,
          Result,
          braced,
          module_file_error,
          module_file_not_found,
          parenthesized,
          parse_macro_body,
          parse_result,
          push_error,
        },
        module_definition::prelude::*,
      },
      heck::{
        ToShoutySnakeCase,
        ToSnakeCase,
        ToUpperCamelCase,
      },
      proc_macro::{
        Span,
        TokenStream,
      },
      proc_macro2::{
        Span as Span2,
        TokenStream as TokenStream2,
      },
      quote::{
        ToTokens,
        quote,
      },
      std::{
        env::var_os,
        fmt::Display,
        fs::{
          canonicalize,
          read_to_string,
        },
        path::{
          Path,
          PathBuf,
        },
        result::Result as StdResult,
      },
      syn::{
        Attribute,
        Error as SynError,
        Ident,
        Item,
        ItemMod,
        ItemUse,
        Meta,
        Token,
        Visibility,
        ext::IdentExt,
        parse::{
          Parse,
          ParseStream,
        },
        parse_quote,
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
  let result = (|| {
    let options = syn::parse(attribute)?;
    let module = syn::parse(item)?;
    expand_prelude(&options, module)
  })();
  error::emit(result)
}

/// Generate module preludes from one crate-level hierarchy declaration.
///
/// A module override may specify `internal_prefix` independently of `prefix`.
/// It names that module's internal exports and the names its parent imports;
/// the public prefix continues to name exports passed up the public hierarchy.
/// Explicitly overridden private modules may participate without becoming public.
#[proc_macro]
pub fn export_tree(input: TokenStream) -> TokenStream {
  error::emit(
    syn::parse::<tree::Config>(input)
      .map_err(Error::from)
      .and_then(tree::expand),
  )
}
