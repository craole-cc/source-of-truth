use crate::__internal::prelude::*;

struct Export {
  definition: Definition,
  source: TokenStream2,
}

pub fn expand(mut module: ItemMod, options: Options) -> Result<TokenStream2> {
  let root = super::source::root(&options)?;
  expand_module(&mut module, options, true, root.as_deref())?;
  Ok(quote! { #module })
}

fn expand_module(
  module: &mut ItemMod,
  mut options: Options,
  root: bool,
  directory: Option<&std::path::Path>,
) -> Result<Vec<Definition>> {
  if !root && options.root.is_some() {
    return Err(Error::new_spanned(
      &module.ident,
      "`root` is only allowed on the outer attribute",
    ));
  }
  let source = super::source::load(module, directory)?;
  let child_directory = source.as_ref().map(|source| source.directory.as_path()).or(directory);
  if !options.exports.is_empty() {
    return Err(Error::new_spanned(
      &module.ident,
      "explicit exports are not supported in hierarchical exports",
    ));
  }
  if options.prefix.is_none() {
    options.prefix = Some(module.ident.unraw().to_string());
  }
  let name = module.ident.clone();
  let Some((_, items)) = &mut module.content else {
    return Err(Error::new_spanned(name, "hierarchical exports require inline modules"));
  };
  if items
    .iter()
    .any(|item| matches!(item, Item::Mod(m) if m.ident == "prelude" || m.ident == "__internal"))
  {
    return Err(Error::new_spanned(
      name,
      "hierarchical exports reserve `prelude` and `__internal`",
    ));
  }

  let children = collect_children(items, &options, child_directory)?;

  let own_items: Vec<Item> = items
    .iter()
    .filter(|item| !matches!(item, Item::Mod(_)))
    .cloned()
    .collect();
  let mut errors = None;
  let definitions = collect_definitions(&own_items, &options, &mut errors);
  if let Some(error) = errors {
    return Err(error);
  }
  let mut exports: Vec<Export> = definitions
    .into_iter()
    .map(|definition| {
      let ident = &definition.name;
      let source = quote! { super::super::#ident };
      Export { definition, source }
    })
    .collect();
  exports.extend(children);
  let mut definitions: Vec<Definition> = exports
    .iter()
    .map(|export| Definition {
      name: export.definition.name.clone(),
      alias: export.definition.alias.clone(),
      namespace: export.definition.namespace,
      kind: export.definition.kind,
      conditions: export.definition.conditions.clone(),
    })
    .collect();
  check_alias_collisions(&definitions, &mut errors);
  if let Some(error) = errors {
    return Err(error);
  }

  let internal = exports.iter().map(|export| {
    let source = &export.source;
    let name = &export.definition.name;
    let conditions = &export.definition.conditions;
    quote! { #(#conditions)* pub use #source as #name; }
  });
  let public = exports.iter().map(|export| {
    let name = &export.definition.name;
    let alias = &export.definition.alias;
    let conditions = &export.definition.conditions;
    quote! { #(#conditions)* pub use super::__internal::prelude::#name as #alias; }
  });
  if let Some(source) = source {
    super::source::emit(items, &source)?;
  }
  items.push(syn::parse2(
    quote! { pub mod __internal { pub mod prelude { #(#internal)* } } },
  )?);
  items.push(syn::parse2(quote! { pub mod prelude { #(#public)* } })?);
  items.push(syn::parse2(quote! { pub use self::__internal::prelude::*; })?);
  if root {
    items.push(syn::parse2(quote! { pub use self::prelude::*; })?);
  }
  Ok(take(&mut definitions))
}

fn collect_children(
  items: &mut [Item],
  options: &Options,
  child_directory: Option<&std::path::Path>,
) -> Result<Vec<Export>> {
  let mut children = Vec::new();
  for item in items.iter_mut() {
    if let Item::Mod(child) = item {
      if !matches!(child.vis, Visibility::Public(_)) {
        continue;
      }
      let mut child_options = Options::default();
      let mut found = false;
      let mut retained = Vec::new();
      for attr in take(&mut child.attrs) {
        if attr.path().is_ident("exports") {
          if found {
            return Err(Error::new_spanned(attr, "duplicate exports options"));
          }
          child_options = attr.parse_args()?;
          found = true;
        } else {
          retained.push(attr);
        }
      }
      child.attrs = retained;
      let conditions = conditional_attributes(&child.attrs)?;
      let ident = child.ident.clone();
      let definitions = expand_module(child, child_options, false, child_directory)?;
      for mut def in definitions {
        let child_alias = def.alias.clone();
        let mut attrs = conditions.clone();
        attrs.extend(def.conditions);
        def = definition(&child_alias, def.namespace, def.kind, &attrs, options)?;
        children.push(Export {
          definition: def,
          source: quote! { super::super::#ident::prelude::#child_alias },
        });
      }
    }
  }

  Ok(children)
}
