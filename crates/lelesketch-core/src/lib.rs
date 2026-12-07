//! Core headless domain logic for `lelesketch`.

pub mod canvas;
pub mod document;
pub mod history;
pub mod i18n;
pub mod selection;

pub use canvas::{BlendMode, BrushMode, BrushPreset, BrushSettings, CanvasBuffer, DirtyRect, Rgba};
pub use document::{LayerTrack, OnionSkinSettings, Project};
pub use history::{HistoryStack, PixelDelta, StrokeRecorder};
pub use i18n::{Language, TextKey};
pub use selection::{FloatingTransform, SelectionMask};
