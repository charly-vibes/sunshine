---
tags: [pipeline-run:tdd-ro5u-2026-11-18-sun-mqs-anchor-manifest-schema-strict-parser, pipeline-step:quality-ledger]
---

RO5U-FIXES (all Critical/High fixed; every Medium fixed; Lows fixed except none deferred):
H1 — parse_str now re-reads the raw document as StrictJson, a visitor that refuses duplicate keys in any object at any depth before the typed model is built; EvidenceSpan also guards duplicate fields per arm. Test duplicate_json_keys_refuse (top-level and evidence text) + duplicate_evidence_field_refuses.
M1 — absent marker coverage: absent_marker_parses_and_canonicalizes, absent_marker_carrying_span_fields_refuses, absent_marker_missing_reason_refuses, unknown_field_in_evidence_span_refuses; bound under p_claim_fields and p_strict_parse.
M2 — golden vector (manifest text, canonical bytes, sha256 computed independently with Python json+hashlib) replaces the self-referential digest test; other_field_mutation_changes_digest now sweeps claim_key, status, text, evidence present text/episode, absent reason, lineage, locator scheme/selector, hedges, all three provenance fields, and claim removal.
M3 — whitespace_claim_key_refuses, empty_episode_lineage_refuses, blank_locator_component_refuses assert each code.
L1 — stability test re-parses an independently re-serialized document (BTreeMap key order) and compares canonical bytes to the golden literal.
L2 — refusals name claims[i] and the empty locator component.
L3 — evidence_span unknown-field message names the fields of both variants.
L4 — render tests: valid -> E_UNIMPLEMENTED, stale digest -> E_DIGEST_MISMATCH, unknown field -> E_MANIFEST_STRICT, directory -> E_MANIFEST_UNREADABLE.
L5 — canonical_bytes documents why serialization cannot fail and that a schema change must revisit the expect.
Verified: command=cargo test — 33 passed (31 unit + 2 fleet boundary), 0 failed. command=python3 tools/gates/ah_check_ratchet.py --run-tests — OK: 28 passed, 49 declared-undeclared. command=just gates — spk lint clean, ratchet OK, pretender green.
