//! Timeline layer tracks, cels, onion-skinning, and project state.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::audio::AudioTrack;
use crate::canvas::{BlendMode, BrushSettings, CanvasBuffer, DirtyRect, Rgba, SymmetrySettings};
use crate::history::PixelDelta;
use crate::selection::SelectionMask;
use crate::text::{TextStamp, rasterize_text};

/// Onion-skinning configuration for previewing adjacent frames.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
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

/// A persistent timeline layer track spanning all frames, holding sparse keyframe cels.
#[derive(Debug, Clone, PartialEq)]
pub struct LayerTrack {
    pub id: u64,
    pub name: String,
    pub visible: bool,
    pub locked: bool,
    pub alpha_lock: bool,
    pub opacity: f32,
    pub blend_mode: BlendMode,
    pub cels: BTreeMap<usize, CanvasBuffer>,
}

impl LayerTrack {
    #[must_use]
    pub fn new(id: u64, name: impl Into<String>, width: u32, height: u32) -> Self {
        let mut cels = BTreeMap::new();
        cels.insert(0, CanvasBuffer::new(width, height));
        Self {
            id,
            name: name.into(),
            visible: true,
            locked: false,
            alpha_lock: false,
            opacity: 1.0,
            blend_mode: BlendMode::Normal,
            cels,
        }
    }

    /// Returns `true` if this layer has an explicit keyframe cel at `frame_idx`.
    #[must_use]
    pub fn has_keyframe(&self, frame_idx: usize) -> bool {
        self.cels.contains_key(&frame_idx)
    }

    /// Resolves the active cel visible at `frame_idx` (exact keyframe or most recent held cel).
    #[must_use]
    pub fn resolved_cel(&self, frame_idx: usize) -> Option<(usize, &CanvasBuffer)> {
        self.cels
            .range(..=frame_idx)
            .next_back()
            .map(|(&idx, buf)| (idx, buf))
    }

    /// Returns a mutable reference to an explicit keyframe cel at `frame_idx`, creating it if absent.
    pub fn ensure_cel_mut(
        &mut self,
        frame_idx: usize,
        width: u32,
        height: u32,
    ) -> &mut CanvasBuffer {
        self.cels
            .entry(frame_idx)
            .or_insert_with(|| CanvasBuffer::new(width, height))
    }

    fn shift_cels_for_insert(&mut self, insert_idx: usize) {
        let shifted = std::mem::take(&mut self.cels)
            .into_iter()
            .map(|(k, v)| (if k >= insert_idx { k + 1 } else { k }, v))
            .collect();
        self.cels = shifted;
    }

    fn shift_cels_for_delete(&mut self, remove_idx: usize) {
        let shifted: BTreeMap<usize, CanvasBuffer> = std::mem::take(&mut self.cels)
            .into_iter()
            .filter_map(|(k, v)| {
                if k == remove_idx {
                    None
                } else if k > remove_idx {
                    Some((k - 1, v))
                } else {
                    Some((k, v))
                }
            })
            .collect();
        self.cels = shifted;
    }
}

/// Root animation project state using global timeline layer tracks.
#[derive(Debug, Clone)]
pub struct Project {
    pub width: u32,
    pub height: u32,
    pub fps: f32,
    pub loop_enabled: bool,
    pub background: Rgba,
    pub onion_skin: OnionSkinSettings,
    pub symmetry: SymmetrySettings,
    pub frame_holds: Vec<u32>,
    pub layers: Vec<LayerTrack>,
    pub audio: Option<AudioTrack>,
    pub active_frame: usize,
    pub active_layer: usize,
    pub(crate) next_layer_id: u64,
    pub(crate) next_layer_number: u64,
}

impl Project {
    /// Creates a new project with one frame and one layer track.
    #[must_use]
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            fps: 12.0,
            loop_enabled: true,
            background: Rgba::WHITE,
            onion_skin: OnionSkinSettings::default(),
            symmetry: SymmetrySettings::default(),
            frame_holds: vec![1],
            layers: vec![LayerTrack::new(1, "Layer 1", width, height)],
            audio: None,
            active_frame: 0,
            active_layer: 0,
            next_layer_id: 2,
            next_layer_number: 2,
        }
    }

    #[must_use]
    pub fn total_exposure_frames(&self) -> u32 {
        self.frame_holds.iter().map(|&h| h.max(1)).sum()
    }

    #[must_use]
    pub fn total_duration_secs(&self) -> f64 {
        f64::from(self.total_exposure_frames()) / f64::from(self.fps.max(1.0))
    }

    #[must_use]
    pub fn frame_start_exposure(&self, frame_idx: usize) -> u32 {
        self.frame_holds
            .iter()
            .take(frame_idx)
            .map(|&h| h.max(1))
            .sum()
    }

    #[must_use]
    pub fn frame_count(&self) -> usize {
        self.frame_holds.len()
    }

    #[must_use]
    pub fn active_layer_ref(&self) -> Option<&LayerTrack> {
        self.layers.get(self.active_layer)
    }

    pub fn active_layer_mut(&mut self) -> Option<&mut LayerTrack> {
        self.layers.get_mut(self.active_layer)
    }

    /// Resolves the buffer currently shown on the active layer at `active_frame`.
    #[must_use]
    pub fn active_cel_ref(&self) -> Option<&CanvasBuffer> {
        self.active_layer_ref()?
            .resolved_cel(self.active_frame)
            .map(|(_, buf)| buf)
    }

    /// Ensures the active layer has an editable keyframe cel at `active_frame` (unless locked).
    pub fn ensure_active_cel_mut(&mut self) -> Option<(u64, &mut CanvasBuffer)> {
        let w = self.width;
        let h = self.height;
        let frame_idx = self.active_frame;
        let layer = self.layers.get_mut(self.active_layer)?;
        if layer.locked {
            return None;
        }
        let id = layer.id;
        Some((id, layer.ensure_cel_mut(frame_idx, w, h)))
    }

    /// Inserts a new timeline frame after `active_frame` and creates a blank cel on the active layer.
    pub fn add_frame_after_active(&mut self) {
        let insert_idx = (self.active_frame + 1).min(self.frame_holds.len());
        self.frame_holds.insert(insert_idx, 1);
        for layer in &mut self.layers {
            layer.shift_cels_for_insert(insert_idx);
        }
        if let Some(layer) = self.layers.get_mut(self.active_layer) {
            layer
                .cels
                .insert(insert_idx, CanvasBuffer::new(self.width, self.height));
        }
        self.active_frame = insert_idx;
    }

    /// Duplicates the active frame slot and clones the active layer's resolved cel into it.
    pub fn duplicate_active_frame(&mut self) {
        let src_frame = self.active_frame;
        let hold = self.frame_holds.get(src_frame).copied().unwrap_or(1);
        let insert_idx = (src_frame + 1).min(self.frame_holds.len());
        let cloned_cel = self
            .layers
            .get(self.active_layer)
            .and_then(|l| l.resolved_cel(src_frame))
            .map(|(_, buf)| buf.clone())
            .unwrap_or_else(|| CanvasBuffer::new(self.width, self.height));

        self.frame_holds.insert(insert_idx, hold);
        for layer in &mut self.layers {
            layer.shift_cels_for_insert(insert_idx);
        }
        if let Some(layer) = self.layers.get_mut(self.active_layer) {
            layer.cels.insert(insert_idx, cloned_cel);
        }
        self.active_frame = insert_idx;
    }

    /// Deletes the active frame slot if more than one frame exists.
    pub fn delete_active_frame(&mut self) {
        if self.frame_holds.len() <= 1 {
            return;
        }
        let remove_idx = self.active_frame;
        self.frame_holds.remove(remove_idx);
        for layer in &mut self.layers {
            layer.shift_cels_for_delete(remove_idx);
        }
        if self.active_frame >= self.frame_holds.len() {
            self.active_frame = self.frame_holds.len() - 1;
        }
    }

    /// Reorders a frame slot from `from_idx` to `to_idx`, remapping all layer cels cleanly.
    pub fn move_frame(&mut self, from_idx: usize, to_idx: usize) -> bool {
        let len = self.frame_holds.len();
        if from_idx >= len || to_idx >= len || from_idx == to_idx {
            return false;
        }
        let hold = self.frame_holds.remove(from_idx);
        self.frame_holds.insert(to_idx, hold);

        let remap = |k: usize| -> usize {
            if k == from_idx {
                to_idx
            } else if from_idx < to_idx {
                if k > from_idx && k <= to_idx {
                    k - 1
                } else {
                    k
                }
            } else if k >= to_idx && k < from_idx {
                k + 1
            } else {
                k
            }
        };

        for layer in &mut self.layers {
            let remapped = std::mem::take(&mut layer.cels)
                .into_iter()
                .map(|(k, v)| (remap(k), v))
                .collect();
            layer.cels = remapped;
        }
        self.active_frame = remap(self.active_frame);
        true
    }

    /// Creates or resets a blank keyframe cel at `(active_layer, active_frame)`.
    pub fn insert_blank_keyframe(&mut self) {
        let w = self.width;
        let h = self.height;
        let frame_idx = self.active_frame;
        if let Some(layer) = self.layers.get_mut(self.active_layer)
            && !layer.locked
        {
            layer.cels.insert(frame_idx, CanvasBuffer::new(w, h));
        }
    }

    fn layer_name_exists(&self, name: &str) -> bool {
        self.layers
            .iter()
            .any(|layer| layer.name.eq_ignore_ascii_case(name))
    }

    /// Adds a new layer track above the active layer and selects it.
    pub fn add_layer(&mut self, base_name: &str) {
        let id = self.next_layer_id;
        self.next_layer_id += 1;
        let mut number = self.next_layer_number;
        let name = loop {
            let candidate = format!("{base_name} {number}");
            number += 1;
            if !self.layer_name_exists(&candidate) {
                break candidate;
            }
        };
        self.next_layer_number = number;
        let insert_idx = (self.active_layer + 1).min(self.layers.len());
        self.layers.insert(
            insert_idx,
            LayerTrack::new(id, name, self.width, self.height),
        );
        self.active_layer = insert_idx;
    }

    /// Duplicates the active layer track above itself and selects the copy.
    pub fn duplicate_active_layer(&mut self) {
        if let Some(cloned) = self.layers.get(self.active_layer).cloned() {
            self.paste_layer(cloned);
        }
    }

    /// Inserts a copied layer track above the active layer with a fresh ID and unique name.
    pub fn paste_layer(&mut self, mut layer: LayerTrack) {
        layer.id = self.next_layer_id;
        self.next_layer_id += 1;
        let base_copy = format!("{} *", layer.name);
        let mut copy_name = base_copy.clone();
        let mut suffix = 2u32;
        while self.layer_name_exists(&copy_name) {
            copy_name = format!("{base_copy} {suffix}");
            suffix += 1;
        }
        layer.name = copy_name;
        let insert_idx = (self.active_layer + 1).min(self.layers.len());
        self.layers.insert(insert_idx, layer);
        self.active_layer = insert_idx;
    }

    /// Captures the active frame's hold duration and keyframe cels across layers for clipboard copy.
    #[must_use]
    pub fn copy_frame_snapshot(&self) -> Option<(u32, Vec<(u64, CanvasBuffer)>)> {
        let src_frame = self.active_frame;
        let hold = self.frame_holds.get(src_frame).copied()?;
        let mut cels = Vec::new();
        for (idx, layer) in self.layers.iter().enumerate() {
            if let Some(cel) = layer.cels.get(&src_frame) {
                cels.push((layer.id, cel.clone()));
            } else if idx == self.active_layer
                && let Some((_, resolved)) = layer.resolved_cel(src_frame)
            {
                cels.push((layer.id, resolved.clone()));
            }
        }
        Some((hold, cels))
    }

    /// Pastes a copied frame snapshot right after `active_frame` and selects it.
    pub fn paste_frame_snapshot(&mut self, hold: u32, cels: &[(u64, CanvasBuffer)]) {
        let insert_idx = (self.active_frame + 1).min(self.frame_holds.len());
        self.frame_holds.insert(insert_idx, hold.max(1));
        for layer in &mut self.layers {
            layer.shift_cels_for_insert(insert_idx);
            if let Some((_, buf)) = cels.iter().find(|(id, _)| *id == layer.id) {
                layer.cels.insert(insert_idx, buf.clone());
            }
        }
        if let Some(active) = self.layers.get_mut(self.active_layer)
            && !active.cels.contains_key(&insert_idx)
            && let Some((_, fallback)) = cels.first()
        {
            active.cels.insert(insert_idx, fallback.clone());
        }
        self.active_frame = insert_idx;
    }

    /// Deletes the active layer track if more than one layer exists.
    pub fn delete_active_layer(&mut self) {
        if self.layers.len() <= 1 {
            return;
        }
        self.layers.remove(self.active_layer);
        if self.active_layer >= self.layers.len() {
            self.active_layer = self.layers.len() - 1;
        }
    }

    /// Moves the active layer track one step higher in the stack.
    pub fn move_active_layer_up(&mut self) -> bool {
        if self.active_layer + 1 >= self.layers.len() {
            return false;
        }
        self.layers.swap(self.active_layer, self.active_layer + 1);
        self.active_layer += 1;
        true
    }

    /// Moves the active layer track one step lower in the stack.
    pub fn move_active_layer_down(&mut self) -> bool {
        if self.active_layer == 0 {
            return false;
        }
        self.layers.swap(self.active_layer, self.active_layer - 1);
        self.active_layer -= 1;
        true
    }

    /// Merges the active layer down into the layer immediately below it across all keyframes.
    pub fn merge_active_layer_down(&mut self) -> bool {
        if self.active_layer == 0 || self.active_layer >= self.layers.len() {
            return false;
        }
        let upper = self.layers.remove(self.active_layer);
        self.active_layer -= 1;
        let lower = &mut self.layers[self.active_layer];

        let mut all_frames = BTreeSet::new();
        all_frames.extend(lower.cels.keys().copied());
        all_frames.extend(upper.cels.keys().copied());

        for frame_idx in all_frames {
            let mut merged = lower
                .resolved_cel(frame_idx)
                .map(|(_, b)| b.clone())
                .unwrap_or_else(|| CanvasBuffer::new(self.width, self.height));
            if upper.visible
                && let Some((_, up_buf)) = upper.resolved_cel(frame_idx)
            {
                merged.composite_over_with_mode(up_buf, upper.opacity, None, upper.blend_mode);
            }
            lower.cels.insert(frame_idx, merged);
        }
        true
    }

    /// Clears the active cel (or ensures a blank keyframe at `active_frame`), returning a delta.
    pub fn clear_active_cel(&mut self) -> Option<PixelDelta> {
        let w = self.width;
        let h = self.height;
        let frame_idx = self.active_frame;
        let layer = self.layers.get_mut(self.active_layer)?;
        if layer.locked {
            return None;
        }
        let layer_id = layer.id;
        let cel = layer.ensure_cel_mut(frame_idx, w, h);
        let rect = cel.full_rect();
        let before_rgba = cel.as_bytes().to_vec();
        cel.clear();
        let after_rgba = cel.as_bytes().to_vec();
        (before_rgba != after_rgba).then_some(PixelDelta {
            layer_id,
            frame_idx,
            rect,
            before_rgba,
            after_rgba,
        })
    }

    /// Flips the active cel horizontally (`horizontal = true`) or vertically, returning a delta.
    pub fn flip_active_cel(&mut self, horizontal: bool) -> Option<PixelDelta> {
        let w = self.width;
        let h = self.height;
        let frame_idx = self.active_frame;
        let layer = self.layers.get_mut(self.active_layer)?;
        if layer.locked {
            return None;
        }
        let layer_id = layer.id;
        let resolved_clone = layer.resolved_cel(frame_idx).map(|(_, b)| b.clone());
        let cel = layer
            .cels
            .entry(frame_idx)
            .or_insert_with(|| resolved_clone.unwrap_or_else(|| CanvasBuffer::new(w, h)));
        let rect = cel.full_rect();
        let before_rgba = cel.as_bytes().to_vec();
        if horizontal {
            cel.flip_horizontal();
        } else {
            cel.flip_vertical();
        }
        let after_rgba = cel.as_bytes().to_vec();
        (before_rgba != after_rgba).then_some(PixelDelta {
            layer_id,
            frame_idx,
            rect,
            before_rgba,
            after_rgba,
        })
    }

    /// Flood-fills the active cel at `(x, y)` and returns a reversible [`PixelDelta`].
    pub fn flood_fill_active_cel(
        &mut self,
        x: u32,
        y: u32,
        color: Rgba,
        tolerance: u8,
        selection: Option<&SelectionMask>,
    ) -> Option<PixelDelta> {
        let w = self.width;
        let h = self.height;
        let frame_idx = self.active_frame;
        let layer = self.layers.get_mut(self.active_layer)?;
        if layer.locked {
            return None;
        }
        let layer_id = layer.id;
        let alpha_lock = layer.alpha_lock;
        let cel = layer.ensure_cel_mut(frame_idx, w, h);
        let snapshot = cel.clone();
        let rect = cel.flood_fill(x, y, color, tolerance, alpha_lock, selection)?;
        let mut before_rgba = Vec::new();
        let mut after_rgba = Vec::new();
        snapshot.write_region_rgba(rect, &mut before_rgba);
        cel.write_region_rgba(rect, &mut after_rgba);
        Some(PixelDelta {
            layer_id,
            frame_idx,
            rect,
            before_rgba,
            after_rgba,
        })
    }

    /// Applies an undo or redo [`PixelDelta`] by layer ID.
    pub fn apply_delta(&mut self, delta: &PixelDelta, is_undo: bool) -> bool {
        let Some((layer_idx, layer)) = self
            .layers
            .iter_mut()
            .enumerate()
            .find(|(_, l)| l.id == delta.layer_id)
        else {
            return false;
        };
        let cel = layer.ensure_cel_mut(delta.frame_idx, self.width, self.height);
        let bytes = if is_undo {
            &delta.before_rgba
        } else {
            &delta.after_rgba
        };
        cel.apply_region_rgba(delta.rect, bytes);
        self.active_layer = layer_idx;
        if delta.frame_idx < self.frame_holds.len() {
            self.active_frame = delta.frame_idx;
        }
        true
    }

    /// Paints a stroke segment onto the active cel, mirroring across active symmetry axes.
    pub fn draw_stroke_segment(
        &mut self,
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        brush: &BrushSettings,
        selection: Option<&SelectionMask>,
    ) -> Option<DirtyRect> {
        let w = self.width;
        let h = self.height;
        let wf = w as f32;
        let hf = h as f32;
        let sym = self.symmetry;
        let frame_idx = self.active_frame;
        let layer = self.layers.get_mut(self.active_layer)?;
        if !layer.visible || layer.locked {
            return None;
        }
        let alpha_lock = layer.alpha_lock;
        let cel = layer.ensure_cel_mut(frame_idx, w, h);

        let mut dirty = cel.draw_stroke_segment((x0, y0), (x1, y1), brush, alpha_lock, selection);
        let mut combine = |rect: Option<DirtyRect>| {
            if let Some(r) = rect {
                dirty = Some(match dirty {
                    Some(prev) => prev.union(r),
                    None => r,
                });
            }
        };

        if sym.mirror_x {
            combine(cel.draw_stroke_segment(
                (wf - x0, y0),
                (wf - x1, y1),
                brush,
                alpha_lock,
                selection,
            ));
        }
        if sym.mirror_y {
            combine(cel.draw_stroke_segment(
                (x0, hf - y0),
                (x1, hf - y1),
                brush,
                alpha_lock,
                selection,
            ));
        }
        if sym.mirror_x && sym.mirror_y {
            combine(cel.draw_stroke_segment(
                (wf - x0, hf - y0),
                (wf - x1, hf - y1),
                brush,
                alpha_lock,
                selection,
            ));
        }

        dirty
    }

    /// Rasterizes text onto the active cel and returns a reversible [`PixelDelta`].
    pub fn stamp_text_active_cel(
        &mut self,
        stamp: &TextStamp<'_>,
        selection: Option<&SelectionMask>,
    ) -> Option<PixelDelta> {
        let w = self.width;
        let h = self.height;
        let frame_idx = self.active_frame;
        let layer = self.layers.get_mut(self.active_layer)?;
        if !layer.visible || layer.locked {
            return None;
        }
        let layer_id = layer.id;
        let alpha_lock = layer.alpha_lock;
        let cel = layer.ensure_cel_mut(frame_idx, w, h);
        let snapshot = cel.clone();
        let rect = rasterize_text(cel, stamp, alpha_lock, selection)?;
        let mut before_rgba = Vec::new();
        let mut after_rgba = Vec::new();
        snapshot.write_region_rgba(rect, &mut before_rgba);
        cel.write_region_rgba(rect, &mut after_rgba);
        Some(PixelDelta {
            layer_id,
            frame_idx,
            rect,
            before_rgba,
            after_rgba,
        })
    }

    /// Advances `active_frame` by one step, wrapping around at the end.
    pub fn step_next_frame(&mut self) {
        if !self.frame_holds.is_empty() {
            self.active_frame = (self.active_frame + 1) % self.frame_holds.len();
        }
    }

    /// Steps `active_frame` back by one frame, wrapping around at zero.
    pub fn step_prev_frame(&mut self) {
        if !self.frame_holds.is_empty() {
            self.active_frame = if self.active_frame == 0 {
                self.frame_holds.len() - 1
            } else {
                self.active_frame - 1
            };
        }
    }

    fn composite_frame_layers_into(
        &self,
        frame_idx: usize,
        target: &mut CanvasBuffer,
        opacity: f32,
        tint: Option<[u8; 3]>,
    ) {
        for layer in &self.layers {
            if !layer.visible {
                continue;
            }
            if let Some((_, cel)) = layer.resolved_cel(frame_idx) {
                let mode = if tint.is_some() {
                    BlendMode::Normal
                } else {
                    layer.blend_mode
                };
                target.composite_over_with_mode(cel, layer.opacity * opacity, tint, mode);
            }
        }
    }

    /// Renders background + onion skin overlays + layers below the active layer.
    #[must_use]
    pub fn render_underlay(&self, include_onion_skin: bool) -> CanvasBuffer {
        let mut out = CanvasBuffer::filled(self.width, self.height, self.background);

        if include_onion_skin && self.onion_skin.enabled {
            if let Some(prev_idx) = self.active_frame.checked_sub(1) {
                self.composite_frame_layers_into(
                    prev_idx,
                    &mut out,
                    self.onion_skin.prev_opacity,
                    Some(self.onion_skin.prev_tint),
                );
            }
            if self.active_frame + 1 < self.frame_holds.len() {
                self.composite_frame_layers_into(
                    self.active_frame + 1,
                    &mut out,
                    self.onion_skin.next_opacity,
                    Some(self.onion_skin.next_tint),
                );
            }
        }

        for layer in self.layers.iter().take(self.active_layer) {
            if layer.visible
                && let Some((_, cel)) = layer.resolved_cel(self.active_frame)
            {
                out.composite_over_with_mode(cel, layer.opacity, None, layer.blend_mode);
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
        self.recomposite_region_inner(underlay, target, rect, None);
    }

    /// Recomposites `rect` using `underlay`, overriding the active layer pixels with `active_override`.
    pub fn recomposite_region_with_active_override(
        &self,
        underlay: &CanvasBuffer,
        target: &mut CanvasBuffer,
        rect: DirtyRect,
        active_override: &CanvasBuffer,
    ) {
        self.recomposite_region_inner(underlay, target, rect, Some(active_override));
    }

    fn recomposite_region_inner(
        &self,
        underlay: &CanvasBuffer,
        target: &mut CanvasBuffer,
        rect: DirtyRect,
        active_override: Option<&CanvasBuffer>,
    ) {
        target.copy_region_from(underlay, rect);
        for (offset, layer) in self.layers.iter().skip(self.active_layer).enumerate() {
            if !layer.visible {
                continue;
            }
            if offset == 0
                && let Some(override_buf) = active_override
            {
                target.composite_region_over(
                    override_buf,
                    rect,
                    layer.opacity,
                    None,
                    layer.blend_mode,
                );
            } else if let Some((_, cel)) = layer.resolved_cel(self.active_frame) {
                target.composite_region_over(cel, rect, layer.opacity, None, layer.blend_mode);
            }
        }
    }

    /// Renders the complete composited frame into a new display buffer.
    #[must_use]
    pub fn render_composite(&self, include_onion_skin: bool) -> CanvasBuffer {
        let mut out = self.render_underlay(include_onion_skin);
        for layer in self.layers.iter().skip(self.active_layer) {
            if layer.visible
                && let Some((_, cel)) = layer.resolved_cel(self.active_frame)
            {
                out.composite_over_with_mode(cel, layer.opacity, None, layer.blend_mode);
            }
        }
        out
    }

    /// Renders a clean flattened frame (no onion skin) suitable for PNG/GIF/MP4 export.
    #[must_use]
    pub fn render_frame_flat(&self, frame_idx: usize, transparent_bg: bool) -> CanvasBuffer {
        let bg = if transparent_bg {
            Rgba::TRANSPARENT
        } else {
            self.background
        };
        let mut out = CanvasBuffer::filled(self.width, self.height, bg);
        for layer in &self.layers {
            if layer.visible
                && let Some((_, cel)) = layer.resolved_cel(frame_idx)
            {
                out.composite_over_with_mode(cel, layer.opacity, None, layer.blend_mode);
            }
        }
        out
    }

    /// Adds a new layer above `active_layer` initialized with `image` at `active_frame` (centered).
    pub fn add_image_layer(&mut self, base_name: &str, image: &CanvasBuffer) {
        let id = self.next_layer_id;
        self.next_layer_id += 1;
        let mut final_name = base_name.to_owned();
        if self.layer_name_exists(&final_name) {
            let mut suffix = 2u32;
            loop {
                let candidate = format!("{base_name} {suffix}");
                if !self.layer_name_exists(&candidate) {
                    final_name = candidate;
                    break;
                }
                suffix += 1;
            }
        }

        let mut layer = LayerTrack {
            id,
            name: final_name,
            visible: true,
            locked: false,
            alpha_lock: false,
            opacity: 1.0,
            blend_mode: BlendMode::Normal,
            cels: BTreeMap::new(),
        };

        let mut cel = CanvasBuffer::new(self.width, self.height);
        let dst_ox = ((self.width as i32 - image.width() as i32) / 2).max(0) as u32;
        let dst_oy = ((self.height as i32 - image.height() as i32) / 2).max(0) as u32;
        let src_ox = ((image.width() as i32 - self.width as i32) / 2).max(0) as u32;
        let src_oy = ((image.height() as i32 - self.height as i32) / 2).max(0) as u32;
        let copy_w = image.width().min(self.width);
        let copy_h = image.height().min(self.height);

        for y in 0..copy_h {
            for x in 0..copy_w {
                if let Some(px) = image.pixel(src_ox + x, src_oy + y) {
                    cel.set_pixel_unchecked(dst_ox + x, dst_oy + y, px);
                }
            }
        }

        layer.cels.insert(self.active_frame, cel);
        let insert_idx = (self.active_layer + 1).min(self.layers.len());
        self.layers.insert(insert_idx, layer);
        self.active_layer = insert_idx;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_and_layer_track_holds_work() {
        let mut project = Project::new(16, 16);
        assert_eq!(project.frame_count(), 1);

        let brush = BrushSettings::default();
        project.draw_stroke_segment(2.0, 2.0, 10.0, 2.0, &brush, None);

        // Add a second layer ("Lineart") and add frame 1.
        project.add_layer("Layer");
        assert_eq!(project.layers.len(), 2);
        project.add_frame_after_active();
        assert_eq!(project.frame_count(), 2);
        assert_eq!(project.active_frame, 1);

        // Layer 0 ("Layer 1") still resolves its cel from frame 0 at frame 1.
        let bg_px = project.layers[0]
            .resolved_cel(1)
            .unwrap()
            .1
            .pixel(6, 2)
            .unwrap();
        assert!(bg_px.a > 0);
        // Active layer 1 has a fresh blank keyframe at frame 1.
        assert!(project.layers[1].has_keyframe(1));

        project.delete_active_frame();
        assert_eq!(project.frame_count(), 1);
    }

    #[test]
    fn merge_down_combines_layers_and_respects_blend_mode() {
        let mut project = Project::new(8, 8);
        project.layers[0]
            .cels
            .get_mut(&0)
            .unwrap()
            .fill(Rgba::new(200, 100, 100, 255));
        project.add_layer("Shade");
        project.layers[1].blend_mode = BlendMode::Multiply;
        project.layers[1]
            .cels
            .get_mut(&0)
            .unwrap()
            .fill(Rgba::new(128, 255, 255, 255));

        assert!(project.merge_active_layer_down());
        assert_eq!(project.layers.len(), 1);
        let px = project.layers[0]
            .resolved_cel(0)
            .unwrap()
            .1
            .pixel(0, 0)
            .unwrap();
        assert!(px.r < 110);
    }

    #[test]
    fn symmetry_mirrors_strokes_across_axes() {
        let mut project = Project::new(20, 20);
        project.symmetry.mirror_x = true;
        project.symmetry.mirror_y = true;
        let brush = BrushSettings {
            size: 2.0,
            hardness: 1.0,
            ..BrushSettings::default()
        };
        project.draw_stroke_segment(4.0, 4.0, 4.0, 4.0, &brush, None);
        let cel = project.active_cel_ref().unwrap();
        assert!(cel.pixel(4, 4).unwrap().a > 0);
        assert!(cel.pixel(15, 4).unwrap().a > 0);
        assert!(cel.pixel(4, 15).unwrap().a > 0);
        assert!(cel.pixel(15, 15).unwrap().a > 0);
    }

    #[test]
    fn move_frame_remaps_holds_and_cels() {
        let mut project = Project::new(8, 8);
        project.layers[0]
            .cels
            .get_mut(&0)
            .unwrap()
            .fill(Rgba::BLACK);
        project.add_frame_after_active();
        project.frame_holds[1] = 3;
        assert!(project.move_frame(1, 0));
        assert_eq!(project.frame_holds[0], 3);
        assert!(project.layers[0].has_keyframe(1));
        assert!(project.layers[0].cels[&1].has_ink());
    }

    #[test]
    fn add_layer_never_duplicates_names_after_deletion() {
        let mut project = Project::new(8, 8);
        project.add_layer("Camada");
        assert_eq!(project.layers[1].name, "Camada 2");
        project.add_layer("Camada");
        assert_eq!(project.layers[2].name, "Camada 3");

        // Deleting bottom layer leaves "Camada 2" and "Camada 3"; adding should produce "Camada 4".
        project.active_layer = 0;
        project.delete_active_layer();
        project.add_layer("Camada");
        assert_eq!(project.layers[1].name, "Camada 4");

        // Manual collision check skips already-used numbers.
        project.layers[1].name = "Camada 5".to_string();
        project.add_layer("Camada");
        assert_eq!(project.layers[2].name, "Camada 6");

        // Duplicating twice never reuses the exact same copy name.
        project.active_layer = 2;
        project.duplicate_active_layer();
        assert_eq!(project.layers[3].name, "Camada 6 *");
        project.active_layer = 2;
        project.duplicate_active_layer();
        assert_eq!(project.layers[3].name, "Camada 6 * 2");
    }

    #[test]
    fn copy_and_paste_frame_snapshot_preserves_hold_and_cels() {
        let mut project = Project::new(8, 8);
        project.layers[0]
            .cels
            .get_mut(&0)
            .unwrap()
            .fill(Rgba::new(25, 140, 220, 255));
        project.frame_holds[0] = 3;
        let (hold, cels) = project.copy_frame_snapshot().expect("snapshot");
        project.paste_frame_snapshot(hold, &cels);
        assert_eq!(project.frame_count(), 2);
        assert_eq!(project.active_frame, 1);
        assert_eq!(project.frame_holds[1], 3);
        assert_eq!(
            project.layers[0]
                .resolved_cel(1)
                .unwrap()
                .1
                .pixel(0, 0)
                .unwrap()
                .g,
            140
        );
    }
}
