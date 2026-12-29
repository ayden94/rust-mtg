# Rust M6 and Lean M6: build and execution times

This run used Rust `03d3341`. Keep the [M6.5 rerun](m65-cost.md) separate:
it measured both Rust revisions again. The CLI samples include process
startup; the [life benchmark](#engine-only-life-transition) times a loop
inside each process.

## Cold and warm builds

Measured on 2026-12-29 on the same Apple M4 Pro with Lean at `13ba7bb4f8227cf1bf0f30fd0b4e7ec825e67ab2`,
Rust `1.100.1`, and Verus `0.2026.12.06.d8ac11a`. Each cold run used an
empty build output directory and preinstalled tools; downloads are excluded.
Warm runs repeated the same command with no source changes.

| Command | Cold wall time | Warm wall time | Output directory |
| --- | ---: | ---: | ---: |
| Lean `lake build --wfail` | 14.965 s | 0.167 s | 278 MiB |
| Rust `cargo build --release --offline --locked` | 16.041 s | 0.067 s | 124 MiB |
| Rust `cargo verus focus --offline --locked` | 16.997 s | 11.491 s | 202 MiB |

The commands do different work: Lean's build checks Lean proofs and builds
the project; Rust release builds an executable without running Verus;
Verus focus reruns proof checking (13 verified, zero errors on both runs).
The Rust toolchain, Cargo cache and unpacked Verus were measured separately
at 451 MiB, 11 MiB and 132 MiB at bootstrap; they are not in the artifact sizes
above. The measured Lean executable was 102.87 MiB, Rust release 3.16 MiB.
Do not add mutually exclusive build directories to estimate a normal checkout.

## End-to-end CLI latency

Each sample starts a fresh process, sends the same JSON request on stdin,
and reads the response to EOF. The comparison runner alternates order,
discards ten warm-up samples per binary, then records 100 per binary and
checks parsed output equality throughout.

| Request | Lean median / p95 | Rust median / p95 |
| --- | ---: | ---: |
| v5 accepted additive shortcut, 1,000,000 rounds | 19.38 / 20.11 ms | 2.31 / 2.50 ms |
| v6 combat with continuous effects, prefix 8 | 18.98 / 19.68 ms | 1.94 / 2.21 ms |
| v7 registered coverage | 18.98 / 19.88 ms | 1.85 / 2.11 ms |

Reproduce from the Rust root with the pinned `LEAN_MTG_BIN` and `jq`.
Indices are zero-based. Run on an otherwise idle machine; these timings
are observations, not thresholds.

```sh
cargo build --release --locked --bin rust-mtg --example compare_cli
request=$(mktemp)
compare() {
  jq -c ".[$2].request" "conformance/$1" > "$request" &&
    target/release/examples/compare_cli "$LEAN_MTG_BIN" target/release/rust-mtg "$request"
}
compare v5-additive-differential.json 1
compare v6-conformance.json 8
compare v7-conformance.json 0
rm "$request"
```

This is CLI latency, including startup and JSON I/O. It does not isolate
the engine; the v5 case measures applying a shortcut, not simulating a
million rounds.

The two actual benchmark executables were also checked on all 193
structured v2–v7 fixtures. Exit status and parsed responses matched,
excluding explanatory error prose. This was not a rerun of the separate
v1 lexical tests.

SHA-256 of the tested executables:

- Lean: `3bdcfffeb94a30e591a17a02cc82f38bcb1fddbe1a66a79e02dd6cca261316a9`
- Rust: `087c8fa2d6e00d4f2873aa34006493418263cd8375fafbec88d7ef4c3dc1c9f8`

## Engine-only life transition

`examples/BenchLifeEngine.lean` and `examples/bench_life_engine.rs` time
the existing v1 life rule in native binaries. Each timed loop performs
5,000,003 dependent transitions, alternating unit gains and losses across
both players from `(20, 20)`. Both executables returned `(20, 21)` in all
12 paired runs; order alternated. Timing starts inside each process,
after argument parsing, and ends before output. It includes the loop
and dispatch, not just one arithmetic instruction.

| Native loop | Median total | Range | Median per transition |
| --- | ---: | ---: | ---: |
| Lean `applyLifeEffect` | 21.47 ms | 20.51–26.24 ms | 4.29 ns |
| Rust bounded `apply_delta` | 11.46 ms | 11.28–18.16 ms | 2.29 ns |

This is a small signed-life workload in the common range. Lean uses
arbitrary-precision integer semantics; Rust here runs the checked `i64`
path. These results do not predict whole-game throughput or measure
Rust's arbitrary-precision fallback, combat, or replay.

Build from a disposable, already built archive of the pinned Lean tree:

```sh
cp "$RUST_SNAPSHOT/examples/BenchLifeEngine.lean" examples/
lake env lean -c "$BENCH_DIR/BenchLifeEngine.c" examples/BenchLifeEngine.lean
lake env leanc -O3 -o "$BENCH_DIR/bench-lean-life" \
  "$BENCH_DIR/BenchLifeEngine.c" .lake/build/ir/Mtg/Life.c.o.export
"$BENCH_DIR/bench-lean-life" 5000003
```

From the Rust M6 snapshot:

```sh
cargo run --release --locked --example bench_life_engine -- 5000003
```
