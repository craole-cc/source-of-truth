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

struct NodeExport {
  definition: Definition,
  internal_alias: Option<Ident>,
}

pub fn expand(config: Config) -> Result<TokenStream2> {
  let root = PathBuf::from(
    var_os("CARGO_MANIFEST_DIR").ok_or_else(|| Error::new(Span2::call_site(), "CARGO_MANIFEST_DIR is unavailable"))?,
  )
  .join(&config.root);
  let call_file = Span::call_site().local_file();
  let root_file = if root.is_dir() {
    let file = call_file
      .as_ref()
      .filter(|file| file.parent().and_then(|path| canonicalize(path).ok()) == canonicalize(&root).ok());
    file.cloned().ok_or_else(|| {
      Error::new(
        Span2::call_site(),
        "set root to the crate-root source file, for example `src/lib.rs`",
      )
    })?
  } else {
    if let Some(call_file) = call_file
      && let Ok(call_file) = canonicalize(call_file)
      && canonicalize(&root).is_ok_and(|root| root != call_file)
    {
      return Err(Error::new(
        Span2::call_site(),
        "root must name the file containing the export_tree invocation",
      ));
    }
    root
  };
  let directory = root_file
    .parent()
    .ok_or_else(|| Error::new(Span2::call_site(), "crate root has no parent directory"))?;
  proc_macro::tracked::path(&root_file);
  let root_source = read_to_string(&root_file)
    .map_err(|error| Error::new(Span2::call_site(), format!("cannot read crate root: {error}")))?;
  let root_file = syn::parse_file(&root_source)
    .map_err(|error| Error::new(Span2::call_site(), format!("cannot parse crate root: {error}")))?;
  let modules = scan::discover(&root_file, directory, &[], config.overrides)?;
  let mut arms = Vec::new();
  let mut keys = std::collections::HashSet::new();
  let mut root_exports = Vec::new();
  let root_options = Options {
    prefix: Some(config.prefix.value()),
    ..Options::default()
  };
  for module in &modules {
    let child = module.name.clone();
    for item in node(
      module,
      directory,
      &mut Vec::new(),
      &mut arms,
      &mut keys,
      Some(&root_options),
    )? {
      root_exports.push(child_export(item, &child, &root_options)?);
    }
  }
  checked_definitions(&root_exports)?;
  let mut internal = internal(&root_exports);
  let mut public = public(&root_exports);
  module_aliases(
    &modules,
    config.module_aliases.then_some(&config.prefix),
    &mut internal,
    &mut public,
  )?;
  let root_public = if config.merge {
    quote! {}
  } else {
    quote! {
      pub mod prelude { crate::__export_module!(crate, public); }
      pub use self::__internal::prelude::*;
      pub use self::prelude::*;
    }
  };
  Ok(quote! {
    #[doc(hidden)]
    fn __export_tree_crate_root() {}
    const _: fn() = crate::__export_tree_crate_root;
    macro_rules! __export_module {
      (crate, internal) => { #(#internal)* };
      (crate, public) => { #(#public)* };
      (manual => $(#[$attribute:meta])* pub use $($tree:tt)*) => {
        $(#[$attribute])* pub use $($tree)*
      };
      #(#arms)*
    }
    use __export_module;
    #root_public
  })
}

fn node(
  module: &Module,
  directory: &Path,
  path: &mut Vec<Ident>,
  arms: &mut Vec<proc_macro2::TokenStream>,
  keys: &mut std::collections::HashSet<String>,
  parent_options: Option<&Options>,
) -> Result<Vec<NodeExport>> {
  let file = scan::source(module, directory)?;
  let options = Options {
    prefix: Some(module.prefix.clone().unwrap_or_else(|| module.name.unraw().to_string())),
    suffix: module.suffix.clone(),
    ..Options::default()
  };
  let mut exports: Vec<_> = scan::items(&file, &options)?
    .into_iter()
    .map(|mut definition| -> Result<Export> {
      let name = &definition.name;
      let source = quote! { super::super::#name };
      if let Some(prefix) = &module.internal_prefix {
        let internal_options = Options {
          prefix: Some(prefix.clone()),
          ..Options::default()
        };
        definition.name = definition_for_parent_name(&definition, &internal_options)?;
      }
      Ok(Export { definition, source })
    })
    .collect::<Result<Vec<_>>>()?;
  path.push(module.name.clone());
  let child_dir = directory.join(module.name.unraw().to_string());
  for child in &module.children {
    let ident = &child.name;
    for item in node(child, &child_dir, path, arms, keys, Some(&options))? {
      exports.push(child_export(item, ident, &options)?);
    }
  }

  let definitions = checked_definitions(&exports)?;
  let key_name = path
    .iter()
    .map(|name| name.unraw().to_string())
    .collect::<Vec<_>>()
    .join("::");
  if !keys.insert(key_name) {
    return Err(Error::new_spanned(
      &module.name,
      "module installation hook collides with another hook",
    ));
  }
  let key = quote! { #(#path)::* };
  let mut internal = internal(&exports);

  if let Some(parent_options) = parent_options {
    for export in &exports {
      let parent = definition_for_parent(&export.definition, parent_options)?;
      let source = &export.source;
      let name = &export.definition.name;
      let alias = &export.definition.alias;
      let parent_alias = &parent.alias;
      let conditions = &export.definition.conditions;
      if parent_alias != name && parent_alias != alias {
        internal.push(quote! { #(#conditions)* pub use #source as #parent_alias; });
      }
    }
  }
  let mut public = public(&exports);
  module_aliases(
    &module.children,
    module.path_prefix.as_ref(),
    &mut internal,
    &mut public,
  )?;
  let inherited = module.inherit.as_ref().map(|source| {
    internal.push(quote! { pub use #source::__internal::prelude::*; });
    public.push(quote! { pub use #source::prelude::*; });
    quote! { pub use #source::*; }
  });
  let flatten = if module.children.is_empty() {
    quote! {}
  } else {
    quote! { pub use self::__internal::prelude::*; }
  };
  arms.push(quote! {
    (#key, internal) => { #(#internal)* };
    (#key, public) => { #(#public)* };
    (#key $(, prelude as $alias:ident)?) => {
      #inherited
      pub mod __internal { pub mod prelude { #(#internal)* } }
      pub mod prelude { #(#public)* }
      #flatten
      $(pub use self::__internal::prelude as $alias;)?
    };
  });
  path.pop();
  Ok(
    definitions
      .into_iter()
      .map(|definition| NodeExport {
        internal_alias: module.internal_prefix.as_ref().map(|_| definition.name.clone()),
        definition,
      })
      .collect(),
  )
}

fn checked_definitions(exports: &[Export]) -> Result<Vec<Definition>> {
  let mut errors = None;
  let definitions: Vec<_> = exports.iter().map(|item| item.definition.clone()).collect();
  check_alias_collisions(&definitions, &mut errors);
  let internal: Vec<_> = definitions
    .iter()
    .cloned()
    .map(|mut definition| {
      definition.alias = definition.name.clone();
      definition
    })
    .collect();
  check_alias_collisions(&internal, &mut errors);
  if let Some(error) = errors {
    return Err(error);
  }
  Ok(definitions)
}

fn child_export(item: NodeExport, child: &Ident, options: &Options) -> Result<Export> {
  let alias = item.definition.alias.clone();
  let mut definition = definition_for_parent(&item.definition, options)?;
  let source = if let Some(internal_alias) = item.internal_alias {
    definition.name = internal_alias.clone();
    quote! { super::super::#child::__internal::prelude::#internal_alias }
  } else {
    quote! { super::super::#child::prelude::#alias }
  };
  Ok(Export { definition, source })
}

fn definition_for_parent_name(item: &Definition, options: &Options) -> Result<Ident> {
  Ok(definition(&item.name, item.namespace, item.kind, &item.conditions, options)?.alias)
}

fn module_aliases(
  modules: &[Module],
  prefix: Option<&syn::LitStr>,
  internal: &mut Vec<proc_macro2::TokenStream>,
  public: &mut Vec<proc_macro2::TokenStream>,
) -> Result<()> {
  for module in modules {
    let name = &module.name;
    let alias = if let Some(alias) = &module.alias {
      alias.clone()
    } else if let Some(prefix) = prefix {
      let alias = format!("{}_{}", prefix.value(), name.unraw());
      syn::parse_str::<Ident>(&alias).map_err(|source| {
        let mut diagnostic =
          SynError::new_spanned(prefix, format!("module alias `{alias}` is not a valid Rust identifier"));
        diagnostic.combine(source);
        Error::from(diagnostic)
      })?
    } else {
      continue;
    };
    internal.push(quote! { pub use super::super::{#name, prelude::#alias}; });
    public.push(quote! { pub use super::#name as #alias; });
  }
  Ok(())
}

fn definition_for_parent(child: &Definition, options: &Options) -> Result<Definition> {
  definition(&child.alias, child.namespace, child.kind, &child.conditions, options)
}

fn internal(exports: &[Export]) -> Vec<proc_macro2::TokenStream> {
  exports
    .iter()
    .flat_map(|export| {
      let source = &export.source;
      let name = &export.definition.name;
      let alias = &export.definition.alias;
      let conditions = &export.definition.conditions;
      let mut out = vec![quote! { #(#conditions)* pub use #source as #name; }];
      if alias != name {
        out.push(quote! { #(#conditions)* pub use #source as #alias; });
      }
      out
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

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn rejects_internal_collisions_even_when_public_names_differ() {
    let export = |alias: Ident| Export {
      definition: Definition {
        name: parse_quote!(VaultError),
        alias,
        namespace: Namespace::Type,
        kind: AliasKind::Type,
        conditions: Vec::new(),
      },
      source: quote! { super::Error },
    };
    let exports = [export(parse_quote!(FirstError)), export(parse_quote!(SecondError))];
    assert!(matches!(checked_definitions(&exports), Err(Error::Macro(_))));
  }

  #[test]
  fn invalid_generated_module_alias_keeps_context_and_parser_diagnostic() {
    let name: Ident = parse_quote!(example);
    let module = Module {
      name,
      alias: None,
      prefix: None,
      internal_prefix: None,
      suffix: None,
      path_prefix: None,
      inherit: None,
      children: Vec::new(),
    };
    let prefix = syn::LitStr::new("invalid prefix", Span2::call_site());
    let mut internal = Vec::new();
    let mut public = Vec::new();
    let error = module_aliases(&[module], Some(&prefix), &mut internal, &mut public)
      .expect_err("generated module alias is invalid");
    let Error::Macro(diagnostic) = error;
    let emitted = diagnostic.to_compile_error().to_string();

    assert!(emitted.contains("module alias `invalid prefix_example` is not a valid Rust identifier"));
    assert!(emitted.contains("unexpected token"));
  }
}
