use super::__internal::prelude::*;

pub struct ExportSpec {
  pub source: Ident,
  pub alias: Ident,
  pub conditions: Vec<Attribute>,
}

impl Parse for ExportSpec {
  fn parse(input: ParseStream<'_>) -> ParseResult<Self> {
    parse_result(Self::parse_options(input))
  }
}

impl ExportSpec {
  fn parse_options(input: ParseStream<'_>) -> Result<Self> {
    let conditions = Attribute::parse_outer(input)?;
    let source: Ident = input.parse()?;
    let alias = if input.peek(Token![as]) {
      input.parse::<Token![as]>()?;
      input.parse()?
    } else {
      source.clone()
    };
    Ok(Self {
      source,
      alias,
      conditions,
    })
  }
}

#[derive(Default)]
pub struct Options {
  pub root: Option<String>,
  pub prefix: Option<String>,
  pub suffix: Option<String>,
  pub exports: Vec<ExportSpec>,
}

impl Parse for Options {
  fn parse(input: ParseStream<'_>) -> ParseResult<Self> {
    parse_result(Self::parse_options(input))
  }
}

impl Options {
  fn parse_options(input: ParseStream<'_>) -> Result<Self> {
    let mut options = Self::default();
    let metas = Punctuated::<Meta, Token![,]>::parse_terminated(input)?;
    for meta in metas {
      match meta {
        Meta::NameValue(value) if value.path.is_ident("root") => {
          options.root = Some(parse_string(&value.value, "root")?);
        }
        Meta::NameValue(value) if value.path.is_ident("prefix") => {
          options.prefix = Some(parse_string(&value.value, "prefix")?);
        }
        Meta::NameValue(value) if value.path.is_ident("suffix") => {
          options.suffix = Some(parse_string(&value.value, "suffix")?);
        }
        Meta::List(list) if list.path.is_ident("exports") => {
          let exports = list.parse_args_with(Punctuated::<ExportSpec, Token![,]>::parse_terminated)?;
          options.exports.extend(exports);
        }
        other => {
          return Err(Error::new_spanned(
            other,
            "expected `prefix = \"...\"`, `suffix = \"...\"`, or `exports(Name as Alias, ...)`",
          ));
        }
      }
    }
    Ok(options)
  }
}

fn parse_string(expr: &syn::Expr, name: &str) -> Result<String> {
  if let syn::Expr::Lit(syn::ExprLit {
    lit: syn::Lit::Str(value),
    ..
  }) = expr
  {
    Ok(value.value())
  } else {
    Err(Error::new_spanned(expr, format!("`{name}` must be a string literal")))
  }
}
