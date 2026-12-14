# Changelog

All notable changes to **lelesketch** will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Conventional Commits](https://www.conventionalcommits.org/en/v1.0.0/).

## [0.1.3] - 2026-12-14

### Fixed
- **Linux X11 Startup Crash (`MaximumRequestLengthExceeded`)**:
  - Downscaled the embedded window icon in [`load_app_icon`](crates/lelesketch-app/src/main.rs) via `lelesketch_core::decode_icon_rgba(..., 128)` so X11 `_NET_WM_ICON` stays at 64 KB (`128×128×4`), preventing Xorg/X11 startup failures on Linux Mint and other X11 desktops caused by sending the full `3840×3840` RGBA buffer (~59 MB).

## [0.1.2] - 2026-12-09

### Fixed
- **Panel Resize Stability & Persistence**:
  - Replaced `egui::Panel::resizable(true)` + `ui.set_min_*` feedback sizing on `timeline_dock`, `right_dock`, and `tool_dock` with explicit `exact_size(...)` edge-drag resize handles persisted in `LayoutConfig` (`timeline_height`, `right_dock_width`, `tool_dock_width`), eliminating both timeline self-growth and snap-back/black-gap artifacts.
- **Velocity Pressure Responsiveness (Ink Pen)**:
  - Fixed multi-sample per-frame `dt` division and coalesced zero-distance pointer event velocity drops in `handle_canvas_tool_input`, restoring crisp velocity taper on `BrushPreset::InkPen` and mouse strokes.

## [0.1.1] - 2026-12-08

### Added
- **Customizable Studio Layout & Drawing-Only Mode**:
  - Added a `Layout` tab in Settings and a quick `Layout` dropdown in the top bar to toggle Animation (Timeline & Audio) on/off for a distraction-free drawing-only workspace, plus individual visibility toggles for the Left Tool Dock, Right Studio Dock, Color Selector, Layers, Brush Presets, and Status Bar (persisted in `config.json`).
  - Enabled free panel resizing across the Left Tool Dock, Right Studio Dock (with responsive HSV Color Wheel scaling), Timeline panel (with dynamic grid height), lower minimum window size (`640×440`), and a draggable vertical splitter between Layers and Brush Presets.
- **Expanded Pen & Stylus Pressure Controls**:
  - Added a dedicated `Pen & Pressure` tab in Settings with configurable **Sensitivity Curve (Gamma)** (`Light Touch`, `Linear`, `Firm Touch`, or `0.30–2.50`), **Minimum Size %**, **Minimum Opacity %**, **Hardness** modulation, **Pressure Smoothing**, an interactive sensitivity curve graph, and a live Pressure Test Pad.
  - Improved stylus pressure continuity across `Touch` and `PointerMoved` events and persisted pen pressure settings in `config.json`.

## [0.1.0] - 2026-12-08

### Added
- Initial project repository setup (`AGENTS.md`, `README.md`, `docs/architecture.md`, and ADR 0001).
- Cargo workspace structure with `lelesketch-core` (headless raster/animation core + `en`/`pt-BR` i18n) and `lelesketch` (`eframe` + `wgpu` desktop shell).
- Basic interactive raster canvas prototype with freehand brush/eraser, multi-frame timeline, onion skinning toggle, playback preview, and runtime `EN`/`PT-BR` language switcher.
- ADR 0002 documenting core feature roadmap, architectural inspirations (`storytold/photocraft`, `kde/krita`), and incremental brush rendering pipeline.
- `DirtyRect`-scoped compositing, `Frame::duration_frames` hold timing field, and live brush-size cursor ring.
- Krita/PhotoCraft-inspired dark studio UI (`theme.rs`, vector `icons.rs`, interactive HSV `color_wheel.rs`), slim left tool dock with FG/BG swatches, top tool-options strip, right Color Selector / Layers / Brush Presets dockers, timeline hold controls (`1x..24x`), and thin status bar.
- Rotating equilateral SV triangle inside the HSV hue ring, Krita-style flat horizontal progress scrub bars, full-width Layers stack rows with mini thumbnails, visual Brush Preset stroke preview tiles, dope-sheet Timeline ruler/exposure grid, and quadratic midpoint stroke smoothing.
- ADR 0003 documenting global `LayerTrack` timeline model, layer editing tools, and Phases 1–3 roadmap.
- Timeline `LayerTrack` architecture with sparse per-frame cels and held-cel resolution, multi-track dope-sheet timeline UI, and `+ Keyframe` insertion.
- Layer editing controls: `BlendMode` (`Normal`, `Multiply`, `Screen`, `Overlay`, `Add`), `Alpha Lock`, `Lock`, double-click rename, `Merge Down`, and `Flip H/V`.
- Interactive tools: `Move / Transform (V)` with corner scale, rotation handle, and H/V flip; `Rect Select (M)` and `Lasso Select (Q)` with `Ctrl+C`/`Ctrl+X`/`Ctrl+V`/`Delete`/`Esc` and selection-clipped painting/flood-fill.
- Selection UX & QOL: animated Marching Ants contour extracted from `SelectionMask`, `Ctrl+A` / `Ctrl+D` / `Ctrl+Shift+A` / `Ctrl+T` / `[` `]` / `,` `.` / `Alt+Click` Krita-style shortcuts, and copy/cut/paste working with or without an active selection.
- Right-click Quick Pop-Up Palette on canvas (color swatches, presets, Size/Opacity/Stabilizer bars, Mirror X/Y, Flip H/V, Copy/Cut/Paste/Deselect) plus right-click context menus on Layers and Timeline cells.
- Phase 2 drawing & stylus features: live X/Y Symmetry mirror guides, adjustable Brush Stabilizer (`0%..90%`), toggleable `PressureMode` (`Auto` Windows Ink `WM_POINTER` / Velocity, `Stylus Pen`, `Velocity`, `Off`) with Size/Opacity modulation, and anti-aliased `Text` tool (`T`) via `ab_glyph`.
- Non-blocking background Discord Rich Presence integration (`presence.rs`, App ID `1579549148821200998`) showing elapsed session time while `lelesketch` is open.
- Cursor-anchored Zoom & Pan overhaul: scroll zoom pinned to pointer, `Ctrl + Middle-Drag` / `Ctrl + Space + Drag` scrub zoom, automatic `NEAREST` filtering at `>= 2x` zoom, and clickable status-bar zoom controls (`−`, `%`, `+`, `Fit View`).
- Timeline Dope-Sheet UX upgrades: ruler playhead scrubbing, drag right edge of frame blocks to resize `Hold` (`1x..24x`), drag frame cells horizontally to reorder frames (`Project::move_frame`), and inline `+` frame button.
- Customizable color palette synced between Color Selector and right-click Quick Pop-Up Palette (add, replace, remove, persist in `config.json`).
- `Ctrl + Click` (and `Alt + Click`) instant Color Picker on canvas plus a Settings window (`Shortcuts` tab with live key rebinding, conflict resolution, search filter, and JSON persistence; `General` tab for language and palette reset).
- Pixelated brush toggle (`Pixelated (No AA)` / `Pixelado (Sem Meio-tom)`) in Brush Presets, Top Bar, and Quick Pop-Up Palette for crisp grid-aligned hard-edge pixel strokes without smooth halftone edge transitions.
- Phase 3 File Menu & Media Pipeline (`file_ui.rs`, `io.rs`, `audio.rs`, `audio_player.rs`):
  - **File Menu (`Arquivo` / `File`)**: Clean New Project dialog (presets, **Aspect Ratio Lock** with `16:9`/`9:16`/`4:3`/`1:1`/`Free` quick pills, orientation swap `⇄`, quick FPS chips, and White/Dark/Transparent/Custom background color), native `.lele` Save/Save As/Open (`Ctrl+S` / `Ctrl+Shift+S` / `Ctrl+O`), Image Layer Import (`PNG`, `JPG`, `GIF`, `WebP`), Audio Track Import (`WAV`, `MP3`, `OGG`, `FLAC`), and Export dialog (`Ctrl+Shift+E`).
  - **Exporters**: Single PNG, numbered PNG Sequence (with optional Hold expansion & integer nearest/triangle scaling), Animated GIF (`GifEncoder` honoring FPS/holds/loop), timeline-synced 16-bit PCM WAV export, and MP4 Video export with optional synced audio muxing via FFmpeg.
  - **Bottom Sound Panel (`Painel de Som`)**: Collapsible audio track & waveform visualizer aligned to Timeline exposure columns, drag-to-offset sync (`offset_frames`), Mute, Volume scrub (`0%..150%`), Timeline `Loop` toggle, and live `rodio` playback synchronized to `Space` play/pause and frame scrubbing.
  - **Sound Panel & Audio UX Overhaul**: Non-destructive audio In/Out trimming (`trim_start_secs`, `trim_end_secs`) with draggable waveform edge handles, standalone **Listen** audio preview, real-time ~90ms **Audio Scrubbing** when stepping or dragging frames, 1-click **Align to Frame**, and drag-and-drop import for audio/images/`.lele` files.
  - **Discord Rich Presence & GitHub Auto-Updater (`presence.rs`, `updater.rs`)**: Clickable GitHub repository links + version tooltip (`v0.1.0`) in both Discord Rich Presence (`details_url`, `state_url`, `large_text`, `GitHub` button) and the `lelesketch` header badge, plus background GitHub Releases auto-update check, download, Windows self-replace, and restart in Settings (`General` tab).
- Pre-release Windows packaging & UX polish:
  - Release builds on Windows use `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]` so `lelesketch.exe` launches without a console window.
  - Application window icon and embedded Windows executable `.ico` resource generated from `llsketch.png` via `build.rs` (`winresource`).
  - Dirty-state tracking (`*` indicator in window title & status bar) and an **Unsaved Changes** confirmation dialog (`Save & Continue` / `Discard Changes` / `Cancel`) guarding window close (`X`), **New Project**, and **Open Project** (`File` menu, `Ctrl+O`, or `.lele` drag-and-drop).
  - Full structural Undo/Redo (`HistoryEntry`, `Ctrl+Z` / `Ctrl+Y`) across layer actions (add, duplicate, paste, image import, delete, merge down, reorder, rename, visibility, blend mode, alpha lock, lock, opacity) and timeline frame actions (add, duplicate, paste, delete, reorder, blank keyframe, hold duration).
  - Global accumulated app usage timer (`total_usage_secs` persisted in `config.json`) + current session timer shown in Settings (`General` tab).
  - Dedicated installers & release packaging: Windows GUI installer/uninstaller crate (`lelesketch-setup` with upgrade detection, in-place `.old` binary replacement preserving user data, Start Menu/Desktop shortcuts, `.lele` association, and Apps & Features uninstaller), Linux installer script (`packaging/linux/install.sh` setting up `~/.local/bin`, `.desktop`, icon, and `.lele` MIME type), local build script (`scripts/build-releases.ps1`), and GitHub Actions release workflow (`.github/workflows/release.yml`).
  - Optional private `gift-edition` Cargo feature for embedding a custom first-launch welcome letter modal with a 30-second confirmation timer from git-ignored local assets, persisting the gift payload to `%APPDATA%/lelesketch/gift` so future public auto-updates preserve it cleanly.
  - Added root MIT `LICENSE` and updated `README.md` with full v0.1.0 features, build commands, and shortcut reference.

### Fixed
- Sequential unique layer naming across deletions, manual renames, and duplicates (no longer reuses `layers.len() + 1` or creates duplicate names like two `Camada 2` layers), plus localized initial layer name at startup.
- Keyboard shortcuts reliability (`clipboard_shortcuts: false` so `Ctrl+C`, `Ctrl+X`, and `Ctrl+V` always trigger app actions; `text_edit_focused()` instead of `egui_wants_keyboard_input()` so clicking buttons/panels never blocks shortcuts; non-text focus surrender).
- `Space` tap now toggles Play/Pause animation (`Space + Drag` still pans canvas cleanly without toggling playback on release), plus `ArrowLeft`/`ArrowRight` frame stepping and arrow-key pixel nudging during active floating transforms.
- Context-aware `Ctrl+C`, `Ctrl+X`, `Ctrl+V`, and `Delete` across Canvas selections/transforms, Layers, and Timeline frames (plus Copy/Paste items in Layer and Timeline context menus).
- Optimized large selection / `FloatingTransform` dragging via tight selection cropping (`copy_tight_from`), fast pure-translation pixel blit, row-incremental affine stepping, reusable scratch/underlay caches, and `DirtyRect` partial GPU uploads (`tex.set_partial`) once per UI frame.
- Dirty-region undo/redo (`HistoryStack`, `Ctrl+Z` / `Ctrl+Y`), scanline flood-fill paint bucket (`G`), line/ruler tool (`L`), eyedropper (`I`), brush presets, and full per-frame layer management (add, duplicate, delete, reorder, visibility, opacity).

### Changed
- Optimized brush painting latency via cached underlay buffers, `TextureHandle::set_partial` subregion GPU uploads, immediate primary-press stroke start, sub-frame `PointerMoved` sampling, and optimized dev-profile compilation for pixel loops.
