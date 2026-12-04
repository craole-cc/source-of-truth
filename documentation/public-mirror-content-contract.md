# Public Mirror Content Contract

Status: experimental, not enforced. The public-only helper still does not compare prepared Markdown content. Do not
use this candidate as evidence that a prepared mirror preserves Markdown contents.

The unintegrated candidate is `build/public-mirror-content-contract.py`; run its synthetic tests with
`nix develop -c sh tests/public-mirror-content-contract.sh`. The locked nixpkgs environment provides ruamel.yaml
0.19.1. It rejects YAML aliases, anchors, tags, directives, document markers and every `#` in frontmatter, including
literal hashes. It rejects duplicate keys, unsupported types and oversized, overly deep or overly complex frontmatter.
It compares typed values, checks a proposed restricted permalink grammar and detects collisions across classified source
notes. Its newline and permalink rules are hypotheses, not evidence of Basic Memory compatibility. Its APIs do not
yet implement the existing verifier's descriptor-backed stable reads, shared byte budget or deadline. Missing parser
dependencies fail at import. Do not connect it to the mirror helper until those gaps and the checks below are resolved.
The per-file comparison and snapshot collision check are separate experimental functions; calling either alone does not
verify a snapshot. The candidate has no standalone verification command.

The synthetic suite audits the 25 public sample Markdown files: 19 parse within the candidate's source subset; the six
`_templates/` paths are outside its permalink grammar and their placeholder frontmatter fails parsing. This audit does
not compare prepared output or exercise arbitrary external entries and skill bundles. A disposable Basic Memory helper
attempt timed out after 120 seconds without captured output; it did not establish writer compatibility. Terra reviewed
the candidate independently; anchor, directive and collision-fixture issues were corrected. The next implementer
must verify actual prepared files and the supported Basic Memory version before proposing integration.

On 2026-12-04, a later trial outside the restricted sandbox used Basic Memory 1.0.0 and the public-only helper with a
disposable Git copy of the committed public sample. Preparation and serving each indexed 25 notes with zero failures.
Per-file candidate comparison accepted 19 prepared notes; the six templates failed parsing on placeholder frontmatter.
A separate run showed those six prepared templates were byte-for-byte unchanged. This does not establish that they are
excluded from the index or that their permalinks cannot collide. Both temporary vaults and generated state were removed.
The helper did not run the candidate: whole-snapshot collision handling, bounded integration and standalone dependency
provisioning remain open.

## Candidate Acceptance Boundary

The verifier should fail before serving-index preparation unless every Markdown file meets a documented contract.
The smallest safe starting point is byte equality with the pinned source, using the existing bounded, stable file
reads and shape checks. Byte equality proves only equality at verification time; it does not prove uniqueness of
permalinks, correct indexing, or protection from later mutation. It would reject normal preparations: all 25 tracked
public sample-vault Markdown files lack an explicit `permalink` line, and Basic Memory added one in the recorded
samples.
Do not enable this restriction as the only accepted case without resolving that compatibility loss.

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
3. Body comparison permits only individually specified transformations. CRLF to LF and removal of a single final LF
   are candidates, subject to fixtures demonstrating no change to Markdown meaning. Leading whitespace, trailing
   spaces, extra blank lines, and other body changes remain significant. In particular, never use `strip()` to decide
   equivalence. Define the blank line after the closing fence separately from the body and test the writer's separator
   before allowing any change to it.
4. The expected permalink is derived from a documented, version-bound path subset. An initial candidate is lowercase
   ASCII alphanumeric components separated by single hyphens and an exact `.md` suffix, with the `sot-fixtures` project
   prefix under the current helper's defaults. Verify that proposal with the actual helper. The sample `_templates/`
   path is outside this grammar. Compare all generated and explicit
   permalinks across the complete snapshot, including unchanged notes. Reject collisions and ambiguous paths rather
   than accepting a generated suffix. If any note cannot be classified, fail the uniqueness check. An explicit
   permalink can collide with a generated one. Case, Unicode,
   punctuation and alternate extensions require tests before support.
5. Preserve the existing per-file, total-byte, path, entry and deadline limits, and add parser-specific limits before
   allocating or recursively traversing data. Tests must include malformed and adversarial inputs and changed files
   during reads. The result remains a point-in-time check.

This is a proposed contract, not a specification of every Basic Memory transformation. The implementer must verify
the selected Basic Memory version and the actual helper invocation with synthetic fixtures before enabling it. Test
the sample vault's entry shapes and skill bundles as well as external-vault cases. Report unsupported cases as such;
do not change canonical vault entries to make the verifier pass.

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
reasons to exclude those cases from an initial implementation. These probes establish neither a comprehensive parser
test suite nor compatibility with every supported entry. Next, an implementer should pin and test a strict parser,
write executable acceptance and rejection fixtures for the boundary above, and exercise the actual public-only helper
with synthetic entries before integrating enforcement.
