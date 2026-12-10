use super::__internal::prelude::*;

#[derive(Clone, Copy, Eq, Hash, PartialEq)]
pub enum Namespace {
  Type,
  Value,
  Unknown,
}

#[derive(Clone, Copy)]
pub enum AliasKind {
  Constant,
  Type,
  Function,
  Explicit,
}

#[derive(Clone)]
pub struct Definition {
  pub name: Ident,
  pub alias: Ident,
  pub namespace: Namespace,
  pub kind: AliasKind,
  pub conditions: Vec<Attribute>,
}

pub fn definition(
  name: &Ident,
  namespace: Namespace,
  kind: AliasKind,
  attrs: &[Attribute],
  options: &Options,
) -> Result<Definition> {
  let original = name.unraw().to_string();
  let joined = match (&options.prefix, &options.suffix) {
    (Some(prefix), Some(suffix)) => format!("{prefix}_{original}_{suffix}"),
    (Some(prefix), None) => format!("{prefix}_{original}"),
    (None, Some(suffix)) => format!("{original}_{suffix}"),
    (None, None) => original,
  };
  let alias = match kind {
    AliasKind::Constant => joined.to_shouty_snake_case(),
    AliasKind::Type => joined.to_upper_camel_case(),
    AliasKind::Function => joined.to_snake_case(),
    AliasKind::Explicit => unreachable!(),
  };
  let alias = alias_ident(&alias, name.span())?;
  Ok(Definition {
    name: name.clone(),
    alias,
    namespace,
    kind,
    conditions: conditional_attributes(attrs)?,
  })
}

pub fn conditional_attributes(attrs: &[Attribute]) -> Result<Vec<Attribute>> {
  let mut filtered = Vec::new();
  for attr in attrs {
    if attr.path().is_ident("cfg") {
      filtered.push(attr.clone());
    } else if attr.path().is_ident("cfg_attr")
      && let Some(meta) = filter_cfg_attr(&attr.meta)?
    {
      filtered.push(parse_quote!(#[#meta]));
    }
  }
  Ok(filtered)
}

fn filter_cfg_attr(meta: &Meta) -> Result<Option<Meta>> {
  let Meta::List(list) = meta else {
    return Ok(None);
  };
  let arguments = list.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)?;
  let Some(condition) = arguments.first() else {
    return Ok(None);
  };
  let mut kept = Vec::new();
  for nested in arguments.iter().skip(1) {
    if nested.path().is_ident("cfg") {
      kept.push(nested.clone());
    } else if nested.path().is_ident("cfg_attr")
      && let Some(nested) = filter_cfg_attr(nested)?
    {
      kept.push(nested);
    }
  }
  if kept.is_empty() {
    return Ok(None);
  }
  Ok(Some(parse_quote!(cfg_attr(#condition, #(#kept),*))))
}

fn alias_ident(alias: &str, span: Span2) -> Result<Ident> {
  let keywords = [
    "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum", "extern", "false", "fn",
    "for", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub", "ref", "return", "static",
    "struct", "super", "trait", "true", "type", "unsafe", "use", "where", "while",
  ];
  let identifier = if keywords.contains(&alias) {
    format!("r#{alias}")
  } else {
    alias.to_owned()
  };
  syn::parse_str::<Ident>(&identifier).map_err(|source| {
    let mut diagnostic = SynError::new(
      span,
      format!(
        "generated prelude alias `{alias}` is not a valid Rust identifier; choose different affixes or rename the source item",
      ),
    );
    diagnostic.combine(source);
    Error::from(diagnostic)
  })
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn invalid_generated_alias_keeps_context_and_parser_diagnostic() {
    let error = alias_ident("invalid alias", Span2::call_site()).expect_err("generated alias is invalid");
    let Error::Macro(diagnostic) = error;
    let emitted = diagnostic.to_compile_error().to_string();

    assert!(emitted.contains("generated prelude alias"));
    assert!(emitted.contains("unexpected token"));
  }
}
