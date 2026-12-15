---
tags: [pipeline-run:tdd-ro5u-2026-11-18-sun-mqs-anchor-manifest-schema-strict-parser, pipeline-step:green]
---

GREEN verification: command=cargo test (20 passed, 0 failed; 14 new manifest tests); command=python3 tools/gates/ah_check_ratchet.py --run-tests (OK: 20 passed, 49 declared-undeclared, no other findings); command=just gates (spk lint clean, ratchet OK, pretender green). Changed: src/manifest.rs (new strict model + canonical form + digest), src/main.rs (render parses and verifies the manifest), six .espectacular/anchor-manifest contracts, tools/gates/ah-undeclared.txt re-owned (p-verbatim-span -> sun-30y + sun-dt2, p-status-filter -> sun-dt2, p-schema-published -> sun-yo5, p-claim-key-canon -> sun-mkj, p-relations -> sun-t2m). Out of scope untouched: NFC key equality, join-time episode presence, export, artifact stamping.
