---
tags: [pipeline-run:tdd-ro5u-2026-11-18-sun-jh6-render-and-audit-core, pipeline-step:quality-ledger]
---

QUALITY LEDGER sun-jh6. Changed: src/stamp.rs (RenderStamp, canonical bytes, atomic write with per-invocation exclusive temps), src/audit/mod.rs (drift classes, ordered report, identity/profile/unparseable refusals), src/lib.rs, tests/render_core.rs + tests/audit_core.rs, three render-contract contracts; backlog re-owned to the backend tickets. Verified: command=cargo test — 88 passed; command=python3 tools/gates/ah_check_ratchet.py --run-tests — 70 passed / 35 declared-undeclared; command=just gates — exit 0. Review: RO5U High (shared temp path) and all Medium/Low fixed. Risks: stamp embedding and audit round-trip land with the first backend; no fsync (atomicity against failed renders, not crash durability). Next: ship.
