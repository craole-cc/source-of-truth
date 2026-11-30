use {
  super::{
    config::{
      Config,
      Module,
    },
    scan,
  },
  crate::__internal::prelude::*,
};

struct Export {
  definition: Definition,
  source: proc_macro2::TokenStream,
}

pub(crate) fn expand(config: Config) -> syn::Result<proc_macro2::TokenStream> {
  let directory = PathBuf::from(
    env::var_os("CARGO_MANIFEST_DIR")
      .ok_or_else(|| syn::Error::new(proc_macro2::Span::call_site(), "CARGO_MANIFEST_DIR is unavailable"))?,
  )
  .join(&config.root);
  let mut arms = Vec::new();
  let mut root_exports = Vec::new();
  let root_options = Options {
    prefix: Some(config.prefix),
    ..Options::default()
  };
  for module in &config.modules {
    let child = module.name.clone();
    for definition in node(module, &directory, &mut Vec::new(), &mut arms)? {
      let alias = definition.alias.clone();
      let definition = definition_for_parent(&definition, &root_options)?;
      root_exports.push(Export {
        definition,
        source: quote! { super::super::#child::prelude::#alias },
      });
    }
  }
  let internal = internal(&root_exports);
  let public = public(&root_exports);
  Ok(quote! {
    macro_rules! __sot_install {
      (crate_internal) => { #(#internal)* };
      #(#arms)*
    }
    pub mod prelude { #(#public)* }
    pub use self::__internal::prelude::*;
    pub use self::prelude::*;
  })
}

fn node(
  module: &Module,
  directory: &Path,
  path: &mut Vec<String>,
  arms: &mut Vec<proc_macro2::TokenStream>,
) -> syn::Result<Vec<Definition>> {
  let file = scan::source(module, directory)?;
  let options = Options {
    prefix: Some(module.prefix.clone().unwrap_or_else(|| module.name.unraw().to_string())),
    suffix: module.suffix.clone(),
    ..Options::default()
  };
  let mut exports: Vec<_> = scan::items(&file, &options)?
    .into_iter()
    .map(|definition| {
      let name = &definition.name;
      let source = quote! { super::super::#name };
      Export { definition, source }
    })
    .collect();
  path.push(module.name.unraw().to_string());
  let child_dir = directory.join(module.name.unraw().to_string());
  for child in &module.children {
    let declaration = file.items.iter().find_map(|item| match item {
      Item::Mod(item) if item.ident == child.name => Some(item),
      _ => None,
    });
    if !declaration.is_some_and(|item| matches!(item.vis, Visibility::Public(_)) && item.content.is_none()) {
      return Err(syn::Error::new_spanned(
        &child.name,
        "expected a public out-of-line module declaration",
      ));
    }
    let ident = &child.name;
    for definition in node(child, &child_dir, path, arms)? {
      let alias = definition.alias.clone();
      let definition = definition_for_parent(&definition, &options)?;
      exports.push(Export {
        definition,
        source: quote! { super::super::#ident::prelude::#alias },
      });
    }
  }
  let mut errors = None;
  let definitions: Vec<Definition> = exports
    .iter()
    .map(|item| Definition {
      name: item.definition.name.clone(),
      alias: item.definition.alias.clone(),
      namespace: item.definition.namespace,
      kind: item.definition.kind,
      conditions: item.definition.conditions.clone(),
    })
    .collect();
  check_alias_collisions(&definitions, &mut errors);
  if let Some(error) = errors {
    return Err(error);
  }
  let key = syn::Ident::new(&path.join("_"), module.name.span());
  let internal = internal(&exports);
  let public = public(&exports);
  let flatten = if module.children.is_empty() {
    quote! {}
  } else {
    quote! { pub use self::__internal::prelude::*; }
  };
  arms.push(quote! {
    (#key) => {
      pub mod __internal { pub mod prelude { #(#internal)* } }
      pub mod prelude { #(#public)* }
      #flatten
    };
  });
  path.pop();
  Ok(definitions)
}

fn definition_for_parent(child: &Definition, options: &Options) -> syn::Result<Definition> {
  definition(&child.alias, child.namespace, child.kind, &child.conditions, options)
}

fn internal(exports: &[Export]) -> Vec<proc_macro2::TokenStream> {
  exports
    .iter()
    .map(|export| {
      let source = &export.source;
      let name = &export.definition.name;
      let conditions = &export.definition.conditions;
      quote! { #(#conditions)* pub use #source as #name; }
    })
    .collect()
}

fn public(exports: &[Export]) -> Vec<proc_macro2::TokenStream> {
  exports
    .iter()
    .map(|export| {
      let name = &export.definition.name;
      let alias = &export.definition.alias;
      let conditions = &export.definition.conditions;
      quote! { #(#conditions)* pub use super::__internal::prelude::#name as #alias; }
    })
    .collect()
}
