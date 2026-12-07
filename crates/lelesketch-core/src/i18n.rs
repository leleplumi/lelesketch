//! Runtime localization catalog supporting English (`en`) and Portuguese (`pt-BR`).

/// Supported UI languages.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Language {
    #[default]
    En,
    PtBr,
}

impl Language {
    /// Short display code shown in the language selector.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::En => "EN",
            Self::PtBr => "PT-BR",
        }
    }

    /// Toggles between English and Portuguese.
    #[must_use]
    pub const fn toggle(self) -> Self {
        match self {
            Self::En => Self::PtBr,
            Self::PtBr => Self::En,
        }
    }

    /// Looks up the localized string for a [`TextKey`].
    #[must_use]
    pub const fn text(self, key: TextKey) -> &'static str {
        match (self, key) {
            (Self::En, TextKey::AppTitle) => "lelesketch",
            (Self::PtBr, TextKey::AppTitle) => "lelesketch",

            (Self::En, TextKey::Play) => "Play",
            (Self::PtBr, TextKey::Play) => "Reproduzir",

            (Self::En, TextKey::Pause) => "Pause",
            (Self::PtBr, TextKey::Pause) => "Pausar",

            (Self::En, TextKey::PrevFrame) => "Prev",
            (Self::PtBr, TextKey::PrevFrame) => "Anterior",

            (Self::En, TextKey::NextFrame) => "Next",
            (Self::PtBr, TextKey::NextFrame) => "Próximo",

            (Self::En, TextKey::Fps) => "FPS",
            (Self::PtBr, TextKey::Fps) => "FPS",

            (Self::En, TextKey::Hold) => "Hold",
            (Self::PtBr, TextKey::Hold) => "Duração",

            (Self::En, TextKey::OnionSkin) => "Onion Skin",
            (Self::PtBr, TextKey::OnionSkin) => "Papel Cebola",

            (Self::En, TextKey::Language) => "Lang",
            (Self::PtBr, TextKey::Language) => "Idioma",

            (Self::En, TextKey::Undo) => "Undo",
            (Self::PtBr, TextKey::Undo) => "Desfazer",

            (Self::En, TextKey::Redo) => "Redo",
            (Self::PtBr, TextKey::Redo) => "Refazer",

            (Self::En, TextKey::Tools) => "Tools",
            (Self::PtBr, TextKey::Tools) => "Ferramentas",

            (Self::En, TextKey::Brush) => "Brush",
            (Self::PtBr, TextKey::Brush) => "Pincel",

            (Self::En, TextKey::Eraser) => "Eraser",
            (Self::PtBr, TextKey::Eraser) => "Borracha",

            (Self::En, TextKey::Bucket) => "Paint Bucket",
            (Self::PtBr, TextKey::Bucket) => "Balde de Tinta",

            (Self::En, TextKey::Ruler) => "Line / Ruler",
            (Self::PtBr, TextKey::Ruler) => "Linha / Régua",

            (Self::En, TextKey::Eyedropper) => "Eyedropper",
            (Self::PtBr, TextKey::Eyedropper) => "Conta-gotas",

            (Self::En, TextKey::BrushSize) => "Size",
            (Self::PtBr, TextKey::BrushSize) => "Tamanho",

            (Self::En, TextKey::Opacity) => "Opacity",
            (Self::PtBr, TextKey::Opacity) => "Opacidade",

            (Self::En, TextKey::Hardness) => "Hardness",
            (Self::PtBr, TextKey::Hardness) => "Dureza",

            (Self::En, TextKey::Tolerance) => "Tolerance",
            (Self::PtBr, TextKey::Tolerance) => "Tolerância",

            (Self::En, TextKey::ColorSelector) => "Color Selector",
            (Self::PtBr, TextKey::ColorSelector) => "Seletor de Cor",

            (Self::En, TextKey::Layers) => "Layers",
            (Self::PtBr, TextKey::Layers) => "Camadas",

            (Self::En, TextKey::LayerOpacity) => "Layer Opacity",
            (Self::PtBr, TextKey::LayerOpacity) => "Opacidade da Camada",

            (Self::En, TextKey::AddLayer) => "New Layer",
            (Self::PtBr, TextKey::AddLayer) => "Nova Camada",

            (Self::En, TextKey::DuplicateLayer) => "Duplicate Layer",
            (Self::PtBr, TextKey::DuplicateLayer) => "Duplicar Camada",

            (Self::En, TextKey::DeleteLayer) => "Delete Layer",
            (Self::PtBr, TextKey::DeleteLayer) => "Excluir Camada",

            (Self::En, TextKey::MoveLayerUp) => "Move Up",
            (Self::PtBr, TextKey::MoveLayerUp) => "Subir Camada",

            (Self::En, TextKey::MoveLayerDown) => "Move Down",
            (Self::PtBr, TextKey::MoveLayerDown) => "Descer Camada",

            (Self::En, TextKey::BrushPresets) => "Brush Presets",
            (Self::PtBr, TextKey::BrushPresets) => "Predefinições de Pincel",

            (Self::En, TextKey::PresetPencil) => "Sketch Pencil",
            (Self::PtBr, TextKey::PresetPencil) => "Lápis Sketch",

            (Self::En, TextKey::PresetInk) => "Ink Pen",
            (Self::PtBr, TextKey::PresetInk) => "Caneta Nanquim",

            (Self::En, TextKey::PresetSoft) => "Soft Airbrush",
            (Self::PtBr, TextKey::PresetSoft) => "Aerógrafo Suave",

            (Self::En, TextKey::PresetMarker) => "Marker",
            (Self::PtBr, TextKey::PresetMarker) => "Marcador",

            (Self::En, TextKey::ClearLayer) => "Clear Layer",
            (Self::PtBr, TextKey::ClearLayer) => "Limpar Camada",

            (Self::En, TextKey::Timeline) => "Animation Timeline",
            (Self::PtBr, TextKey::Timeline) => "Linha do Tempo",

            (Self::En, TextKey::AddFrame) => "+ Frame",
            (Self::PtBr, TextKey::AddFrame) => "+ Quadro",

            (Self::En, TextKey::DuplicateFrame) => "Duplicate",
            (Self::PtBr, TextKey::DuplicateFrame) => "Duplicar",

            (Self::En, TextKey::DeleteFrame) => "Delete",
            (Self::PtBr, TextKey::DeleteFrame) => "Excluir",

            (Self::En, TextKey::FrameLabel) => "Frame",
            (Self::PtBr, TextKey::FrameLabel) => "Quadro",

            (Self::En, TextKey::ResetView) => "Fit View",
            (Self::PtBr, TextKey::ResetView) => "Ajustar Zoom",

            (Self::En, TextKey::LayerDefaultName) => "Layer",
            (Self::PtBr, TextKey::LayerDefaultName) => "Camada",

            (Self::En, TextKey::SwapColors) => "Swap FG/BG",
            (Self::PtBr, TextKey::SwapColors) => "Trocar Cores",
        }
    }
}

/// Typed keys for every user-facing UI label.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextKey {
    AppTitle,
    Play,
    Pause,
    PrevFrame,
    NextFrame,
    Fps,
    Hold,
    OnionSkin,
    Language,
    Undo,
    Redo,
    Tools,
    Brush,
    Eraser,
    Bucket,
    Ruler,
    Eyedropper,
    BrushSize,
    Opacity,
    Hardness,
    Tolerance,
    ColorSelector,
    Layers,
    LayerOpacity,
    AddLayer,
    DuplicateLayer,
    DeleteLayer,
    MoveLayerUp,
    MoveLayerDown,
    BrushPresets,
    PresetPencil,
    PresetInk,
    PresetSoft,
    PresetMarker,
    ClearLayer,
    Timeline,
    AddFrame,
    DuplicateFrame,
    DeleteFrame,
    FrameLabel,
    ResetView,
    LayerDefaultName,
    SwapColors,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn translations_differ_for_localized_labels() {
        assert_eq!(Language::En.text(TextKey::Play), "Play");
        assert_eq!(Language::PtBr.text(TextKey::Play), "Reproduzir");
        assert_eq!(Language::En.text(TextKey::OnionSkin), "Onion Skin");
        assert_eq!(Language::PtBr.text(TextKey::OnionSkin), "Papel Cebola");
        assert_eq!(Language::En.text(TextKey::Layers), "Layers");
        assert_eq!(Language::PtBr.text(TextKey::Layers), "Camadas");
    }

    #[test]
    fn toggle_switches_between_en_and_pt_br() {
        assert_eq!(Language::En.toggle(), Language::PtBr);
        assert_eq!(Language::PtBr.toggle(), Language::En);
    }
}
