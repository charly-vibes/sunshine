---
tags: [pipeline-run:tdd-ro5u-2026-11-18-sun-mqs-anchor-manifest-schema-strict-parser, pipeline-step:ship-close]
---

QUALITY LEDGER sun-mqs.
Changed: src/manifest.rs (new: Manifest/Claim/EvidenceSpan/Locator/Provenance, StrictJson duplicate-key scan, strict parse_str + validate, canonical_bytes sorted by claim_key, sha256 computed_digest/verify_digest, 21 unit tests incl. an independently computed golden vector); src/main.rs (mod manifest; render reads, parses and digest-verifies the manifest before E_UNIMPLEMENTED; 4 render tests); .espectacular/anchor-manifest/{p-schema-version,p-strict-parse,p-claim-fields,p-semantic-locator,p-deterministic-export,p-digest}.toml (6 scenarios, 28 bound test names); tools/gates/ah-undeclared.txt (six declared lines pruned; p-claim-key-canon -> sun-mkj, p-relations -> sun-t2m, p-schema-published -> sun-yo5, p-status-filter -> sun-dt2, p-verbatim-span -> sun-30y + sun-dt2); beads sun-dt2 and sun-yo5 filed.
Verified: command=cargo test — 33 passed, 0 failed. command=just test-full — same suite, green. command=python3 tools/gates/ah_check_ratchet.py --run-tests — 28 passed, 49 declared-undeclared, no other findings. command=just gates — spk lint clean, ratchet OK, pretender green. No spec files changed, so no mirror regeneration was needed.
Review: RO5U independent reviewer pass; High H1 (evidence-span duplicate keys) fixed with a whole-document duplicate-key scan; Medium M1-M3 and Low L1-L5 all fixed in this change; none deferred.
Risks: NFC normalization for duplicate claim-key equality is not implemented (p_claim_key_canon stays with sun-mkj); a relations section is refused until sun-t2m; the canonical byte layout is pinned by tests but not yet by a published JSON Schema (sun-yo5); bajan's exporter does not yet emit this shape (sun-dt2); pre-existing dead-code warnings in src/main.rs/src/envelope.rs remain, out of scope.
Next: commit the ticket, close sun-mqs, export beads; then sun-30y (join pipeline) is unblocked.
