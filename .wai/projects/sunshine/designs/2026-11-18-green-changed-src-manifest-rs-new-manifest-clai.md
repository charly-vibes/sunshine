---
tags: [pipeline-run:tdd-ro5u-2026-11-18-sun-mqs-anchor-manifest-schema-strict-parser, pipeline-step:green]
---

GREEN: changed=src/manifest.rs (new: Manifest/Claim/EvidenceSpan/Locator/Provenance, strict parse_str, canonical_bytes sorted by claim_key, sha256 computed_digest/verify_digest), src/main.rs (mod manifest; render parses and verifies the manifest after the existence check so the strict parser is live and a tampered manifest never reaches a backend), .espectacular/anchor-manifest/{p-schema-version,p-strict-parse,p-claim-fields,p-semantic-locator,p-deterministic-export,p-digest}.toml, tools/gates/ah-undeclared.txt (six scenarios pruned; p-verbatim-span -> sun-30y/sun-dt2, p-status-filter -> sun-dt2, p-schema-published -> sun-yo5, p-claim-key-canon -> sun-mkj, p-relations -> sun-t2m). verified=cargo test 20 passed (14 new manifest tests); ah check --run-tests OK 20 passed / 49 declared-undeclared; just gates green incl. pretender. Remaining findings: pre-existing dead-code warnings in src/main.rs/src/envelope.rs (unused ok_envelope/EnvelopeKind import and variants) untouched as out of scope.

Verified: command=cargo test — 20 passed, 0 failed (14 new manifest tests). command=python3 tools/gates/ah_check_ratchet.py --run-tests — OK: 20 passed, 49 declared-undeclared, no other findings. command=just gates — spk lint clean, ratchet OK, pretender all green.
