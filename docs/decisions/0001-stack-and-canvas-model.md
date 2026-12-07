# ADR 0001: UI Stack, Raster Canvas Model, and Workspace Split

- **Status:** Accepted
- **Date:** 2026-12-07

## Context

`lelesketch` aims to be a fast, focused 2D animation sketching tool written in Rust, supporting organic brush strokes, frame-by-frame animation, onion skinning, and runtime localization (`en` and `pt-BR`). We needed to choose:

1. The Rust UI and rendering stack.
2. The underlying canvas representation (vector strokes vs. raster bitmap).
3. The initial crate organization.

## Decision

1. **UI & Rendering Stack — `eframe` (`egui` + `wgpu`):**
   - Provides immediate-mode UI ideal for creative toolbars, timelines, color/brush sliders, and rapid iteration.
   - Uses `wgpu` as the rendering backend for hardware-accelerated texture uploads and cross-platform support (Windows, Linux, macOS).
2. **Canvas Model — Raster / Bitmap per Frame & Layer:**
   - Each frame/layer stores an RGBA pixel buffer (`u8` RGBA8), enabling direct pixel painting, soft/textured brushes, and familiar Aseprite/Krita/TVPaint-style drawing workflows.
3. **Workspace Split — `lelesketch-core` + `lelesketch-app`:**
   - Core animation logic, pixel compositing, brush interpolation, and i18n live in `lelesketch-core` with zero `egui`/`wgpu` dependencies so tests run fast and headlessly.

## Consequences

- **Pros:** Fast vertical-slice iteration; clean headless unit tests for drawing, compositing, and i18n; straightforward GPU texture updates.
- **Cons / Mitigations:** Full-frame cloning for undo would use significant memory on large canvases, so undo/redo must be implemented using dirty-region or tile diffs in an upcoming milestone.
