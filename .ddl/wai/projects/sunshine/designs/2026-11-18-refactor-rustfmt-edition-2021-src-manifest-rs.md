---
tags: [pipeline-run:tdd-ro5u-2026-11-18-sun-mqs-anchor-manifest-schema-strict-parser, pipeline-step:refactor]
---

REFACTOR: rustfmt --edition 2021 src/manifest.rs (only the new file; the pre-existing fmt drift in envelope.rs/main.rs/tests was left alone as unrelated). No behavior change, no renames. Verified: command=cargo test — 20 passed, 0 failed. command=just gates — spk lint clean, ratchet OK, pretender green. command=cargo fmt --check — zero diffs reported for src/manifest.rs.
