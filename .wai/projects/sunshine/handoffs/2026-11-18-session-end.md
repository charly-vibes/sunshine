---
date: 2026-11-18
project: sunshine
phase: research
---

# Session Handoff

## What Was Done

- sun-llk + sun-ea6 decided and landed as corpus amendments: descriptor owns
  episode text (new join-time `ai_episode_presence`), one record per claim with
  a primary span and full lineage.
- sun-e5v research pass: `antithesis/scratchbook/` verdict — no Hegel, no live
  property candidates.
- sun-acy: unused `proptest` dev-dependency removed (lock 78 -> 40 packages).
- sun-mqs: strict consumer implemented (`Manifest::parse_str`, duplicate-key
  scan, canonical bytes sorted by claim key, sha256 digest, render wiring),
  six anchor-manifest scenarios declared with 28 bound tests.
- Follow-ups filed: sun-dt2 (bajan export half), sun-yo5 (JSON Schema).
- Commits: 9309e18, 48bd976, e2cd16a, b524700, 2c3ca55, 322e2e3, 5d48a71,
  c0fd594, aee93c7. Not pushed.

## Key Decisions

- Episode presence is a join-time refusal, never parse-time (sun-llk).
- Multi-episode claims carry one primary span; lineage names every episode
  (sun-ea6).
- Manifest canonical form: `schema_version` + claims sorted by claim key,
  published field order, no whitespace, digest field excluded; sha256 with a
  `sha256:` prefix. Pinned by an independently computed golden vector.
- No Hegel in sunshine; revisit after sun-mqs/sun-30y with `static-engine`.
- `render()` parses and digest-verifies the manifest before its
  `E_UNIMPLEMENTED` stub.

## Gotchas & Surprises

- `pretender check --diff-only` ignores untracked files: a new file can pass
  the local gate and fail only after it is committed. Preview new files with
  `pretender check <paths>` before committing.
- `rustfmt` follows `mod` declarations: formatting `src/lib.rs` reformats
  `src/envelope.rs` too. Revert unrelated formatting churn.
- `wai add review` needs `--file <path> --reviews <filename> --verdict`.
- Pipeline approval is invalidated by any artifact created after it; re-run
  `wai pipeline approve` before the final `wai pipeline next`.

## What Took Longer Than Expected

- The first manifest implementation passed the local gate because the new file
  was untracked; the post-commit gate failure forced a module split into
  `src/lib.rs`, `src/manifest.rs`, `src/manifest/{evidence,strict_json}.rs` and
  integration tests under `tests/`.

## Open Questions

- Should NFC claim-key equality (p_claim_key_canon) add `unicode-normalization`,
  or stay in bajan until the exporter lands? Currently backlogged under sun-mkj.
- Does the relations section (sun-t2m) belong in the same schema version?

## Next Steps

1. `sun-30y` (P1, ready): join pipeline — manifest + descriptor -> anchored IR,
   including the sun-llk join-time episode-presence refusal and
   `ai_verbatim_text` span location.
2. Decide `sun-xgc` (zero-claim render), `sun-jml` (--out overwrite),
   `sun-qhc` (pdf annex carriage).
3. `sun-yo5`: publish the manifest JSON Schema and bind `p_schema_published`.
4. Six older pipeline runs are still at ship-close with empty approvals.