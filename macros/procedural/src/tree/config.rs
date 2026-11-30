use crate::__internal::prelude::*;

pub(crate) struct Config {
  pub(super) root: String,
  pub(super) prefix: String,
  pub(super) modules: Vec<Module>,
}

pub(super) struct Module {
  pub name: Ident,
  pub prefix: Option<String>,
  pub suffix: Option<String>,
  pub children: Vec<Module>,
}

impl Parse for Config {
  fn parse(input: ParseStream<'_>) -> syn::Result<Self> {
    let root_key: Ident = input.parse()?;
    if root_key != "root" {
      return Err(syn::Error::new_spanned(root_key, "expected root"));
    }
    input.parse::<Token![=]>()?;
    let root: syn::LitStr = input.parse()?;
    input.parse::<Token![,]>()?;
    let prefix_key: Ident = input.parse()?;
    if prefix_key != "prefix" {
      return Err(syn::Error::new_spanned(prefix_key, "expected prefix"));
    }
    input.parse::<Token![=]>()?;
    let prefix: syn::LitStr = input.parse()?;
    input.parse::<Token![,]>()?;
    let modules_key: Ident = input.parse()?;
    if modules_key != "modules" {
      return Err(syn::Error::new_spanned(modules_key, "expected modules"));
    }
    let body;
    syn::braced!(body in input);
    let modules = Punctuated::<Module, Token![,]>::parse_terminated(&body)?
      .into_iter()
      .collect();
    if !input.is_empty() {
      return Err(input.error("unexpected hierarchy options"));
    }
    Ok(Self {
      root: root.value(),
      prefix: prefix.value(),
      modules,
    })
  }
}

impl Parse for Module {
  fn parse(input: ParseStream<'_>) -> syn::Result<Self> {
    let name = input.parse()?;
    let mut options = Options::default();
    if input.peek(syn::token::Paren) {
      let body;
      syn::parenthesized!(body in input);
      options = body.parse()?;
      if options.root.is_some() || !options.exports.is_empty() {
        return Err(body.error("only prefix and suffix are supported here"));
      }
    }
    let children = if input.peek(syn::token::Brace) {
      let body;
      syn::braced!(body in input);
      Punctuated::<Module, Token![,]>::parse_terminated(&body)?
        .into_iter()
        .collect()
    } else {
      Vec::new()
    };
    Ok(Self {
      name,
      prefix: options.prefix,
      suffix: options.suffix,
      children,
    })
  }
}
