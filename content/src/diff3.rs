//! Three-way (diff3) merge for save reconciliation (§3.6).
//!
//! `merge(base, current, mine)` combines the content the editor loaded
//! (`base`) with what is stored now (`current`) and what the editor
//! submitted (`mine`). Non-overlapping line edits auto-merge; overlapping
//! edits return [`Conflict`] so the caller can build the structured 409
//! (never dropping either side's text).

/// The two sides changed the same lines differently: the caller reports
/// a structured revision conflict (§3.6).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Conflict;

/// One side's edit against `base`: `base[start..end]` becomes
/// `replacement`.
#[derive(Debug)]
struct Edit<'a> {
  start: usize,
  end: usize,
  replacement: &'a [&'a str],
}

/// Line-based three-way merge over `\n`-normalized text.
///
/// # Errors
///
/// [`Conflict`] when both sides changed the same lines differently, or
/// when the inputs are too large to merge conservatively (fail closed —
/// the caller reports a revision conflict).
///
/// # Panics
///
/// Panics only if the sorted-edit invariants of the merge are broken
/// (unreachable: both edit scripts are produced in ascending order).
pub fn merge(base: &str, current: &str, mine: &str) -> Result<String, Conflict> {
  let base_lines: Vec<&str> = base.split('\n').collect();
  let current_lines: Vec<&str> = current.split('\n').collect();
  let mine_lines: Vec<&str> = mine.split('\n').collect();

  let current_matches = lcs_matches(&base_lines, &current_lines).ok_or(Conflict)?;
  let mine_matches = lcs_matches(&base_lines, &mine_lines).ok_or(Conflict)?;

  let current_edits = edits(&base_lines, &current_lines, &current_matches);
  let mine_edits = edits(&base_lines, &mine_lines, &mine_matches);

  let mut combined: Vec<Edit<'_>> = Vec::with_capacity(current_edits.len() + mine_edits.len());
  let mut mine_iter = mine_edits.into_iter().peekable();
  for edit in current_edits {
    while let Some(other) = mine_iter.peek() {
      if !ranks_before(other, &edit) {
        break;
      }
      combined.push(mine_iter.next().expect("peeked edit"));
    }
    match mine_iter.peek() {
      Some(other) if overlaps(&edit, other) => {
        let other = mine_iter.next().expect("peeked edit");
        if edit.start == other.start && edit.end == other.end && edit.replacement == other.replacement {
          combined.push(edit);
        } else {
          return Err(Conflict);
        }
      }
      _ => combined.push(edit),
    }
  }
  combined.extend(mine_iter);

  // Interleaving can still hide a mine-edit behind a merged current-edit:
  // verify pairwise overlap after the merge order is fixed.
  for (index, left) in combined.iter().enumerate() {
    for right in combined.iter().skip(index + 1) {
      if overlaps(left, right)
        && !(left.start == right.start && left.end == right.end && left.replacement == right.replacement)
      {
        return Err(Conflict);
      }
    }
  }

  let mut output: Vec<&str> = Vec::with_capacity(base_lines.len());
  let mut cursor = 0;
  for edit in &combined {
    output.extend_from_slice(&base_lines[cursor..edit.start]);
    output.extend_from_slice(edit.replacement);
    cursor = edit.end.max(edit.start);
  }
  output.extend_from_slice(&base_lines[cursor..]);
  Ok(output.join("\n"))
}

/// Whether `left` should be applied before `right` in the combined
/// order: by start, with pure insertions before replacements at the
/// same position.
fn ranks_before(left: &Edit<'_>, right: &Edit<'_>) -> bool {
  (left.start, left.end) < (right.start, right.end)
}

/// Whether two edits touch the same base lines. Empty ranges (pure
/// insertions) do not intersect other ranges by position, but two
/// insertions at the same point do collide with each other.
const fn overlaps(left: &Edit<'_>, right: &Edit<'_>) -> bool {
  if left.start == left.end && right.start == right.end {
    return left.start == right.start;
  }
  left.start < right.end && right.start < left.end
}

/// The edit script turning `base` into `side`, derived from the line
/// matches between them.
fn edits<'a>(base: &[&'a str], side: &'a [&'a str], matches: &[(usize, usize)]) -> Vec<Edit<'a>> {
  let mut edits = Vec::new();
  let mut base_cursor = 0;
  let mut side_cursor = 0;
  for &(base_index, side_index) in matches {
    if base_index > base_cursor || side_index > side_cursor {
      edits.push(Edit {
        start: base_cursor,
        end: base_index,
        replacement: &side[side_cursor..side_index],
      });
    }
    base_cursor = base_index + 1;
    side_cursor = side_index + 1;
  }
  if base_cursor < base.len() || side_cursor < side.len() {
    edits.push(Edit {
      start: base_cursor,
      end: base.len(),
      replacement: &side[side_cursor..],
    });
  }
  edits
}

/// Matching line pairs `(base_index, side_index)` in increasing order,
/// via common affixes plus an LCS over the remainder. `None` when the
/// remainder is too large to merge conservatively.
fn lcs_matches(base: &[&str], side: &[&str]) -> Option<Vec<(usize, usize)>> {
  let mut prefix = 0;
  while prefix < base.len() && prefix < side.len() && base[prefix] == side[prefix] {
    prefix += 1;
  }
  let mut base_end = base.len();
  let mut side_end = side.len();
  while base_end > prefix && side_end > prefix {
    let (base_prev, side_prev) = (base_end - 1, side_end - 1);
    if base[base_prev] != side[side_prev] {
      break;
    }
    base_end -= 1;
    side_end -= 1;
  }

  let mut matches: Vec<(usize, usize)> = (0..prefix).map(|index| (index, index)).collect();
  let middle_base = &base[prefix..base_end];
  let middle_side = &side[prefix..side_end];
  if middle_base.is_empty() || middle_side.is_empty() {
    // One side only inserted or deleted relative to the affixes.
  } else {
    // Fail closed on pathological inputs: the dynamic-programming table
    // stays bounded (1 Mi cells ≈ 4 MiB).
    let cells = middle_base.len().checked_mul(middle_side.len())?;
    if cells > 1_048_576 {
      return None;
    }
    let width = middle_side.len() + 1;
    let mut table = vec![0u32; (middle_base.len() + 1) * width];
    for (row, base_line) in middle_base.iter().enumerate().rev() {
      for (column, side_line) in middle_side.iter().enumerate().rev() {
        let index = row * width + column;
        table[index] = if base_line == side_line {
          table[(row + 1) * width + column + 1] + 1
        } else {
          table[(row + 1) * width + column].max(table[row * width + column + 1])
        };
      }
    }
    let (mut row, mut column) = (0, 0);
    while row < middle_base.len() && column < middle_side.len() {
      if middle_base[row] == middle_side[column] {
        matches.push((prefix + row, prefix + column));
        row += 1;
        column += 1;
      } else if table[(row + 1) * width + column] >= table[row * width + column + 1] {
        row += 1;
      } else {
        column += 1;
      }
    }
  }
  let suffix = base.len() - base_end;
  matches.extend((0..suffix).map(|offset| (base_end + offset, side_end + offset)));
  Some(matches)
}

#[cfg(test)]
mod tests {
  use super::merge;

  #[test]
  fn identical_inputs_merge_unchanged() {
    let text = "one\ntwo\nthree";
    assert_eq!(merge(text, text, text).expect("merge"), text);
  }

  #[test]
  fn non_overlapping_edits_auto_merge() {
    let base = "alpha\nbeta\ngamma\ndelta";
    let current = "alpha\nbeta changed\ngamma\ndelta";
    let mine = "alpha\nbeta\ngamma\nmine changed";
    let merged = merge(base, current, mine).expect("merge");
    assert_eq!(merged, "alpha\nbeta changed\ngamma\nmine changed");
  }

  #[test]
  fn one_side_only_takes_that_side() {
    let base = "one\ntwo\nthree";
    let mine = "one\ntwo\nthree\nfour";
    assert_eq!(merge(base, base, mine).expect("merge"), "one\ntwo\nthree\nfour");
    let deleted = "one\nthree";
    assert_eq!(merge(base, deleted, base).expect("merge"), deleted);
  }

  #[test]
  fn overlapping_edits_conflict() {
    let base = "alpha\nbeta\ngamma";
    let current = "alpha\nbeta from current\ngamma";
    let mine = "alpha\nbeta from mine\ngamma";
    assert!(merge(base, current, mine).is_err());
  }

  #[test]
  fn identical_overlapping_edits_dedupe() {
    let base = "alpha\nbeta\ngamma";
    let same = "alpha\nbeta same\ngamma";
    assert_eq!(merge(base, same, same).expect("merge"), same);
  }

  #[test]
  fn simultaneous_insertions_at_the_same_point_conflict_unless_identical() {
    let base = "one\ntwo";
    let current = "one\ninserted by current\ntwo";
    let mine = "one\ninserted by mine\ntwo";
    assert!(merge(base, current, mine).is_err());
    let identical = "one\ninserted\ntwo";
    assert_eq!(merge(base, identical, identical).expect("merge"), identical);
  }

  #[test]
  fn insertion_at_a_boundary_merges_before_the_replacement() {
    let base = "one\ntwo\nthree";
    let current = "one\ntwo replaced\nthree";
    let mine = "one\ninserted\ntwo\nthree";
    let merged = merge(base, current, mine).expect("merge");
    assert_eq!(merged, "one\ninserted\ntwo replaced\nthree");
  }

  #[test]
  fn newlines_round_trip() {
    let base = "one\ntwo\n";
    let mine = "one\ntwo\nthree\n";
    assert_eq!(merge(base, base, mine).expect("merge"), mine);
  }

  #[test]
  fn pathological_inputs_fail_closed() {
    let mut base_lines = Vec::new();
    let mut other_lines = Vec::new();
    for index in 0..1200 {
      base_lines.push(format!("base line {index} with some content"));
      other_lines.push(format!("other line {index} with some content"));
    }
    let base = base_lines.join("\n");
    let other = other_lines.join("\n");
    // 1200 × 1200 > 1 Mi cells: merge refuses instead of guessing.
    assert!(merge(&base, &base, &other).is_err());
  }
}
