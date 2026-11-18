---
tags: [pipeline-run:tdd-ro5u-2026-11-18-sun-t2m-manifest-relations-section, pipeline-step:quality-ledger]
---

QUALITY LEDGER sun-t2m: Changed src/manifest.rs (Relation, Manifest.relations, canonical ordering, refusals), specs/anchor-manifest.md + mirrors, tests/manifest_relations.rs (6 tests), p-relations contract. Verified: cargo test 81; ratchet 67/35; just gates exit 0. Risks: NFC claim-key equality still pending (sun-mkj); relations render only once backends land. Next: ship.
