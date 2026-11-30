//! Project defaults generated from workspace metadata.

sot_macros::define_modules!(
  glob
  : { error, __resolved }
  also { __generated }
  use {
    miette::Result as MietteResult,
    sot_macros::prelude::*,
    std::{
      env::{
        args,
        var,
        var_os,
      },
      error::Error as StdError,
      fs::read_to_string,
      io::Error as IOError,
      num::ParseIntError,
      ops::RangeInclusive,
      path::Path,
      process::{
        Command,
        exit,
      },
      result::Result as StdResult,
      string::FromUtf8Error,
    },
    toml::de::Error as TomlError,
  }
);

include!(concat!(env!("OUT_DIR"), "/metadata.rs"));
