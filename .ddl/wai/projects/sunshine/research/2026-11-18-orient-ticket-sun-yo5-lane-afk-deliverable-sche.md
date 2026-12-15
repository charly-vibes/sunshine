---
tags: [pipeline-run:tdd-ro5u-2026-11-18-sun-yo5-publish-the-manifest-json-schema, pipeline-step:orient]
---

ORIENT: ticket=sun-yo5 lane=afk. Deliverable: schema/anchor-manifest.schema.json + conformance tests binding p_schema_published. Decision: no new dependency; draft-07 schema interpreted by a small test-local validator (type/required/properties/additionalProperties/items/enum/oneOf/minItems/pattern), so publication and parser cannot drift. Out of scope: semantic claim-key reference checks (parser-level), relations rendering.
