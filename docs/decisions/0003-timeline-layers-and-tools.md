# ADR 0003: Timeline Layer Tracks, Layer Editing, Selection, and Tool Roadmap

- **Status:** Accepted
- **Date:** 2026-12-07

## Context

To support real animation production workflows (static backgrounds held beneath animated foregrounds, shading inside lineart, moving/scaling artwork, and future audio/video export), per-frame isolated layer lists are insufficient. We also defined the full toolset and media pipeline for `lelesketch`.

## Decision

1. **Global Timeline Layer Tracks (`LayerTrack`):**
   - Layers belong to the `Project` timeline rather than being isolated per frame.
   - Each `LayerTrack` owns `opacity`, `blend_mode` (`Normal`, `Multiply`, `Screen`, `Overlay`, `Add`), `visible`, `locked`, `alpha_lock`, and a sparse `BTreeMap<usize, CanvasBuffer>` of cels keyed by frame index.
   - When a frame has no explicit keyframe on a layer, the layer resolves its most recent prior keyframe (`<= frame_idx`), enabling static backgrounds and held cels without duplicating pixel buffers.
2. **Interactive Layer & Selection Tools:**
   - **Move / Transform (`V`):** Lifts the active cel or active selection into a non-destructive floating transform supporting translation, scaling, rotation, and H/V flipping before committing a single `PixelDelta` undo step.
   - **Rectangular (`M`) & Freehand Lasso (`Q`) Selections:** Rasterizes selection masks supporting Cut/Copy/Paste (`Ctrl+X`/`C`/`V`), Delete, and masked brush/fill operations.
3. **Upcoming Phases:**
   - **Phase 2:** Live X/Y Symmetry mirror guides, adjustable Brush Smoothing (stabilizer), Text tool (`T`), and toggleable Windows Ink (`WM_POINTER`) + Mouse Velocity pressure curves.
   - **Phase 3:** Native `.lele` project save/load, image layer import, audio track import with timeline waveform & synced playback, and export to PNG sequence, animated GIF, WAV, and FFmpeg-backed MP4.

## Consequences

- **Pros:** Matches Krita/Clip Studio animation workflows; dramatically lowers memory usage for multi-frame animations; enables true multi-track dope-sheet editing.
- **Cons:** Undo deltas must track `layer_id` + `frame_idx` and handle cel creation/deletion cleanly.
