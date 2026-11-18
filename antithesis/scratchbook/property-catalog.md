---
sut_path: /var/home/sasha/para/areas/dev/gh/charly/sunshine
commit: 856cf97611454279f13046825452d6856052e3ae
updated: 2026-11-18
external_references:
  - path: https://hegel.dev/
    why: PBT engine under evaluation for this repo (hegeltest 0.52.7).
  - path: https://github.com/antithesishq/antithesis-skills
    why: Research method and catalog format used for this pass.
  - path: /var/home/sasha/para/areas/dev/gh/charly/reports/hegel-eval-2026-11-16/README.md
    why: Prior Hegel evaluation; already lists sunshine as a no-property scaffold.
  - path: /var/home/sasha/para/areas/dev/gh/charly/antithesis/scratchbook/property-catalog.md
    why: Fleet-wide property baseline this pass updates for sunshine.
---

# Property catalog — sunshine (short pass)

## Verdict

**No property-based testing is justified in sunshine today, in Hegel or in
proptest.** The executable surface is an example-territory CLI skeleton: a
closed four-member format set, a missing-input refusal, two unimplemented
commands, and an envelope serializer. All of it is decided by fixed examples
and is already covered by six tests. The corpus declares ~60 `p_*` properties,
but none has an implementation to test; the generated
`specodelic/*_props.rs` files are inert scaffolding outside the crate's module
tree, and their bodies call `todo_predicate!` (69 call sites across six files)
so wiring them would panic, not assert.

Recommendation: **do not add Hegel now; remove the dead `proptest`
dev-dependency** (ticket sun-acy). Revisit Hegel when the manifest parser and
join pipeline land (see "Future candidates").

## What exists at this commit

| Surface | Evidence | Nature |
|---|---|---|
| CLI: `render`, `audit` | `src/main.rs:24-70` | Two subcommands, fixed flags |
| Closed format set | `src/main.rs:82` (`FORMATS`) | Four-element finite set |
| Missing-input refusal | `src/main.rs:91-106` | Fixed example per input |
| Unimplemented backends | `src/main.rs:99`, `:116` | `E_UNIMPLEMENTED`, refuses by design |
| Envelope shape | `src/envelope.rs:1-99` | Pure serialization, no I/O |
| Fleet-boundary static checks | `tests/fleet_boundary_static.rs` | Deterministic surface/dep-snapshot checks |
| Declared contracts | `.espectacular/{render-contract,fleet-boundaries}/*.toml` | 5 scenarios, 6 tests, all passing |

`cargo tree -i proptest` shows exactly one use: `sunshine`'s own
`[dev-dependencies]`. No `use proptest` appears in `src/` or `tests/`, and the
generated `specodelic/*_props.rs` files are not declared as modules.

## Catalog entries

No entry reaches the bar for a generated-input property today: none of the
live behavior varies over an unbounded input domain. The five implemented
scenarios are fixed-example checks and stay as ordinary tests.

### Future candidates (declared in the corpus, not yet testable)

These are recorded now because they are the properties Hegel could plausibly
serve after the owning tickets land. Each is **predicted red** at this commit:
the implementation is absent, and the stub refuses with `E_UNIMPLEMENTED`
before any of them can be exercised.

| id | owning ticket | invariant | check mode | seam / generator plan |
|---|---|---|---|---|
| `am_strict_parse` (p_strict_parse) | sun-mqs | unknown field or duplicate claim key refuses with a machine-readable reason; nothing is silently ignored | in-process library test (needs the strict parser as a pub item; today binary-only) | valid manifest + one injected unknown key; duplicate keys incl. NFC/NFD pair; dropped required field |
| `am_deterministic_export` / `am_digest` (p_deterministic_export, p_digest) | sun-mqs | same store state and options → byte-identical manifest; digest covers canonical form with the digest field excluded and any other byte mutation changes it | in-process | claim lists shuffled in source order; NFC vs NFD key forms; mutate digest field alone vs any other byte |
| `ai_deterministic_join` (p_deterministic_join) | sun-30y | identical (manifest, descriptor) pair → identical IR; overlapping anchors resolve by (start, length, claim key) | in-process over IR types (needs them pub) | manifests + descriptors with shuffled claim and span order; overlapping ranges |
| `ai_episode_presence` (p_episode_presence) | sun-30y | a manifest naming an absent episode refuses naming it; never an unanchored fallback | in-process | descriptor episode sets: full, partial, disjoint vs the manifest lineage |
| `ac_roundtrip` (p_roundtrip) | sun-jh6 + backend tickets | `audit(render(m)) == m` under the published canonicalization, per backend | subprocess CLI state machine (manifest/descriptor in a tempdir, artifact out, re-audit) | generated manifests + descriptors; artifact mutations by drift class |
| `rb_determinism_pdf` (p_deterministic_pdf) | sun-4y6 | artifact bytes derive only from the manifest digest; no wall clock or random source reaches them | subprocess, two runs under differing TZ/host state | identical manifests rendered twice; compare bytes |

If Hegel is adopted for the first two groups, use `static-engine` and pin
`hegeltest = "=0.52.7"` per the 2026-11-16 evaluation (default engine adds a
nested cargo build, is absent from `Cargo.lock`, and breaks vendored builds).

## Recommendation

1. **No Hegel in sunshine now.** There is no property to run; adopting a beta
   harness to test a four-element set is build risk for zero information.
2. **Remove the dead `proptest` dev-dependency** (sun-acy). That also drops
   `rand`, `tempfile`, `rusty-fork`, and `wait-timeout` from `Cargo.lock` and
   `tests/fleet_boundary_deps.txt`.
3. **Revisit after sun-mqs and sun-30y.** Canonicalization, digest, and join
   determinism are cheap in-process properties with real input domains; that
   is the first defensible pilot in this repo.

## Assumptions

- The generated `specodelic/*_props.rs` artifacts stay outside the compiled
  module tree; `spk compile` regeneration alone does not change that.
- The 2026-11-16 evaluation's build findings still hold at Hegel 0.52.7.

## Open questions

- Should the future manifest/IR tests live behind a `lib.rs` (so properties can
  run in-process) rather than through the binary? Decided by sun-mqs's layout.

## Deviations from the standard skill run

- One catalog plus one evidence file (`properties/sunshine.md`) instead of one
  file per property — the pass found no live properties.
- No `deployment-topology.md`: every candidate is a local, single-process
  check, and Antithesis is out of scope for this repo.
- No evaluation lenses: nothing to evaluate at zero live properties.