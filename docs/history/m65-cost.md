# M6.5 build, verification and runtime costs

Warm Verus checking took 12.864 s at Rust M6.5 (`281aa3e`), up from
11.351 s at M6 (`03d3341`). The CLI timings do not show a general speedup.
These runs used Lean M6 (`13ba7bb`) on the same Apple M4 Pro, macOS arm64,
on 2026-12-29. The [theorem ledger](m65-proofs.md) explains why the proof
scopes differ.

## Build and verification

Clean means an empty output directory with the toolchains and dependencies
already installed. Warm means the immediately following invocation with no
changes. These are individual elapsed times, not averages. Rust release
and Verus used separate target directories, six Cargo jobs and three
verifier threads. Lean checks proofs in its build. A Rust release build
alone does not run Verus.

| Operation | Clean (s) | Warm (s) | Output (KiB) |
| --- | ---: | ---: | ---: |
| Lean `lake build --wfail` | 14.597 | 0.160 | 285,104 |
| Rust M6 release | 15.782 | 0.073 | 127,428 |
| Rust M6.5 release | 15.144 | 0.048 | 127,780 |
| M6 Verus | 16.472 | 11.351 | 206,244 |
| M6.5 Verus | 18.166 | 12.864 | 212,284 |

## Maintenance

| Measure | Lean M6 | Rust M6 | Rust M6.5 |
| --- | ---: | ---: | ---: |
| CLI bytes | 107,867,424 | 3,312,336 | 3,493,632 |
| Core and adapter files | 54 | 37 | 47 |
| Core and adapter lines | 5,497 | 5,412 | 8,995 |
| Test files | 14 | 6 | 14 |
| Test lines | 2,168 | 738 | 1,578 |
| Named `spec fn` or `proof fn` declarations | — | 3 | 131 |
| Verus verified items | — | 13 | 161 |

Count physical lines (including blanks and comments) in `src/**/*.rs`
and `tests/**/*.rs`, or `Mtg/**/*.lean`, `Mtg.lean`, `Main.lean` and
`Tests/**/*.lean`, `Tests.lean`. Fixtures, benchmarks, dependencies and
build products are excluded. The declaration count includes optional
`pub`, `open` and `closed` prefixes; it misses inline contracts, assertions
and loop invariants by design. The count does not measure proof coverage.

M6.5 adds 3,583 source lines and 840 test lines over Rust M6. The 1.513 s
increase in warm verification time says little about maintenance effort.
For example, a new zone affects legality and visibility. A new cursor affects
turn progression and resumption. A new effect can invalidate reserve or
forced-chain guards. Update the relevant contracts and add a cross-CLI case
before relying on an existing certificate.

## CLI latency

The table reports median / p95 in milliseconds, including process launch,
JSON I/O and shutdown. Two interleaved pairwise runs, ten warmups and
100 samples per executable per input in each pair. The harness requires
successful exits and equal parsed responses. Keep the two M6.5 columns
separate: the same binary varied more between runs than most of the
within-pair differences. No general speedup is inferred.

| Request | Rust M6 | M6.5 vs M6 | Lean M6 | M6.5 vs Lean |
| --- | ---: | ---: | ---: | ---: |
| v1 life | 1.34 / 1.83 | 1.33 / 1.83 | 18.22 / 19.62 | 1.80 / 2.09 |
| v2 reverse 60 cards | 2.07 / 2.52 | 2.10 / 2.43 | 19.86 / 21.00 | 2.61 / 2.92 |
| v2 reverse 250 cards | 4.01 / 4.36 | 4.13 / 4.54 | 22.12 / 23.47 | 4.69 / 5.14 |
| v5 one million rounds | 1.75 / 1.90 | 1.72 / 1.87 | 18.92 / 19.84 | 2.14 / 2.44 |
| v6 combat prefix 8 | 1.44 / 1.64 | 1.44 / 1.57 | 18.51 / 19.49 | 1.97 / 2.18 |
| v7 coverage | 1.34 / 1.57 | 1.34 / 1.52 | 18.21 / 19.17 | 1.70 / 2.00 |

The M6.5 shuffle uses stable extraction instead of the M6 hash-map lookup. It can take quadratic time. The 250-card run was 0.12 ms slower
at the median; do not extrapolate that difference to arbitrarily large
libraries.

### Native life transition

The 5,000,003-step bounded-life microbenchmark (12 samples,
rotating order, final life 20/21) had medians 21.544 ms Lean, 11.417 ms
Rust M6 and 11.380 ms Rust M6.5. The Rust control is unchanged `apply_delta`:
this does not measure limb conversion, fallback arithmetic or a game loop.

## Reproduction

Use the pinned Rust 1.100.1 and Verus `0.2026.12.06.d8ac11a`. In each
Rust checkout use separate empty target directories for the release and
proof steps. Run each timed command twice, then build examples.

```sh
export CARGO_BUILD_JOBS=6
time cargo build --offline --release --locked
time CARGO_TARGET_DIR="$PWD/proof" cargo verus focus --offline --locked -- --no-cheating --num-threads 3
cargo build --offline --release --locked --examples
```

Use the [M6 native benchmark instructions](performance.md) for the
Lean executable. From M6.5, with the sibling checkout paths adjusted:

```sh
export LEAN_MTG_BIN="$PWD/../lean-mtg/.lake/build/bin/mtg"
export M6_BIN="$PWD/../rust-mtg-m6/target/release/rust-mtg"
export M65_BIN="$PWD/target/release/rust-mtg"
bash tools/compare-m65.sh
```

Measured SHA-256 digests (toolchain and path dependent):

* Lean: `3bdcfffeb94a30e591a17a02cc82f38bcb1fddbe1a66a79e02dd6cca261316a9`
* M6: `087c8fa2d6e00d4f2873aa34006493418263cd8375fafbec88d7ef4c3dc1c9f8`
* M6.5: `027a9c8abbc42ba3963c9051afad9830ab2b8a73183ec3ffc4ea0a4d9247e89c`
