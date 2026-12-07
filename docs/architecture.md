# Architecture Overview

`lelesketch` is structured as a Rust Cargo workspace that keeps domain logic strictly separate from the desktop UI and GPU rendering layer.

## Workspace Crates

```text
crates/
├── lelesketch-core/   # Headless document, raster buffers, brush engine, timeline, i18n
└── lelesketch-app/    # Desktop binary (`lelesketch`) built with eframe (egui + wgpu)
```

### `lelesketch-core`

Responsible for all pure-Rust, UI-independent state and operations:

- **Document & Timeline:** Canvas dimensions, FPS, frame list, active frame index, and onion skin configuration.
- **Raster Frame & Layers:** RGBA pixel buffers (`CanvasBuffer`) with alpha compositing (`alpha_over`), brush dab stamping, and line-segment stroke interpolation.
- **i18n (`i18n.rs`):** Typed translation keys (`TextKey`) with built-in `Language::En` and `Language::PtBr` catalogs for runtime switching without restarting.

### `lelesketch-app` (`lelesketch`)

Responsible for presentation, user input, and GPU texture upload:

- Hosts the `eframe::App` loop backed by `wgpu`.
- Composites the active frame (plus optional onion-skin overlays) into an RGBA texture uploaded to `egui`/`wgpu`.
- Maps pointer drags on the canvas viewport to canvas pixel coordinates and drives `lelesketch-core` brush strokes.
- Renders the top bar (play/pause, FPS, onion skin, language switcher `EN` / `PT-BR`), tool controls, and bottom frame timeline.

## Next Architectural Milestones

1. **Dirty-Region / Tile Undo History:** Record bounding-box pixel diffs per stroke so undo/redo stays lightweight on larger canvases.
2. **Multi-Layer Per-Frame Support in UI:** Layer stack panel with visibility, opacity, and blend controls.
3. **Project Persistence (`.lele`):** Compressed archive or binary format documented via an ADR.
4. **Stylus / Tablet Pressure:** Native pressure curve integration alongside mouse velocity fallback.
