---
tags: [pipeline-run:tdd-ro5u-2026-11-18-sun-jh6-render-and-audit-core, pipeline-step:fix-review]
---

RO5U-FIXES: per-invocation exclusive temp names (pid+counter, create_new, retry-once) with a distinct-temp test; p_stamp description narrowed; stamp-bytes purity test; partial-write cleanup and rename-failure tests; drift sort key (class,key,field,expected,actual) with a tie test; 64-byte whole-replacement seed; atomic_write_with doc(hidden) test seam. Verified: command=cargo test 88 passed; command=just gates exit 0.
