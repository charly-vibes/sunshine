---
tags: [pipeline-run:tdd-ro5u-2026-11-18-sun-30y-anchored-ir-join-pipeline, pipeline-step:plan]
---

PLAN sun-30y: src/ir.rs public Descriptor (strict parse) + Ir (serializable published model: text, anchors with claim-key lists, unanchored, unordered) + join(). Span location normalizes both sides (NFC + whitespace collapse + trim) and maps matches back to verbatim char offsets; anchors fuse identical ranges and sort by (start, length, key); claims processed in key order. Tests in tests/ir_contract.rs (+ ir_verbatim.rs if needed) named for every declared scenario; contract TOMLs under .espectacular/anchored-ir/. Narrow: cargo test ir_; full: just test-full && just gates. Mirrors unchanged (no spec edit).
