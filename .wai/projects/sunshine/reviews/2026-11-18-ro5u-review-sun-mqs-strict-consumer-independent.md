---
reviews: sun-mqs-ro5u.md
verdict: fail
tags: [pipeline-run:tdd-ro5u-2026-11-18-sun-mqs-anchor-manifest-schema-strict-parser, pipeline-step:fix-review]
---

RO5U review — sun-mqs strict consumer (independent reviewer pass)

Verdict at review time: incorrect — one High strictness hole, several coverage gaps.

High
- H1 duplicate keys inside the hand-written evidence_span visitor were last-wins
  (serde's generated structs guard duplicates; the visitor did not). Evidence:
  {"state":"present","episode_id":"ep-1","text":"A","text":"B"} parsed to text B,
  and canonical_bytes/digest hashed only B.

Medium
- M1 the absent marker variant had zero tests (serialization, canonical bytes,
  exclusivity refusals all unverified).
- M2 digest test was self-referential (expected value from the code under test)
  and mutated only Claim::text; no golden vector pinned the byte layout.
- M3 E_CLAIM_KEY_INVALID, E_CLAIM_LINEAGE_EMPTY, E_LOCATOR_INVALID had no tests.

Low
- L1 canonical_bytes_are_stable_across_runs compared a pure function to itself.
- L2 refusals named the claim but not claims[i] or the blank locator component.
- L3 evidence_span unknown-field message listed only the present-variant fields.
- L4 render()'s new refusal surface (parse + digest) was untested.
- L5 production expect on the canonical serialization path undocumented.

Coverage judgement: genuinely covered — p_schema_version, p_strict_parse
(unknown fields, duplicate claim keys), p_claim_fields top level,
p_semantic_locator structural, p_deterministic_export ordering, p_digest
mechanism. Correctly deferred — p_claim_key_canon (sun-mkj), p_relations
(sun-t2m), p_status_filter (sun-dt2), p_verbatim_span (sun-30y + sun-dt2),
p_schema_published (sun-yo5).

