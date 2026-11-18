---
tags: [pipeline-run:tdd-ro5u-2026-11-18-sun-30y-anchored-ir-join-pipeline, pipeline-step:red]
---

RED: first verification run: cargo test failed with 'unresolved import sunshine::ir' in tests/ir_contract.rs + tests/ir_verbatim.rs (module not yet wired), then a borrow-after-move in corrupt_descriptor_refuses_naming_the_input; ah ratchet reported test-failing for anchor-manifest scenarios because the suite could not compile. Fixed by the implementer before green.
