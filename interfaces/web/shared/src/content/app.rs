//! Framework-independent shared app content and styling.
use crate::__internal::prelude::*;

define_preludes!(
  prefix(app)
  : {
      const BRAND: &str = "source of truth";
      const TITLE: &str = "Source of Truth";
      const STYLESHEET: &str = include_str!("../../styles/landing.css");
      const BACK_TO_HOME: &str = "Home";
      const HOME_LABEL: &str = "Source of Truth home";
  }
);
