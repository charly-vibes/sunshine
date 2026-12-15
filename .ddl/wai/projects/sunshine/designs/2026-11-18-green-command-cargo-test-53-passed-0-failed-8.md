---
tags: [pipeline-run:tdd-ro5u-2026-11-18-sun-30y-anchored-ir-join-pipeline, pipeline-step:green]
---

GREEN: command=cargo test — 53 passed, 0 failed (8 ir_contract + 7 ir_verbatim + existing 38); command=python3 tools/gates/ah_check_ratchet.py --run-tests — 48 passed, 39 declared-undeclared, no other findings; command=just gates — exit 0 including pretender on src/ir.rs, src/main.rs, tests/ir_verbatim.rs. Changed: src/ir.rs (388), src/lib.rs (pub mod ir), tests/ir_contract.rs + tests/ir_verbatim.rs, nine .espectacular/anchored-ir TOMLs; backlog re-owned (nine declared, p-single-ir -> sun-jh6). Complexity: main/render helpers split, assert_schema_fields simplified.
