---
tags: [pipeline-run:tdd-ro5u-2026-11-18-sun-yo5-publish-the-manifest-json-schema, pipeline-step:fix-review]
---

QUALITY LEDGER sun-yo5: Changed schema/anchor-manifest.schema.json, tests/manifest_schema.rs, p-schema-published.toml, plus the null-refusal in src/manifest.rs. Verified: cargo test 88; ratchet 70/35; just gates exit 0. Risks: schema cannot express duplicate-key/NFC/dangling checks (documented). Next: ship.
