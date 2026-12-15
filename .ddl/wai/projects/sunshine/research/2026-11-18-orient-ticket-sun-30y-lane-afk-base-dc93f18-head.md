---
tags: [pipeline-run:tdd-ro5u-2026-11-18-sun-30y-anchored-ir-join-pipeline, pipeline-step:orient]
---

ORIENT: ticket=sun-30y lane=afk base=dc93f18 (HEAD 91c7ce3, advanced by this session). files=specs/anchored-ir.md, src/ir.rs. In scope: ai_descriptor_required, ai_reading_order, ai_charrange_anchor, ai_verbatim_text, ai_deterministic_join, ai_unanchored, ai_no_semantics, ai_ir_schema, ai_episode_presence. Out of scope: ai_single_ir (backend trait, sun-jh6), descriptor full DSC (sunset owns it), rendering. Decision: v1 descriptor is a strict minimal projection (episodes + reading-order char spans); whitespace rule needs unicode-normalization + unicode-segmentation (added).
