use super::__internal::prelude::*;

pub fn expand_prelude(options: &Options, mut module: ItemMod) -> syn::Result<proc_macro2::TokenStream> {
  if options.root.is_some() {
    return Err(syn::Error::new_spanned(
      &module.ident,
      "`root` is only supported by hierarchical exports",
    ));
  }
  let Some((_, items)) = &mut module.content else {
    return Err(syn::Error::new_spanned(
      module,
      "`#[sot_exports::prelude]` requires an inline module body",
    ));
  };

  if items
    .iter()
    .any(|item| matches!(item, Item::Mod(found) if found.ident == "prelude"))
  {
    return Err(syn::Error::new_spanned(
      &module.ident,
      "annotated modules reserve the `prelude` module name",
    ));
  }
  if items
    .iter()
    .any(|item| matches!(item, Item::Mod(found) if found.ident == "__internal"))
  {
    return Err(syn::Error::new_spanned(
      &module.ident,
      "annotated modules reserve the `__internal` module name",
    ));
  }

  let mut errors = None;
  let mut definitions = collect_definitions(items, options, &mut errors);
  for export in &options.exports {
    add_definition(&mut definitions, explicit_definition(export), &mut errors);
  }
  check_alias_collisions(&definitions, &mut errors);

  if let Some(errors) = errors {
    return Err(errors);
  }

  append_preludes(items, &definitions)?;
  Ok(quote! { #module })
}

fn append_preludes(items: &mut Vec<Item>, definitions: &[Definition]) -> syn::Result<()> {
  let internal_exports = definitions.iter().map(|definition| {
    let name = &definition.name;
    let conditions = &definition.conditions;
    if matches!(definition.kind, AliasKind::Explicit) && definition.alias != *name {
      let alias = &definition.alias;
      quote! {
        #(#conditions)* pub use super::super::#name;
        #(#conditions)* pub use super::super::#name as #alias;
      }
    } else {
      quote! { #(#conditions)* pub use super::super::#name; }
    }
  });
  let public_exports = definitions.iter().map(|definition| {
    let name = &definition.name;
    let alias = &definition.alias;
    let conditions = &definition.conditions;
    if name == alias {
      quote! { #(#conditions)* pub use super::__internal::prelude::#name; }
    } else {
      quote! { #(#conditions)* pub use super::__internal::prelude::#name as #alias; }
    }
  });

  items.push(syn::parse2(quote! {
    pub mod __internal {
      pub mod prelude {
        #(#internal_exports)*
      }
    }
  })?);
  items.push(syn::parse2(quote! {
    pub mod prelude {
      #(#public_exports)*
    }
  })?);
  Ok(())
}
