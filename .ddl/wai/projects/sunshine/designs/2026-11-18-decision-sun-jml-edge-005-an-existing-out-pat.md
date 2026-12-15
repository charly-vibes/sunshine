---
tags: [pipeline-run:tdd-ro5u-2026-11-18-sun-jh6-render-and-audit-core]
---

DECISION sun-jml (EDGE-005): an existing --out path refuses without an explicit --force, before any write; the refusal class names the path and the remedy. Landed as rc_out_exists + p_out_exists in specs/render-contract.md and implemented in the CLI (--force flag, E_OUT_EXISTS, destination untouched), with fleet-boundary snapshots updated.
