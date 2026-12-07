//! Animation document, frame, layer, and onion-skin compositing model.

use crate::canvas::{BrushSettings, CanvasBuffer, DirtyRect, Rgba};
use crate::history::PixelDelta;

/// Onion-skinning configuration for previewing adjacent frames.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OnionSkinSettings {
    pub enabled: bool,
    pub prev_opacity: f32,
    pub next_opacity: f32,
    pub prev_tint: [u8; 3],
    pub next_tint: [u8; 3],
}

impl Default for OnionSkinSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            prev_opacity: 0.25,
            next_opacity: 0.20,
            prev_tint: [220, 70, 70],
            next_tint: [60, 130, 230],
        }
    }
}

/// A single raster layer inside a frame.
#[derive(Debug, Clone, PartialEq)]
pub struct Layer {
    pub name: String,
    pub visible: bool,
    pub opacity: f32,
    pub buffer: CanvasBuffer,
}

impl Layer {
    #[must_use]
    pub fn new(name: impl Into<String>, width: u32, height: u32) -> Self {
        Self {
            name: name.into(),
            visible: true,
            opacity: 1.0,
            buffer: CanvasBuffer::new(width, height),
        }
    }
}

/// A single animation frame composed of one or more raster layers.
#[derive(Debug, Clone, PartialEq)]
pub struct Frame {
    /// How many timeline ticks (1 = normal 1/FPS) this frame is held.
    pub duration_frames: u32,
    pub layers: Vec<Layer>,
}

impl Frame {
    #[must_use]
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            duration_frames: 1,
            layers: vec![Layer::new("Layer 1", width, height)],
        }
    }

    /// Composites all visible layers of this frame into `target`.
    pub fn composite_into(&self, target: &mut CanvasBuffer, opacity: f32, tint: Option<[u8; 3]>) {
        for layer in &self.layers {
            if layer.visible {
                target.composite_over(&layer.buffer, layer.opacity * opacity, tint);
            }
        }
    }
}

/// Root animation project state.
#[derive(Debug, Clone)]
pub struct Project {
    pub width: u32,
    pub height: u32,
    pub fps: f32,
    pub background: Rgba,
    pub onion_skin: OnionSkinSettings,
    pub frames: Vec<Frame>,
    pub active_frame: usize,
    pub active_layer: usize,
}

impl Project {
    /// Creates a new project with a single blank frame.
    #[must_use]
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            fps: 12.0,
            background: Rgba::WHITE,
            onion_skin: OnionSkinSettings::default(),
            frames: vec![Frame::new(width, height)],
            active_frame: 0,
            active_layer: 0,
        }
    }

    /// Returns a reference to the active layer, if valid.
    #[must_use]
    pub fn active_layer_ref(&self) -> Option<&Layer> {
        self.frames
            .get(self.active_frame)
            .and_then(|frame| frame.layers.get(self.active_layer))
    }

    /// Returns a mutable reference to the active layer, if valid.
    pub fn active_layer_mut(&mut self) -> Option<&mut Layer> {
        self.frames
            .get_mut(self.active_frame)
            .and_then(|frame| frame.layers.get_mut(self.active_layer))
    }

    /// Appends a blank frame after the active frame and selects it.
    pub fn add_frame_after_active(&mut self) {
        let insert_idx = (self.active_frame + 1).min(self.frames.len());
        self.frames
            .insert(insert_idx, Frame::new(self.width, self.height));
        self.active_frame = insert_idx;
        self.active_layer = 0;
    }

    /// Duplicates the active frame after itself and selects the copy.
    pub fn duplicate_active_frame(&mut self) {
        let cloned = self.frames[self.active_frame].clone();
        let insert_idx = (self.active_frame + 1).min(self.frames.len());
        self.frames.insert(insert_idx, cloned);
        self.active_frame = insert_idx;
        self.active_layer = self
            .active_layer
            .min(self.frames[self.active_frame].layers.len() - 1);
    }

    /// Deletes the active frame if more than one frame exists.
    pub fn delete_active_frame(&mut self) {
        if self.frames.len() <= 1 {
            return;
        }
        self.frames.remove(self.active_frame);
        if self.active_frame >= self.frames.len() {
            self.active_frame = self.frames.len() - 1;
        }
        self.active_layer = self
            .active_layer
            .min(self.frames[self.active_frame].layers.len() - 1);
    }

    /// Adds a new blank layer above the active layer and selects it.
    pub fn add_layer(&mut self, base_name: &str) {
        let frame = &mut self.frames[self.active_frame];
        let number = frame.layers.len() + 1;
        let insert_idx = (self.active_layer + 1).min(frame.layers.len());
        frame.layers.insert(
            insert_idx,
            Layer::new(format!("{base_name} {number}"), self.width, self.height),
        );
        self.active_layer = insert_idx;
    }

    /// Duplicates the active layer above itself and selects the copy.
    pub fn duplicate_active_layer(&mut self) {
        let frame = &mut self.frames[self.active_frame];
        if let Some(mut cloned) = frame.layers.get(self.active_layer).cloned() {
            cloned.name = format!("{} *", cloned.name);
            let insert_idx = (self.active_layer + 1).min(frame.layers.len());
            frame.layers.insert(insert_idx, cloned);
            self.active_layer = insert_idx;
        }
    }

    /// Deletes the active layer if the active frame has more than one layer.
    pub fn delete_active_layer(&mut self) {
        let frame = &mut self.frames[self.active_frame];
        if frame.layers.len() <= 1 {
            return;
        }
        frame.layers.remove(self.active_layer);
        if self.active_layer >= frame.layers.len() {
            self.active_layer = frame.layers.len() - 1;
        }
    }

    /// Moves the active layer one step higher in the stack.
    pub fn move_active_layer_up(&mut self) -> bool {
        let frame = &mut self.frames[self.active_frame];
        if self.active_layer + 1 >= frame.layers.len() {
            return false;
        }
        frame.layers.swap(self.active_layer, self.active_layer + 1);
        self.active_layer += 1;
        true
    }

    /// Moves the active layer one step lower in the stack.
    pub fn move_active_layer_down(&mut self) -> bool {
        let frame = &mut self.frames[self.active_frame];
        if self.active_layer == 0 {
            return false;
        }
        frame.layers.swap(self.active_layer, self.active_layer - 1);
        self.active_layer -= 1;
        true
    }

    /// Clears the active layer of the active frame, returning a full-canvas delta if non-empty.
    pub fn clear_active_layer(&mut self) -> Option<PixelDelta> {
        let frame_idx = self.active_frame;
        let layer_idx = self.active_layer;
        let layer = self.active_layer_mut()?;
        let rect = layer.buffer.full_rect();
        let before_rgba = layer.buffer.as_bytes().to_vec();
        layer.buffer.clear();
        let after_rgba = layer.buffer.as_bytes().to_vec();
        if before_rgba == after_rgba {
            return None;
        }
        Some(PixelDelta {
            frame_idx,
            layer_idx,
            rect,
            before_rgba,
            after_rgba,
        })
    }

    /// Flood-fills the active layer starting at `(x, y)` and returns a reversible [`PixelDelta`].
    pub fn flood_fill_active_layer(
        &mut self,
        x: u32,
        y: u32,
        color: Rgba,
        tolerance: u8,
    ) -> Option<PixelDelta> {
        let frame_idx = self.active_frame;
        let layer_idx = self.active_layer;
        let layer = self.active_layer_mut()?;
        let snapshot = layer.buffer.clone();
        let rect = layer.buffer.flood_fill(x, y, color, tolerance)?;
        let mut before_rgba = Vec::new();
        let mut after_rgba = Vec::new();
        snapshot.write_region_rgba(rect, &mut before_rgba);
        layer.buffer.write_region_rgba(rect, &mut after_rgba);
        Some(PixelDelta {
            frame_idx,
            layer_idx,
            rect,
            before_rgba,
            after_rgba,
        })
    }

    /// Applies an undo or redo [`PixelDelta`], returning `true` if the active frame changed.
    pub fn apply_delta(&mut self, delta: &PixelDelta, is_undo: bool) -> bool {
        let Some(frame) = self.frames.get_mut(delta.frame_idx) else {
            return false;
        };
        let Some(layer) = frame.layers.get_mut(delta.layer_idx) else {
            return false;
        };
        let bytes = if is_undo {
            &delta.before_rgba
        } else {
            &delta.after_rgba
        };
        layer.buffer.apply_region_rgba(delta.rect, bytes);
        self.active_frame = delta.frame_idx;
        self.active_layer = delta.layer_idx;
        true
    }

    /// Paints a stroke segment onto the active layer of the active frame and returns the modified region.
    pub fn draw_stroke_segment(
        &mut self,
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        brush: &BrushSettings,
    ) -> Option<DirtyRect> {
        let layer = self.active_layer_mut()?;
        if !layer.visible {
            return None;
        }
        layer.buffer.draw_stroke_segment(x0, y0, x1, y1, brush)
    }

    /// Advances `active_frame` by one step, wrapping around at the end.
    pub fn step_next_frame(&mut self) {
        if !self.frames.is_empty() {
            self.active_frame = (self.active_frame + 1) % self.frames.len();
            self.active_layer = self
                .active_layer
                .min(self.frames[self.active_frame].layers.len() - 1);
        }
    }

    /// Steps `active_frame` back by one frame, wrapping around at zero.
    pub fn step_prev_frame(&mut self) {
        if !self.frames.is_empty() {
            self.active_frame = if self.active_frame == 0 {
                self.frames.len() - 1
            } else {
                self.active_frame - 1
            };
            self.active_layer = self
                .active_layer
                .min(self.frames[self.active_frame].layers.len() - 1);
        }
    }

    /// Renders background + onion skin overlays + layers below the active layer.
    #[must_use]
    pub fn render_underlay(&self, include_onion_skin: bool) -> CanvasBuffer {
        let mut out = CanvasBuffer::filled(self.width, self.height, self.background);

        if include_onion_skin && self.onion_skin.enabled {
            if let Some(prev_idx) = self.active_frame.checked_sub(1) {
                self.frames[prev_idx].composite_into(
                    &mut out,
                    self.onion_skin.prev_opacity,
                    Some(self.onion_skin.prev_tint),
                );
            }
            if let Some(next_frame) = self.frames.get(self.active_frame + 1) {
                next_frame.composite_into(
                    &mut out,
                    self.onion_skin.next_opacity,
                    Some(self.onion_skin.next_tint),
                );
            }
        }

        for layer in self.frames[self.active_frame]
            .layers
            .iter()
            .take(self.active_layer)
        {
            if layer.visible {
                out.composite_over(&layer.buffer, layer.opacity, None);
            }
        }

        out
    }

    /// Recomposites `rect` using a precomputed `underlay` plus the active and upper layers.
    pub fn recomposite_region(
        &self,
        underlay: &CanvasBuffer,
        target: &mut CanvasBuffer,
        rect: DirtyRect,
    ) {
        target.copy_region_from(underlay, rect);
        for layer in self.frames[self.active_frame]
            .layers
            .iter()
            .skip(self.active_layer)
        {
            if layer.visible {
                target.composite_region_over(&layer.buffer, rect, layer.opacity, None);
            }
        }
    }

    /// Renders the complete composited frame into a new display buffer.
    #[must_use]
    pub fn render_composite(&self, include_onion_skin: bool) -> CanvasBuffer {
        let mut out = self.render_underlay(include_onion_skin);
        for layer in self.frames[self.active_frame]
            .layers
            .iter()
            .skip(self.active_layer)
        {
            if layer.visible {
                out.composite_over(&layer.buffer, layer.opacity, None);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_lifecycle_add_duplicate_delete() {
        let mut project = Project::new(16, 16);
        assert_eq!(project.frames.len(), 1);

        let brush = BrushSettings::default();
        project.draw_stroke_segment(2.0, 2.0, 10.0, 2.0, &brush);
        project.duplicate_active_frame();
        assert_eq!(project.frames.len(), 2);
        assert_eq!(project.active_frame, 1);

        let px = project.frames[1].layers[0].buffer.pixel(6, 2).unwrap();
        assert!(px.a > 0);

        project.add_frame_after_active();
        assert_eq!(project.frames.len(), 3);
        assert_eq!(project.active_frame, 2);

        project.delete_active_frame();
        assert_eq!(project.frames.len(), 2);

        project.delete_active_frame();
        project.delete_active_frame();
        assert_eq!(project.frames.len(), 1);
    }

    #[test]
    fn layer_stack_add_reorder_delete() {
        let mut project = Project::new(8, 8);
        assert_eq!(project.frames[0].layers.len(), 1);

        project.add_layer("Layer");
        assert_eq!(project.frames[0].layers.len(), 2);
        assert_eq!(project.active_layer, 1);

        assert!(project.move_active_layer_down());
        assert_eq!(project.active_layer, 0);
        assert!(project.move_active_layer_up());
        assert_eq!(project.active_layer, 1);

        project.delete_active_layer();
        assert_eq!(project.frames[0].layers.len(), 1);
        project.delete_active_layer();
        assert_eq!(project.frames[0].layers.len(), 1);
    }
}
