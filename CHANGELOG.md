# Changelog

All notable changes to **lelesketch** will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Conventional Commits](https://www.conventionalcommits.org/en/v1.0.0/).

## [Unreleased]

### Added
- Initial project repository setup (`AGENTS.md`, `README.md`, `docs/architecture.md`, and ADR 0001).
- Cargo workspace structure with `lelesketch-core` (headless raster/animation core + `en`/`pt-BR` i18n) and `lelesketch` (`eframe` + `wgpu` desktop shell).
- Basic interactive raster canvas prototype with freehand brush/eraser, multi-frame timeline, onion skinning toggle, playback preview, and runtime `EN`/`PT-BR` language switcher.
- ADR 0002 documenting core feature roadmap, architectural inspirations (`storytold/photocraft`, `kde/krita`), and incremental brush rendering pipeline.
- `DirtyRect`-scoped compositing, `Frame::duration_frames` hold timing field, and live brush-size cursor ring.

### Changed
- Optimized brush painting latency via cached underlay buffers, `TextureHandle::set_partial` subregion GPU uploads, immediate primary-press stroke start, sub-frame `PointerMoved` sampling, and optimized dev-profile compilation for pixel loops.
