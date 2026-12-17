---
id: fact-public-mirror-content-contract
type: fact
title: Public Mirror Content Contract
created: 2026-12-15
modified: 2026-12-15
author: manual
source_tool: manual
visibility: internal
lifecycle: active
tags: [documentation]
---

# Public Mirror Content Contract

Status: enforced by `build/verify-public-archive.py --prepared-shape`. Run the public-only helper inside the declared
Nix environment so its `python3` has the pinned `ruamel.yaml` parser: `nix develop -c sh build/agent-mirror.sh
--public-only ...`. The helper checks the parser dependency before starting Basic Memory and fails closed if it is
missing. Run the synthetic suite with `nix develop -c sh tests/public-mirror-content-contract.sh`; it now runs the
Rust contract tests for the `sot-xtask` binary `public-mirror-content-contract`: unit tests for the frontmatter
parser, typed-value resolution, comparison, and document handling, plus a CLI audit of the sample vault. The
archive runtime is unchanged. The verifier and its callers still use the Python implementation until that caller is
ported and verified separately; the Rust suite replaces the synthetic tests only and does not establish runtime parity.

The contract compares Markdown while the verifier opens each file relative to its pinned directory descriptor, rejects
symlinks and hard links, checks the file identity and timestamps before and after reading, enforces a 16 MiB parser
limit, shares the existing total-byte budget, and checks the overall deadline before and after parsing. The deadline
does not interrupt a parser already running. It rejects duplicate YAML keys, aliases,
anchors, tags, directives, document markers, comments, unsupported types, non-string mapping keys, and excessive YAML
depth or node counts. Typed frontmatter values must remain unchanged; only the exact generated permalink may be added.
Body comparison permits source CRLF to prepared LF and removal of one final LF. Other whitespace changes fail.

Every Markdown entry must have a classifiable source permalink, either explicit or derived from the constrained path
grammar. The verifier rejects duplicate generated and explicit values in its source-derived permalink map. This does not
establish Basic Memory index uniqueness. For source files under `public/_templates/`, the verifier maps a constrained
`_templates/<slug>.md` path to `templates/<slug>`; actual index collision behavior remains unverified. The six
repository templates contain placeholder YAML and were byte-for-byte unchanged by the recorded preparation, so exact
equality is accepted; any changed template fails. Placeholder-aware parsing exists only to classify those source
template permalinks. Valid external template frontmatter and explicit permalinks are parsed and included in collision
checks; unclassifiable templates fail closed.

On 2026-12-04, Basic Memory 1.0.0 prepared the 25-file public sample: 19 notes received the observed permalink/body
normalizations and six templates stayed byte-identical. Synthetic tests cover accepted normalization, changed-template
rejection, explicit/generated and template permalink collisions, malformed YAML, size limits, and file mutation during
reads. This verifies content at comparison time; it does not prove indexing correctness or protect against later writes.

## Candidate Acceptance Boundary

The verifier fails before serving-index preparation when a Markdown document falls outside the supported subset.
Byte-identical files are accepted as unchanged, then still classified for snapshot permalink collisions. Equality proves
only that bytes matched at verification time; it does not prove indexing correctness or prevent later mutation.

For changed files, a candidate extension must require all of the following, and reject anything outside the supported
subset rather than guess:

1. Both documents have UTF-8, well-formed frontmatter mappings; every original field and its typed value is preserved.
   The only new field is the exact expected generated permalink. No-frontmatter insertion and changes to an existing
   permalink are unsupported until separately specified and tested.
2. A pinned parser rejects duplicate keys at every depth, aliases, merge keys, explicit tags, unsupported scalar types,
   non-string mapping keys, and excessive nesting, nodes and frontmatter bytes. Comparison distinguishes booleans,
   integers, strings and other admitted types. Parser errors, missing dependencies and limit exhaustion fail closed.
   Dates and timestamps need an explicit policy matching supported entries; converting arbitrary YAML to strings is not
   sufficient. Semantic equality alone discards comments and other YAML syntax that could carry unverified text. The
   contract must also constrain the prepared serialization or reject such syntax. A parser must be available in both
   the declared environment and the standalone helper runtime.
3. Body comparison permits only individually specified transformations. Source CRLF to prepared LF and removal of a
   single final LF are supported. Leading whitespace, trailing
   spaces, extra blank lines, and other body changes remain significant. In particular, never use `strip()` to decide
   equivalence. Define the blank line after the closing fence separately from the body and test the writer's separator
   before allowing any change to it.
4. The expected permalink is derived from a documented, version-bound path subset. It uses lowercase
   ASCII alphanumeric components separated by single hyphens and an exact `.md` suffix, with the `sot-fixtures` project
   prefix under the current helper's defaults. The constrained `_templates/` component maps to `templates` as observed
   with Basic Memory 1.0.0. Compare all generated and explicit
   permalinks across the complete snapshot, including unchanged notes. Reject collisions and ambiguous paths rather
   than accepting a generated suffix. If any note cannot be classified, fail the uniqueness check. An explicit
   permalink can collide with a generated one. Case, Unicode,
   punctuation and alternate extensions require tests before support.
5. Preserve the existing per-file, total-byte, path, entry and deadline limits, and add parser-specific limits before
   allocating or recursively traversing data. Tests must include malformed and adversarial inputs and changed files
   during reads. The result remains a point-in-time check.

This is a narrow contract, not a specification of every Basic Memory transformation. The next implementer should add
fixtures before extending accepted normalization or path rules. Do not change canonical vault entries to make the
verifier pass.

## Synthetic Probe Results

On 2026-12-04, the installed Basic Memory executable reported version 1.0.0; its Python environment contained PyYAML
6.0.4. In a disposable in-process probe, its `SimpleSafeLoader` accepted `a: 1` followed by `a: 2` as `{'a': 2}`,
rejected an alias and an unknown tag, and resolved `true`, `1` and `2026-12-04` to boolean, integer and date values.
Python regards `True == 1` as true, so plain container equality is insufficient. The repository's `nix develop`
Python could not import `yaml`; the installed executable's dependency is not a pinned verifier dependency.

The same installed version's `generate_permalink` mapped each of `public/a b.md` and `public/a-b.md` to `public/a-b`,
each of `public/note.md` and `public/note.markdown` to `public/note`, and each of `public/A.md` and `public/a.md` to
`public/a`. The helper's full generated permalink and collision suffix behavior require separate end-to-end tests.
Applying Python `strip()` to synthetic bodies removed leading indentation, trailing spaces and a leading blank line
respectively. Those transformations cannot be treated as content equivalence merely because a normalizer
performs them.

The independent review inspected the installed normalizer and identified collision suffixes and body stripping as
reasons to exclude those cases from the initial implementation. These historical probes establish neither a
comprehensive parser test suite nor compatibility with every entry. The strict parser, acceptance and rejection
fixtures, and helper enforcement were subsequently integrated as described above. Extend the contract only with
additional fixtures and review; no action on the historical probe is required.
