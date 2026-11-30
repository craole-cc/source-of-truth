//! Span-aware errors emitted by the procedural macros.
use crate::__internal::prelude::*;

#[derive(Debug, thiserror::Error)]
pub enum Error {
  #[error(transparent)]
  Macro(#[from] SynError),
}

pub type Result<T> = StdResult<T, Error>;
pub type ParseResult<T> = syn::Result<T>;

impl Error {
  pub fn new(span: Span2, message: impl Display) -> Self {
    Self::Macro(SynError::new(span, message))
  }

  pub fn new_spanned(tokens: impl ToTokens, message: impl Display) -> Self {
    Self::Macro(SynError::new_spanned(tokens, message))
  }
}

pub fn parse_result<T>(result: Result<T>) -> ParseResult<T> {
  result.map_err(|Error::Macro(source)| source)
}

pub fn parse_macro_body<T>(mac: &syn::Macro, parse: impl FnOnce(ParseStream<'_>) -> Result<T>) -> Result<T> {
  mac
    .parse_body_with(|input: ParseStream<'_>| parse_result(parse(input)))
    .map_err(Error::from)
}

pub fn braced(input: ParseStream<'_>) -> Result<syn::parse::ParseBuffer<'_>> {
  (|| -> ParseResult<_> {
    let body;
    syn::braced!(body in input);
    Ok(body)
  })()
  .map_err(Error::from)
}

pub fn parenthesized(input: ParseStream<'_>) -> Result<syn::parse::ParseBuffer<'_>> {
  (|| -> ParseResult<_> {
    let body;
    syn::parenthesized!(body in input);
    Ok(body)
  })()
  .map_err(Error::from)
}

pub fn emit(result: Result<TokenStream2>) -> proc_macro::TokenStream {
  match result {
    Ok(tokens) => tokens.into(),
    Err(Error::Macro(error)) => error.into_compile_error().into(),
  }
}

pub fn push_error(errors: &mut Option<Error>, error: Error) {
  if let Some(Error::Macro(existing)) = errors {
    let Error::Macro(error) = error;
    existing.combine(error);
  } else {
    *errors = Some(error);
  }
}

pub fn module_file_not_found(module: &syn::Ident, directory: &std::path::Path) -> Error {
  Error::new_spanned(module, format!("module file not found under {}", directory.display()))
}

pub fn module_file_error(
  module: &syn::Ident,
  path: &std::path::Path,
  action: &str,
  source: impl std::fmt::Display,
) -> Error {
  Error::new_spanned(module, format!("cannot {action} {}: {source}", path.display()))
}
