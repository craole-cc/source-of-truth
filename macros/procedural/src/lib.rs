#![feature(proc_macro_tracked_path)]
#![doc = include_str!("module_definition/README.md")]

mod error;
mod hierarchy;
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
        mem::take,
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
  expand_attribute(attribute, item, |module, options| expand_prelude(&options, module))
}

/// Generate hierarchical preludes for an inline module tree.
#[proc_macro_attribute]
pub fn exports(attribute: TokenStream, item: TokenStream) -> TokenStream {
  expand_attribute(attribute, item, hierarchy::expand)
}

/// Generate module preludes from one crate-level hierarchy declaration.
#[proc_macro]
pub fn export_tree(input: TokenStream) -> TokenStream {
  error::emit(
    syn::parse::<tree::Config>(input)
      .map_err(Error::from)
      .and_then(tree::expand),
  )
}

fn expand_attribute(
  attribute: TokenStream,
  item: TokenStream,
  expand: impl FnOnce(ItemMod, Options) -> Result<TokenStream2>,
) -> TokenStream {
  let result = (|| {
    let options = syn::parse(attribute)?;
    let module = syn::parse(item)?;
    expand(module, options)
  })();
  error::emit(result)
}
