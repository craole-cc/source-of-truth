//! Macros for generating consistent module exports and normalized preludes.
//!
//! Two primary macros are exported:
//! - [`define_modules!`]: Declares child modules and populates `_internal::prelude`
//!   and `prelude` with optional prefix and suffix naming conventions.
//! - [`define_preludes!`]: Generates normalized constants (`UPPER_CASE`) and types
//!   (`PascalCase`) inside `_internal::prelude` and `prelude` (with optional affixes).

#[doc(hidden)]
#[macro_export]
macro_rules! __emit_mod_preludes {
  // No prefix, no suffix
  ((), (), [$($mod_name:ident),*]) => {
    pub mod _internal {
      pub mod prelude {
        $(
          pub use super::super::$mod_name;
        )*
      }
    }

    pub mod prelude {
      $(
        pub use super::_internal::prelude::$mod_name;
      )*
    }
  };

  // Prefix only
  (($prefix:ident), (), [$($mod_name:ident),*]) => {
    pub mod _internal {
      pub mod prelude {
        $(
          pub use super::super::$mod_name;
        )*
      }
    }

    pub mod prelude {
      $(
        ::paste::paste! {
          pub use super::_internal::prelude::{$mod_name as [<$prefix _ $mod_name>]};
        }
      )*
    }
  };

  // Suffix only
  ((), ($suffix:ident), [$($mod_name:ident),*]) => {
    pub mod _internal {
      pub mod prelude {
        $(
          ::paste::paste! {
            pub use super::super::$mod_name as [<$mod_name _ $suffix>];
          }
        )*
      }
    }

    pub mod prelude {
      $(
        ::paste::paste! {
          pub use super::_internal::prelude::{
            [<$mod_name _ $suffix>] as [<$mod_name _ $suffix>]
          };
        }
      )*
    }
  };

  // Both prefix and suffix
  (($prefix:ident), ($suffix:ident), [$($mod_name:ident),*]) => {
    pub mod _internal {
      pub mod prelude {
        $(
          ::paste::paste! {
            pub use super::super::$mod_name as [<$mod_name _ $suffix>];
          }
        )*
      }
    }

    pub mod prelude {
      $(
        ::paste::paste! {
          pub use super::_internal::prelude::{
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
      ::paste::paste! {
        pub use super::_internal::prelude::[<$const_name:upper>];
      }
    )*
    $(
      ::paste::paste! {
        pub use super::_internal::prelude::[<$struct_name:camel>];
      }
    )*
    $(
      ::paste::paste! {
        pub use super::_internal::prelude::[<$enum_name:camel>];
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
      ::paste::paste! {
        pub use super::_internal::prelude::{
          [<$const_name:upper>] as [<$prefix:upper _ $const_name:upper>]
        };
      }
    )*
    $(
      ::paste::paste! {
        pub use super::_internal::prelude::{
          [<$struct_name:camel>] as [<$prefix:camel $struct_name:camel>]
        };
      }
    )*
    $(
      ::paste::paste! {
        pub use super::_internal::prelude::{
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
      ::paste::paste! {
        pub use super::_internal::prelude::{
          [<$const_name:upper>] as [<$const_name:upper _ $suffix:upper>]
        };
      }
    )*
    $(
      ::paste::paste! {
        pub use super::_internal::prelude::{
          [<$struct_name:camel>] as [<$struct_name:camel $suffix:camel>]
        };
      }
    )*
    $(
      ::paste::paste! {
        pub use super::_internal::prelude::{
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
      ::paste::paste! {
        pub use super::_internal::prelude::{
          [<$const_name:upper>] as [<$prefix:upper _ $const_name:upper _ $suffix:upper>]
        };
      }
    )*
    $(
      ::paste::paste! {
        pub use super::_internal::prelude::{
          [<$struct_name:camel>] as [<$prefix:camel $struct_name:camel $suffix:camel>]
        };
      }
    )*
    $(
      ::paste::paste! {
        pub use super::_internal::prelude::{
          [<$enum_name:camel>] as [<$prefix:camel $enum_name:camel $suffix:camel>]
        };
      }
    )*
  };
}

/// Declares child modules and generates `_internal::prelude` and `prelude` re-exports.
///
/// # Syntax
/// ```rust
/// define_modules!(
///   [prefix(<ident>)]
///   [suffix(<ident>)]
///   : { <mod_name>, ... }
/// );
/// ```
///
/// Both `prefix(...)` and `suffix(...)` are optional and can be omitted independently.
/// - `_internal::prelude` exports `<mod_name>` or `<mod_name>_<suffix>`.
/// - `prelude` exports `<mod_name>` with optional `<prefix>_` and `_<suffix>`.
#[macro_export]
macro_rules! define_modules {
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
/// `_internal::prelude` and `prelude` (with optional affixes).
///
/// # Syntax
/// ```rust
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
#[macro_export]
macro_rules! define_preludes {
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
    pub mod _internal {
      pub mod prelude {
        pub use super::super::*;

        $(
          ::paste::paste! {
            pub const [<$name:upper>]: $ty = $val;
          }
        )*

        $(
          ::paste::paste! {
            #[derive(Debug, Clone, Copy, PartialEq, Eq)]
            pub struct [<$struct_name:camel>] {
              $(
                pub [<$field_name:snake>]: $field_ty,
              )*
            }
          }
        )*

        $(
          ::paste::paste! {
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
  };
}
