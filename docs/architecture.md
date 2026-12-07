# Architecture Overview

`lelesketch` is structured as a Rust Cargo workspace that keeps domain logic strictly separate from the desktop UI and GPU rendering layer, taking architectural inspiration from [`storytold/photocraft`](https://github.com/storytold/photocraft) and [`kde/krita`](https://github.com/kde/krita).

## Workspace Crates

```text
crates/
├── lelesketch-core/   # Headless document, timeline layer tracks, raster buffers, selection/transform, undo, i18n
└── lelesketch-app/    # Desktop binary (`lelesketch`) built with eframe (egui + wgpu)
```

### `lelesketch-core`

Responsible for all pure-Rust, UI-independent state and operations:

- **Timeline & Layer Tracks (`document.rs`):** Global `LayerTrack` list spanning all timeline frames (`frame_holds`), holding sparse `BTreeMap<usize, CanvasBuffer>` cels. Unkeyed frames resolve to the most recent prior cel (`<= frame_idx`), enabling static backgrounds and held exposures without cloning pixel buffers.
- **Raster Engine (`canvas.rs`):** RGBA8 pixel buffers (`CanvasBuffer`), `BlendMode` (`Normal`, `Multiply`, `Screen`, `Overlay`, `Add`), `Alpha Lock` painting/filling, `flip_horizontal`/`flip_vertical`, bilinear sampling, region-scoped compositing, scanline flood fill, and dab/segment stamping returning `DirtyRect`.
- **Selection & Transform (`selection.rs`):** `SelectionMask` (rectangular and scanline-rasterized polygon lasso) and non-destructive `FloatingTransform` (translate, scale, rotate, flip H/V) with preview rendering.
- **History (`history.rs`):** Bounded `HistoryStack` storing compact `DirtyRect` `PixelDelta` entries keyed by `layer_id` and `frame_idx`.
- **i18n (`i18n.rs`):** Typed translation keys (`TextKey`) with built-in `Language::En` and `Language::PtBr` catalogs for runtime switching without restarting.

### `lelesketch-app` (`lelesketch`)

Responsible for presentation, low-latency pointer/stylus input, and GPU texture uploads:

- `main.rs` — App shell, shortcuts, viewport zoom/pan, pointer stroke smoothing, selection/transform overlay handles, top bar, tool dock, status bar, and partial GPU texture upload (`set_partial`).
- `panels.rs` — Right dockers (HSV triangle Color Selector, Layer Tracks with blend/alpha-lock/lock/rename/merge-down, visual Brush Presets) and multi-track Dope-Sheet Timeline.
- `color_wheel.rs`, `icons.rs`, `theme.rs` — Rotating SV triangle hue wheel, vector painter icons, and flat Krita-inspired dark studio theme & scrub bars.

## Upcoming Phases

- **Phase 2:** Live X/Y Symmetry mirror guides, Brush Smoothing stabilizer, Text tool (`T`), and toggleable Windows Ink (`WM_POINTER`) + Mouse Velocity pressure curves.
- **Phase 3:** Native `.lele` project save/load, image layer import, audio track import with waveform & synced playback, and export to PNG sequence, GIF, WAV, and MP4 (FFmpeg).
