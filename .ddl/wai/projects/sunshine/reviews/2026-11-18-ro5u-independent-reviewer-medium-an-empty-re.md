---
reviews: sun-t2m-ro5u.md
verdict: fail
tags: [pipeline-run:tdd-ro5u-2026-11-18-sun-t2m-manifest-relations-section, pipeline-step:ro5u-review]
---

RO5U (independent reviewer): Medium — an empty `relations: []` array canonicalized differently from an absent section, so identical content produced different digests; Low — am_relations was declared advisory while its expression mandates refusals. Both fixed: [] canonicalizes as None with a regression test; kind amended to invariant. Vocabulary, dangling/self-edge refusals and canonical ordering judged sound.

