//! Test bounded matching without reading any real private companion data.
#[path = "../src/bin/check_skill_companion_bodies/matcher.rs"]
mod matcher;

mod __internal {
  pub mod prelude {
    pub use {
      crate::matcher::{
        Match,
        Matcher,
        normalize_private,
      },
      std::collections::HashMap,
    };
  }
}
use crate::__internal::prelude::*;

#[test]
fn private_newline_normalization() {
  assert_eq!(normalize_private(b"\r\n\rA\r\nB\r\n"), b"A\nB");
  assert_eq!(normalize_private(b"\n\r\n"), Vec::<u8>::new());
}

#[test]
fn exact_match_across_chunks_and_line_endings() {
  let private = normalize_private(b"alpha\r\nbeta\rterminal");
  let mut matcher = Matcher::new(&private);
  for chunk in [
    b"before alpha\r".as_slice(),
    b"\nbeta\r".as_slice(),
    b"terminal after".as_slice(),
  ] {
    matcher.push(chunk);
  }
  assert_eq!(matcher.finish(), Match::Full);
}

#[test]
fn excerpt_boundary_and_full_priority() {
  let private: Vec<u8> = (0..200).map(|i| b'!' + (i % 80)).collect();
  let mut short = Matcher::new(&private);
  short.push(&private[0..159]);
  assert_eq!(short.finish(), Match::None);
  let mut excerpt = Matcher::new(&private);
  excerpt.push(&private[10..90]);
  excerpt.push(&private[90..170]);
  assert_eq!(excerpt.finish(), Match::Excerpt);
  let mut full = Matcher::new(&private);
  full.push(&private);
  assert!(full.has_full_match());
  assert_eq!(full.finish(), Match::Full);
}

#[test]
fn trailing_carriage_return_flushes() {
  let mut matcher = Matcher::new(b"end\n");
  matcher.push(b"end\r");
  assert_eq!(matcher.finish(), Match::Full);
}
