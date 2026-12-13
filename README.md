# StonePath

CAD/CAM Tooth Path Generator: 2D and 2.5D CAM for hobby CNC milling. Turn DXF drawings and
3D models into G-code, simulate the cut, and send it to your machine with
StoneSender.

## Download

**[Download the latest version](https://github.com/ChantzMakes/StonePath/releases/latest)** for
Windows (macOS and Linux are coming). [How to install it](INSTALL.md) (with what to click when your computer
warns about a new app). StonePath keeps itself up to date after that.

What's new in each version: [RELEASE_NOTES.md](RELEASE_NOTES.md).

## For developers

2D / 2.5D CAM for milling (Fusion 360–style workflow), companion to StoneSender.
See [STONEPATH_PLAN.md](STONEPATH_PLAN.md) for the full plan and [docs/decisions.md](docs/decisions.md)
for design decisions. [RELEASING.md](RELEASING.md) covers building installers and publishing updates.

```
stonepath-core/   headless library: import, geom, model, ops, link, validate, post, preview
stonepath-cli/    `stonepath` binary
app/              desktop app: Tauri 2 shell (app/src-tauri) + TypeScript/three.js UI (app/src)
```

## Build & test (core + CLI)

```
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo run -p stonepath-cli -- generate stonepath-core/tests/fixtures/m1_plate.stonepath.json -o plate.nc
```

## Desktop app

Needs Node 20+ and, on Windows, the WebView2 runtime (preinstalled on Windows 11).

```
cd app
npm install
npm run tauri dev        # run the app (hot-reloads the UI)
npm run tauri build      # installer in app/src-tauri/target/release/bundle
npm test                 # UI unit tests (vitest)
cd src-tauri && cargo test --features dev-bridge   # command-layer tests
```

Workflow: **Import DXF → Create setup (stock fits the drawing) → Add tool → select outlines
(click them in the view) → Add 2D Contour → Generate toolpaths → Export G-code**.
Projects save as `*.stonepath.json`. Export stays disabled while the validator reports errors.

**Browser dev mode** (no native window): `npm run bridge` in one terminal and `npm run dev`
in another, then open http://localhost:5173. The bridge is a local-only HTTP server that runs
the same Rust command layer; file dialogs become an upload box and downloads.

All internal units are millimetres. Tolerances live in `stonepath-core/src/geom/tol.rs`.
