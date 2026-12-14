//! Core headless domain logic for `lelesketch`.

pub mod audio;
pub mod canvas;
pub mod document;
pub mod history;
pub mod i18n;
pub mod io;
pub mod selection;
pub mod text;

pub use audio::{AudioTrack, PEAKS_PER_SECOND};
pub use canvas::{
    BlendMode, BrushMode, BrushPreset, BrushSettings, CanvasBuffer, DirtyRect, PressureMode, Rgba,
    SymmetrySettings,
};
pub use document::{LayerTrack, OnionSkinSettings, Project};
pub use history::{HistoryEntry, HistoryStack, LayerMetaSnapshot, PixelDelta, StrokeRecorder};
pub use i18n::{Language, TextKey};
pub use io::{
    ExportOptions, decode_icon_rgba, decode_image_bytes, export_gif_to_file, export_png_sequence,
    export_png_to_file, load_project_from_bytes, load_project_from_file, render_export_rgba_image,
    save_project_to_bytes, save_project_to_file,
};
pub use selection::{FloatingTransform, SelectionMask};
pub use text::{TextStamp, rasterize_text};
