# AGENTS.md

> Working agreement and engineering guide for AI agents and contributors working on **lelesketch**.

## 1. Project Vision

- **Name:** `lelesketch`
- **Goal:** A lightweight, responsive 2D raster frame-by-frame animation and sketching application built in **Rust**.
- **Repository Visibility:** Private on GitHub (`leleplumi/lelesketch`) during early development, documented from day one so it is ready for public release later.
- **Localization (i18n):** The application UI supports runtime language switching between **English (`en`)** and **Portuguese (`pt-BR`)**.

## 2. Tech Stack (Rust)

- **Language:** Rust (edition 2024, toolchain `1.99+`)
- **UI & Rendering:** `eframe` (`egui` + `wgpu` backend)
- **Canvas Model:** Raster / bitmap per frame & layer (RGBA pixel buffers uploaded as GPU textures, supporting textured/antialiased brushes and organic drawing).
- **Workspace Layout:**
  - `crates/lelesketch-core` — Headless domain logic: project/document model, frames, layers, raster pixel buffers, brush stamping, undo/redo deltas, and `en` / `pt-BR` i18n strings.
  - `crates/lelesketch-app` (binary `lelesketch`) — `eframe` + `wgpu` desktop shell, canvas viewport, timeline, toolbar, and language switcher.
- **Core Capabilities (Roadmap):**
  - Low-latency freehand raster brush & eraser with size, opacity, hardness, smoothing, and stylus/pen pressure support
  - Basic drawing tools: paint bucket (flood fill), HSV color wheel, and ruler/line guides
  - Layers per frame (visibility, opacity, blend/ordering)
  - Image & audio import (reference images, layer import, and timeline audio sync)
  - Frame-by-frame timeline (add, duplicate, delete, reorder, adjustable FPS, and per-frame hold/exposure duration)
  - Onion skinning (tinted previous/next frame overlays)
  - Memory-conscious undo/redo history (dirty-region / sparse tile diffs, inspired by `storytold/photocraft`)
  - Playback preview with adjustable FPS, frame timing, & loop toggle
  - Runtime i18n (`en` / `pt-BR`)
  - Project save/load + export/rendering (MP4, WAV, animated GIF, and PNG image sequence)
- **Design & Engineering Inspirations:**
  - [`storytold/photocraft`](https://github.com/storytold/photocraft) — Pure-Rust core + `egui`/`wgpu` shell, sparse tile buffers, dirty-region texture updates, and command-based undo/actions.
  - [`kde/krita`](https://github.com/kde/krita) — Animation timeline exposures/spacing, onion skinning, brush feel, color wheel, rulers/assistants, and stylus pressure workflows.

## 3. Repository & Documentation Workflow

All repository documentation, code comments, and commit history are written in **English**.

- **Docs Structure:**
  - [README.md](README.md) — Project overview, features, build & run instructions.
  - [CHANGELOG.md](CHANGELOG.md) — Milestone-by-milestone progress log (Keep a Changelog style).
  - [docs/architecture.md](docs/architecture.md) — Crate boundaries, raster buffer & undo design, rendering pipeline, and i18n setup.
  - [docs/decisions/](docs/decisions/) — Architecture Decision Records (ADRs) for major technical choices.
- **Commit Style:** Conventional Commits (`feat:`, `fix:`, `docs:`, `chore:`, `refactor:`, `test:`) in English. Every meaningful feature or architectural change updates the relevant docs/`CHANGELOG.md`.

## 4. Engineering Conventions

- **Verification Commands:**
  - `cargo fmt --all -- --check`
  - `cargo clippy --workspace --all-targets -- -D warnings`
  - `cargo test --workspace`
  - `cargo run` (launches `lelesketch`)
- **Architecture Principles:**
  - Keep core animation data structures (`lelesketch-core`) **strictly decoupled from `eframe`/`egui`** so core logic is fast and testable headlessly.
  - Design undo/redo with compact dirty-region or tile diffs rather than cloning entire frame buffers on every stroke.
  - Keep all user-facing UI labels behind the i18n catalog (`en` / `pt-BR`) from day one — never hardcode visible UI strings directly in widgets.
  - Build a working minimal vertical slice (draw -> add frame -> onion skin -> play) before expanding tools and export formats.

## 5. Decisions Log

- [x] **Project & crate name:** `lelesketch` (`lelesketch-core` + `lelesketch` binary) — see [ADR 0001](docs/decisions/0001-stack-and-canvas-model.md)
- [x] **Repo documentation language:** English (app UI supports runtime switching between `en` and `pt-BR`)
- [x] **Primary Rust UI / rendering stack:** `eframe` (`egui` + `wgpu`)
- [x] **Canvas model:** Raster / bitmap per timeline layer track & cel — see [ADR 0003](docs/decisions/0003-timeline-layers-and-tools.md)
- [x] **Project `.lele` file format & media export:** `LELE1` binary + gzip-compressed cels/audio (`io.rs`), `rodio` audio playback, and PNG/GIF/WAV/FFmpeg-MP4 export
