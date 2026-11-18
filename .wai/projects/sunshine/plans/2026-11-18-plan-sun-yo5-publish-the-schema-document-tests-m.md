---
tags: [pipeline-run:tdd-ro5u-2026-11-18-sun-yo5-publish-the-manifest-json-schema, pipeline-step:plan]
---

PLAN sun-yo5: publish the schema document; tests/manifest_schema.rs validates golden + relations manifests, rejects unknown/missing fields, bad version, bad evidence span, coordinate locator; one test proves the schema's claim property set equals serde's emitted Claim fields; p-schema-published TOML binds eight tests. Full: cargo test && just gates.
