# Architecture Overview

`lelesketch` is structured as a Rust Cargo workspace that keeps domain logic strictly separate from the desktop UI and GPU rendering layer, taking architectural inspiration from [`storytold/photocraft`](https://github.com/storytold/photocraft) and [`kde/krita`](https://github.com/kde/krita).

## Workspace Crates

```text
crates/
├── lelesketch-core/   # Headless document, raster buffers, brush engine, timeline, i18n
└── lelesketch-app/    # Desktop binary (`lelesketch`) built with eframe (egui + wgpu)
```

### `lelesketch-core`

Responsible for all pure-Rust, UI-independent state and operations:

- **Document & Timeline:** Canvas dimensions, FPS, per-frame duration/hold counts, frame list, active frame/layer indices, and onion-skin configuration.
- **Raster Frame & Layers:** RGBA8 pixel buffers (`CanvasBuffer`) with alpha compositing (`alpha_over`), region-scoped compositing (`composite_region_into`), brush dab stamping returning `DirtyRect`, and interpolated stroke segments.
- **i18n (`i18n.rs`):** Typed translation keys (`TextKey`) with built-in `Language::En` and `Language::PtBr` catalogs for runtime switching without restarting.

### `lelesketch-app` (`lelesketch`)

Responsible for presentation, low-latency pointer/stylus input, and GPU texture uploads:

- Hosts the `eframe::App` loop backed by `wgpu`.
- Maintains a cached background + onion-skin + inactive-layer buffer so live strokes only recomposite their `DirtyRect` and upload subregions via `TextureHandle::set_partial`.
- Drains sub-frame `Event::PointerMoved` samples on primary press for smooth, low-latency strokes and renders a live brush-size cursor ring.
- Renders the top bar (play/pause, FPS, onion skin, language switcher `EN` / `PT-BR`), tool controls, and bottom frame timeline.

## Planned Core Systems

1. **Layers & Blending:** Multi-layer stack per frame with visibility, opacity, blend modes, and image layer import.
2. **Drawing Tools:** Flood-fill paint bucket, HSV color wheel, ruler/line guide, and stylus pressure curves.
3. **Timeline & Audio Sync:** Per-frame hold/exposure timing and imported audio waveform scrubbing.
4. **Dirty-Region / Sparse Tile Undo History:** Compact undo/redo deltas (inspired by PhotoCraft's sparse tiles).
5. **Export Pipeline:** PNG sequence, animated GIF, WAV audio mix, and MP4 video rendering.
