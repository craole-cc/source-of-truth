use {
  super::config::Module,
  crate::__internal::prelude::*,
};

pub(super) fn source(module: &Module, directory: &Path) -> syn::Result<syn::File> {
  if directory.to_str().is_none() {
    return Err(syn::Error::new_spanned(&module.name, "module directory is not UTF-8"));
  }
  proc_macro::tracked::path(directory);
  let name = module.name.unraw().to_string();
  let flat = directory.join(format!("{name}.rs"));
  let nested = directory.join(&name).join("mod.rs");
  let path = match (flat.is_file(), nested.is_file()) {
    (true, false) => flat,
    (false, true) => nested,
    (true, true) => return Err(syn::Error::new_spanned(&module.name, "ambiguous module files")),
    _ => {
      return Err(syn::Error::new_spanned(
        &module.name,
        format!("module file not found under {}", directory.display()),
      ));
    }
  };
  if path.to_str().is_none() {
    return Err(syn::Error::new_spanned(&module.name, "module file path is not UTF-8"));
  }
  proc_macro::tracked::path(&path);
  let text = fs::read_to_string(&path)
    .map_err(|error| syn::Error::new_spanned(&module.name, format!("cannot read {}: {error}", path.display())))?;
  syn::parse_file(&text)
    .map_err(|error| syn::Error::new_spanned(&module.name, format!("cannot parse {}: {error}", path.display())))
}

pub(super) fn items(file: &syn::File, options: &Options) -> syn::Result<Vec<Definition>> {
  let mut selected = Vec::new();
  for item in &file.items {
    match item {
      Item::Mod(module)
        if matches!(module.vis, Visibility::Public(_))
          && module
            .attrs
            .iter()
            .any(|a| a.path().is_ident("cfg") || a.path().is_ident("cfg_attr") || a.path().is_ident("path")) =>
      {
        return Err(syn::Error::new_spanned(
          module,
          "conditional and #[path] module discovery is not supported yet",
        ));
      }
      Item::Mod(_) => {}
      Item::Macro(item) if item.mac.path.is_ident("__sot_install") => {}
      Item::Macro(item) => {
        return Err(syn::Error::new_spanned(
          item,
          "item macros cannot be inspected for exports",
        ));
      }
      Item::Use(item) if matches!(item.vis, Visibility::Public(_)) => {
        return Err(syn::Error::new_spanned(
          item,
          "public imports cannot be discovered; use an explicit Rust re-export",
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
