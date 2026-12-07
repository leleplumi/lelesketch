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

            (Self::En, TextKey::Fps) => "FPS",
            (Self::PtBr, TextKey::Fps) => "FPS",

            (Self::En, TextKey::OnionSkin) => "Onion Skin",
            (Self::PtBr, TextKey::OnionSkin) => "Papel Cebola",

            (Self::En, TextKey::Language) => "Language",
            (Self::PtBr, TextKey::Language) => "Idioma",

            (Self::En, TextKey::Tools) => "Tools",
            (Self::PtBr, TextKey::Tools) => "Ferramentas",

            (Self::En, TextKey::Brush) => "Brush",
            (Self::PtBr, TextKey::Brush) => "Pincel",

            (Self::En, TextKey::Eraser) => "Eraser",
            (Self::PtBr, TextKey::Eraser) => "Borracha",

            (Self::En, TextKey::BrushSize) => "Size",
            (Self::PtBr, TextKey::BrushSize) => "Tamanho",

            (Self::En, TextKey::Opacity) => "Opacity",
            (Self::PtBr, TextKey::Opacity) => "Opacidade",

            (Self::En, TextKey::Color) => "Color",
            (Self::PtBr, TextKey::Color) => "Cor",

            (Self::En, TextKey::ClearFrame) => "Clear Frame",
            (Self::PtBr, TextKey::ClearFrame) => "Limpar Quadro",

            (Self::En, TextKey::Timeline) => "Timeline",
            (Self::PtBr, TextKey::Timeline) => "Linha do Tempo",

            (Self::En, TextKey::AddFrame) => "+ Frame",
            (Self::PtBr, TextKey::AddFrame) => "+ Quadro",

            (Self::En, TextKey::DuplicateFrame) => "Duplicate",
            (Self::PtBr, TextKey::DuplicateFrame) => "Duplicar",

            (Self::En, TextKey::DeleteFrame) => "Delete",
            (Self::PtBr, TextKey::DeleteFrame) => "Excluir",

            (Self::En, TextKey::FrameLabel) => "Frame",
            (Self::PtBr, TextKey::FrameLabel) => "Quadro",

            (Self::En, TextKey::ResetView) => "Reset Zoom",
            (Self::PtBr, TextKey::ResetView) => "Resetar Zoom",
        }
    }
}

/// Typed keys for every user-facing UI label.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextKey {
    AppTitle,
    Play,
    Pause,
    Fps,
    OnionSkin,
    Language,
    Tools,
    Brush,
    Eraser,
    BrushSize,
    Opacity,
    Color,
    ClearFrame,
    Timeline,
    AddFrame,
    DuplicateFrame,
    DeleteFrame,
    FrameLabel,
    ResetView,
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
    }

    #[test]
    fn toggle_switches_between_en_and_pt_br() {
        assert_eq!(Language::En.toggle(), Language::PtBr);
        assert_eq!(Language::PtBr.toggle(), Language::En);
    }
}
