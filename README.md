# lelesketch

A lightweight, responsive 2D raster frame-by-frame animation and sketching desktop application built in **Rust** with `eframe` (`egui` + `wgpu`).

> **v2.0.2** — 120fps GPU selection/perspective transforms, customizable base themes & accent colors, layer groups & clipping masks, 10 blend modes, live filters (`HSL`, `Blur`, `Auto Outline`), direct text layers with font search, Photoshop-style Bézier pen, 8 varied brush presets, multi-document tabs, floating reference & history panels, palette manager, and autosave crash recovery.

## Features

- **Responsive Raster Canvas & Brushes**
  - Antialiased and **Pixelated (No AA)** brush modes, eraser, adjustable brush size, opacity, hardness, stabilizer (`0%–90%`), and stylus/velocity pressure modulation (`Auto` Windows Ink `WM_POINTER` / Velocity, `Stylus Pen`, `Velocity`, `Off`)
  - Presets (`Pencil`, `Ink Pen`, `Soft Airbrush`, `Marker`), HSV Color Wheel with rotating SV triangle, customizable palette, flood-fill Paint Bucket, Line/Ruler tool, anti-aliased Text tool, and X/Y live Mirror Symmetry
  - Cursor-anchored zoom & pan, automatic nearest-neighbor filtering at `≥ 2×` zoom, and `DirtyRect`-scoped compositing + partial GPU texture uploads
- **Layers & Selections**
  - Per-project layer tracks with `Normal`, `Multiply`, `Screen`, `Overlay`, and `Add` blend modes, visibility toggles, opacity, `Alpha Lock`, `Lock`, rename, reorder, duplicate, merge down, and flip H/V
  - `Rect Select` and `Lasso Select` with animated Marching Ants, floating Move/Transform (`scale`, `rotate`, `flip`, arrow nudge), and context-aware Copy/Cut/Paste/Delete across canvas selections, layers, and frames
- **Frame-by-Frame Timeline & Onion Skinning**
  - Dope-sheet timeline with per-frame `Hold` exposures (`1x–24x`), drag-to-resize holds, drag-to-reorder frames, blank keyframes, duplicate frames, adjustable FPS (`1–60`), playback preview, and loop toggle
  - Previous/next frame onion skin overlays
- **Audio Track & Sync (`Painel de Som`)**
  - Import `WAV`, `MP3`, `OGG`, or `FLAC` tracks (via File menu or drag-and-drop) with waveform visualization aligned to timeline frames
  - Draggable clip frame offset (`offset_frames`), 1-click Align to Frame, non-destructive In/Out trim handles, Mute, Volume (`0%–150%`), standalone Listen preview, and ~90 ms audio scrubbing
- **Projects & Export (`Arquivo` / `File`)**
  - New Project dialog with aspect ratio presets (`16:9`, `9:16`, `4:3`, `1:1`, `Free`), orientation swap, quick FPS chips, and background options (White, Dark, Transparent, Custom)
  - Compressed `.lele` save/load (`Ctrl+S` / `Ctrl+Shift+S` / `Ctrl+O`), drag-and-drop import, and unsaved-changes confirmation guard
  - Export **PNG**, **PNG Sequence**, **Animated GIF**, **WAV Audio**, and **MP4 Video** (with optional synced audio muxing when `ffmpeg` is available on `PATH`)
- **Studio Quality of Life**
  - Runtime UI switching between **English (`en`)** and **Português (`pt-BR`)**
  - Global accumulated app time & current session timer in **Settings -> General**
  - Customizable keyboard shortcuts in Settings, right-click canvas Quick Pop-Up Palette, Discord Rich Presence, and GitHub Releases auto-update checker
  - Native Windows per-user GUI installer (`lelesketch-windows-x86_64-setup.exe`) and Linux desktop installer (`install.sh`) adding Start Menu / application launcher shortcuts and `.lele` file associations

## Workspace Structure

- `crates/lelesketch-core` — Headless domain logic: project/timeline model, sparse layer cels, raster pixel buffers, brush stamping, flood fill, selection/transform math, compact delta undo/redo, `.lele` serialization, audio peak/WAV export, exporters, and `en`/`pt-BR` i18n strings.
- `crates/lelesketch-app` (binary `lelesketch`) — `eframe` + `wgpu` desktop UI, canvas viewport, dockers, timeline, audio playback (`rodio`), settings, and GitHub auto-updater.
- `crates/lelesketch-setup` (binary `lelesketch-setup`) — Windows GUI installer/uninstaller creating Start Menu & Desktop shortcuts, `.lele` file association, and Apps & Features entry.

## Installation (Releases)

- **Windows:** Download and run `lelesketch-windows-x86_64-setup.exe` from the [GitHub Releases](https://github.com/leleplumi/lelesketch/releases) page (or extract `lelesketch-windows-x86_64.exe` for portable use).
- **Linux:** Download `lelesketch-linux-x86_64.tar.gz`, extract it, and run `./install.sh` (or install directly with `curl -fsSL https://github.com/leleplumi/lelesketch/releases/latest/download/install.sh | sh`) to install into `~/.local/bin` and add the desktop application menu entry. Run `./install.sh --uninstall` to remove.

## Build & Run

### Prerequisites

- Rust toolchain (`1.99+` / edition 2024)
- *(Optional, for MP4 export)* `ffmpeg` available in your system `PATH`

### Commands

```bash
# Run the desktop application
cargo run -p lelesketch-app

# Run formatting, lints, and workspace tests
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

## Quick Shortcuts

| Action | Shortcut |
| --- | --- |
| Brush / Eraser / Bucket / Ruler / Text | `B` / `E` / `F` or `G` / `L` / `T` |
| Move & Transform / Rect Select / Lasso | `V` or `Ctrl+T` / `M` / `Q` |
| Eyedropper / Swap FG-BG Colors | `I` or `Alt` (`Ctrl+Click` on canvas) / `X` |
| Brush Size Down / Up | `[` / `]` |
| Undo / Redo | `Ctrl+Z` / `Ctrl+Y` (`Ctrl+Shift+Z`) |
| Copy / Cut / Paste / Select All / Deselect | `Ctrl+C` / `Ctrl+X` / `Ctrl+V` / `Ctrl+A` / `Ctrl+D` |
| Play & Pause / Prev & Next Frame | `Space` (tap) / `,` & `.` (or Left/Right arrows) |
| Save / Save As / Open / Export | `Ctrl+S` / `Ctrl+Shift+S` / `Ctrl+O` / `Ctrl+Shift+E` |

## Documentation & License

- [Architecture Guide](docs/architecture.md)
- [Architecture Decision Records](docs/decisions/)
- [Changelog](CHANGELOG.md)
- Licensed under the [MIT License](LICENSE)
