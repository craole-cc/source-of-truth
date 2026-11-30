use super::__internal::prelude::*;

pub fn collect_definitions(items: &[Item], options: &Options, errors: &mut Option<syn::Error>) -> Vec<Definition> {
  let mut definitions = Vec::new();
  for item in items {
    match item {
      Item::Const(item) if is_public(&item.vis) => add_definition(
        &mut definitions,
        definition(&item.ident, Namespace::Value, AliasKind::Constant, &item.attrs, options),
        errors,
      ),
      Item::Struct(item) if is_public(&item.vis) => add_definition(
        &mut definitions,
        definition(&item.ident, Namespace::Type, AliasKind::Type, &item.attrs, options),
        errors,
      ),
      Item::Enum(item) if is_public(&item.vis) => add_definition(
        &mut definitions,
        definition(&item.ident, Namespace::Type, AliasKind::Type, &item.attrs, options),
        errors,
      ),
      Item::Fn(item) if is_public(&item.vis) => add_definition(
        &mut definitions,
        definition(
          &item.sig.ident,
          Namespace::Value,
          AliasKind::Function,
          &item.attrs,
          options,
        ),
        errors,
      ),
      Item::Type(item) if is_public(&item.vis) => add_definition(
        &mut definitions,
        definition(&item.ident, Namespace::Type, AliasKind::Type, &item.attrs, options),
        errors,
      ),
      Item::Use(item) if is_public(&item.vis) => {
        let names = use_tree_names(&item.tree);
        let explicitly_named = !options.exports.is_empty()
          && (names.is_empty()
            || options
              .exports
              .iter()
              .any(|export| names.iter().any(|name| same_ident(name, &export.source))));
        if !explicitly_named {
          push_error(
            errors,
            syn::Error::new_spanned(
              item,
              "public imports need an explicit `exports(Source as Alias)` entry because their item kind cannot be inferred",
            ),
          );
        }
      }
      Item::Macro(item) => {
        if options.exports.is_empty() {
          push_error(
            errors,
            syn::Error::new_spanned(
              item,
              "item macros may generate public names; list them in `exports(Source as Alias, ...)`",
            ),
          );
        }
      }
      Item::ForeignMod(item) if has_public_foreign_items(item) => push_error(
        errors,
        syn::Error::new_spanned(
          item,
          "public foreign items cannot be collected by this attribute; re-export them with ordinary Rust outside the annotated module",
        ),
      ),
      other
        if is_public_item(other)
          && public_item_name(other)
            .is_some_and(|name| !options.exports.iter().any(|export| same_ident(name, &export.source))) =>
      {
        push_error(
          errors,
          syn::Error::new_spanned(
            other,
            "this public item kind is not collected automatically; list its name in `exports(Source as Alias, ...)`",
          ),
        );
      }
      _ => {}
    }
  }
  definitions
}

pub fn explicit_definition(export: &ExportSpec) -> syn::Result<Definition> {
  Ok(Definition {
    name: export.source.clone(),
    alias: export.alias.clone(),
    namespace: Namespace::Unknown,
    kind: AliasKind::Explicit,
    conditions: conditional_attributes(&export.conditions)?,
  })
}

pub fn add_definition(
  definitions: &mut Vec<Definition>,
  result: syn::Result<Definition>,
  errors: &mut Option<syn::Error>,
) {
  match result {
    Ok(definition) => definitions.push(definition),
    Err(error) => push_error(errors, error),
  }
}

pub fn check_alias_collisions(definitions: &[Definition], errors: &mut Option<syn::Error>) {
  for (index, left) in definitions.iter().enumerate() {
    for right in definitions.iter().skip(index + 1) {
      let same_namespace = left.namespace == Namespace::Unknown
        || right.namespace == Namespace::Unknown
        || left.namespace == right.namespace;
      let conditional = !left.conditions.is_empty() || !right.conditions.is_empty();
      if same_ident(&left.name, &right.name) && left.namespace != right.namespace && !conditional {
        push_error(
          errors,
          syn::Error::new_spanned(
            &right.name,
            "same source name appears in multiple Rust namespaces; add an ordinary Rust re-export outside this module",
          ),
        );
      }
      if left.alias == right.alias && same_namespace && !conditional {
        push_error(
          errors,
          syn::Error::new_spanned(&right.alias, "prelude alias collides with another exported item"),
        );
      }
    }
  }
}

const fn is_public(visibility: &Visibility) -> bool {
  matches!(visibility, Visibility::Public(_))
}

fn has_public_foreign_items(item: &syn::ItemForeignMod) -> bool {
  item.items.iter().any(|foreign| match foreign {
    syn::ForeignItem::Fn(function) => is_public(&function.vis),
    syn::ForeignItem::Static(value) => is_public(&value.vis),
    _ => false,
  })
}

fn is_public_item(item: &Item) -> bool {
  match item {
    Item::Const(item) => is_public(&item.vis),
    Item::Enum(item) => is_public(&item.vis),
    Item::ExternCrate(item) => is_public(&item.vis),
    Item::Fn(item) => is_public(&item.vis),
    Item::ForeignMod(item) => has_public_foreign_items(item),
    Item::Mod(item) => is_public(&item.vis),
    Item::Static(item) => is_public(&item.vis),
    Item::Struct(item) => is_public(&item.vis),
    Item::Trait(item) => is_public(&item.vis),
    Item::TraitAlias(item) => is_public(&item.vis),
    Item::Type(item) => is_public(&item.vis),
    Item::Union(item) => is_public(&item.vis),
    Item::Use(item) => is_public(&item.vis),
    _ => false,
  }
}

const fn public_item_name(item: &Item) -> Option<&Ident> {
  match item {
    Item::ExternCrate(item) => Some(&item.ident),
    Item::Mod(item) => Some(&item.ident),
    Item::Static(item) => Some(&item.ident),
    Item::Trait(item) => Some(&item.ident),
    Item::TraitAlias(item) => Some(&item.ident),
    Item::Union(item) => Some(&item.ident),
    _ => None,
  }
}

fn use_tree_names(tree: &syn::UseTree) -> Vec<Ident> {
  match tree {
    syn::UseTree::Path(path) => use_tree_names(&path.tree),
    syn::UseTree::Name(name) => vec![name.ident.clone()],
    syn::UseTree::Rename(rename) => vec![rename.rename.clone()],
    syn::UseTree::Group(group) => group.items.iter().flat_map(use_tree_names).collect(),
    syn::UseTree::Glob(_) => Vec::new(),
  }
}

fn same_ident(left: &Ident, right: &Ident) -> bool {
  left.unraw() == right.unraw()
}

fn push_error(errors: &mut Option<syn::Error>, error: syn::Error) {
  if let Some(existing) = errors {
    existing.combine(error);
  } else {
    *errors = Some(error);
  }
}
