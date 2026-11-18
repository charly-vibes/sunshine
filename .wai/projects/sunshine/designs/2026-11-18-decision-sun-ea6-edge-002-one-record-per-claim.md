---
tags: [pipeline-run:tdd-ro5u-2026-11-16-sun-mkj-corpus-decisions-medium-tier, pipeline-step:ship-close]
---

DECISION sun-ea6 (EDGE-002): one record per claim with a designated primary locator. am_claim_fields now states that a claim grounded in several episodes exports one record whose evidence_span and locator are its primary support and whose episode lineage names every supporting episode; per-episode span lists are not part of this schema version. p_claim_fields gained the multi-episode case. Rationale: one claim is one record, lineage stays provenance, and per-episode tuples can layer later as an optional field without breaking the seam.
