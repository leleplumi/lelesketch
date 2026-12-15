//! Timeline layer tracks, cels, onion-skinning, and project state.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::audio::AudioTrack;
use crate::canvas::{
    BlendMode, BrushSettings, CanvasBuffer, DirtyRect, GradientKind, Rgba, ShapeKind, ShapeOptions,
    SymmetrySettings,
};
use crate::history::{HistoryEntry, LayerMetaSnapshot, PixelDelta};
use crate::selection::SelectionMask;
use crate::text::{TextLayerData, TextStamp, rasterize_text};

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
    pub clip_to_below: bool,
    pub collapsed: bool,
    pub is_group: bool,
    pub parent_id: Option<u64>,
    pub opacity: f32,
    pub blend_mode: BlendMode,
    pub text_data: Option<TextLayerData>,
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
            clip_to_below: false,
            collapsed: false,
            is_group: false,
            parent_id: None,
            opacity: 1.0,
            blend_mode: BlendMode::Normal,
            text_data: None,
            cels,
        }
    }

    /// Creates an empty folder/group layer track containing no direct pixel cels.
    #[must_use]
    pub fn new_group(id: u64, name: impl Into<String>) -> Self {
        Self {
            id,
            name: name.into(),
            visible: true,
            locked: false,
            alpha_lock: false,
            clip_to_below: false,
            collapsed: false,
            is_group: true,
            parent_id: None,
            opacity: 1.0,
            blend_mode: BlendMode::Normal,
            text_data: None,
            cels: BTreeMap::new(),
        }
    }

    /// Captures reversible metadata for undo/redo of layer properties.
    #[must_use]
    pub fn meta_snapshot(&self) -> LayerMetaSnapshot {
        LayerMetaSnapshot {
            name: self.name.clone(),
            visible: self.visible,
            locked: self.locked,
            alpha_lock: self.alpha_lock,
            clip_to_below: self.clip_to_below,
            collapsed: self.collapsed,
            is_group: self.is_group,
            parent_id: self.parent_id,
            opacity: self.opacity,
            blend_mode: self.blend_mode,
            text_data: self.text_data.clone(),
        }
    }

    /// Applies a previously captured [`LayerMetaSnapshot`] to this layer.
    pub fn apply_meta_snapshot(&mut self, snap: &LayerMetaSnapshot) {
        self.name = snap.name.clone();
        self.visible = snap.visible;
        self.locked = snap.locked;
        self.alpha_lock = snap.alpha_lock;
        self.clip_to_below = snap.clip_to_below;
        self.collapsed = snap.collapsed;
        self.is_group = snap.is_group;
        self.parent_id = snap.parent_id;
        self.opacity = snap.opacity;
        self.blend_mode = snap.blend_mode;
        self.text_data = snap.text_data.clone();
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

    /// Ensures the active layer has an editable keyframe cel at `active_frame`
    /// (unless locked, a group folder, or a dedicated text-only layer).
    pub fn ensure_active_cel_mut(&mut self) -> Option<(u64, &mut CanvasBuffer)> {
        let w = self.width;
        let h = self.height;
        let frame_idx = self.active_frame;
        if self.is_layer_effectively_locked(self.active_layer) {
            return None;
        }
        let layer = self.layers.get_mut(self.active_layer)?;
        if layer.locked || layer.is_group || layer.text_data.is_some() {
            return None;
        }
        let id = layer.id;
        Some((id, layer.ensure_cel_mut(frame_idx, w, h)))
    }

    /// Inserts a new timeline frame after `active_frame` and creates a blank cel on the active layer.
    pub fn add_frame_after_active(&mut self) -> HistoryEntry {
        let prev_active_frame = self.active_frame;
        let insert_idx = (self.active_frame + 1).min(self.frame_holds.len());
        self.frame_holds.insert(insert_idx, 1);
        for layer in &mut self.layers {
            layer.shift_cels_for_insert(insert_idx);
        }
        let mut cels = Vec::new();
        if let Some(layer) = self.layers.get_mut(self.active_layer) {
            let blank = CanvasBuffer::new(self.width, self.height);
            cels.push((layer.id, blank.clone()));
            layer.cels.insert(insert_idx, blank);
        }
        self.active_frame = insert_idx;
        HistoryEntry::InsertFrame {
            idx: insert_idx,
            hold: 1,
            cels,
            prev_active_frame,
            next_active_frame: insert_idx,
        }
    }

    /// Duplicates the active frame slot and clones the active layer's resolved cel into it.
    pub fn duplicate_active_frame(&mut self) -> HistoryEntry {
        let prev_active_frame = self.active_frame;
        let hold = self
            .frame_holds
            .get(prev_active_frame)
            .copied()
            .unwrap_or(1);
        let insert_idx = (prev_active_frame + 1).min(self.frame_holds.len());
        let cloned_cel = self
            .layers
            .get(self.active_layer)
            .and_then(|l| l.resolved_cel(prev_active_frame))
            .map(|(_, buf)| buf.clone())
            .unwrap_or_else(|| CanvasBuffer::new(self.width, self.height));

        self.frame_holds.insert(insert_idx, hold);
        for layer in &mut self.layers {
            layer.shift_cels_for_insert(insert_idx);
        }
        let mut cels = Vec::new();
        if let Some(layer) = self.layers.get_mut(self.active_layer) {
            cels.push((layer.id, cloned_cel.clone()));
            layer.cels.insert(insert_idx, cloned_cel);
        }
        self.active_frame = insert_idx;
        HistoryEntry::InsertFrame {
            idx: insert_idx,
            hold,
            cels,
            prev_active_frame,
            next_active_frame: insert_idx,
        }
    }

    /// Deletes the active frame slot if more than one frame exists.
    pub fn delete_active_frame(&mut self) -> Option<HistoryEntry> {
        if self.frame_holds.len() <= 1 {
            return None;
        }
        let remove_idx = self.active_frame;
        let hold = self.frame_holds[remove_idx];
        let mut cels = Vec::new();
        for layer in &self.layers {
            if let Some(buf) = layer.cels.get(&remove_idx) {
                cels.push((layer.id, buf.clone()));
            }
        }
        self.frame_holds.remove(remove_idx);
        for layer in &mut self.layers {
            layer.shift_cels_for_delete(remove_idx);
        }
        if self.active_frame >= self.frame_holds.len() {
            self.active_frame = self.frame_holds.len() - 1;
        }
        Some(HistoryEntry::DeleteFrame {
            idx: remove_idx,
            hold,
            cels,
            prev_active_frame: remove_idx,
            next_active_frame: self.active_frame,
        })
    }

    fn move_frame_internal(&mut self, from_idx: usize, to_idx: usize) -> bool {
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

    /// Reorders a frame slot from `from_idx` to `to_idx`, remapping all layer cels cleanly.
    pub fn move_frame(&mut self, from_idx: usize, to_idx: usize) -> Option<HistoryEntry> {
        self.move_frame_internal(from_idx, to_idx)
            .then_some(HistoryEntry::MoveFrame { from_idx, to_idx })
    }

    /// Creates or resets a blank keyframe cel at `(active_layer, active_frame)`.
    pub fn insert_blank_keyframe(&mut self) -> Option<HistoryEntry> {
        let w = self.width;
        let h = self.height;
        let frame_idx = self.active_frame;
        let prev_active_layer = self.active_layer;
        let layer = self.layers.get_mut(prev_active_layer)?;
        if layer.locked {
            return None;
        }
        let layer_id = layer.id;
        let before_cel = layer.cels.get(&frame_idx).cloned();
        let blank = CanvasBuffer::new(w, h);
        layer.cels.insert(frame_idx, blank.clone());
        Some(HistoryEntry::ReplaceCel {
            layer_id,
            frame_idx,
            before_cel,
            after_cel: Some(blank),
            prev_active_layer,
            prev_active_frame: frame_idx,
        })
    }

    fn layer_name_exists(&self, name: &str) -> bool {
        self.layers
            .iter()
            .any(|layer| layer.name.eq_ignore_ascii_case(name))
    }

    fn layer_has_ancestor(&self, layer_idx: usize, ancestor_id: u64) -> bool {
        let mut cur = self.layers.get(layer_idx).and_then(|l| l.parent_id);
        for _ in 0..16 {
            let Some(pid) = cur else {
                return false;
            };
            if pid == ancestor_id {
                return true;
            }
            cur = self
                .layers
                .iter()
                .find(|l| l.id == pid)
                .and_then(|l| l.parent_id);
        }
        false
    }

    /// Nesting depth of `layer_idx` (`0` for root layers/groups).
    #[must_use]
    pub fn layer_depth(&self, layer_idx: usize) -> usize {
        let mut depth = 0usize;
        let mut cur = self.layers.get(layer_idx).and_then(|l| l.parent_id);
        while let Some(pid) = cur {
            depth += 1;
            if depth >= 16 {
                break;
            }
            cur = self
                .layers
                .iter()
                .find(|l| l.id == pid)
                .and_then(|l| l.parent_id);
        }
        depth
    }

    /// Returns `true` if `layer_idx` and all its ancestor groups are visible.
    #[must_use]
    pub fn is_layer_effectively_visible(&self, layer_idx: usize) -> bool {
        let Some(layer) = self.layers.get(layer_idx) else {
            return false;
        };
        if !layer.visible {
            return false;
        }
        let mut cur = layer.parent_id;
        for _ in 0..16 {
            let Some(pid) = cur else {
                return true;
            };
            let Some(parent) = self.layers.iter().find(|l| l.id == pid) else {
                return true;
            };
            if !parent.visible {
                return false;
            }
            cur = parent.parent_id;
        }
        true
    }

    /// Returns `true` if `layer_idx` or any ancestor group is content-locked.
    #[must_use]
    pub fn is_layer_effectively_locked(&self, layer_idx: usize) -> bool {
        let Some(layer) = self.layers.get(layer_idx) else {
            return true;
        };
        if layer.locked {
            return true;
        }
        let mut cur = layer.parent_id;
        for _ in 0..16 {
            let Some(pid) = cur else {
                return false;
            };
            let Some(parent) = self.layers.iter().find(|l| l.id == pid) else {
                return false;
            };
            if parent.locked {
                return true;
            }
            cur = parent.parent_id;
        }
        false
    }

    /// Returns `true` if any ancestor group of `layer_idx` is collapsed in the Layers UI.
    #[must_use]
    pub fn layer_hidden_by_collapse(&self, layer_idx: usize) -> bool {
        let mut cur = self.layers.get(layer_idx).and_then(|l| l.parent_id);
        for _ in 0..16 {
            let Some(pid) = cur else {
                return false;
            };
            let Some(parent) = self.layers.iter().find(|l| l.id == pid) else {
                return false;
            };
            if parent.collapsed {
                return true;
            }
            cur = parent.parent_id;
        }
        false
    }

    /// Returns `true` if `layer_idx` can receive direct raster pixel strokes on canvas.
    #[must_use]
    pub fn can_paint_layer(&self, layer_idx: usize) -> bool {
        let Some(layer) = self.layers.get(layer_idx) else {
            return false;
        };
        !layer.is_group
            && layer.text_data.is_none()
            && self.is_layer_effectively_visible(layer_idx)
            && !self.is_layer_effectively_locked(layer_idx)
    }

    /// Returns `true` if `layer_idx` can clip to a sibling layer directly below it.
    #[must_use]
    pub fn can_clip_layer(&self, layer_idx: usize) -> bool {
        let Some(layer) = self.layers.get(layer_idx) else {
            return false;
        };
        if layer_idx == 0 {
            return false;
        }
        self.layers[..layer_idx]
            .iter()
            .rev()
            .find(|cand| cand.parent_id == layer.parent_id)
            .is_some_and(|cand| !cand.clip_to_below || self.can_clip_base_below(layer_idx))
    }

    fn can_clip_base_below(&self, layer_idx: usize) -> bool {
        let Some(layer) = self.layers.get(layer_idx) else {
            return false;
        };
        self.layers[..layer_idx]
            .iter()
            .any(|cand| cand.parent_id == layer.parent_id && !cand.clip_to_below)
    }

    /// Contiguous index range `(start, end)` of `idx` and all its descendants (if `idx` is a group).
    #[must_use]
    pub fn layer_subtree_range(&self, idx: usize) -> (usize, usize) {
        let Some(layer) = self.layers.get(idx) else {
            return (0, 0);
        };
        if !layer.is_group {
            return (idx, idx + 1);
        }
        let gid = layer.id;
        let mut start = idx;
        while start > 0 && self.layer_has_ancestor(start - 1, gid) {
            start -= 1;
        }
        (start, idx + 1)
    }

    /// Returns `true` if any layer uses a group folder or clipping mask.
    #[must_use]
    pub fn has_groups_or_clips(&self) -> bool {
        self.layers
            .iter()
            .any(|l| l.is_group || l.clip_to_below || l.parent_id.is_some())
    }

    /// Adds a new layer track above the active layer and selects it.
    pub fn add_layer(&mut self, base_name: &str) -> HistoryEntry {
        let prev_active_layer = self.active_layer;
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
        let parent_id = self
            .layers
            .get(self.active_layer)
            .and_then(|l| if l.is_group { Some(l.id) } else { l.parent_id });
        let insert_idx = self
            .layers
            .get(self.active_layer)
            .map_or(self.layers.len(), |l| {
                if l.is_group {
                    self.active_layer
                } else {
                    (self.active_layer + 1).min(self.layers.len())
                }
            });
        let mut layer = LayerTrack::new(id, name, self.width, self.height);
        layer.parent_id = parent_id;
        self.layers.insert(insert_idx, layer.clone());
        self.active_layer = insert_idx;
        HistoryEntry::InsertLayer {
            idx: insert_idx,
            layer,
            prev_active_layer,
            next_active_layer: insert_idx,
        }
    }

    /// Adds a new empty Layer Group folder above the active layer.
    pub fn add_group_layer(&mut self, base_name: &str) -> HistoryEntry {
        let prev_active_layer = self.active_layer;
        let id = self.next_layer_id;
        self.next_layer_id += 1;
        let mut number = 1u32;
        let name = loop {
            let candidate = format!("{base_name} {number}");
            number += 1;
            if !self.layer_name_exists(&candidate) {
                break candidate;
            }
        };
        let parent_id = self.layers.get(self.active_layer).and_then(|l| l.parent_id);
        let insert_idx = (self.active_layer + 1).min(self.layers.len());
        let mut layer = LayerTrack::new_group(id, name);
        layer.parent_id = parent_id;
        self.layers.insert(insert_idx, layer.clone());
        self.active_layer = insert_idx;
        HistoryEntry::InsertLayer {
            idx: insert_idx,
            layer,
            prev_active_layer,
            next_active_layer: insert_idx,
        }
    }

    /// Adds a new dedicated text-only layer above the active layer and rasterizes `text_data` onto it.
    pub fn add_text_layer(
        &mut self,
        base_name: &str,
        text_data: TextLayerData,
        font_bytes: &[u8],
    ) -> HistoryEntry {
        let prev_active_layer = self.active_layer;
        let id = self.next_layer_id;
        self.next_layer_id += 1;
        let mut number = 1u32;
        let name = loop {
            let candidate = format!("{base_name} {number}");
            number += 1;
            if !self.layer_name_exists(&candidate) {
                break candidate;
            }
        };
        let parent_id = self
            .layers
            .get(self.active_layer)
            .and_then(|l| if l.is_group { Some(l.id) } else { l.parent_id });
        let insert_idx = self
            .layers
            .get(self.active_layer)
            .map_or(self.layers.len(), |l| {
                if l.is_group {
                    self.active_layer
                } else {
                    (self.active_layer + 1).min(self.layers.len())
                }
            });
        let mut layer = LayerTrack::new(id, name, self.width, self.height);
        layer.parent_id = parent_id;
        layer.text_data = Some(text_data.clone());
        let cel = layer.ensure_cel_mut(self.active_frame, self.width, self.height);
        let stamp = TextStamp {
            font_bytes,
            text: &text_data.text,
            origin_x: text_data.origin_x,
            origin_y: text_data.origin_y,
            font_size: text_data.font_size,
            color: text_data.color,
        };
        rasterize_text(cel, &stamp, false, None);
        self.layers.insert(insert_idx, layer.clone());
        self.active_layer = insert_idx;
        HistoryEntry::InsertLayer {
            idx: insert_idx,
            layer,
            prev_active_layer,
            next_active_layer: insert_idx,
        }
    }

    /// Updates a dedicated text layer's metadata and re-rasterizes its active cel atomically.
    pub fn update_text_layer(
        &mut self,
        layer_idx: usize,
        new_data: TextLayerData,
        font_bytes: &[u8],
    ) -> Option<HistoryEntry> {
        let w = self.width;
        let h = self.height;
        let frame_idx = self.active_frame;
        if self.is_layer_effectively_locked(layer_idx) {
            return None;
        }
        let layer = self.layers.get_mut(layer_idx)?;
        if layer.is_group {
            return None;
        }
        let layer_id = layer.id;
        let before_meta = layer.meta_snapshot();
        if before_meta.text_data.as_ref() == Some(&new_data) {
            return None;
        }
        let before_cel = layer.cels.get(&frame_idx).cloned();
        let mut new_cel = CanvasBuffer::new(w, h);
        let stamp = TextStamp {
            font_bytes,
            text: &new_data.text,
            origin_x: new_data.origin_x,
            origin_y: new_data.origin_y,
            font_size: new_data.font_size,
            color: new_data.color,
        };
        rasterize_text(&mut new_cel, &stamp, false, None);
        layer.text_data = Some(new_data);
        layer.cels.insert(frame_idx, new_cel.clone());
        let after_meta = layer.meta_snapshot();
        Some(HistoryEntry::Batch(vec![
            HistoryEntry::LayerProps {
                layer_id,
                before: before_meta,
                after: after_meta,
            },
            HistoryEntry::ReplaceCel {
                layer_id,
                frame_idx,
                before_cel,
                after_cel: Some(new_cel),
                prev_active_layer: layer_idx,
                prev_active_frame: frame_idx,
            },
        ]))
    }

    /// Converts a dedicated text-only layer into a regular raster layer while preserving its pixels.
    pub fn rasterize_text_layer(&mut self, layer_idx: usize) -> Option<HistoryEntry> {
        let layer = self.layers.get_mut(layer_idx)?;
        layer.text_data.as_ref()?;
        let before = layer.meta_snapshot();
        let layer_id = layer.id;
        layer.text_data = None;
        let after = layer.meta_snapshot();
        Some(HistoryEntry::LayerProps {
            layer_id,
            before,
            after,
        })
    }

    /// Assigns `layer_idx` into `target_group_id` (or detaches to root if `None`) atomically.
    pub fn set_layer_parent(
        &mut self,
        layer_idx: usize,
        target_group_id: Option<u64>,
    ) -> Option<HistoryEntry> {
        let layer_id = self.layers.get(layer_idx)?.id;
        if let Some(gid) = target_group_id {
            if gid == layer_id {
                return None;
            }
            if self.layers.get(layer_idx)?.is_group {
                let g_idx = self.layers.iter().position(|l| l.id == gid)?;
                if self.layer_has_ancestor(g_idx, layer_id) {
                    return None;
                }
            }
        }
        let layer = self.layers.get_mut(layer_idx)?;
        if layer.parent_id == target_group_id {
            return None;
        }
        let before_meta = layer.meta_snapshot();
        layer.parent_id = target_group_id;
        let after_meta = layer.meta_snapshot();
        let mut ops = vec![HistoryEntry::LayerProps {
            layer_id,
            before: before_meta,
            after: after_meta,
        }];
        if let Some(gid) = target_group_id
            && let Some(g_idx) = self.layers.iter().position(|l| l.id == gid)
        {
            // Keep child contiguous directly below its group header
            let cur_idx = self.layers.iter().position(|l| l.id == layer_id)?;
            let target_idx = if cur_idx < g_idx { g_idx - 1 } else { g_idx };
            let mut idx = cur_idx;
            while idx < target_idx {
                self.layers.swap(idx, idx + 1);
                ops.push(HistoryEntry::MoveLayer {
                    from_idx: idx,
                    to_idx: idx + 1,
                });
                idx += 1;
            }
            while idx > target_idx {
                self.layers.swap(idx, idx - 1);
                ops.push(HistoryEntry::MoveLayer {
                    from_idx: idx,
                    to_idx: idx - 1,
                });
                idx -= 1;
            }
            self.active_layer = target_idx;
        }
        Some(HistoryEntry::Batch(ops))
    }

    /// Duplicates the active layer track above itself and selects the copy.
    pub fn duplicate_active_layer(&mut self) -> Option<HistoryEntry> {
        let cloned = self.layers.get(self.active_layer).cloned()?;
        Some(self.paste_layer(cloned))
    }

    /// Inserts a copied layer track above the active layer with a fresh ID and unique name.
    pub fn paste_layer(&mut self, mut layer: LayerTrack) -> HistoryEntry {
        let prev_active_layer = self.active_layer;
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
        self.layers.insert(insert_idx, layer.clone());
        self.active_layer = insert_idx;
        HistoryEntry::InsertLayer {
            idx: insert_idx,
            layer,
            prev_active_layer,
            next_active_layer: insert_idx,
        }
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
    pub fn paste_frame_snapshot(
        &mut self,
        hold: u32,
        cels: &[(u64, CanvasBuffer)],
    ) -> HistoryEntry {
        let prev_active_frame = self.active_frame;
        let insert_idx = (self.active_frame + 1).min(self.frame_holds.len());
        let clamped_hold = hold.max(1);
        self.frame_holds.insert(insert_idx, clamped_hold);
        let mut inserted_cels = Vec::new();
        for layer in &mut self.layers {
            layer.shift_cels_for_insert(insert_idx);
            if let Some((_, buf)) = cels.iter().find(|(id, _)| *id == layer.id) {
                layer.cels.insert(insert_idx, buf.clone());
                inserted_cels.push((layer.id, buf.clone()));
            }
        }
        if let Some(active) = self.layers.get_mut(self.active_layer)
            && !active.cels.contains_key(&insert_idx)
            && let Some((_, fallback)) = cels.first()
        {
            active.cels.insert(insert_idx, fallback.clone());
            inserted_cels.push((active.id, fallback.clone()));
        }
        self.active_frame = insert_idx;
        HistoryEntry::InsertFrame {
            idx: insert_idx,
            hold: clamped_hold,
            cels: inserted_cels,
            prev_active_frame,
            next_active_frame: insert_idx,
        }
    }

    /// Deletes the active layer track (and children if deleting a group) if at least 1 layer remains.
    pub fn delete_active_layer(&mut self) -> Option<HistoryEntry> {
        let idx = self.active_layer;
        if idx >= self.layers.len() {
            return None;
        }
        let (start, end) = self.layer_subtree_range(idx);
        let remove_count = end.saturating_sub(start);
        if self.layers.len().saturating_sub(remove_count) < 1 {
            return None;
        }
        if remove_count == 1 {
            let removed = self.layers.remove(idx);
            if self.active_layer >= self.layers.len() {
                self.active_layer = self.layers.len() - 1;
            }
            return Some(HistoryEntry::DeleteLayer {
                idx,
                layer: removed,
                prev_active_layer: idx,
                next_active_layer: self.active_layer,
            });
        }
        let mut ops = Vec::with_capacity(remove_count);
        for rem_idx in (start..end).rev() {
            let prev_act = self.active_layer;
            let removed = self.layers.remove(rem_idx);
            let next_act = prev_act.min(self.layers.len().saturating_sub(1));
            self.active_layer = next_act;
            ops.push(HistoryEntry::DeleteLayer {
                idx: rem_idx,
                layer: removed,
                prev_active_layer: prev_act,
                next_active_layer: next_act,
            });
        }
        Some(HistoryEntry::Batch(ops))
    }

    /// Moves the active layer (or entire group subtree) one step higher in the stack.
    pub fn move_active_layer_up(&mut self) -> Option<HistoryEntry> {
        let (start, end) = self.layer_subtree_range(self.active_layer);
        if end >= self.layers.len() {
            return None;
        }
        if start + 1 == end {
            let from_idx = self.active_layer;
            let to_idx = from_idx + 1;
            self.layers.swap(from_idx, to_idx);
            self.active_layer = to_idx;
            return Some(HistoryEntry::MoveLayer { from_idx, to_idx });
        }
        // Rotate group block [start..end] up over the element at `end`
        let mut ops = Vec::with_capacity(end - start);
        let mut pos = end;
        while pos > start {
            self.layers.swap(pos - 1, pos);
            ops.push(HistoryEntry::MoveLayer {
                from_idx: pos,
                to_idx: pos - 1,
            });
            pos -= 1;
        }
        self.active_layer += 1;
        Some(HistoryEntry::Batch(ops))
    }

    /// Moves the active layer (or entire group subtree) one step lower in the stack.
    pub fn move_active_layer_down(&mut self) -> Option<HistoryEntry> {
        let (start, end) = self.layer_subtree_range(self.active_layer);
        if start == 0 {
            return None;
        }
        if start + 1 == end {
            let from_idx = self.active_layer;
            let to_idx = from_idx - 1;
            self.layers.swap(from_idx, to_idx);
            self.active_layer = to_idx;
            return Some(HistoryEntry::MoveLayer { from_idx, to_idx });
        }
        let mut ops = Vec::with_capacity(end - start);
        let mut pos = start - 1;
        while pos + 1 < end {
            self.layers.swap(pos, pos + 1);
            ops.push(HistoryEntry::MoveLayer {
                from_idx: pos,
                to_idx: pos + 1,
            });
            pos += 1;
        }
        self.active_layer = self.active_layer.saturating_sub(1);
        Some(HistoryEntry::Batch(ops))
    }

    /// Merges the active layer down into the layer immediately below it across all keyframes.
    pub fn merge_active_layer_down(&mut self) -> Option<HistoryEntry> {
        if self.active_layer == 0 || self.active_layer >= self.layers.len() {
            return None;
        }
        if self.layers[self.active_layer].is_group || self.layers[self.active_layer - 1].is_group {
            return None;
        }
        let upper_idx = self.active_layer;
        let lower_before = self.layers[upper_idx - 1].clone();
        let upper = self.layers.remove(upper_idx);
        self.active_layer -= 1;
        let lower = &mut self.layers[self.active_layer];
        lower.text_data = None;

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
                if upper.clip_to_below {
                    merged.composite_clipped_with_mode(up_buf, upper.opacity, upper.blend_mode);
                } else {
                    merged.composite_over_with_mode(up_buf, upper.opacity, None, upper.blend_mode);
                }
            }
            lower.cels.insert(frame_idx, merged);
        }
        let lower_after = lower.clone();
        Some(HistoryEntry::MergeLayerDown {
            upper_idx,
            upper: Box::new(upper),
            lower_before: Box::new(lower_before),
            lower_after: Box::new(lower_after),
        })
    }

    /// Clears the active cel (or ensures a blank keyframe at `active_frame`), returning a delta.
    pub fn clear_active_cel(&mut self) -> Option<PixelDelta> {
        if !self.can_paint_layer(self.active_layer) {
            return None;
        }
        let w = self.width;
        let h = self.height;
        let frame_idx = self.active_frame;
        let layer = self.layers.get_mut(self.active_layer)?;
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
        if !self.can_paint_layer(self.active_layer) {
            return None;
        }
        let w = self.width;
        let h = self.height;
        let frame_idx = self.active_frame;
        let layer = self.layers.get_mut(self.active_layer)?;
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

    /// Shared helper to apply a reversible mutation on the active cel and return a [`PixelDelta`].
    pub fn record_active_cel_edit<F>(&mut self, op: F) -> Option<PixelDelta>
    where
        F: FnOnce(&mut CanvasBuffer, bool) -> Option<DirtyRect>,
    {
        if !self.can_paint_layer(self.active_layer) {
            return None;
        }
        let w = self.width;
        let h = self.height;
        let frame_idx = self.active_frame;
        let resolved = self
            .active_cel_ref()
            .cloned()
            .unwrap_or_else(|| CanvasBuffer::new(w, h));
        let layer = self.layers.get_mut(self.active_layer)?;
        let layer_id = layer.id;
        let alpha_lock = layer.alpha_lock;
        let cel = layer.ensure_cel_mut(frame_idx, w, h);
        if !cel.has_ink() && resolved.has_ink() {
            *cel = resolved;
        }
        let snapshot = cel.clone();
        let rect = op(cel, alpha_lock)?;
        let mut before_rgba = Vec::new();
        let mut after_rgba = Vec::new();
        snapshot.write_region_rgba(rect, &mut before_rgba);
        cel.write_region_rgba(rect, &mut after_rgba);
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
        self.flood_fill_active_cel_advanced(x, y, color, tolerance, 0, None, selection)
    }

    /// Flood-fills the active cel with fringe expansion and optional all-layers reference composite.
    #[allow(clippy::too_many_arguments)]
    pub fn flood_fill_active_cel_advanced(
        &mut self,
        x: u32,
        y: u32,
        color: Rgba,
        tolerance: u8,
        expand_px: u8,
        reference: Option<&CanvasBuffer>,
        selection: Option<&SelectionMask>,
    ) -> Option<PixelDelta> {
        self.record_active_cel_edit(|cel, alpha_lock| {
            cel.flood_fill_advanced(
                x, y, color, tolerance, expand_px, reference, alpha_lock, selection,
            )
        })
    }

    /// Draws a geometric shape (`Rect`, `Ellipse`, or `Polygon`) onto the active cel as a reversible [`PixelDelta`].
    pub fn draw_shape_active_cel(
        &mut self,
        kind: ShapeKind,
        points: &[(f32, f32)],
        color: Rgba,
        opts: ShapeOptions,
        selection: Option<&SelectionMask>,
    ) -> Option<PixelDelta> {
        self.record_active_cel_edit(|cel, alpha_lock| match kind {
            ShapeKind::Rect if points.len() >= 2 => {
                cel.draw_shape_rect(points[0], points[1], color, opts, alpha_lock, selection)
            }
            ShapeKind::Ellipse if points.len() >= 2 => {
                cel.draw_shape_ellipse(points[0], points[1], color, opts, alpha_lock, selection)
            }
            ShapeKind::Polygon => cel.draw_polygon(points, color, opts, alpha_lock, selection),
            _ => None,
        })
    }

    /// Draws a cubic Bézier curve onto the active cel as a reversible [`PixelDelta`].
    #[allow(clippy::too_many_arguments)]
    pub fn draw_bezier_active_cel(
        &mut self,
        p0: (f32, f32),
        c1: (f32, f32),
        c2: (f32, f32),
        p1: (f32, f32),
        brush: &BrushSettings,
        selection: Option<&SelectionMask>,
    ) -> Option<PixelDelta> {
        self.record_active_cel_edit(|cel, alpha_lock| {
            cel.draw_bezier_curve(p0, c1, c2, p1, brush, alpha_lock, selection)
        })
    }

    /// Draws an unlimited multi-point Bézier / spline curve onto the active cel as a [`PixelDelta`].
    pub fn draw_polybezier_active_cel(
        &mut self,
        points: &[(f32, f32)],
        brush: &BrushSettings,
        selection: Option<&SelectionMask>,
    ) -> Option<PixelDelta> {
        self.record_active_cel_edit(|cel, alpha_lock| {
            cel.draw_polybezier(points, brush, alpha_lock, selection)
        })
    }

    /// Rasterizes a Photoshop-style piecewise cubic Bézier path (`nodes`, optionally `closed`).
    pub fn draw_bezier_path_active_cel(
        &mut self,
        nodes: &[crate::canvas::BezierNode],
        closed: bool,
        opts: ShapeOptions,
        brush: &BrushSettings,
        selection: Option<&SelectionMask>,
    ) -> Option<PixelDelta> {
        self.record_active_cel_edit(|cel, alpha_lock| {
            cel.draw_bezier_path(nodes, closed, opts, brush, alpha_lock, selection)
        })
    }

    /// Draws a Linear or Radial gradient onto the active cel as a reversible [`PixelDelta`].
    #[allow(clippy::too_many_arguments)]
    pub fn draw_gradient_active_cel(
        &mut self,
        start: (f32, f32),
        end: (f32, f32),
        c0: Rgba,
        c1: Rgba,
        kind: GradientKind,
        selection: Option<&SelectionMask>,
    ) -> Option<PixelDelta> {
        self.record_active_cel_edit(|cel, alpha_lock| {
            cel.draw_gradient(start, end, c0, c1, kind, alpha_lock, selection)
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

    /// Applies an undo or redo [`HistoryEntry`] across pixels, layers, or timeline frames.
    pub fn apply_history_entry(&mut self, entry: &HistoryEntry, is_undo: bool) -> bool {
        match entry {
            HistoryEntry::Pixels(delta) => self.apply_delta(delta, is_undo),
            HistoryEntry::InsertLayer {
                idx,
                layer,
                prev_active_layer,
                next_active_layer,
            } => {
                if is_undo {
                    if self.layers.len() <= 1 {
                        return false;
                    }
                    if let Some(pos) = self.layers.iter().position(|l| l.id == layer.id) {
                        self.layers.remove(pos);
                    } else if *idx < self.layers.len() {
                        self.layers.remove(*idx);
                    }
                    self.active_layer = (*prev_active_layer).min(self.layers.len() - 1);
                } else {
                    let insert_at = (*idx).min(self.layers.len());
                    self.layers.insert(insert_at, layer.clone());
                    self.active_layer = (*next_active_layer).min(self.layers.len() - 1);
                }
                true
            }
            HistoryEntry::DeleteLayer {
                idx,
                layer,
                prev_active_layer,
                next_active_layer,
            } => {
                if is_undo {
                    let insert_at = (*idx).min(self.layers.len());
                    self.layers.insert(insert_at, layer.clone());
                    self.active_layer = (*prev_active_layer).min(self.layers.len() - 1);
                } else {
                    if self.layers.len() <= 1 {
                        return false;
                    }
                    if let Some(pos) = self.layers.iter().position(|l| l.id == layer.id) {
                        self.layers.remove(pos);
                    } else if *idx < self.layers.len() {
                        self.layers.remove(*idx);
                    }
                    self.active_layer = (*next_active_layer).min(self.layers.len() - 1);
                }
                true
            }
            HistoryEntry::MoveLayer { from_idx, to_idx } => {
                let (a, b, target_active) = if is_undo {
                    (*to_idx, *from_idx, *from_idx)
                } else {
                    (*from_idx, *to_idx, *to_idx)
                };
                if a >= self.layers.len() || b >= self.layers.len() {
                    return false;
                }
                self.layers.swap(a, b);
                self.active_layer = target_active.min(self.layers.len() - 1);
                true
            }
            HistoryEntry::MergeLayerDown {
                upper_idx,
                upper,
                lower_before,
                lower_after,
            } => {
                if is_undo {
                    let lower_idx = upper_idx.saturating_sub(1);
                    if lower_idx >= self.layers.len() {
                        return false;
                    }
                    self.layers[lower_idx] = (**lower_before).clone();
                    let insert_at = (*upper_idx).min(self.layers.len());
                    self.layers.insert(insert_at, (**upper).clone());
                    self.active_layer = insert_at;
                } else {
                    if *upper_idx == 0 || *upper_idx >= self.layers.len() {
                        return false;
                    }
                    self.layers.remove(*upper_idx);
                    self.layers[upper_idx - 1] = (**lower_after).clone();
                    self.active_layer = upper_idx - 1;
                }
                true
            }
            HistoryEntry::LayerProps {
                layer_id,
                before,
                after,
            } => {
                let Some((layer_idx, layer)) = self
                    .layers
                    .iter_mut()
                    .enumerate()
                    .find(|(_, l)| l.id == *layer_id)
                else {
                    return false;
                };
                let target = if is_undo { before } else { after };
                layer.apply_meta_snapshot(target);
                self.active_layer = layer_idx;
                true
            }
            HistoryEntry::InsertFrame {
                idx,
                hold,
                cels,
                prev_active_frame,
                next_active_frame,
            } => {
                if is_undo {
                    if self.frame_holds.len() <= 1 || *idx >= self.frame_holds.len() {
                        return false;
                    }
                    self.frame_holds.remove(*idx);
                    for layer in &mut self.layers {
                        layer.shift_cels_for_delete(*idx);
                    }
                    self.active_frame = (*prev_active_frame).min(self.frame_holds.len() - 1);
                } else {
                    let insert_at = (*idx).min(self.frame_holds.len());
                    self.frame_holds.insert(insert_at, (*hold).max(1));
                    for layer in &mut self.layers {
                        layer.shift_cels_for_insert(insert_at);
                        if let Some((_, buf)) = cels.iter().find(|(id, _)| *id == layer.id) {
                            layer.cels.insert(insert_at, buf.clone());
                        }
                    }
                    self.active_frame = (*next_active_frame).min(self.frame_holds.len() - 1);
                }
                true
            }
            HistoryEntry::DeleteFrame {
                idx,
                hold,
                cels,
                prev_active_frame,
                next_active_frame,
            } => {
                if is_undo {
                    let insert_at = (*idx).min(self.frame_holds.len());
                    self.frame_holds.insert(insert_at, (*hold).max(1));
                    for layer in &mut self.layers {
                        layer.shift_cels_for_insert(insert_at);
                        if let Some((_, buf)) = cels.iter().find(|(id, _)| *id == layer.id) {
                            layer.cels.insert(insert_at, buf.clone());
                        }
                    }
                    self.active_frame = (*prev_active_frame).min(self.frame_holds.len() - 1);
                } else {
                    if self.frame_holds.len() <= 1 || *idx >= self.frame_holds.len() {
                        return false;
                    }
                    self.frame_holds.remove(*idx);
                    for layer in &mut self.layers {
                        layer.shift_cels_for_delete(*idx);
                    }
                    self.active_frame = (*next_active_frame).min(self.frame_holds.len() - 1);
                }
                true
            }
            HistoryEntry::ReplaceCel {
                layer_id,
                frame_idx,
                before_cel,
                after_cel,
                prev_active_layer,
                prev_active_frame,
            } => {
                let Some((layer_idx, layer)) = self
                    .layers
                    .iter_mut()
                    .enumerate()
                    .find(|(_, l)| l.id == *layer_id)
                else {
                    return false;
                };
                let replacement = if is_undo { before_cel } else { after_cel };
                match replacement {
                    Some(buf) => {
                        layer.cels.insert(*frame_idx, buf.clone());
                    }
                    None => {
                        layer.cels.remove(frame_idx);
                    }
                }
                self.active_layer = if is_undo {
                    (*prev_active_layer).min(self.layers.len() - 1)
                } else {
                    layer_idx
                };
                self.active_frame = (*prev_active_frame).min(self.frame_holds.len() - 1);
                true
            }
            HistoryEntry::MoveFrame { from_idx, to_idx } => {
                if is_undo {
                    self.move_frame_internal(*to_idx, *from_idx)
                } else {
                    self.move_frame_internal(*from_idx, *to_idx)
                }
            }
            HistoryEntry::FrameHold {
                frame_idx,
                before_hold,
                after_hold,
            } => {
                let Some(slot) = self.frame_holds.get_mut(*frame_idx) else {
                    return false;
                };
                *slot = if is_undo { *before_hold } else { *after_hold }.max(1);
                if *frame_idx < self.frame_holds.len() {
                    self.active_frame = *frame_idx;
                }
                true
            }
            HistoryEntry::Batch(entries) => {
                if is_undo {
                    for e in entries.iter().rev() {
                        if !self.apply_history_entry(e, true) {
                            return false;
                        }
                    }
                } else {
                    for e in entries {
                        if !self.apply_history_entry(e, false) {
                            return false;
                        }
                    }
                }
                true
            }
        }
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
        if !self.can_paint_layer(self.active_layer) {
            return None;
        }
        let w = self.width;
        let h = self.height;
        let wf = w as f32;
        let hf = h as f32;
        let sym = self.symmetry;
        let cx = wf * sym.center_x;
        let cy = hf * sym.center_y;
        let frame_idx = self.active_frame;
        let layer = self.layers.get_mut(self.active_layer)?;
        let alpha_lock = layer.alpha_lock;
        let cel = layer.ensure_cel_mut(frame_idx, w, h);

        let mut dirty: Option<DirtyRect> = None;
        let mut combine = |rect: Option<DirtyRect>| {
            if let Some(r) = rect {
                dirty = Some(match dirty {
                    Some(prev) => prev.union(r),
                    None => r,
                });
            }
        };

        let mut strokes = vec![((x0, y0), (x1, y1))];
        if sym.radial_segments > 1 {
            let n = sym.radial_segments.clamp(2, 16);
            let rotate_pt = |px: f32, py: f32, sin_a: f32, cos_a: f32| -> (f32, f32) {
                let dx = px - cx;
                let dy = py - cy;
                (cx + dx * cos_a - dy * sin_a, cy + dx * sin_a + dy * cos_a)
            };
            if sym.kaleidoscope {
                // Mirror across the symmetry center vertical axis before radial stepping
                strokes.push(((2.0 * cx - x0, y0), (2.0 * cx - x1, y1)));
            }
            let base_len = strokes.len();
            for k in 1..n {
                let angle = (k as f32 / n as f32) * std::f32::consts::TAU;
                let (sin_a, cos_a) = angle.sin_cos();
                for i in 0..base_len {
                    let (a, b) = strokes[i];
                    strokes.push((
                        rotate_pt(a.0, a.1, sin_a, cos_a),
                        rotate_pt(b.0, b.1, sin_a, cos_a),
                    ));
                }
            }
        } else {
            if sym.mirror_x {
                let len = strokes.len();
                for i in 0..len {
                    let (a, b) = strokes[i];
                    strokes.push(((2.0 * cx - a.0, a.1), (2.0 * cx - b.0, b.1)));
                }
            }
            if sym.mirror_y {
                let len = strokes.len();
                for i in 0..len {
                    let (a, b) = strokes[i];
                    strokes.push(((a.0, 2.0 * cy - a.1), (b.0, 2.0 * cy - b.1)));
                }
            }
        }

        for (a, b) in strokes {
            combine(cel.draw_stroke_segment(a, b, brush, alpha_lock, selection));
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
        if !self.is_layer_effectively_visible(self.active_layer)
            || self.is_layer_effectively_locked(self.active_layer)
        {
            return None;
        }
        let layer = self.layers.get_mut(self.active_layer)?;
        if layer.is_group {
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

    #[allow(clippy::too_many_arguments)]
    fn composite_single_item(
        &self,
        idx: usize,
        frame_idx: usize,
        target: &mut CanvasBuffer,
        dst_origin: (u32, u32),
        rect: DirtyRect,
        opacity_mul: f32,
        tint: Option<[u8; 3]>,
        active_override: Option<&CanvasBuffer>,
        clipped: bool,
        force_full_normal: bool,
    ) {
        let layer = &self.layers[idx];
        let eff_opacity = if force_full_normal {
            1.0
        } else {
            layer.opacity * opacity_mul
        };
        let eff_mode = if tint.is_some() || force_full_normal {
            BlendMode::Normal
        } else {
            layer.blend_mode
        };
        if layer.is_group {
            let mut grp_buf = CanvasBuffer::new(rect.width, rect.height);
            self.composite_tree_rect(
                Some(layer.id),
                frame_idx,
                &mut grp_buf,
                (0, 0),
                rect,
                1.0,
                None,
                active_override,
            );
            target.composite_aligned_rect(
                dst_origin,
                &grp_buf,
                (0, 0),
                (rect.width, rect.height),
                eff_opacity,
                tint,
                eff_mode,
                clipped,
            );
        } else {
            let cel_opt = if frame_idx == self.active_frame
                && idx == self.active_layer
                && active_override.is_some()
            {
                active_override
            } else {
                layer.resolved_cel(frame_idx).map(|(_, b)| b)
            };
            if let Some(cel) = cel_opt {
                target.composite_aligned_rect(
                    dst_origin,
                    cel,
                    (rect.x, rect.y),
                    (rect.width, rect.height),
                    eff_opacity,
                    tint,
                    eff_mode,
                    clipped,
                );
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn composite_tree_rect(
        &self,
        parent_id: Option<u64>,
        frame_idx: usize,
        target: &mut CanvasBuffer,
        dst_origin: (u32, u32),
        rect: DirtyRect,
        opacity_mul: f32,
        tint: Option<[u8; 3]>,
        active_override: Option<&CanvasBuffer>,
    ) {
        let direct: Vec<usize> = self
            .layers
            .iter()
            .enumerate()
            .filter(|(_, l)| l.parent_id == parent_id)
            .map(|(i, _)| i)
            .collect();
        let mut i = 0;
        while i < direct.len() {
            let idx = direct[i];
            let base = &self.layers[idx];
            if !base.visible {
                i += 1;
                while i < direct.len() && self.layers[direct[i]].clip_to_below {
                    i += 1;
                }
                continue;
            }
            if base.clip_to_below {
                self.composite_single_item(
                    idx,
                    frame_idx,
                    target,
                    dst_origin,
                    rect,
                    opacity_mul,
                    tint,
                    active_override,
                    false,
                    false,
                );
                i += 1;
                continue;
            }
            let mut clip_end = i + 1;
            while clip_end < direct.len() && self.layers[direct[clip_end]].clip_to_below {
                clip_end += 1;
            }
            if clip_end == i + 1 || tint.is_some() {
                self.composite_single_item(
                    idx,
                    frame_idx,
                    target,
                    dst_origin,
                    rect,
                    opacity_mul,
                    tint,
                    active_override,
                    false,
                    false,
                );
            } else {
                let mut base_buf = CanvasBuffer::new(rect.width, rect.height);
                self.composite_single_item(
                    idx,
                    frame_idx,
                    &mut base_buf,
                    (0, 0),
                    rect,
                    1.0,
                    None,
                    active_override,
                    false,
                    true,
                );
                for &c_idx in &direct[i + 1..clip_end] {
                    if self.layers[c_idx].visible {
                        self.composite_single_item(
                            c_idx,
                            frame_idx,
                            &mut base_buf,
                            (0, 0),
                            rect,
                            1.0,
                            None,
                            active_override,
                            true,
                            false,
                        );
                    }
                }
                target.composite_aligned_rect(
                    dst_origin,
                    &base_buf,
                    (0, 0),
                    (rect.width, rect.height),
                    base.opacity * opacity_mul,
                    tint,
                    base.blend_mode,
                    false,
                );
            }
            i = clip_end;
        }
    }

    fn composite_frame_layers_into(
        &self,
        frame_idx: usize,
        target: &mut CanvasBuffer,
        rect: DirtyRect,
        opacity: f32,
        tint: Option<[u8; 3]>,
    ) {
        if !self.has_groups_or_clips() {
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
                    target.composite_region_over(cel, rect, layer.opacity * opacity, tint, mode);
                }
            }
        } else {
            self.composite_tree_rect(
                None,
                frame_idx,
                target,
                (rect.x, rect.y),
                rect,
                opacity,
                tint,
                None,
            );
        }
    }

    /// Renders background + onion skin overlays + layers below the active layer.
    #[must_use]
    pub fn render_underlay(&self, include_onion_skin: bool) -> CanvasBuffer {
        let mut out = CanvasBuffer::filled(self.width, self.height, self.background);
        let full = out.full_rect();

        if include_onion_skin && self.onion_skin.enabled {
            if let Some(prev_idx) = self.active_frame.checked_sub(1) {
                self.composite_frame_layers_into(
                    prev_idx,
                    &mut out,
                    full,
                    self.onion_skin.prev_opacity,
                    Some(self.onion_skin.prev_tint),
                );
            }
            if self.active_frame + 1 < self.frame_holds.len() {
                self.composite_frame_layers_into(
                    self.active_frame + 1,
                    &mut out,
                    full,
                    self.onion_skin.next_opacity,
                    Some(self.onion_skin.next_tint),
                );
            }
        }

        if !self.has_groups_or_clips() {
            for layer in self.layers.iter().take(self.active_layer) {
                if layer.visible
                    && let Some((_, cel)) = layer.resolved_cel(self.active_frame)
                {
                    out.composite_over_with_mode(cel, layer.opacity, None, layer.blend_mode);
                }
            }
        } else {
            for idx in 0..self.active_layer {
                let layer = &self.layers[idx];
                if !layer.is_group
                    && self.is_layer_effectively_visible(idx)
                    && let Some((_, cel)) = layer.resolved_cel(self.active_frame)
                {
                    out.composite_over_with_mode(cel, layer.opacity, None, layer.blend_mode);
                }
            }
        }

        out
    }

    /// Renders visible layers strictly above `active_layer` onto a transparent overlay buffer.
    ///
    /// Returns `None` if no visible upper layers contain ink on the active frame.
    #[must_use]
    pub fn render_above_active_overlay(&self) -> Option<CanvasBuffer> {
        let mut out: Option<CanvasBuffer> = None;
        for (idx, layer) in self.layers.iter().enumerate().skip(self.active_layer + 1) {
            if layer.is_group || !self.is_layer_effectively_visible(idx) {
                continue;
            }
            if let Some((_, cel)) = layer.resolved_cel(self.active_frame)
                && cel.has_ink()
            {
                let buf = out.get_or_insert_with(|| CanvasBuffer::new(self.width, self.height));
                buf.composite_over_with_mode(cel, layer.opacity, None, layer.blend_mode);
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
        if !self.has_groups_or_clips() {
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
        } else {
            target.fill_region(rect, self.background);
            if self.onion_skin.enabled {
                if let Some(prev_idx) = self.active_frame.checked_sub(1) {
                    self.composite_frame_layers_into(
                        prev_idx,
                        target,
                        rect,
                        self.onion_skin.prev_opacity,
                        Some(self.onion_skin.prev_tint),
                    );
                }
                if self.active_frame + 1 < self.frame_holds.len() {
                    self.composite_frame_layers_into(
                        self.active_frame + 1,
                        target,
                        rect,
                        self.onion_skin.next_opacity,
                        Some(self.onion_skin.next_tint),
                    );
                }
            }
            self.composite_tree_rect(
                None,
                self.active_frame,
                target,
                (rect.x, rect.y),
                rect,
                1.0,
                None,
                active_override,
            );
        }
    }

    /// Renders the complete composited frame into a new display buffer.
    #[must_use]
    pub fn render_composite(&self, include_onion_skin: bool) -> CanvasBuffer {
        if !self.has_groups_or_clips() {
            let mut out = self.render_underlay(include_onion_skin);
            for layer in self.layers.iter().skip(self.active_layer) {
                if layer.visible
                    && let Some((_, cel)) = layer.resolved_cel(self.active_frame)
                {
                    out.composite_over_with_mode(cel, layer.opacity, None, layer.blend_mode);
                }
            }
            return out;
        }
        let mut out = CanvasBuffer::filled(self.width, self.height, self.background);
        let full = out.full_rect();
        if include_onion_skin && self.onion_skin.enabled {
            if let Some(prev_idx) = self.active_frame.checked_sub(1) {
                self.composite_frame_layers_into(
                    prev_idx,
                    &mut out,
                    full,
                    self.onion_skin.prev_opacity,
                    Some(self.onion_skin.prev_tint),
                );
            }
            if self.active_frame + 1 < self.frame_holds.len() {
                self.composite_frame_layers_into(
                    self.active_frame + 1,
                    &mut out,
                    full,
                    self.onion_skin.next_opacity,
                    Some(self.onion_skin.next_tint),
                );
            }
        }
        self.composite_frame_layers_into(self.active_frame, &mut out, full, 1.0, None);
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
        let full = out.full_rect();
        self.composite_frame_layers_into(frame_idx, &mut out, full, 1.0, None);
        out
    }

    /// Adds a new layer above `active_layer` initialized with `image` at `active_frame` (centered).
    pub fn add_image_layer(&mut self, base_name: &str, image: &CanvasBuffer) -> HistoryEntry {
        let prev_active_layer = self.active_layer;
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
            clip_to_below: false,
            collapsed: false,
            is_group: false,
            parent_id: None,
            opacity: 1.0,
            blend_mode: BlendMode::Normal,
            text_data: None,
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
        self.layers.insert(insert_idx, layer.clone());
        self.active_layer = insert_idx;
        HistoryEntry::InsertLayer {
            idx: insert_idx,
            layer,
            prev_active_layer,
            next_active_layer: insert_idx,
        }
    }

    /// Applies an image adjustment or filter to the active cel as a single undoable [`PixelDelta`].
    pub fn apply_filter_active_cel(
        &mut self,
        op: crate::filters::FilterOp,
        selection: Option<&SelectionMask>,
    ) -> Option<PixelDelta> {
        if !self.can_paint_layer(self.active_layer) {
            return None;
        }
        let w = self.width;
        let h = self.height;
        let frame_idx = self.active_frame;
        let resolved = self
            .active_cel_ref()
            .cloned()
            .unwrap_or_else(|| CanvasBuffer::new(w, h));
        let layer = self.layers.get_mut(self.active_layer)?;
        let layer_id = layer.id;
        let alpha_lock = layer.alpha_lock;
        let (filtered, dirty) =
            crate::filters::apply_filter_to_buffer(&resolved, op, alpha_lock, selection);
        let rect = dirty?;
        let cel = layer.ensure_cel_mut(frame_idx, w, h);
        let mut before_rgba = Vec::new();
        let mut after_rgba = Vec::new();
        resolved.write_region_rgba(rect, &mut before_rgba);
        *cel = filtered;
        cel.write_region_rgba(rect, &mut after_rgba);
        (before_rgba != after_rgba).then_some(PixelDelta {
            layer_id,
            frame_idx,
            rect,
            before_rgba,
            after_rgba,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::HistoryStack;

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

        assert!(project.merge_active_layer_down().is_some());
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
        assert!(project.move_frame(1, 0).is_some());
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

    #[test]
    fn undo_redo_restores_deleted_merged_and_reordered_layers_and_frames() {
        let mut project = Project::new(8, 8);
        let mut history = HistoryStack::new(64);
        let brush = BrushSettings {
            color: Rgba::new(220, 40, 80, 255),
            size: 3.0,
            hardness: 1.0,
            ..BrushSettings::default()
        };

        // Add layer 2 and paint on it
        let add_entry = project.add_layer("Layer");
        history.push(add_entry);
        let added_id = project.layers[1].id;
        project.draw_stroke_segment(4.0, 4.0, 4.0, 4.0, &brush, None);
        assert!(project.layers[1].cels[&0].pixel(4, 4).unwrap().a > 0);

        // Delete layer 2 -> Undo restores it with same id & pixels -> Redo deletes again
        let del_entry = project.delete_active_layer().expect("delete layer");
        history.push(del_entry);
        assert_eq!(project.layers.len(), 1);

        let u1 = history.pop_undo().unwrap();
        assert!(project.apply_history_entry(&u1, true));
        assert_eq!(project.layers.len(), 2);
        assert_eq!(project.layers[1].id, added_id);
        assert!(project.layers[1].cels[&0].pixel(4, 4).unwrap().a > 0);

        let r1 = history.pop_redo().unwrap();
        assert!(project.apply_history_entry(&r1, false));
        assert_eq!(project.layers.len(), 1);

        // Undo deletion back, merge down, then undo merge
        let u2 = history.pop_undo().unwrap();
        assert!(project.apply_history_entry(&u2, true));
        let merge_entry = project.merge_active_layer_down().expect("merge down");
        history.push(merge_entry);
        assert_eq!(project.layers.len(), 1);
        assert!(project.layers[0].cels[&0].pixel(4, 4).unwrap().a > 0);

        let u3 = history.pop_undo().unwrap();
        assert!(project.apply_history_entry(&u3, true));
        assert_eq!(project.layers.len(), 2);
        assert_eq!(project.layers[0].cels[&0].pixel(4, 4).unwrap().a, 0);

        // Add and delete a frame, then undo frame deletion
        let f_add = project.add_frame_after_active();
        history.push(f_add);
        assert_eq!(project.frame_count(), 2);
        project.draw_stroke_segment(2.0, 2.0, 2.0, 2.0, &brush, None);

        let f_del = project.delete_active_frame().expect("delete frame");
        history.push(f_del);
        assert_eq!(project.frame_count(), 1);

        let uf = history.pop_undo().unwrap();
        assert!(project.apply_history_entry(&uf, true));
        assert_eq!(project.frame_count(), 2);
        assert!(project.layers[1].cels[&1].pixel(2, 2).unwrap().a > 0);
    }

    #[test]
    fn radial_and_kaleidoscope_symmetry_paints_all_sectors() {
        let mut project = Project::new(40, 40);
        project.symmetry.radial_segments = 4;
        project.symmetry.kaleidoscope = true;
        let brush = BrushSettings {
            size: 3.0,
            color: Rgba::new(255, 40, 120, 255),
            ..BrushSettings::default()
        };
        project.draw_stroke_segment(30.0, 20.0, 30.0, 20.0, &brush, None);
        let cel = project.active_cel_ref().expect("cel created");
        // Sector 0 (30, 20), Sector 1 (20, 30), Sector 2 (10, 20), Sector 3 (20, 10)
        assert!(cel.pixel(30, 20).unwrap().a > 200);
        assert!(cel.pixel(20, 30).unwrap().a > 200);
        assert!(cel.pixel(10, 20).unwrap().a > 200);
        assert!(cel.pixel(20, 10).unwrap().a > 200);
    }

    #[test]
    fn layer_groups_clipping_blend_modes_text_layers_and_symmetry_origin_work() {
        let mut project = Project::new(32, 32);
        project.background = Rgba::TRANSPARENT;

        // Custom symmetry axis x = 0.25 * 32 = 8.0; mirror of 4.5 is 11.5 (pixel 11)
        project.symmetry.mirror_x = true;
        project.symmetry.center_x = 0.25;
        let brush = BrushSettings {
            size: 2.0,
            color: Rgba::new(255, 0, 0, 255),
            ..BrushSettings::default()
        };
        project.draw_stroke_segment(4.5, 16.5, 4.5, 16.5, &brush, None);
        let cel0 = project.active_cel_ref().unwrap();
        assert!(cel0.pixel(4, 16).unwrap().a > 200);
        assert!(cel0.pixel(11, 16).unwrap().a > 200);

        // Clipping mask over base layer: clipped stroke outside base remains transparent
        project.add_layer("Clip");
        project.layers[1].clip_to_below = true;
        let blue = BrushSettings {
            size: 3.0,
            color: Rgba::new(0, 0, 255, 255),
            ..BrushSettings::default()
        };
        project.draw_stroke_segment(26.5, 26.5, 26.5, 26.5, &blue, None);
        project.draw_stroke_segment(4.5, 16.5, 4.5, 16.5, &blue, None);
        let comp = project.render_frame_flat(0, true);
        assert_eq!(comp.pixel(26, 26).unwrap().a, 0);
        assert!(comp.pixel(4, 16).unwrap().b > 200);

        // Group folder wrapping + cascade visibility + undoable delete
        let mut history = HistoryStack::new(16);
        let g_entry = project.add_group_layer("Folder");
        history.push(g_entry);
        let grp_id = project.active_layer_ref().unwrap().id;
        assert!(project.active_layer_ref().unwrap().is_group);
        let move_in = project.set_layer_parent(1, Some(grp_id)).unwrap();
        history.push(move_in);
        project
            .layers
            .iter_mut()
            .find(|l| l.id == grp_id)
            .unwrap()
            .visible = false;
        let hidden_comp = project.render_frame_flat(0, true);
        assert!(hidden_comp.pixel(4, 16).unwrap().r > 200);

        // Dedicated text-only layer blocks raster painting/paste/cuts until rasterized
        let t_entry = project.add_text_layer(
            "Text",
            TextLayerData {
                text: "Hi".to_owned(),
                origin_x: 2.0,
                origin_y: 2.0,
                font_size: 12.0,
                color: Rgba::BLACK,
                font_name: String::new(),
            },
            &[],
        );
        history.push(t_entry);
        assert!(!project.can_paint_layer(project.active_layer));
        assert!(project.ensure_active_cel_mut().is_none());
        let rast = project.rasterize_text_layer(project.active_layer).unwrap();
        history.push(rast);
        // Unhide group so rasterized child becomes paintable again
        assert!(!project.can_paint_layer(project.active_layer));
        project
            .layers
            .iter_mut()
            .find(|l| l.id == grp_id)
            .unwrap()
            .visible = true;
        assert!(project.can_paint_layer(project.active_layer));
    }
}
