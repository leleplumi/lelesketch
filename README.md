# lelesketch

A lightweight, responsive 2D raster frame-by-frame animation and sketching application written in **Rust**.

> **Status:** Early development (v0.1.0-alpha bootstrap).

## Features (Planned & In Progress)

- **Raster Canvas & Brushes:** Direct pixel-buffer painting per frame and layer with smooth stroke interpolation, opacity, and brush size controls.
- **Frame-by-Frame Timeline:** Create, duplicate, reorder, and preview animation frames with adjustable FPS.
- **Onion Skinning:** Configurable ghost overlays for previous and next frames.
- **Layers & Undo/Redo:** Per-frame layers with visibility/opacity and memory-efficient dirty-region undo history.
- **Bilingual UI (`EN` / `PT-BR`):** Instant runtime language switching between English and Portuguese.
- **Export:** PNG sequence, animated GIF, and video export *(planned)*.

## Tech Stack

- **Language:** Rust (2024 edition)
- **GUI & GPU Rendering:** [`eframe`](https://crates.io/crates/eframe) (`egui` + `wgpu`)
- **Architecture:** Decoupled workspace (`lelesketch-core` for headless animation/raster logic, `lelesketch` desktop app shell)

## Getting Started

### Prerequisites

- Rust toolchain (`1.99+` recommended)

### Build & Run

```bash
cargo run
```

### Run Checks & Tests

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

## Documentation

- [AGENTS.md](AGENTS.md) — Engineering conventions and project workflow
- [Architecture Overview](docs/architecture.md) — Crate boundaries, raster pipeline, and i18n design
- [Architecture Decisions](docs/decisions/0001-stack-and-canvas-model.md) — ADRs explaining key technical choices
- [Changelog](CHANGELOG.md) — Progress log across milestones
