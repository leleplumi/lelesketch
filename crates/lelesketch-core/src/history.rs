//! Compact dirty-region undo/redo history for raster strokes, fills, and transforms.

use crate::canvas::{CanvasBuffer, DirtyRect};

/// Reversible pixel edit restricted to a single [`DirtyRect`] on one layer track and frame.
#[derive(Debug, Clone)]
pub struct PixelDelta {
    pub layer_id: u64,
    pub frame_idx: usize,
    pub rect: DirtyRect,
    pub before_rgba: Vec<u8>,
    pub after_rgba: Vec<u8>,
}

/// Bounded undo/redo stack for raster layer edits.
#[derive(Debug, Clone, Default)]
pub struct HistoryStack {
    undo_stack: Vec<PixelDelta>,
    redo_stack: Vec<PixelDelta>,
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

    pub fn push(&mut self, delta: PixelDelta) {
        if delta.before_rgba == delta.after_rgba {
            return;
        }
        if self.undo_stack.len() >= self.max_entries {
            self.undo_stack.remove(0);
        }
        self.undo_stack.push(delta);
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

    pub fn pop_undo(&mut self) -> Option<PixelDelta> {
        let delta = self.undo_stack.pop()?;
        self.redo_stack.push(delta.clone());
        Some(delta)
    }

    pub fn pop_redo(&mut self) -> Option<PixelDelta> {
        let delta = self.redo_stack.pop()?;
        self.undo_stack.push(delta.clone());
        Some(delta)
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

        let undo = history.pop_undo().unwrap();
        buf.apply_region_rgba(undo.rect, &undo.before_rgba);
        assert_eq!(buf.pixel(12, 8).unwrap().a, 0);

        let redo = history.pop_redo().unwrap();
        buf.apply_region_rgba(redo.rect, &redo.after_rgba);
        assert!(buf.pixel(12, 8).unwrap().a > 0);
    }
}
