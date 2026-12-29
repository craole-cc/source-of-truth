//! URL and RFC 3339 checks that mirror Python's urlsplit and fromisoformat.
//!
//! The url crate accepts a different set than Python, so the split, the port
//! probe and the calendar checks are hand written. Python 3.13's `.port`
//! rejects underscored ports, so the digits-only port check matches it.
#[allow(unused_imports)]
#[rustfmt::skip]
use crate::__internal::prelude::*;
use super::patterns::{
  URL_SCHEME,
  full_match,
};

const RFC3339: &str =
  r"[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}(?:\.[0-9]+)?(?:Z|[+-][0-9]{2}:[0-9]{2})\z";

struct Parts {
  scheme: String,
  netloc: String,
  path: String,
}

// Python's urlsplit: the scheme must start at byte 0 and be followed by '//'
// for a netloc; the fragment is cut before the query, and the query before the
// fragment boundary.
fn split(value: &str) -> Parts {
  let mut scheme = String::new();
  let mut rest = value;
  if let Some(colon) = value.find(':') {
    let candidate = &value[..colon];
    if candidate.starts_with(|character: char| character.is_ascii_alphabetic())
      && candidate
        .chars()
        .all(|character| character.is_ascii_alphanumeric() || matches!(character, '+' | '.' | '-'))
    {
      scheme = candidate.to_ascii_lowercase();
      rest = &value[colon + 1..];
    }
  }
  let mut netloc = String::new();
  let tail = rest.strip_prefix("//").map_or(rest, |after| {
    let end = after.find(['/', '?', '#']).unwrap_or(after.len());
    netloc.clear();
    netloc.push_str(&after[..end]);
    &after[end..]
  });
  let path = cut_query_and_fragment(tail);
  Parts { scheme, netloc, path }
}

fn cut_query_and_fragment(tail: &str) -> String {
  let query = tail.find('?');
  let fragment = tail.find('#');
  match (query, fragment) {
    (Some(query), Some(fragment)) if query < fragment => tail[..query].to_owned(),
    (_, Some(fragment)) => tail[..fragment].to_owned(),
    (Some(query), None) => tail[..query].to_owned(),
    (None, None) => tail.to_owned(),
  }
}

// Python's SplitResult._hostinfo: drop userinfo, honour bracketed hosts, then
// split the port. Returns None when Python would raise ValueError.
fn host_and_port(netloc: &str) -> Option<(String, Option<u32>)> {
  let hostinfo = netloc.rsplit_once('@').map_or(netloc, |(_, host)| host);
  let (host, port) = hostinfo.strip_prefix('[').map_or_else(
    || hostinfo.split_once(':').unwrap_or((hostinfo, "")),
    |rest| {
      // Python's partition keeps the whole string when the delimiter is absent.
      let (host, after) = rest.split_once(']').unwrap_or((rest, ""));
      let (_, port) = after.split_once(':').unwrap_or((after, ""));
      (host, port)
    },
  );
  let parsed = if port.is_empty() {
    None
  } else if port.bytes().all(|byte| byte.is_ascii_digit()) && port.len() <= 5 {
    let port: u32 = port.parse().ok()?;
    if port > 65535 {
      return None;
    }
    Some(port)
  } else {
    return None;
  };
  Some((host.to_ascii_lowercase(), parsed))
}

pub fn valid_url(value: &str) -> bool {
  if value
    .chars()
    .any(|character| (character as u32) <= 32 || character as u32 == 127)
  {
    return false;
  }
  let bytes = value.as_bytes();
  for (index, byte) in bytes.iter().enumerate() {
    if *byte == b'%' {
      let hex = |position: usize| bytes.get(position).is_some_and(u8::is_ascii_hexdigit);
      if !(hex(index + 1) && hex(index + 2)) {
        return false;
      }
    }
  }
  let parts = split(value);
  if !full_match(URL_SCHEME, &parts.scheme) {
    return false;
  }
  if matches!(parts.scheme.as_str(), "http" | "https" | "ftp") {
    let Some((host, _)) = host_and_port(&parts.netloc) else {
      return false;
    };
    !host.is_empty()
  } else {
    !parts.netloc.is_empty() || !parts.path.is_empty()
  }
}

const fn is_leap_year(year: i64) -> bool {
  year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}

fn valid_date(text: &str) -> bool {
  let Ok(year) = text[..4].parse::<i64>() else {
    return false;
  };
  if year < 1 {
    // datetime.fromisoformat rejects year 0000 (MIN_YEAR is 1).
    return false;
  }
  let Ok(month) = text[5..7].parse::<u64>() else {
    return false;
  };
  let Ok(day) = text[8..10].parse::<u64>() else {
    return false;
  };
  let days = match month {
    1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
    4 | 6 | 9 | 11 => 30,
    2 if is_leap_year(year) => 29,
    2 => 28,
    _ => return false,
  };
  (1..=days).contains(&day)
}

fn valid_time(text: &str) -> bool {
  let (hours, minutes, seconds) = (&text[..2], &text[3..5], &text[6..8]);
  hours.parse::<u64>().is_ok_and(|hours| hours <= 23)
    && minutes.parse::<u64>().is_ok_and(|minutes| minutes <= 59)
    && seconds.parse::<u64>().is_ok_and(|seconds| seconds <= 59)
}

fn valid_offset(text: &str) -> bool {
  if text.len() != 6 {
    return false;
  }
  let (sign, hours, minutes) = (&text[..1], &text[1..3], &text[4..6]);
  if !matches!(sign, "+" | "-") || text.as_bytes()[3] != b':' {
    return false;
  }
  let (Ok(hours), Ok(minutes)) = (hours.parse::<i64>(), minutes.parse::<u64>()) else {
    return false;
  };
  let total = if sign == "-" { -(hours * 60) } else { hours * 60 } + i64::try_from(minutes).unwrap_or(i64::MAX);
  (-1439..=1439).contains(&total)
}

pub fn valid_rfc3339(value: &str) -> bool {
  if !full_match(RFC3339, value) {
    return false;
  }
  // Python rewrites the Z suffix and clamps the leap second before parsing.
  let normalized = value
    .strip_suffix('Z')
    .map_or_else(|| value.to_owned(), |stem| format!("{stem}+00:00"));
  let normalized = if normalized.as_bytes().get(17..19) == Some(b"60") {
    format!("{}59{}", &normalized[..17], &normalized[19..])
  } else {
    normalized
  };
  // A fractional second sits between the seconds and the offset.
  let mut tail = 19;
  if normalized.as_bytes().get(tail) == Some(&b'.') {
    tail += 1;
    while normalized.as_bytes().get(tail).is_some_and(u8::is_ascii_digit) {
      tail += 1;
    }
  }
  valid_date(&normalized[..10])
    && normalized.as_bytes()[10] == b'T'
    && valid_time(&normalized[11..19])
    && valid_offset(&normalized[tail..])
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn valid_url_table() {
    for url in [
      "https://example.invalid/skill",
      "ftp://example.invalid/file",
      "mailto:someone@example.invalid",
      "https://example.invalid:8080/skill",
      "https://[::1]:8080/skill",
    ] {
      assert!(valid_url(url), "{url} should be valid");
    }
    for url in [
      "relative/path",
      "ftp:/invalid",
      "https://example.invalid:99999/skill",
      "https://example.invalid/space here",
      "https://example.invalid/%zz",
      "https://",
      "http://:8080/skill",
      "//example.invalid/skill",
    ] {
      assert!(!valid_url(url), "{url} should be invalid");
    }
  }

  #[test]
  fn valid_rfc3339_table() {
    for stamp in [
      "2026-12-15T04:45:22Z",
      "2026-12-15T04:45:22.123456+05:30",
      "2026-12-15T23:59:60Z",
      "2028-02-29T00:00:00-00:00",
      "2026-12-15T04:45:22+00:60",
    ] {
      assert!(valid_rfc3339(stamp), "{stamp} should be valid");
    }
    for stamp in [
      "2026-02-30T00:00:00Z",
      "2026-12-15T24:00:00Z",
      "2026-12-15T04:45Z",
      "2026-12-15 04:45:22Z",
      "2026-12-15T04:45:22+24:00",
      "15-12-2026T04:45:22Z",
      "2026-02-29T00:00:00-00:00",
      "0000-01-01T00:00:00Z",
      "0000-01-01T00:00:00.5+00:00",
    ] {
      assert!(!valid_rfc3339(stamp), "{stamp} should be invalid");
    }
  }
}
