# ADR 0002: Low-Latency Brush Pipeline and Core Feature Roadmap

- **Status:** Accepted
- **Date:** 2026-12-07

## Context

The initial prototype recomposited the entire canvas (`width * height` pixels across background, onion skin, and active frame) and uploaded the entire texture to `wgpu` on every pointer move. In unoptimized dev builds, this caused noticeable brush input lag and dropped pointer samples.

Additionally, we aligned on the core toolset needed for real 2D animation workflows, drawing strong inspiration from [`storytold/photocraft`](https://github.com/storytold/photocraft) (pure-Rust `egui`/`wgpu` editor architecture, sparse tiles, dirty-region updates) and [`kde/krita`](https://github.com/kde/krita) (animation timeline exposures, brush tools, color wheel, rulers, and stylus pressure).

## Decision

1. **Incremental Dirty-Region Compositing & Partial GPU Texture Uploads:**
   - Cache static background + onion-skin + inactive layer pixels in an underlay/composite buffer when frames or settings change.
   - Return a tight `DirtyRect` from every brush dab / stroke segment.
   - Composite only pixels inside the `DirtyRect` and upload only that subregion via `egui::TextureHandle::set_partial`.
2. **Low-Latency Pointer Capture:**
   - Start strokes immediately on primary pointer press inside the canvas (bypassing drag-threshold delay).
   - Drain all `egui::Event::PointerMoved` events generated during the frame so fast strokes preserve intermediate points.
3. **Dev Profile Optimization:**
   - Enable `opt-level = 1` for workspace crates and `opt-level = 3` for dependencies in `[profile.dev]` so interactive painting stays smooth during `cargo run`.
4. **Core Roadmap:**
   - Layers, timeline with FPS & per-frame duration (holds/exposures), audio & image import, brush + flood-fill bucket + color wheel + ruler guide, pen pressure, onion skinning, and export to MP4, WAV, GIF, and PNG image sequence.

## Consequences

- **Pros:** Brush updates touch only the stroke bounding box (orders of magnitude less CPU/GPU bandwidth per frame), keeping stroke drawing responsive even on larger canvases.
- **Cons:** Requires careful cache invalidation whenever the active frame, layer visibility, onion skin, or canvas dimensions change.
