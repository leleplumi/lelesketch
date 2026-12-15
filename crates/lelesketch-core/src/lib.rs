//! Core headless domain logic for `lelesketch`.

pub mod audio;
pub mod canvas;
pub mod document;
pub mod filters;
pub mod history;
pub mod i18n;
pub mod io;
pub mod selection;
pub mod text;

pub use audio::{AudioTrack, PEAKS_PER_SECOND};
pub use canvas::{
    BezierNode, BlendMode, BrushMode, BrushPreset, BrushSettings, BrushTip, CanvasBuffer,
    DirtyRect, GradientKind, PressureMode, Rgba, ShapeKind, ShapeOptions, SymmetrySettings,
    sample_bezier_path, sample_spline_points,
};
pub use document::{LayerTrack, OnionSkinSettings, Project};
pub use filters::{FilterOp, OutlineCache, OutlinePosition, apply_filter_to_buffer};
pub use history::{HistoryEntry, HistoryStack, LayerMetaSnapshot, PixelDelta, StrokeRecorder};
pub use i18n::{Language, TextKey};
pub use io::{
    ExportOptions, decode_icon_rgba, decode_image_bytes, export_gif_to_file, export_png_sequence,
    export_png_to_file, extract_canvas_palette, format_gpl_palette, format_hex_palette,
    load_project_from_bytes, load_project_from_file, parse_gpl_palette, parse_hex_palette,
    render_export_rgba_image, save_project_to_bytes, save_project_to_file,
};
pub use selection::{FloatingTransform, SelectionMask};
pub use text::{
    TextLayerData, TextLayoutMetrics, TextStamp, is_valid_font_bytes, measure_text_box,
    rasterize_text,
};
