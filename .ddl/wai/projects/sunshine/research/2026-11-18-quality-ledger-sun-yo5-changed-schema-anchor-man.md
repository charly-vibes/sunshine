---
tags: [pipeline-run:tdd-ro5u-2026-11-18-sun-yo5-publish-the-manifest-json-schema, pipeline-step:quality-ledger]
---

QUALITY LEDGER sun-yo5. Changed: schema/anchor-manifest.schema.json (draft-07, closed records, evidence oneOf, digest pattern, optional relations, parser-only checks documented), tests/manifest_schema.rs (396 lines, schema-interpreting validator, 11 tests), p-schema-published contract, relations:null refusal in src/manifest.rs. Verified: command=cargo test — 88 passed; command=python3 tools/gates/ah_check_ratchet.py --run-tests — 70 passed / 35 declared-undeclared; command=just gates — exit 0. Review: RO5U M1/M2/L1/L2 fixed. Risks: schema cannot express duplicate-key/NFC/dangling checks (documented). Next: ship.
