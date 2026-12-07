//! Core headless domain logic for `lelesketch`.

pub mod canvas;
pub mod document;
pub mod history;
pub mod i18n;

pub use canvas::{BrushMode, BrushPreset, BrushSettings, CanvasBuffer, DirtyRect, Rgba};
pub use document::{Frame, Layer, OnionSkinSettings, Project};
pub use history::{HistoryStack, PixelDelta, StrokeRecorder};
pub use i18n::{Language, TextKey};
