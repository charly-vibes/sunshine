---
tags: [pipeline-run:tdd-ro5u-2026-11-16-sun-mkj-corpus-decisions-medium-tier, pipeline-step:ship-close]
---

DECISION sun-llk (CORR-002): descriptor owns episode text. The manifest carries episode ids only, so am_strict_parse no longer refuses absent-episode references; unknown fields and duplicate claim keys stay parse-time refusals. A new join-time invariant ai_episode_presence (specs/anchored-ir.md) refuses a join whose manifest names an episode the descriptor does not carry, naming the absent episode; refuse_absent_episode is a received->refused transition and p_episode_presence declares the scenario (backlog: sun-30y). Rationale: matches the sunset/bajan division, keeps manifests small, and the check sits where both inputs exist.
