//! Typed frontmatter values and YAML 1.2 plain-scalar resolution.
//!
//! Only plain scalars resolve to non-string types, mirroring the Python
//! contract's pinned parser: quoted and block scalars stay strings, plain
//! dates and timestamps become `Date`/`DateTime`, and plain floats are
//! rejected as unsupported scalar types.

#[allow(unused_imports)]
#[rustfmt::skip]
use crate::__internal::prelude::*;
use super::common::{
  Error,
  Result,
};

// Bound radix conversion work independently of the frontmatter byte limit.
const MAX_INTEGER_DIGITS: usize = 4096;

/// A frontmatter value with its YAML-resolved type preserved.
///
/// Integers keep a canonical decimal string so values beyond `i128` do not
/// lose the Python parser's arbitrary-precision integers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TypedValue {
  /// A YAML null.
  Null,
  /// A YAML boolean.
  Bool(bool),
  /// A YAML integer in canonical decimal form.
  Int(String),
  /// A YAML date in ISO form.
  Date(String),
  /// A YAML timestamp in normalized ISO form.
  DateTime(String),
  /// A YAML string.
  Text(String),
  /// A YAML sequence.
  Seq(Vec<Self>),
  /// A YAML mapping with string keys, in source order.
  Map(Vec<(String, Self)>),
}

impl TypedValue {
  /// Look up a mapping field by key.
  #[must_use]
  pub fn get(&self, key: &str) -> Option<&Self> {
    match self {
      Self::Map(entries) => entries.iter().find(|(name, _)| name == key).map(|(_, value)| value),
      _ => None,
    }
  }

  /// Whether this mapping contains the key.
  #[must_use]
  pub fn contains(&self, key: &str) -> bool {
    self.get(key).is_some()
  }
}

/// Compare two values with YAML types distinguished, as the Python
/// contract does (notably `true` never equals `1`).
#[must_use]
pub fn typed_equal(left: &TypedValue, right: &TypedValue) -> bool {
  match (left, right) {
    (TypedValue::Map(a), TypedValue::Map(b)) => {
      a.len() == b.len()
        && a.iter().all(|(key, value)| {
          b.iter()
            .find(|(other, _)| other == key)
            .is_some_and(|(_, other)| typed_equal(value, other))
        })
    }
    (TypedValue::Seq(a), TypedValue::Seq(b)) => a.len() == b.len() && a.iter().zip(b).all(|(x, y)| typed_equal(x, y)),
    _ => left == right,
  }
}

/// Resolve a plain (unquoted) YAML scalar the way the pinned YAML 1.2
/// parser resolves it for this contract.
pub fn resolve_plain_scalar(raw: &str) -> Result<TypedValue> {
  match raw {
    "" | "~" | "null" | "Null" | "NULL" => return Ok(TypedValue::Null),
    "true" | "True" | "TRUE" => return Ok(TypedValue::Bool(true)),
    "false" | "False" | "FALSE" => return Ok(TypedValue::Bool(false)),
    _ => {}
  }
  if let Some(int) = parse_int(raw)? {
    return Ok(TypedValue::Int(int));
  }
  if is_float(raw) {
    return Err(Error::UnsupportedScalar { scalar_type: "float" });
  }
  if let Some(stamp) = parse_timestamp(raw) {
    return stamp;
  }
  Ok(TypedValue::Text(raw.to_owned()))
}

fn digits_value(digits: &str, radix: u32) -> Option<String> {
  let cleaned: String = digits.chars().filter(|c| *c != '_').collect();
  if cleaned.is_empty() {
    return None;
  }
  let mut decimal: Vec<u8> = vec![0];
  for ch in cleaned.chars() {
    let digit = ch.to_digit(radix)?;
    let mut carry = digit;
    for slot in &mut decimal {
      let total = u32::from(*slot) * radix + carry;
      *slot = (total % 10) as u8;
      carry = total / 10;
    }
    while carry > 0 {
      decimal.push((carry % 10) as u8);
      carry /= 10;
    }
  }
  while decimal.len() > 1 && *decimal.last().unwrap_or(&0) == 0 {
    decimal.pop();
  }
  if decimal.iter().all(|d| *d == 0) {
    return Some("0".to_owned());
  }
  Some(decimal.iter().rev().map(|d| (b'0' + d) as char).collect())
}

fn parse_int(raw: &str) -> Result<Option<String>> {
  // The pinned YAML 1.2 resolver strips underscores anywhere and accepts
  // only lowercase 0b, 0x, and 0o prefixes; a leading-zero decimal such as
  // 017 stays decimal.
  let (sign, body) = raw.strip_prefix('-').map_or_else(
    || raw.strip_prefix('+').map_or(("", raw), |rest| ("", rest)),
    |rest| ("-", rest),
  );
  if body.is_empty() {
    return Ok(None);
  }
  let (digits, radix) = body.strip_prefix("0b").map_or_else(
    || {
      body.strip_prefix("0x").map_or_else(
        || body.strip_prefix("0o").map_or((body, 10), |oct| (oct, 8)),
        |hex| (hex, 16),
      )
    },
    |binary| (binary, 2),
  );
  let mut count = 0;
  for digit in digits.chars().filter(|c| *c != '_') {
    if digit.to_digit(radix).is_none() {
      return Ok(None);
    }
    count += 1;
  }
  if count == 0 {
    return Ok(None);
  }
  if count > MAX_INTEGER_DIGITS {
    return Err(Error::IntegerDigitLimit);
  }
  let Some(magnitude) = digits_value(digits, radix) else {
    return Ok(None);
  };
  if magnitude == "0" {
    Ok(Some(magnitude))
  } else {
    Ok(Some(format!("{sign}{magnitude}")))
  }
}

fn is_float(raw: &str) -> bool {
  // The pinned YAML 1.2 float grammar: an optionally signed mantissa with
  // a dot, an exponent-only form, a leading-dot form whose exponent must
  // carry a sign, and the .inf/.nan spellings.
  let signed = raw.strip_prefix(['-', '+']).unwrap_or(raw);
  if matches!(signed, ".inf" | ".Inf" | ".INF") || matches!(raw, ".nan" | ".NaN" | ".NAN") {
    return true;
  }
  let digits_only = |text: &str| !text.is_empty() && text.chars().all(|c| c.is_ascii_digit() || c == '_');
  let exponent = |text: &str, sign_required: bool| -> bool {
    let digits = text.strip_prefix(['-', '+']);
    if sign_required && digits.is_none() {
      return false;
    }
    digits.unwrap_or(text).chars().all(|c| c.is_ascii_digit()) && !digits.unwrap_or(text).is_empty()
  };
  if let Some(rest) = signed.strip_prefix('.') {
    return match rest.split_once(['e', 'E']) {
      Some((mantissa, exp)) => digits_only(mantissa) && exponent(exp, true),
      None => digits_only(rest),
    };
  }
  let (mantissa, exp) = match signed.split_once(['e', 'E']) {
    Some((m, e)) => (m, Some(e)),
    None => (signed, None),
  };
  let Some((whole, fraction)) = mantissa.split_once('.') else {
    return exp.is_some_and(|e| digits_only(mantissa) && exponent(e, false));
  };
  if whole.is_empty() || !whole.starts_with(|c: char| c.is_ascii_digit()) {
    return false;
  }
  if !whole.chars().all(|c| c.is_ascii_digit() || c == '_') {
    return false;
  }
  let fraction_ok = fraction.chars().all(|c| c.is_ascii_digit() || c == '_');
  fraction_ok && exp.is_none_or(|e| exponent(e, false))
}

fn take_digits(bytes: &[u8], start: usize, count: usize) -> Option<u32> {
  let slice = bytes.get(start..start + count)?;
  if !slice.iter().all(u8::is_ascii_digit) {
    return None;
  }
  std::str::from_utf8(slice).ok()?.parse().ok()
}

fn valid_date(year: u32, month: u32, day: u32) -> bool {
  if !(1..=12).contains(&month) || day == 0 {
    return false;
  }
  let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
  let days = [31, if leap { 29 } else { 28 }, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
  day <= days[(month - 1) as usize]
}

const fn invalid_timestamp() -> Error {
  Error::UnsupportedScalar {
    scalar_type: "timestamp",
  }
}

fn parse_date(raw: &str) -> Option<String> {
  let bytes = raw.as_bytes();
  if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
    return None;
  }
  let year = take_digits(bytes, 0, 4)?;
  let month = take_digits(bytes, 5, 2)?;
  let day = take_digits(bytes, 8, 2)?;
  (year > 0 && valid_date(year, month, day)).then(|| raw.to_owned())
}

fn digit_run(text: &str, min: usize, max: usize) -> Option<u32> {
  if text.len() < min || text.len() > max || !text.chars().all(|c| c.is_ascii_digit()) {
    return None;
  }
  text.parse().ok()
}

const fn decrement_second(
  year: &mut u32,
  month: &mut u32,
  day: &mut u32,
  hour: &mut u32,
  minute: &mut u32,
  second: &mut u32,
) {
  if *second > 0 {
    *second -= 1;
    return;
  }
  *second = 59;
  if *minute > 0 {
    *minute -= 1;
    return;
  }
  *minute = 59;
  if *hour > 0 {
    *hour -= 1;
    return;
  }
  *hour = 23;
  if *day > 1 {
    *day -= 1;
    return;
  }
  if *month > 1 {
    *month -= 1;
  } else {
    *month = 12;
    *year -= 1;
  }
  let leap = *year % 4 == 0 && (*year % 100 != 0 || *year % 400 == 0);
  *day = [31, if leap { 29 } else { 28 }, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31][(*month - 1) as usize];
}

fn parse_timestamp(raw: &str) -> Option<Result<TypedValue>> {
  // Date-only form: the pinned resolver requires two-digit month and day.
  let bytes = raw.as_bytes();
  if bytes.len() == 10 && bytes[4] == b'-' && bytes[7] == b'-' {
    let shaped =
      take_digits(bytes, 0, 4).is_some() && take_digits(bytes, 5, 2).is_some() && take_digits(bytes, 8, 2).is_some();
    if shaped {
      return Some(parse_date(raw).map_or_else(|| Err(invalid_timestamp()), |date| Ok(TypedValue::Date(date))));
    }
    return None;
  }
  // Date-time form: one-or-two-digit month, day, and hour; a T, t, or
  // blank separator; two-digit minute and second; an optional fraction
  // and zone. A shaped value outside the calendar or clock ranges is a
  // construction failure in the pinned parser, not a string.
  let separator = raw.find(['T', 't', ' ', '\t'])?;
  let (date_part, mut rest) = raw.split_at(separator);
  rest = if rest.starts_with(['T', 't']) {
    &rest[1..]
  } else {
    rest.trim_start_matches([' ', '\t'])
  };
  let mut date_fields = date_part.split('-');
  let year = digit_run(date_fields.next()?, 4, 4)?;
  let month = digit_run(date_fields.next()?, 1, 2)?;
  let day = digit_run(date_fields.next()?, 1, 2)?;
  if date_fields.next().is_some() {
    return None;
  }
  let core_end = rest.find(['.', 'Z', '+', '-', ' ', '\t']).unwrap_or(rest.len());
  let mut time_fields = rest[..core_end].split(':');
  let hour = digit_run(time_fields.next()?, 1, 2)?;
  let minute = digit_run(time_fields.next()?, 2, 2)?;
  let second = digit_run(time_fields.next()?, 2, 2)?;
  if time_fields.next().is_some() {
    return None;
  }
  rest = &rest[core_end..];
  let mut micros: u32 = 0;
  if let Some(after_dot) = rest.strip_prefix('.') {
    let digits: String = after_dot.chars().take_while(char::is_ascii_digit).collect();
    let mut padded = format!("{digits:0<6}");
    padded.truncate(6);
    micros = padded.parse().ok()?;
    if digits.len() > 6 && digits.as_bytes()[6] > b'4' {
      micros += 1;
    }
    rest = &after_dot[digits.len()..];
  }
  let zone_text = rest.trim_start_matches([' ', '\t']);
  let zone = if zone_text.is_empty() {
    String::new()
  } else if zone_text == "Z" {
    "+00:00".to_owned()
  } else {
    let negative = zone_text.starts_with('-');
    let digits = zone_text.strip_prefix(['+', '-'])?;
    let (zone_hour_text, zone_minute_text) = match digits.split_once(':') {
      Some((h, m)) => (h, m),
      None => (digits, "0"),
    };
    let zone_hour = digit_run(zone_hour_text, 1, 2)?;
    let zone_minute = if zone_minute_text == "0" {
      0
    } else {
      digit_run(zone_minute_text, 2, 2)?
    };
    let total = zone_hour * 60 + zone_minute;
    if total >= 24 * 60 {
      return Some(Err(invalid_timestamp()));
    }
    format!(
      "{}{:02}:{:02}",
      if negative { "-" } else { "+" },
      total / 60,
      total % 60
    )
  };
  let (mut year, mut month, mut day, mut hour, mut minute, mut second) = (year, month, day, hour, minute, second);
  if year == 0 || !valid_date(year, month, day) || hour > 23 || minute > 59 || second > 59 {
    return Some(Err(invalid_timestamp()));
  }
  if micros > 999_999 {
    micros = 0;
    decrement_second(&mut year, &mut month, &mut day, &mut hour, &mut minute, &mut second);
  }
  let fraction = if micros == 0 {
    String::new()
  } else {
    format!(".{micros:06}")
  };
  Some(Ok(TypedValue::DateTime(format!(
    "{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}{fraction}{zone}"
  ))))
}

#[cfg(test)]
mod tests {
  use super::{
    TypedValue,
    resolve_plain_scalar,
    typed_equal,
  };

  #[test]
  fn resolves_typed_scalars() {
    assert_eq!(resolve_plain_scalar("true").unwrap(), TypedValue::Bool(true));
    assert_eq!(resolve_plain_scalar("1").unwrap(), TypedValue::Int("1".into()));
    assert_eq!(resolve_plain_scalar("-12").unwrap(), TypedValue::Int("-12".into()));
    assert_eq!(resolve_plain_scalar("0x10").unwrap(), TypedValue::Int("16".into()));
    assert_eq!(
      resolve_plain_scalar("2026-12-04").unwrap(),
      TypedValue::Date("2026-12-04".into())
    );
    assert_eq!(resolve_plain_scalar("~").unwrap(), TypedValue::Null);
    assert_eq!(resolve_plain_scalar("note").unwrap(), TypedValue::Text("note".into()));
    assert!(matches!(
      resolve_plain_scalar("1.5"),
      Err(super::super::common::Error::UnsupportedScalar { .. })
    ));
    assert!(!typed_equal(&TypedValue::Bool(true), &TypedValue::Int("1".into())));
    assert!(!typed_equal(
      &resolve_plain_scalar("2026-12-04").unwrap(),
      &TypedValue::Text("2026-12-04".into())
    ));
  }

  #[test]
  fn invalid_timestamps_are_rejected() {
    for raw in ["2026-02-30", "0000-01-01", "2026-01-01T24:00:00", "2026-01-01 01:60:00"] {
      assert!(
        matches!(
          resolve_plain_scalar(raw),
          Err(super::super::common::Error::UnsupportedScalar { .. })
        ),
        "{raw}"
      );
    }
  }

  #[test]
  fn resolver_edge_forms_match_the_pinned_parser() {
    assert_eq!(resolve_plain_scalar("0b101").unwrap(), TypedValue::Int("5".into()));
    assert_eq!(resolve_plain_scalar("_1").unwrap(), TypedValue::Int("1".into()));
    assert_eq!(resolve_plain_scalar("1__0").unwrap(), TypedValue::Int("10".into()));
    assert_eq!(resolve_plain_scalar("017").unwrap(), TypedValue::Int("17".into()));
    assert_eq!(resolve_plain_scalar("0X10").unwrap(), TypedValue::Text("0X10".into()));
    assert!(matches!(
      resolve_plain_scalar("1e3"),
      Err(super::super::common::Error::UnsupportedScalar { .. })
    ));
    assert_eq!(
      resolve_plain_scalar("2026-1-5\t1:02:03+5").unwrap(),
      TypedValue::DateTime("2026-01-05T01:02:03+05:00".into())
    );
    assert_eq!(
      resolve_plain_scalar("2026-01-05 01:02:03.1234567Z").unwrap(),
      TypedValue::DateTime("2026-01-05T01:02:03.123457+00:00".into())
    );
  }

  #[test]
  fn hexadecimal_letters_compare_as_integers() {
    let hex = resolve_plain_scalar("0xff").unwrap();
    assert_eq!(hex, TypedValue::Int("255".into()));
    assert!(typed_equal(&hex, &resolve_plain_scalar("255").unwrap()));
    assert_eq!(resolve_plain_scalar("-0xAB").unwrap(), TypedValue::Int("-171".into()));
  }

  #[test]
  fn integer_conversion_is_bounded_and_invalid_scalars_remain_text() {
    let at_limit = "9".repeat(super::MAX_INTEGER_DIGITS);
    assert_eq!(resolve_plain_scalar(&at_limit).unwrap(), TypedValue::Int(at_limit));
    let oversized = "9".repeat(super::MAX_INTEGER_DIGITS + 1);
    assert!(matches!(
      resolve_plain_scalar(&oversized),
      Err(super::super::common::Error::IntegerDigitLimit)
    ));
    let text = format!("{oversized}z");
    assert_eq!(resolve_plain_scalar(&text).unwrap(), TypedValue::Text(text));
  }
}
