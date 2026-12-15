---
tags: [pipeline-run:tdd-ro5u-2026-11-18-sun-30y-anchored-ir-join-pipeline, pipeline-step:fix-review]
---

RO5U-FIXES: canonical_relations treats [] as None (empty relations now match the absent digest, with a test); per-episode Normalized cache threaded through join/place_claim/place_present; UNANCHORED_ABSENT constant with prose moved to Unanchored.detail; Ir::validate + Ir::parse_str rejecting inverted/out-of-bounds/keyless anchors; four descriptor refusal tests; Unordered field set pinned; am_relations kind amended advisory->invariant. Verified: command=cargo test 81 passed; command=python3 tools/gates/ah_check_ratchet.py --run-tests 67 passed / 35 declared-undeclared; command=just gates exit 0; pretender green on every changed/new file.
