//! Compact dirty-region and structural undo/redo history for raster, layer, and timeline edits.

use crate::canvas::{BlendMode, CanvasBuffer, DirtyRect};
use crate::document::LayerTrack;
use crate::text::TextLayerData;

/// Snapshot of a layer's non-pixel metadata for undoable property edits.
#[derive(Debug, Clone, PartialEq)]
pub struct LayerMetaSnapshot {
    pub name: String,
    pub visible: bool,
    pub locked: bool,
    pub alpha_lock: bool,
    pub clip_to_below: bool,
    pub collapsed: bool,
    pub is_group: bool,
    pub parent_id: Option<u64>,
    pub opacity: f32,
    pub blend_mode: BlendMode,
    pub text_data: Option<TextLayerData>,
}

/// Reversible pixel edit restricted to a single [`DirtyRect`] on one layer track and frame.
#[derive(Debug, Clone)]
pub struct PixelDelta {
    pub layer_id: u64,
    pub frame_idx: usize,
    pub rect: DirtyRect,
    pub before_rgba: Vec<u8>,
    pub after_rgba: Vec<u8>,
}

/// Reversible edit entry stored in [`HistoryStack`].
#[derive(Debug, Clone)]
pub enum HistoryEntry {
    Pixels(PixelDelta),
    InsertLayer {
        idx: usize,
        layer: LayerTrack,
        prev_active_layer: usize,
        next_active_layer: usize,
    },
    DeleteLayer {
        idx: usize,
        layer: LayerTrack,
        prev_active_layer: usize,
        next_active_layer: usize,
    },
    MoveLayer {
        from_idx: usize,
        to_idx: usize,
    },
    MergeLayerDown {
        upper_idx: usize,
        upper: Box<LayerTrack>,
        lower_before: Box<LayerTrack>,
        lower_after: Box<LayerTrack>,
    },
    LayerProps {
        layer_id: u64,
        before: LayerMetaSnapshot,
        after: LayerMetaSnapshot,
    },
    InsertFrame {
        idx: usize,
        hold: u32,
        cels: Vec<(u64, CanvasBuffer)>,
        prev_active_frame: usize,
        next_active_frame: usize,
    },
    DeleteFrame {
        idx: usize,
        hold: u32,
        cels: Vec<(u64, CanvasBuffer)>,
        prev_active_frame: usize,
        next_active_frame: usize,
    },
    ReplaceCel {
        layer_id: u64,
        frame_idx: usize,
        before_cel: Option<CanvasBuffer>,
        after_cel: Option<CanvasBuffer>,
        prev_active_layer: usize,
        prev_active_frame: usize,
    },
    MoveFrame {
        from_idx: usize,
        to_idx: usize,
    },
    FrameHold {
        frame_idx: usize,
        before_hold: u32,
        after_hold: u32,
    },
    /// Compound atomic action undone in reverse order and redone in forward order.
    Batch(Vec<HistoryEntry>),
}

impl From<PixelDelta> for HistoryEntry {
    fn from(delta: PixelDelta) -> Self {
        Self::Pixels(delta)
    }
}

/// Bounded undo/redo stack for raster, layer, and timeline edits.
#[derive(Debug, Clone, Default)]
pub struct HistoryStack {
    undo_stack: Vec<HistoryEntry>,
    redo_stack: Vec<HistoryEntry>,
    max_entries: usize,
}

impl HistoryStack {
    #[must_use]
    pub fn new(max_entries: usize) -> Self {
        Self {
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            max_entries: max_entries.max(1),
        }
    }

    pub fn push(&mut self, entry: impl Into<HistoryEntry>) {
        let entry = entry.into();
        let is_noop = match &entry {
            HistoryEntry::Pixels(d) => d.before_rgba == d.after_rgba,
            HistoryEntry::LayerProps { before, after, .. } => before == after,
            HistoryEntry::FrameHold {
                before_hold,
                after_hold,
                ..
            } => before_hold == after_hold,
            HistoryEntry::MoveLayer { from_idx, to_idx }
            | HistoryEntry::MoveFrame { from_idx, to_idx } => from_idx == to_idx,
            HistoryEntry::InsertLayer { .. }
            | HistoryEntry::DeleteLayer { .. }
            | HistoryEntry::MergeLayerDown { .. }
            | HistoryEntry::InsertFrame { .. }
            | HistoryEntry::DeleteFrame { .. }
            | HistoryEntry::ReplaceCel { .. } => false,
            HistoryEntry::Batch(items) => items.is_empty(),
        };
        if is_noop {
            return;
        }
        if self.undo_stack.len() >= self.max_entries {
            self.undo_stack.remove(0);
        }
        self.undo_stack.push(entry);
        self.redo_stack.clear();
    }

    #[must_use]
    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    #[must_use]
    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    pub fn clear(&mut self) {
        self.undo_stack.clear();
        self.redo_stack.clear();
    }

    pub fn pop_undo(&mut self) -> Option<HistoryEntry> {
        let entry = self.undo_stack.pop()?;
        self.redo_stack.push(entry.clone());
        Some(entry)
    }

    pub fn pop_redo(&mut self) -> Option<HistoryEntry> {
        let entry = self.redo_stack.pop()?;
        self.undo_stack.push(entry.clone());
        Some(entry)
    }

    #[must_use]
    pub fn undo_entries(&self) -> &[HistoryEntry] {
        &self.undo_stack
    }

    #[must_use]
    pub fn redo_entries(&self) -> &[HistoryEntry] {
        &self.redo_stack
    }
}

/// Records an in-progress stroke's pre-edit cel copy to compute a compact delta on commit.
#[derive(Debug, Clone)]
pub struct StrokeRecorder {
    pub layer_id: u64,
    pub frame_idx: usize,
    pub snapshot: CanvasBuffer,
    pub dirty: Option<DirtyRect>,
}

impl StrokeRecorder {
    #[must_use]
    pub fn begin(layer_id: u64, frame_idx: usize, cel_buffer: &CanvasBuffer) -> Self {
        Self {
            layer_id,
            frame_idx,
            snapshot: cel_buffer.clone(),
            dirty: None,
        }
    }

    pub fn record_dirty(&mut self, rect: Option<DirtyRect>) {
        if let Some(rect) = rect {
            self.dirty = Some(match self.dirty {
                Some(prev) => prev.union(rect),
                None => rect,
            });
        }
    }

    #[must_use]
    pub fn finish(self, current_buffer: &CanvasBuffer) -> Option<PixelDelta> {
        let rect = self.dirty?;
        let mut before_rgba = Vec::new();
        let mut after_rgba = Vec::new();
        self.snapshot.write_region_rgba(rect, &mut before_rgba);
        current_buffer.write_region_rgba(rect, &mut after_rgba);
        if before_rgba == after_rgba {
            return None;
        }
        Some(PixelDelta {
            layer_id: self.layer_id,
            frame_idx: self.frame_idx,
            rect,
            before_rgba,
            after_rgba,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canvas::{BrushSettings, Rgba};

    #[test]
    fn stroke_recorder_captures_compact_delta_and_roundtrips() {
        let mut buf = CanvasBuffer::new(32, 32);
        let mut rec = StrokeRecorder::begin(1, 0, &buf);
        let brush = BrushSettings {
            color: Rgba::new(255, 0, 0, 255),
            size: 6.0,
            ..BrushSettings::default()
        };
        rec.record_dirty(buf.draw_stroke_segment((8.0, 8.0), (16.0, 8.0), &brush, false, None));
        let delta = rec.finish(&buf).expect("non-empty stroke delta");
        assert!(delta.rect.width < 32);
        assert!(delta.rect.height < 32);

        let mut history = HistoryStack::new(32);
        history.push(delta);

        let HistoryEntry::Pixels(undo) = history.pop_undo().unwrap() else {
            panic!("expected pixel delta");
        };
        buf.apply_region_rgba(undo.rect, &undo.before_rgba);
        assert_eq!(buf.pixel(12, 8).unwrap().a, 0);

        let HistoryEntry::Pixels(redo) = history.pop_redo().unwrap() else {
            panic!("expected pixel delta");
        };
        buf.apply_region_rgba(redo.rect, &redo.after_rgba);
        assert!(buf.pixel(12, 8).unwrap().a > 0);
    }
}
