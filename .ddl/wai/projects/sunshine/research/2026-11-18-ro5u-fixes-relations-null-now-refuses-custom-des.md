---
tags: [pipeline-run:tdd-ro5u-2026-11-18-sun-yo5-publish-the-manifest-json-schema, pipeline-step:fix-review]
---

RO5U-FIXES: relations:null now refuses (custom deserializer + relations_null_refuses bound in p-relations); schema pins the digest pattern and names parser-only checks; cross-checks extended to locator/provenance/relation and both evidence branches; chained $ref resolution with a hop limit; bad-digest rejection test. Verified: command=cargo test 88 passed; command=just gates exit 0.
