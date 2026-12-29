# Comparing the v1–v7 scenarios with Lean

For new rulings, use the [v8 adjudicator](../README.md). These reports cover
the earlier scenario interfaces. M6.5 changed the proof scope without adding
a protocol version. No bulk card data is included.

## Choose a comparison

| Question | Rust M6 (`03d3341`) | Rust M6.5 (`281aa3e`) |
| --- | --- | --- |
| Do both CLIs agree on the inputs? | [204 requests](comparison.md) and [milestone cases](validation.md) | [Rerun the same fixtures](#differential-checks) |
| Which properties correspond? | [28 selected Lean theorems](proof-comparison.md) | [81 named Lean theorems](m65-proofs.md#theorem-ledger) |
| What did building and running cost? | [Original M6 run](performance.md) | [Paired rerun](m65-cost.md) |

The reference is `ayden94/lean-mtg` at
`13ba7bb4f8227cf1bf0f30fd0b4e7ec825e67ab2` (Lean M6). Compare acceptance,
rejection and output separately from integer domains and proof assumptions.
Matching fixtures do not establish equivalent proofs.

## Differential checks

Build the pinned Lean executable separately. From the Rust repository root,
set its path and run the two opt-in checks:

```sh
export LEAN_MTG_BIN=/absolute/path/to/lean-mtg/.lake/build/bin/mtg
fixtures=$(printf '%s:' conformance/*.json)
MTG_CONFORMANCE_FIXTURES=${fixtures%:} \
  cargo test --locked --test v1 --test conformance -- --ignored
```

The runner compares JSON and exit codes on 11 raw v1 requests and 193
structured v2–v7 requests, including integers larger than `i64`. On rejection
it ignores only the explanatory `message` field. See [the comparison contract](comparison.md)
for the scope of each version and cases outside the corpus.

## Life arithmetic and input limits

M0 introduced the v1 life transition. By M6.5, Verus checked both the `i64`
path and the signed limb arithmetic used for larger operands or overflowing
results. Parsing, serialization and conversion between `num-bigint` and limbs
remain outside the proof.

Before the transition, the Rust CLI rejects duplicate keys, lone UTF-16
surrogate escapes and exponent expansion beyond 1,000,000 added decimal
zeros. Lean substitutes U+FFFD for a lone surrogate. For a scalar in an
ignored top-level field, 126 nested arrays work in both CLIs. With 127,
Rust returns `invalid_json` (exit 1) without state or events. Lean accepts
both inputs.

## M0 measurements

These prototype runs predate M6. Compare native execution and CLI replay
separately on the same inputs. Report cold builds, warm rebuilds and Verus
checks separately. Keep installation bytes, dependency caches and build
outputs distinct. Exclude Oracle exports.

### Bootstrap measurement: Apple M4 Pro

Verus `0.2026.12.06.d8ac11a` (official `arm64-macos` artifact) uses Rust
`1.100.1-aarch64-apple-darwin`. The isolated minimal Rust installation took
7.71 seconds and occupied 451 MiB (`RUSTUP_HOME`) plus 11 MiB (`CARGO_HOME`).
Unpacked Verus occupied 132 MiB. These are toolchain sizes, excluding the
download archive. The one-file life probe verified in 1.19 seconds; an
immediate verify-and-compile pass took 0.33 seconds and emitted a 28 KiB
library (allocated size). These interactive measurements are not M6
build timings and do not compare engine runtime.

The pinned Lean M6 checkout, built from a source archive with no `.lake`
directory, took 14.64 seconds clean and 0.15 seconds for an immediate unchanged
rerun of `lake build --wfail`. Its `.lake` occupied 278 MiB, including the
103 MiB `mtg` executable. The full Lean regression suite passed afterward.
These are individual lab measurements, not a comparison of matched workloads
against the Rust v1 implementation.

### M0 build comparison

Single runs on the same Mac, using the historical Lean M0 source (`e4f3378`)
and the Rust v1 CLI before duplicate-key validation. Each command started with its own empty build
directory, then ran unchanged again. The Rust dependency download cache was
already populated, and both Rust runs used `--offline --locked`.

| Command | Empty build dir | Immediate rerun | Build directory |
| --- | ---: | ---: | ---: |
| Lean `lake build --wfail` | 3.53 s | 0.14 s | 204 MiB |
| `cargo build` | 6.18 s | 0.03 s | 119 MiB |
| `cargo verus build` | 20.57 s | 17.45 s | 194 MiB |

In the measured rerun, `cargo verus build` ran the verifier again. None of
these figures is an engine execution benchmark, and the proof domains of
the two M0 implementations differ.

### M0 single-request CLI smoke benchmark

Using the historical Lean M0 executable and the optimized Rust executable
built with `cargo verus build --offline --locked --release`, send the same
`examples/life-loss.json` request to each process. Compare complete JSON
results and exit codes first, then alternate the execution order for 100
samples per binary after ten warmups per binary. Wall time includes process
start, stdin, JSON decoding, the transition, and reading stdout/stderr.
This run includes the duplicate-key handling in the Rust executable. The
driver is `cargo run --locked --release --example compare_cli -- LEFT RIGHT REQUEST_JSON`.

| Executable | Median | p95 | Binary size |
| --- | ---: | ---: | ---: |
| Lean M0 | 18.17 ms | 19.25 ms | 101 MiB |
| Rust v1 (optimized, verified `i64` case) | 1.75 ms | 2.07 ms | 692 KiB |

The timings are local single-request process measurements. They do not
measure transition throughput or predict game, combat, or loop performance.
