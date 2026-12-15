---
tags: [pipeline-run:tdd-ro5u-2026-11-18-sun-jh6-render-and-audit-core, pipeline-step:plan]
---

PLAN sun-jh6: src/stamp.rs (RenderStamp from inputs, canonical bytes, atomic_write + injected-failure seam), src/audit/mod.rs (DriftClass/Drift/DriftReport ordered; check_manifest_identity, check_profile, unparseable), src/lib.rs modules, tests/render_core.rs + tests/audit_core.rs, p-stamp/p-atomic-write/p-purity TOMLs. Full: cargo test && just gates.
