//! Animation document, frame, layer, and onion-skin compositing model.

use crate::canvas::{BrushSettings, CanvasBuffer, DirtyRect, Rgba};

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
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layer {
    pub name: String,
    pub visible: bool,
    pub buffer: CanvasBuffer,
}

impl Layer {
    #[must_use]
    pub fn new(name: impl Into<String>, width: u32, height: u32) -> Self {
        Self {
            name: name.into(),
            visible: true,
            buffer: CanvasBuffer::new(width, height),
        }
    }
}

/// A single animation frame composed of one or more raster layers.
#[derive(Debug, Clone, PartialEq, Eq)]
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
                target.composite_over(&layer.buffer, opacity, tint);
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
        self.active_layer = 0;
    }

    /// Clears the active layer of the active frame.
    pub fn clear_active_layer(&mut self) {
        if let Some(layer) = self.active_layer_mut() {
            layer.buffer.clear();
        }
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
        self.active_layer_mut()?
            .buffer
            .draw_stroke_segment(x0, y0, x1, y1, brush)
    }

    /// Advances `active_frame` by one step, wrapping around at the end.
    pub fn step_next_frame(&mut self) {
        if !self.frames.is_empty() {
            self.active_frame = (self.active_frame + 1) % self.frames.len();
        }
    }

    /// Renders background + onion skin overlays + layers below the active layer.
    ///
    /// Caching this buffer allows live brush strokes to recomposite only their [`DirtyRect`].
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
                out.composite_over(&layer.buffer, 1.0, None);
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
                target.composite_region_over(&layer.buffer, rect, 1.0, None);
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
                out.composite_over(&layer.buffer, 1.0, None);
            }
        }
        out
    }

    fn active_layer_mut(&mut self) -> Option<&mut Layer> {
        self.frames
            .get_mut(self.active_frame)
            .and_then(|frame| frame.layers.get_mut(self.active_layer))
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

        // Duplicated frame preserves drawn pixels.
        let px = project.frames[1].layers[0].buffer.pixel(6, 2).unwrap();
        assert!(px.a > 0);

        project.add_frame_after_active();
        assert_eq!(project.frames.len(), 3);
        assert_eq!(project.active_frame, 2);

        project.delete_active_frame();
        assert_eq!(project.frames.len(), 2);

        project.delete_active_frame();
        // Cannot delete the last remaining frame.
        project.delete_active_frame();
        assert_eq!(project.frames.len(), 1);
    }
}
