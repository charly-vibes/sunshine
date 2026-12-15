---
tags: [pipeline-run:tdd-ro5u-2026-11-18-sun-mqs-anchor-manifest-schema-strict-parser, pipeline-step:ship-close]
---

SHIP addendum: commit aee93c7 (refactor: split the manifest consumer under the complexity gate). The first committed shape violated pretender (file_lines 907 > 400, function_lines 84/54/66 > 40); pretender's --diff-only mode had ignored the untracked new files, so the violation appeared only after commit. Split into src/lib.rs + src/manifest.rs + manifest/{evidence,strict_json}.rs with tests moved to tests/{common,manifest_contract,manifest_canonical}; behavior unchanged. Verified after the split: command=cargo test — 33 passed; command=python3 tools/gates/ah_check_ratchet.py --run-tests — 28 passed / 49 declared-undeclared; command=just gates — green including pretender on every new file. src/envelope.rs formatting drift reverted (untouched).
