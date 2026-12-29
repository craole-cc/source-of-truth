//! Bounded streaming comparison of normalized public and private companion text.
use crate::__internal::prelude::*;

const MIN_EXCERPT_BYTES: usize = 160;

#[derive(Clone, Default)]
struct State {
  next: HashMap<u8, usize>,
  link: Option<usize>,
  length: usize,
}

/// Result of comparing one public stream against a normalized private body.
#[derive(Debug, PartialEq, Eq)]
pub enum Match {
  Full,
  Excerpt,
  None,
}

/// Tracks exact matches and common substrings without retaining the public stream.
pub struct Matcher<'a> {
  needle: &'a [u8],
  states: Vec<State>,
  state: usize,
  matched: usize,
  pending_cr: bool,
  full: bool,
  excerpt: bool,
}

impl<'a> Matcher<'a> {
  #[must_use]
  pub fn new(needle: &'a [u8]) -> Self {
    let mut states = vec![State::default()];
    let mut last = 0;
    for &byte in needle {
      let current = states.len();
      states.push(State {
        length: states[last].length + 1,
        ..State::default()
      });
      let mut previous = Some(last);
      while let Some(index) = previous {
        if states[index].next.contains_key(&byte) {
          break;
        }
        states[index].next.insert(byte, current);
        previous = states[index].link;
      }
      if let Some(index) = previous {
        let target = states[index].next[&byte];
        if states[index].length + 1 == states[target].length {
          states[current].link = Some(target);
        } else {
          let clone = states.len();
          let mut copied = states[target].clone();
          copied.length = states[index].length + 1;
          states.push(copied);
          while let Some(index) = previous {
            if states[index].next.get(&byte) != Some(&target) {
              break;
            }
            states[index].next.insert(byte, clone);
            previous = states[index].link;
          }
          states[target].link = Some(clone);
          states[current].link = Some(clone);
        }
      } else {
        states[current].link = Some(0);
      }
      last = current;
    }
    Self {
      needle,
      states,
      state: 0,
      matched: 0,
      pending_cr: false,
      full: false,
      excerpt: false,
    }
  }

  fn normalized_byte(&mut self, byte: u8) {
    while self.state != 0 && !self.states[self.state].next.contains_key(&byte) {
      self.state = self.states[self.state].link.expect("non-root state has suffix link");
      self.matched = self.states[self.state].length;
    }
    if let Some(&next) = self.states[self.state].next.get(&byte) {
      self.state = next;
      self.matched += 1;
      self.excerpt |= self.matched >= MIN_EXCERPT_BYTES;
      self.full |= !self.needle.is_empty() && self.matched == self.needle.len();
    } else {
      self.state = 0;
      self.matched = 0;
    }
  }

  pub fn push(&mut self, bytes: &[u8]) {
    for &byte in bytes {
      if self.pending_cr {
        self.normalized_byte(b'\n');
        self.pending_cr = false;
        if byte == b'\n' {
          continue;
        }
      }
      if byte == b'\r' {
        self.pending_cr = true;
      } else {
        self.normalized_byte(byte);
      }
    }
  }

  #[must_use]
  pub const fn has_full_match(&self) -> bool {
    self.full
  }

  #[must_use]
  pub fn finish(mut self) -> Match {
    if self.pending_cr {
      self.normalized_byte(b'\n');
    }
    if self.full {
      Match::Full
    } else if self.excerpt {
      Match::Excerpt
    } else {
      Match::None
    }
  }
}

/// Normalize the bounded private body exactly as the current checker does.
#[must_use]
pub fn normalize_private(bytes: &[u8]) -> Vec<u8> {
  let mut normalized = Vec::with_capacity(bytes.len());
  let mut index = 0;
  while index < bytes.len() {
    if bytes[index] == b'\r' {
      normalized.push(b'\n');
      if bytes.get(index + 1) == Some(&b'\n') {
        index += 1;
      }
    } else {
      normalized.push(bytes[index]);
    }
    index += 1;
  }
  let start = normalized.iter().position(|&b| b != b'\n').unwrap_or(normalized.len());
  let end = normalized.iter().rposition(|&b| b != b'\n').map_or(start, |i| i + 1);
  normalized[start..end].to_vec()
}
