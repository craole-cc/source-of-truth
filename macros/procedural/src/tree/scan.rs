use {
  super::config::Module,
  crate::__internal::prelude::*,
};

pub(super) fn discover(
  file: &syn::File,
  directory: &Path,
  parent: &[Ident],
  mut overrides: Vec<Module>,
) -> Result<Vec<Module>> {
  let mut modules = Vec::new();
  for item in &file.items {
    let Item::Mod(declaration) = item else { continue };
    if (!matches!(declaration.vis, Visibility::Public(_))
      && !overrides.iter().any(|module| module.name == declaration.ident))
      || declaration.content.is_some()
      || !has_native_attributes(declaration)
    {
      continue;
    }
    let configured = overrides.iter().position(|module| module.name == declaration.ident);
    let mut module = configured.map_or_else(
      || Module::native(declaration.ident.clone()),
      |index| overrides.remove(index),
    );
    let file = source(&module, directory)?;
    let mut path = parent.to_vec();
    path.push(module.name.clone());
    if !has_module_hook(&file, &path)? {
      if configured.is_some() {
        return Err(Error::new_spanned(
          &module.name,
          "export override requires an export_module! hook",
        ));
      }
      continue;
    }

    let child_dir = directory.join(module.name.unraw().to_string());
    module.children = discover(&file, &child_dir, &path, module.children)?;
    modules.push(module);
  }
  if let Some(unknown) = overrides.first() {
    return Err(Error::new_spanned(
      &unknown.name,
      "export override requires a public native module declaration",
    ));
  }
  Ok(modules)
}

fn has_module_hook(file: &syn::File, path: &[Ident]) -> Result<bool> {
  let mut found = false;
  for item in &file.items {
    let Item::Macro(item) = item else { continue };
    if !is_install_hook(&item.mac.path) {
      continue;
    }
    let hook = parse_macro_body(&item.mac, |input| {
      let target = input.call(syn::Path::parse_mod_style)?;
      let manual = target.is_ident("manual") && input.peek(Token![=>]);
      let _: TokenStream2 = input.parse()?;
      Ok((!manual).then_some(target))
    })?;
    let Some(hook) = hook else { continue };
    if hook.leading_colon.is_some() || !hook.segments.iter().map(|segment| &segment.ident).eq(path) {
      return Err(Error::new_spanned(
        hook,
        "export_module! path must match its Rust module",
      ));
    }
    if found || !item.attrs.is_empty() {
      return Err(Error::new_spanned(
        item,
        "expected one unconditional export_module! hook",
      ));
    }
    found = true;
  }
  Ok(found)
}

fn has_native_attributes(declaration: &ItemMod) -> bool {
  declaration.attrs.iter().all(|attr| {
    ["doc", "allow", "warn", "deny", "forbid"]
      .iter()
      .any(|name| attr.path().is_ident(name))
  })
}

pub(super) fn source(module: &Module, directory: &Path) -> Result<syn::File> {
  if directory.to_str().is_none() {
    return Err(Error::new_spanned(&module.name, "module directory is not UTF-8"));
  }
  proc_macro::tracked::path(directory);
  let name = module.name.unraw().to_string();
  let flat = directory.join(format!("{name}.rs"));
  let nested_dir = directory.join(&name);
  if nested_dir.is_dir() {
    proc_macro::tracked::path(&nested_dir);
  }
  let nested = nested_dir.join("mod.rs");
  let path = match (flat.is_file(), nested.is_file()) {
    (true, false) => flat,
    (false, true) => nested,
    (true, true) => return Err(Error::new_spanned(&module.name, "ambiguous module files")),
    _ => {
      return Err(module_file_not_found(&module.name, directory));
    }
  };
  if path.to_str().is_none() {
    return Err(Error::new_spanned(&module.name, "module file path is not UTF-8"));
  }
  proc_macro::tracked::path(&path);
  let text = read_to_string(&path).map_err(|error| module_file_error(&module.name, &path, "read", error))?;
  syn::parse_file(&text).map_err(|error| module_file_error(&module.name, &path, "parse", error))
}

pub(super) fn items(file: &syn::File, options: &Options) -> Result<Vec<Definition>> {
  let mut selected = Vec::new();
  for item in &file.items {
    validate_item_attributes(item_attributes(item))?;
    match item {
      Item::Mod(module)
        if matches!(module.vis, Visibility::Public(_))
          && module
            .attrs
            .iter()
            .any(|a| a.path().is_ident("cfg") || a.path().is_ident("cfg_attr") || a.path().is_ident("path")) =>
      {
        return Err(Error::new_spanned(
          module,
          "conditional and #[path] module discovery is not supported yet",
        ));
      }
      Item::Mod(_) => {}
      Item::Macro(item) if is_install_hook(&item.mac.path) => {
        parse_macro_body(&item.mac, |input| {
          if input.peek(Ident) && input.peek2(Token![=>]) && input.fork().parse::<Ident>()? == "manual" {
            input.parse::<Ident>()?;
            input.parse::<Token![=>]>()?;
            let reexport: ItemUse = input.parse()?;
            if !matches!(reexport.vis, Visibility::Public(_)) {
              return Err(Error::new_spanned(reexport, "expected one public Rust re-export"));
            }
            return Ok(());
          }
          let _: TokenStream2 = input.parse()?;
          Ok(())
        })?;
      }
      Item::Macro(item) => {
        return Err(Error::new_spanned(item, "item macros cannot be inspected for exports"));
      }
      Item::Use(item) if matches!(item.vis, Visibility::Public(_)) => {
        return Err(Error::new_spanned(
          item,
          "public imports cannot be discovered; use `export_module!(manual => pub use ...;)` to keep the existing path",
        ));
      }
      other => selected.push(other.clone()),
    }
  }
  let mut error = None;
  let result = collect_definitions(&selected, options, &mut error);
  if let Some(error) = error {
    return Err(error);
  }
  Ok(result)
}

fn item_attributes(item: &Item) -> &[Attribute] {
  match item {
    Item::Const(item) => &item.attrs,
    Item::Enum(item) => &item.attrs,
    Item::Fn(item) => &item.attrs,
    Item::Struct(item) => &item.attrs,
    Item::Type(item) => &item.attrs,
    Item::Use(item) => &item.attrs,
    _ => &[],
  }
}

fn validate_item_attributes(attrs: &[Attribute]) -> Result<()> {
  for attr in attrs {
    if attr.path().is_ident("derive") {
      let derives = attr.parse_args_with(Punctuated::<syn::Path, Token![,]>::parse_terminated)?;
      if derives.iter().all(is_supported_derive) {
        continue;
      }
    }
    if ![
      "doc",
      "cfg",
      "allow",
      "warn",
      "deny",
      "forbid",
      "deprecated",
      "must_use",
      "inline",
      "cold",
      "track_caller",
      "repr",
      "non_exhaustive",
    ]
    .iter()
    .any(|name| attr.path().is_ident(name))
    {
      return Err(Error::new_spanned(
        attr,
        "item attributes that may change exports are not supported",
      ));
    }
  }
  Ok(())
}

fn is_supported_derive(path: &syn::Path) -> bool {
  let segments: Vec<_> = path.segments.iter().map(|segment| &segment.ident).collect();
  path.leading_colon.is_none()
    && (path.is_ident("Debug")
      || path.is_ident("Clone")
      || path.is_ident("Copy")
      || path.is_ident("PartialEq")
      || path.is_ident("Eq")
      || path.is_ident("Hash")
      || path.is_ident("Default")
      || path.is_ident("Ord")
      || path.is_ident("PartialOrd")
      || segments.as_slice() == ["miette", "Diagnostic"]
      || segments.as_slice() == ["thiserror", "Error"])
}

fn is_install_hook(path: &syn::Path) -> bool {
  if path.leading_colon.is_some() {
    return false;
  }
  let matches = |expected: &[&str]| {
    path.segments.len() == expected.len()
      && path
        .segments
        .iter()
        .zip(expected)
        .all(|(segment, name)| segment.ident == *name)
  };
  matches(&["export_module"])
    || matches(&["macros", "export_module"])
    || matches(&["crate", "__internal", "prelude", "export_module"])
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn scanner_accepts_known_error_derives_and_rejects_unknown_derives() {
    let accepted: syn::File = parse_quote! {
      #[derive(Debug, miette::Diagnostic, thiserror::Error)]
      pub enum Error {}
    };
    assert!(items(&accepted, &Options::default()).is_ok());

    let unknown: syn::File = parse_quote! {
      #[derive(GenerateExtraItems)]
      pub struct Value;
    };
    assert!(matches!(items(&unknown, &Options::default()), Err(Error::Macro(_))));
  }
}
