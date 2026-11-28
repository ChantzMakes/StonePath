# StonePath

2D / 2.5D CAM for milling (Fusion 360–style workflow), companion to StoneSender.
See [STONEPATH_PLAN.md](STONEPATH_PLAN.md) for the full plan and [docs/decisions.md](docs/decisions.md)
for design decisions.

```
stonepath-core/   headless library: geom, model, toolpath IR (ops, post, sim to come)
stonepath-cli/    `stonepath` binary
```

## Build & test

```
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo run -p stonepath-cli -- check stonepath-core/tests/fixtures/m0_sample.stonepath.json
```

All internal units are millimetres. Tolerances live in `stonepath-core/src/geom/tol.rs`.
