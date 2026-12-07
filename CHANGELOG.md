# Changelog

All notable changes to **lelesketch** will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Conventional Commits](https://www.conventionalcommits.org/en/v1.0.0/).

## [Unreleased]

### Added
- Initial project repository setup (`AGENTS.md`, `README.md`, `docs/architecture.md`, and ADR 0001).
- Cargo workspace structure with `lelesketch-core` (headless raster/animation core + `en`/`pt-BR` i18n) and `lelesketch` (`eframe` + `wgpu` desktop shell).
- Basic interactive raster canvas prototype with freehand brush/eraser, multi-frame timeline, onion skinning toggle, playback preview, and runtime `EN`/`PT-BR` language switcher.
