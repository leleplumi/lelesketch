# ADR 0004: `lelesketch` 2.0 Roadmap, GPU Transform Pipeline & Compatibility

- **Status:** Accepted (aligned via `/grill-me` design review)
- **Date:** 2026-12-14
- **Target Release:** `v2.0.0` (delivered incrementally across 4 verified milestones on `main`, publishing `v2.0.0` once all 4 phases are complete)

## Context

`lelesketch` `0.1.x` delivered a working raster animation & drawing studio (`lelesketch-core` + `lelesketch-app`). Before tagging a major `2.0.0` release, we want to expand the studio into a much more complete sketching & illustration suite while fixing a key interactive bottleneck:

- Moving/scaling/rotating large selections (`FloatingTransform`) currently re-blends the dirty region on CPU and calls `tex.set_partial(...)` every pointer frame, causing frame drops on large buffers (e.g. `1920×1080`+ pasted images).

## Decisions

### 1. Backward-Compatible `.lele` Persistence & Recovery
- Keep the `LELE1` container format with `#[serde(default)]` extensions so existing `0.1.x` `.lele` files load cleanly with zero breaking migration.
- Store background autosave & crash recovery snapshots in an isolated directory (`%APPDATA%/lelesketch/autosave/` on Windows, `~/.config/lelesketch/autosave/` on Linux).

### 2. Delivery Plan (4 Incremental Milestones)

#### Phase 1 — GPU 120fps Selection Transform & Expanded Selection Tools
- **Zero-copy GPU transform preview:** Lift `FloatingTransform` once into a dedicated `floating_tex` GPU texture (and cache `above_overlay_tex` once if visible layers exist above the active layer), rendering interactive translation, non-uniform scale, rotation, flip, and 4-corner perspective via an `8×8` subdivided `egui::Mesh` in `render_canvas_viewport`. CPU pixel compositing runs only once on commit.
- **Transform UX:** Independent X/Y scale handles (`Shift` locks aspect ratio), 4-corner Free Transform / Perspective homography (`Ctrl+Drag` corner or Perspective toggle), and quick Center / Fit-to-Canvas controls.
- **Selection Tools (`lelesketch-core::selection`):**
  - Magic Wand (`W`) with adjustable color tolerance, contiguous/global mode, and sample-all-layers option.
  - Invert Selection (`Ctrl+Shift+I`), Grow/Shrink (`±N px`), Feather (`0..=N px` soft mask alpha), and Layer Alpha-to-Selection.

#### Phase 2 — Brush Engine, Shapes, Gradients & Guides
- **Brushes:** Smudge & Blur modes, calligraphic/textured brush dab stamps (angle & scatter controls).
- **Vector-to-Raster Shapes & Gradients:** Rectangle, Ellipse, Polygon, and interactive Bézier curve tools (fill/outline/stroke width) plus Linear & Radial Gradient tool.
- **Enhanced Flood Fill:** Adjustable color tolerance, `+N px` expansion (prevents anti-aliased fringe gaps), and Sample All Layers.
- **Symmetry & Guides:** N-axis Radial / Kaleidoscope symmetry, 1/2/3-point Perspective Rulers, and configurable Pixel Grid overlay.

#### Phase 3 — Layer Groups, Clipping Masks & Live Adjustments
- **Layers:** Collapsible Layer Groups/Folders (group opacity, bulk move/delete), Clipping Masks (`clip_to_below`), Content Lock vs Alpha Lock, and extended Blend Modes (`Darken`, `Lighten`, `ColorDodge`, `SoftLight`, `Difference`).
- **Live-Preview Adjustments & Filters:** Hue/Saturation/Lightness (HSV), Brightness/Contrast, Gaussian Blur, Invert Colors, and Auto Outline/Stroke, backed by single undoable `PixelDelta` commits.

#### Phase 4 — Studio Productivity & Multi-Document Workflow
- **Viewport:** Free Canvas Rotation (`Shift+Drag` / `R` + visual mirror-view toggle without altering pixels).
- **Workspace:** Multi-document project tabs (copy layers/selections between open `.lele` projects), floating Reference Image panel (load file or `Ctrl+V` paste, independent pan/zoom, direct color picking), Visual History panel (jump N steps), Palette Manager (`.hex`/`.gpl` import/export & extract from canvas), and background Autosave + Crash Recovery prompt.
