//! Multi-document tab state for `lelesketch`.

use std::path::PathBuf;

use eframe::egui::Vec2;
use lelesketch_core::{CanvasBuffer, FloatingTransform, HistoryStack, Project, SelectionMask};

pub(crate) type BoundarySegment = ((u32, u32), (u32, u32));

/// Snapshot of one open project tab when inactive (or placeholder while active).
pub(crate) struct DocumentTab {
    pub(crate) project: Project,
    pub(crate) history: HistoryStack,
    pub(crate) current_project_path: Option<PathBuf>,
    pub(crate) has_unsaved_changes: bool,
    pub(crate) zoom: f32,
    pub(crate) pan: Vec2,
    pub(crate) view_rotation_rad: f32,
    pub(crate) view_mirror_x: bool,
    pub(crate) selection: Option<SelectionMask>,
    pub(crate) selection_segments: Vec<BoundarySegment>,
    pub(crate) floating_transform: Option<FloatingTransform>,
    pub(crate) transform_snapshot: Option<(u64, usize, CanvasBuffer)>,
    pub(crate) sound_panel_open: bool,
}

impl DocumentTab {
    /// Tiny placeholder stored in the currently active slot of `LelesketchApp::tabs`.
    pub(crate) fn placeholder() -> Self {
        Self {
            project: Project::new(1, 1),
            history: HistoryStack::new(1),
            current_project_path: None,
            has_unsaved_changes: false,
            zoom: 1.0,
            pan: Vec2::ZERO,
            view_rotation_rad: 0.0,
            view_mirror_x: false,
            selection: None,
            selection_segments: Vec::new(),
            floating_transform: None,
            transform_snapshot: None,
            sound_panel_open: false,
        }
    }

    pub(crate) fn format_title(
        path: Option<&PathBuf>,
        has_unsaved_changes: bool,
        untitled: &str,
        index_one_based: usize,
    ) -> String {
        let base = path
            .and_then(|p| p.file_stem().and_then(|s| s.to_str()))
            .filter(|s| !s.is_empty())
            .map_or_else(|| format!("{untitled} {index_one_based}"), str::to_owned);
        if has_unsaved_changes {
            format!("{base}*")
        } else {
            base
        }
    }
}
