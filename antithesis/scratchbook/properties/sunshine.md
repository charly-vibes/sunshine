# Evidence trail — sunshine

Read at commit `856cf97611454279f13046825452d6856052e3ae` (2026-11-18), working
tree carrying the sun-llk/sun-ea6 corpus amendment.

## Executable surface

- `src/main.rs:75-106` — `render`: rejects formats outside
  `["pdf","md","org","html"]` (`:82`), rejects a missing manifest (`:91`), then
  returns `E_UNIMPLEMENTED` (`:99`). No manifest is ever parsed.
- `src/main.rs:107-120` — `audit`: rejects a missing `--against` manifest, then
  returns `E_UNIMPLEMENTED` (`:116`). No artifact is ever parsed.
- `src/envelope.rs` — envelope constants, `EnvelopeKind`, `Envelope`,
  `WeaveError` with non-empty remediation, `ok_envelope`. Pure, no I/O.
- `src/main.rs:122-140` — two unit tests: unknown format refusal, missing
  manifest refusal.
- `src/envelope.rs` tests — envelope shape, error remediation non-empty.
- `tests/fleet_boundary_static.rs` — `p_claim_owner` (CLI surface exposes no
  claim mutation; `--manifest` is the only claim input) and `p_geometry_owner`
  (no PDF text-extraction/OCR dependency; exact render input surface), checked
  against `Cargo.lock` and a checked-in dependency snapshot.

`cargo test` at this tree: 6 passed, 0 failed.

## Why the corpus properties are not runnable evidence

- `specodelic/{anchor-manifest,anchored-ir,audit-contract,fleet-boundaries,render-backends,render-contract}_props.rs`
  contain generated `proptest!`/`#[test]` blocks whose bodies are
  `todo_predicate!(...)` (69 call sites). They are not modules of the crate, so
  `cargo test` never compiles them, and wiring them would panic on execution.
- `spec_gen::tooltips()` / `spec_gen::formatting()` / `spec_gen::only()` /
  `spec_gen::bearing()` referenced by two generated blocks do not exist in this
  repo; the generators were never translated.
- `ah check` reports 5 scenarios with contracts and 55 declared-undeclared
  (ratchet backlog owned by sun-mqs, sun-30y, sun-jh6 and the backend tickets).

## Proptest audit

- `Cargo.toml:17` declares `proptest = "1"` under `[dev-dependencies]`.
- `cargo tree -i proptest` resolves exactly one reverse edge: the `sunshine`
  package itself. No source or test file imports it.
- Consequently `Cargo.lock` and `tests/fleet_boundary_deps.txt` carry
  `proptest`, `rand`, `rand_core`, `rand_xorshift`, `rusty-fork`, `tempfile`,
  `wait-timeout`, `quick-error`, `bit-set`, `bit-vec`, `unarray`, `fnv`, and
  `fastrand` only because of that unused dev-dependency.

## Hegel fit

- Every invariant above needs an input domain that does not exist yet. The live
  surface varies over four fixed strings and two path-existence outcomes.
- A Hegel dependency would add a native engine build (`libhegel`) and, per the
  2026-11-16 evaluation, either an out-of-band nested cargo build or
  `static-engine`'s ~17 extra crates — measurable build cost with no property
  to pay it back.
- Predicted status for all future candidates: **red** (unimplemented). No
  candidate can be green until sun-mqs/sun-30y land.

## Recommendation

No Hegel; remove the dead `proptest` dev-dependency (sun-acy); re-evaluate
Hegel once the manifest parser, canonical serializer/digest, and join pipeline
exist, with in-process tests over a published library surface.