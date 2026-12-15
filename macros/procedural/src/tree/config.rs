use crate::__internal::prelude::*;

pub struct Config {
  pub(super) root: String,
  pub(super) prefix: syn::LitStr,
  pub(super) merge: bool,
  pub(super) module_aliases: bool,
  pub(super) overrides: Vec<Module>,
}

pub(super) struct Module {
  pub name: Ident,
  pub alias: Option<Ident>,
  pub prefix: Option<String>,
  pub internal_prefix: Option<String>,
  pub suffix: Option<String>,
  pub path_prefix: Option<syn::LitStr>,
  pub inherit: Option<syn::Path>,
  pub children: Vec<Self>,
}

impl Module {
  pub(super) const fn native(name: Ident) -> Self {
    Self {
      name,
      alias: None,
      prefix: None,
      internal_prefix: None,
      suffix: None,
      path_prefix: None,
      inherit: None,
      children: Vec::new(),
    }
  }
}

impl Parse for Config {
  fn parse(input: ParseStream<'_>) -> ParseResult<Self> {
    parse_result(Self::parse_options(input))
  }
}

impl Config {
  fn parse_options(input: ParseStream<'_>) -> Result<Self> {
    let root_key: Ident = input.parse()?;
    if root_key != "root" {
      return Err(Error::new_spanned(root_key, "expected root"));
    }
    input.parse::<Token![=]>()?;
    let root: syn::LitStr = input.parse()?;
    input.parse::<Token![,]>()?;
    let prefix_key: Ident = input.parse()?;
    if prefix_key != "prefix" {
      return Err(Error::new_spanned(prefix_key, "expected prefix"));
    }
    input.parse::<Token![=]>()?;
    let prefix: syn::LitStr = input.parse()?;
    input.parse::<Token![,]>()?;
    let mut overrides_key: Ident = input.parse()?;
    let mut merge = false;
    if overrides_key == "merge" {
      input.parse::<Token![=]>()?;
      let value: syn::LitBool = input.parse()?;
      merge = value.value;
      input.parse::<Token![,]>()?;
      overrides_key = input.parse()?;
    }
    let mut module_aliases = false;
    if overrides_key == "module_aliases" {
      input.parse::<Token![=]>()?;
      let value: syn::LitBool = input.parse()?;
      module_aliases = value.value;
      input.parse::<Token![,]>()?;
      overrides_key = input.parse()?;
    }
    if overrides_key != "overrides" {
      return Err(Error::new_spanned(overrides_key, "expected overrides"));
    }
    let body = braced(input)?;
    let overrides = Punctuated::<Module, Token![,]>::parse_terminated(&body)?
      .into_iter()
      .collect();
    if !input.is_empty() {
      return Err(Error::new(input.span(), "unexpected hierarchy options"));
    }
    Ok(Self {
      root: root.value(),
      prefix,
      merge,
      module_aliases,
      overrides,
    })
  }
}

impl Parse for Module {
  fn parse(input: ParseStream<'_>) -> ParseResult<Self> {
    parse_result(Self::parse_options(input))
  }
}

impl Module {
  fn parse_options(input: ParseStream<'_>) -> Result<Self> {
    let name = input.parse()?;
    let alias = if input.peek(Token![as]) {
      input.parse::<Token![as]>()?;
      Some(input.parse()?)
    } else {
      None
    };
    let mut prefix = None;
    let mut internal_prefix = None;
    let mut suffix = None;
    let mut module_prefix = None;
    let mut inherit = None;
    if input.peek(syn::token::Paren) {
      let body = parenthesized(input)?;
      while !body.is_empty() {
        let key: Ident = body.parse()?;
        body.parse::<Token![=]>()?;
        if key == "inherit" {
          let path = body.call(syn::Path::parse_mod_style)?;
          if path.leading_colon.is_none() && path.segments.first().is_none_or(|segment| segment.ident != "crate") {
            return Err(Error::new_spanned(
              path,
              "inherit requires a path starting with crate:: or ::",
            ));
          }
          if inherit.replace(path).is_some() {
            return Err(Error::new_spanned(key, "duplicate module option"));
          }
        } else {
          let option = match key.to_string().as_str() {
            "prefix" => &mut prefix,
            "internal_prefix" => &mut internal_prefix,
            "suffix" => &mut suffix,
            "module_prefix" => &mut module_prefix,
            _ => {
              return Err(Error::new_spanned(
                key,
                "expected prefix, internal_prefix, suffix, module_prefix, or inherit",
              ));
            }
          };
          if option.replace(body.parse::<syn::LitStr>()?).is_some() {
            return Err(Error::new_spanned(key, "duplicate module option"));
          }
        }
        if !body.is_empty() {
          body.parse::<Token![,]>()?;
        }
      }
    }
    let children = if input.peek(syn::token::Brace) {
      let body = braced(input)?;
      Punctuated::<Self, Token![,]>::parse_terminated(&body)?
        .into_iter()
        .collect()
    } else {
      Vec::new()
    };
    Ok(Self {
      name,
      alias,
      prefix: prefix.map(|value| value.value()),
      internal_prefix: internal_prefix.map(|value| value.value()),
      suffix: suffix.map(|value| value.value()),
      path_prefix: module_prefix,
      inherit,
      children,
    })
  }
}
