//! Load explicitly rooted, separate module files for hierarchy generation.

use {
  crate::__internal::prelude::*,
  std::{
    env,
    fs,
    path::{
      Path,
      PathBuf,
    },
  },
};

pub(super) struct Source {
  pub directory: PathBuf,
  path: PathBuf,
  has_children: bool,
}

pub(super) fn root(options: &Options) -> syn::Result<Option<PathBuf>> {
  let Some(path) = &options.root else {
    return Ok(None);
  };
  let base = env::var_os("CARGO_MANIFEST_DIR")
    .ok_or_else(|| syn::Error::new(proc_macro2::Span::call_site(), "CARGO_MANIFEST_DIR is unavailable"))?;
  let root = PathBuf::from(base).join(path);
  if !root.is_dir() {
    return Err(syn::Error::new(
      proc_macro2::Span::call_site(),
      format!("module root does not exist: {}", root.display()),
    ));
  }
  Ok(Some(root))
}

pub(super) fn load(module: &mut ItemMod, directory: Option<&Path>) -> syn::Result<Option<Source>> {
  if module.content.is_some() {
    return Ok(None);
  }
  if module.attrs.iter().any(|attr| attr.path().is_ident("path")) {
    return Err(syn::Error::new_spanned(
      &module.ident,
      "#[path] modules are not supported by hierarchical exports",
    ));
  }
  let Some(directory) = directory else {
    return Err(syn::Error::new_spanned(
      &module.ident,
      "separate modules require `root = \"...\"`",
    ));
  };
  let name = module.ident.unraw().to_string();
  let flat = directory.join(format!("{name}.rs"));
  let nested = directory.join(&name).join("mod.rs");
  let path = match (flat.is_file(), nested.is_file()) {
    (true, false) => flat,
    (false, true) => nested,
    (true, true) => return Err(syn::Error::new_spanned(&module.ident, "both module file forms exist")),
    _ => {
      return Err(syn::Error::new_spanned(
        &module.ident,
        format!("module file not found under {}", directory.display()),
      ));
    }
  };
  let text = fs::read_to_string(&path)
    .map_err(|error| syn::Error::new_spanned(&module.ident, format!("cannot read {}: {error}", path.display())))?;
  let file = syn::parse_file(&text)
    .map_err(|error| syn::Error::new_spanned(&module.ident, format!("cannot parse {}: {error}", path.display())))?;
  if !file.attrs.is_empty() {
    return Err(syn::Error::new_spanned(
      &module.ident,
      "inner attributes in separate modules are not supported",
    ));
  }
  let has_children = file.items.iter().any(|item| matches!(item, Item::Mod(_)));
  if has_children && file.items.iter().any(|item| !matches!(item, Item::Mod(_))) {
    return Err(syn::Error::new_spanned(
      &module.ident,
      "separate parent modules may contain module declarations only",
    ));
  }
  module.content = Some((syn::token::Brace::default(), file.items));
  module.semi = None;
  let child_directory = directory.join(name);
  Ok(Some(Source {
    directory: child_directory,
    path,
    has_children,
  }))
}

pub(super) fn emit(items: &mut Vec<Item>, source: &Source) -> syn::Result<()> {
  let path = source
    .path
    .to_str()
    .ok_or_else(|| syn::Error::new(proc_macro2::Span::call_site(), "module path is not UTF-8"))?;
  if !source.has_children {
    items.clear();
    items.push(syn::parse2(quote! { include!(#path); })?);
  }
  items.push(syn::parse2(quote! { const _: &[u8] = include_bytes!(#path); })?);
  Ok(())
}
