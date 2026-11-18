---
tags: [pipeline-run:tdd-ro5u-2026-11-18-sun-yo5-publish-the-manifest-json-schema, pipeline-step:red]
---

RED: first verification run flagged the six schema tests as min_assertions 0 (assertions hidden in helpers) and the p-schema-published backlog line as stale. Fixed by asserting on helper return values and pruning the baseline line.
