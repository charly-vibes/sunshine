---
tags: [pipeline-run:tdd-ro5u-2026-11-18-sun-30y-anchored-ir-join-pipeline, pipeline-step:quality-ledger]
---

QUALITY LEDGER sun-30y: Changed src/ir.rs (Descriptor + Ir + join), src/lib.rs, tests/ir_contract.rs, tests/ir_verbatim.rs, nine .espectacular/anchored-ir contracts, dependencies unicode-normalization/unicode-segmentation. Verified: cargo test 81; ratchet 67/35; just gates green. Review: RO5U Medium/Low all fixed. Risks: descriptor is a documented v1 projection of sunset's DSC; spans crossing adjacent order entries are reported unordered. Next: ship.
