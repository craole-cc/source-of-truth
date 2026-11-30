//! Macros for generating consistent module exports and normalized preludes.
//!
//! Two primary macros are exported:
//! - [`define_modules!`]: Declares child modules and populates `__internal::prelude` and `prelude` with optional prefix
//!   and suffix naming conventions.
//! - [`define_preludes!`]: Generates normalized constants (`UPPER_CASE`) and types (`PascalCase`) inside
//!   `__internal::prelude` and `prelude` (with optional affixes).

#[doc(hidden)]
#[macro_export]
macro_rules! __emit_mod_preludes {
  // No prefix, no suffix
  ((), (), [$($mod_name:ident),*]) => {
    pub mod __internal {
      pub mod prelude {
        $(
          pub use super::super::$mod_name;
        )*
      }
    }

    pub mod prelude {
      $(
        pub use super::__internal::prelude::$mod_name;
      )*
    }
  };

  // Prefix only
  (($prefix:ident), (), [$($mod_name:ident),*]) => {
    pub mod __internal {
      pub mod prelude {
        $(
          pub use super::super::$mod_name;
        )*
      }
    }

    pub mod prelude {
      $(
        $crate::__internal::prelude::paste::paste! {
          pub use super::__internal::prelude::{$mod_name as [<$prefix _ $mod_name>]};
        }
      )*
    }
  };

  // Suffix only
  ((), ($suffix:ident), [$($mod_name:ident),*]) => {
    pub mod __internal {
      pub mod prelude {
        $(
          $crate::__internal::prelude::paste::paste! {
            pub use super::super::$mod_name as [<$mod_name _ $suffix>];
          }
        )*
      }
    }

    pub mod prelude {
      $(
        $crate::__internal::prelude::paste::paste! {
          pub use super::__internal::prelude::{
            [<$mod_name _ $suffix>] as [<$mod_name _ $suffix>]
          };
        }
      )*
    }
  };

  // Both prefix and suffix
  (($prefix:ident), ($suffix:ident), [$($mod_name:ident),*]) => {
    pub mod __internal {
      pub mod prelude {
        $(
          $crate::__internal::prelude::paste::paste! {
            pub use super::super::$mod_name as [<$mod_name _ $suffix>];
          }
        )*
      }
    }

    pub mod prelude {
      $(
        $crate::__internal::prelude::paste::paste! {
          pub use super::__internal::prelude::{
            [<$mod_name _ $suffix>] as [<$prefix _ $mod_name _ $suffix>]
          };
        }
      )*
    }
  };
}

#[doc(hidden)]
#[macro_export]
macro_rules! __emit_prelude_exports {
  (
    (),
    (),
    [$($const_name:ident),*],
    [$($struct_name:ident),*],
    [$($enum_name:ident),*]
  ) => {
    $(
      $crate::__internal::prelude::paste::paste! {
        pub use super::__internal::prelude::[<$const_name:upper>];
      }
    )*
    $(
      $crate::__internal::prelude::paste::paste! {
        pub use super::__internal::prelude::[<$struct_name:camel>];
      }
    )*
    $(
      $crate::__internal::prelude::paste::paste! {
        pub use super::__internal::prelude::[<$enum_name:camel>];
      }
    )*
  };

  (
    ($prefix:ident),
    (),
    [$($const_name:ident),*],
    [$($struct_name:ident),*],
    [$($enum_name:ident),*]
  ) => {
    $(
      $crate::__internal::prelude::paste::paste! {
        pub use super::__internal::prelude::{
          [<$const_name:upper>] as [<$prefix:upper _ $const_name:upper>]
        };
      }
    )*
    $(
      $crate::__internal::prelude::paste::paste! {
        pub use super::__internal::prelude::{
          [<$struct_name:camel>] as [<$prefix:camel $struct_name:camel>]
        };
      }
    )*
    $(
      $crate::__internal::prelude::paste::paste! {
        pub use super::__internal::prelude::{
          [<$enum_name:camel>] as [<$prefix:camel $enum_name:camel>]
        };
      }
    )*
  };

  (
    (),
    ($suffix:ident),
    [$($const_name:ident),*],
    [$($struct_name:ident),*],
    [$($enum_name:ident),*]
  ) => {
    $(
      $crate::__internal::prelude::paste::paste! {
        pub use super::__internal::prelude::{
          [<$const_name:upper>] as [<$const_name:upper _ $suffix:upper>]
        };
      }
    )*
    $(
      $crate::__internal::prelude::paste::paste! {
        pub use super::__internal::prelude::{
          [<$struct_name:camel>] as [<$struct_name:camel $suffix:camel>]
        };
      }
    )*
    $(
      $crate::__internal::prelude::paste::paste! {
        pub use super::__internal::prelude::{
          [<$enum_name:camel>] as [<$enum_name:camel $suffix:camel>]
        };
      }
    )*
  };

  (
    ($prefix:ident),
    ($suffix:ident),
    [$($const_name:ident),*],
    [$($struct_name:ident),*],
    [$($enum_name:ident),*]
  ) => {
    $(
      $crate::__internal::prelude::paste::paste! {
        pub use super::__internal::prelude::{
          [<$const_name:upper>] as [<$prefix:upper _ $const_name:upper _ $suffix:upper>]
        };
      }
    )*
    $(
      $crate::__internal::prelude::paste::paste! {
        pub use super::__internal::prelude::{
          [<$struct_name:camel>] as [<$prefix:camel $struct_name:camel $suffix:camel>]
        };
      }
    )*
    $(
      $crate::__internal::prelude::paste::paste! {
        pub use super::__internal::prelude::{
          [<$enum_name:camel>] as [<$prefix:camel $enum_name:camel $suffix:camel>]
        };
      }
    )*
  };
}

#[doc(hidden)]
#[macro_export]
macro_rules! __emit_root_exports {
  (
    [$($const_name:ident),*],
    [$($struct_name:ident),*],
    [$($enum_name:ident),*]
  ) => {
    $(
      $crate::__internal::prelude::paste::paste! {
        pub use __internal::prelude::[<$const_name:upper>];
      }
    )*
    $(
      $crate::__internal::prelude::paste::paste! {
        pub use __internal::prelude::[<$struct_name:camel>];
      }
    )*
    $(
      $crate::__internal::prelude::paste::paste! {
        pub use __internal::prelude::[<$enum_name:camel>];
      }
    )*
  };
}

#[doc(hidden)]
#[macro_export]
macro_rules! __emit_item_prelude {
  // No export list: the public prelude globs everything.
  (($($prefix:ident)?), []) => {
    pub use super::__internal::prelude::*;
  };

  // Export list without prefix.
  ((), [$($name:ident),+]) => {
    pub use super::__internal::prelude::{ $($name),+ };
  };

  // Export list with prefix: `Error` becomes `<Prefix>Error`.
  (($prefix:ident), [$($name:ident),+]) => {
    $(
      $crate::__internal::prelude::paste::paste! {
        pub use super::__internal::prelude::{
          $name as [<$prefix:camel $name:camel>]
        };
      }
    )+
  };
}

/// Declares child modules and generates `__internal::prelude` and `prelude` re-exports.
///
/// # Syntax
/// ```text
/// define_modules!(
///   [prefix(<ident>)]
///   [suffix(<ident>)]
///   : { <mod_name>, ... }
/// );
/// ```
///
/// Both `prefix(...)` and `suffix(...)` are optional and can be omitted independently.
/// - `__internal::prelude` exports `<mod_name>` or `<mod_name>_<suffix>`.
/// - `prelude` exports `<mod_name>` with optional `<prefix>_` and `_<suffix>`.
///
/// # Glob form
///
/// ```text
/// define_modules!(
///   glob
///   : { <mod_name>, ... }
///   [also { <existing_mod>, ... }]
///   [use { <imports> }]
/// );
/// ```
///
/// Declares each `<mod_name>` but globs their contents rather than naming them:
/// the invoking module re-exports every `<mod_name>::__internal::prelude::*`,
/// `prelude` globs `<mod_name>::prelude::*` (plus `<existing_mod>::prelude::*`
/// for modules that already exist, e.g. from `include!`), and
/// `__internal::prelude` globs all internal preludes, the invoking module's
/// `prelude::*`, and the `use { ... }` imports.
#[macro_export]
macro_rules! define_modules {
  (
    glob
    : { $($mod_name:ident),* $(,)? }
    $(also { $($extra:ident),* $(,)? })?
    $(use { $($imports:tt)* })?
  ) => {
    $(
      pub mod $mod_name;
    )*

    pub use { $( $mod_name::__internal::prelude::*, )* };

    pub mod prelude {
      pub use super::{
        $( $mod_name::prelude::*, )*
        $($( $extra::prelude::*, )*)?
      };
    }

    pub mod __internal {
      pub mod prelude {
        pub use {
          super::super::{
            $( $mod_name::__internal::prelude::*, )*
            prelude::*
          },
          $($($imports)*)?
        };
      }
    }
  };

  (
    $(prefix($prefix:ident))?
    $(suffix($suffix:ident))?
    : { $($mod_name:ident),* $(,)? }
  ) => {
    $(
      pub mod $mod_name;
    )*

    $crate::__emit_mod_preludes!(
      ($($prefix)?),
      ($($suffix)?),
      [$($mod_name),*]
    );
  };
}

/// Defines normalized constants (`UPPER_CASE`) and types (`PascalCase`) inside
/// `__internal::prelude` and `prelude` (with optional affixes).
///
/// # Syntax
/// ```text
/// define_preludes!(
///   [prefix(<ident>)]
///   [suffix(<ident>)]
///   : {
///     const <NAME>: <TYPE> = <EXPR>;
///     struct <Name> { <field>: <FieldType>, ... }
///     enum <Name> { <Variant>, ... }
///   }
/// );
/// ```
///
/// Both `prefix(...)` and `suffix(...)` are optional.
/// Section order inside the block must follow `const`, then `struct`, then `enum`.
///
/// The raw (unprefixed) names are also re-exported from the invoking module itself,
/// so a module `app` defining `const TITLE` is reachable as `app::TITLE`.
///
/// # Items form
///
/// ```text
/// define_preludes!(
///   [prefix(<ident>)]
///   [use { <imports> }]
///   [export { <Type>, ... }]
///   : items { <any items> }
/// );
/// ```
///
/// Places arbitrary items in `__internal::prelude` (after a private
/// `use { <imports> };`) and re-exports them from the invoking module.
/// `prelude` globs everything, or with `export` only the listed names, renamed
/// `<Prefix><Name>` when `prefix(...)` is given.
#[macro_export]
macro_rules! define_preludes {
  (
    $(prefix($prefix:ident))?
    $(use { $($imports:tt)* })?
    $(export { $($export:ident),* $(,)? })?
    : items { $($item:item)* }
  ) => {
    pub use __internal::prelude::*;

    pub mod prelude {
      $crate::__emit_item_prelude!(
        ($($prefix)?),
        [$($($export),*)?]
      );
    }

    pub mod __internal {
      pub mod prelude {
        $( use { $($imports)* }; )?
        $($item)*
      }
    }
  };

  (
    $(prefix($prefix:ident))?
    $(suffix($suffix:ident))?
    : {
      $(const $name:ident : $ty:ty = $val:expr;)*
      $(struct $struct_name:ident { $($field_name:ident : $field_ty:ty),* $(,)? })*
      $(enum $enum_name:ident { $($variant_name:ident),* $(,)? })*
    }
  ) => {
    /// Internal unprefixed/raw items and enclosing module imports.
    pub mod __internal {
      pub mod prelude {
        pub use super::super::*;

        $(
          $crate::__internal::prelude::paste::paste! {
            pub const [<$name:upper>]: $ty = $val;
          }
        )*

        $(
          $crate::__internal::prelude::paste::paste! {
            #[derive(Debug, Clone, Copy, PartialEq, Eq)]
            pub struct [<$struct_name:camel>] {
              $(
                pub [<$field_name:snake>]: $field_ty,
              )*
            }
          }
        )*

        $(
          $crate::__internal::prelude::paste::paste! {
            #[derive(Debug, Clone, Copy, PartialEq, Eq)]
            pub enum [<$enum_name:camel>] {
              $(
                [<$variant_name:camel>],
              )*
            }
          }
        )*
      }
    }

    /// Prefixed/suffixed items for cross-module imports.
    pub mod prelude {
      $crate::__emit_prelude_exports!(
        ($($prefix)?),
        ($($suffix)?),
        [$($name),*],
        [$($struct_name),*],
        [$($enum_name),*]
      );
    }

    // Raw (unprefixed) names at the module root, e.g. `app::TITLE`.
    $crate::__emit_root_exports!(
      [$($name),*],
      [$($struct_name),*],
      [$($enum_name),*]
    );
  };
}
