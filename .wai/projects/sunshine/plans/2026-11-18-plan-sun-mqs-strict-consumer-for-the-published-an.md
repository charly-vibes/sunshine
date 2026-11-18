---
tags: [pipeline-run:tdd-ro5u-2026-11-18-sun-mqs-anchor-manifest-schema-strict-parser, pipeline-step:plan]
---

PLAN sun-mqs: strict consumer for the published anchor manifest.
Behavior: Manifest::parse_str validates schema_version against SUPPORTED_SCHEMA_VERSIONS (refusal names the supported set), refuses unknown fields and duplicate claim keys (sun-llk removed absent-episode from parse time), enforces the exact claim field set with a nonempty lineage, and models locators as scheme + selector strings (a coordinate payload cannot parse). canonical_bytes sorts claims by claim_key and serializes schema_version+claims without the digest field; content_digest is sha256 over those bytes; verify_digest compares. render() parses the manifest after the existence check so the parser is live.
Out of scope: relations (sun-t2m), export (bajan), NFC claim-key equality (p_claim_key_canon), absent-episode refusal (join-time, sun-30y), artifact stamping (render-contract), JSON Schema publication.
Test-first: .espectacular/anchor-manifest/{p-schema-version,p-strict-parse,p-claim-fields,p-semantic-locator,p-deterministic-export,p-digest}.toml pointing at unit tests in src/manifest.rs; declared scenarios pruned from tools/gates/ah-undeclared.txt, remaining backlog re-owned (p-verbatim-span -> sun-30y, p-status-filter/p-schema-published -> follow-up tickets, p-claim-key-canon -> sun-mkj, p-relations -> sun-t2m).
Narrow: cargo test manifest:: ; gate: ah check --run-tests ; full: just test-full && just gates.
Files: src/manifest.rs (new), src/main.rs, .espectacular/anchor-manifest/*.toml, tools/gates/ah-undeclared.txt.
