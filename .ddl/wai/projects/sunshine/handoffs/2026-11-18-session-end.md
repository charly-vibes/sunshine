---
date: 2026-11-18
project: sunshine
phase: research
---

# Session Handoff

## What Was Done

- sun-30y: anchored-IR join pipeline (`src/ir.rs`) — strict v1 descriptor,
  join-time episode-presence refusal, verbatim text in descriptor order,
  NFC+whitespace span location mapped back to verbatim char ranges, fused
  claim-key anchors, published overlap order, typed unordered/unanchored
  records, `Ir::validate`/`parse_str`.
- sun-t2m: manifest relations section — closed vocabulary
  supports/contradicts, dangling/self-edge/null refusals, canonical ordering,
  empty list canonicalized as absent (golden digest unchanged).
- sun-yo5: published `schema/anchor-manifest.schema.json`, interpreted
  directly by `tests/manifest_schema.rs` (no new dependency).
- sun-jh6: render/audit core — seven-field stamp, canonical bytes,
  whole-or-nothing atomic writes with per-invocation exclusive temps, drift
  classes and deterministic report ordering, identity/profile/unparseable
  refusals.
- Commits: 170f44a, f3242e0, 0dddd67, 364b237, d56517f, 42f4907 (not pushed).

## Key Decisions

- Episode presence is a join-time refusal; the manifest parser never sees
  episode text.
- Span location applies NFC + whitespace collapse to both sides and maps back
  to verbatim char ranges; one episode is normalized once per join.
- Empty `relations: []` canonicalizes exactly like an absent section;
  `relations: null` refuses.
- Metadata-only writes are atomic via `<name>.<pid>.<counter>.tmp` with
  `create_new` and one retry; no fsync (failed-render atomicity, not crash
  durability).
- `p_stamp`'s embedding clause is deferred to the first backend; the contract
  description now states only the proven field/value behavior.

## Gotchas & Surprises

- `pretender check --diff-only` ignores untracked files: new files can pass
  locally and fail only after commit (hit twice this session). Preview with
  `pretender check <paths>`.
- Pretender's test role requires assertions inside the test function; helpers
  that assert leave `min_assertions 0`.
- Adding a contract TOML makes the ah ratchet treat the scenario as declared;
  a partially proven scenario cannot stay in the declared backlog.
- `wai pipeline next` runs `just gates`; a red gate rejects the step, and any
  artifact created after approval invalidates the approval.

## What Took Longer Than Expected

- Complexity-gate churn: file/function/cyclomatic limits forced module splits
  (`ir.rs`, `stamp.rs`) and repeated test-file compaction.

## Open Questions

- `sun-xgc`, `sun-jml`, `sun-qhc` decisions remain (design lane).
- NFC claim-key equality (`p_claim_key_canon`, sun-mkj) is still unimplemented.
- Descriptor is a documented v1 projection of sunset's DSC; the full DSC seam
  is not defined here.

## Next Steps

1. All four backends (md, html, org, pdf) and the cross-backend contracts are
   landed and green. Remaining backlog is roadmap-level: p_single_ir (the
   trait is the type-level guarantee; a mechanical test may not exist),
   p_new_backend (admission path), p_ship_bar (fuzz-scale totality), audit
   round-trip over generated suites, and NFC claim-key equality (sun-mkj).
2. Cross-repo P3s live in bajan: sun-dt2 (export status filter + span
   containment) and sun-4oe (proposal-import path).