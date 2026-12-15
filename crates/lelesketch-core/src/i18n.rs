//! Runtime localization catalog supporting English (`en`) and Portuguese (`pt-BR`).

use crate::canvas::{BlendMode, PressureMode};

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

    /// Localized name for a [`BlendMode`].
    #[must_use]
    pub const fn blend_mode(self, mode: BlendMode) -> &'static str {
        match (self, mode) {
            (Self::En, BlendMode::Normal) => "Normal",
            (Self::PtBr, BlendMode::Normal) => "Normal",
            (Self::En, BlendMode::Multiply) => "Multiply",
            (Self::PtBr, BlendMode::Multiply) => "Multiplicar",
            (Self::En, BlendMode::Screen) => "Screen",
            (Self::PtBr, BlendMode::Screen) => "Tela",
            (Self::En, BlendMode::Overlay) => "Overlay",
            (Self::PtBr, BlendMode::Overlay) => "Sobrepor",
            (Self::En, BlendMode::Add) => "Add",
            (Self::PtBr, BlendMode::Add) => "Adicionar",
            (Self::En, BlendMode::Darken) => "Darken",
            (Self::PtBr, BlendMode::Darken) => "Escurecer",
            (Self::En, BlendMode::Lighten) => "Lighten",
            (Self::PtBr, BlendMode::Lighten) => "Clarear",
            (Self::En, BlendMode::ColorDodge) => "Color Dodge",
            (Self::PtBr, BlendMode::ColorDodge) => "Subexposição (Dodge)",
            (Self::En, BlendMode::SoftLight) => "Soft Light",
            (Self::PtBr, BlendMode::SoftLight) => "Luz Suave",
            (Self::En, BlendMode::Difference) => "Difference",
            (Self::PtBr, BlendMode::Difference) => "Diferença",
        }
    }

    /// Localized name for a [`PressureMode`].
    #[must_use]
    pub const fn pressure_mode(self, mode: PressureMode) -> &'static str {
        match (self, mode) {
            (Self::En, PressureMode::Auto) => "Auto (Pen/Vel)",
            (Self::PtBr, PressureMode::Auto) => "Auto (Caneta/Vel)",
            (Self::En, PressureMode::Pen) => "Stylus Pen",
            (Self::PtBr, PressureMode::Pen) => "Caneta",
            (Self::En, PressureMode::Velocity) => "Velocity",
            (Self::PtBr, PressureMode::Velocity) => "Velocidade",
            (Self::En, PressureMode::Off) => "Off",
            (Self::PtBr, PressureMode::Off) => "Desligada",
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

            (Self::En, TextKey::MoveTransform) => "Move / Transform",
            (Self::PtBr, TextKey::MoveTransform) => "Mover / Transformar",

            (Self::En, TextKey::RectSelect) => "Rect Select",
            (Self::PtBr, TextKey::RectSelect) => "Seleção Retangular",

            (Self::En, TextKey::LassoSelect) => "Lasso Select",
            (Self::PtBr, TextKey::LassoSelect) => "Laço Livre",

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

            (Self::En, TextKey::BlendModeLabel) => "Blend",
            (Self::PtBr, TextKey::BlendModeLabel) => "Mesclagem",

            (Self::En, TextKey::AlphaLock) => "Alpha Lock",
            (Self::PtBr, TextKey::AlphaLock) => "Travar Alfa",

            (Self::En, TextKey::LockLayer) => "Lock Layer",
            (Self::PtBr, TextKey::LockLayer) => "Bloquear Camada",

            (Self::En, TextKey::MergeDown) => "Merge Down",
            (Self::PtBr, TextKey::MergeDown) => "Mesclar Abaixo",

            (Self::En, TextKey::FlipHorizontal) => "Flip H",
            (Self::PtBr, TextKey::FlipHorizontal) => "Espelhar H",

            (Self::En, TextKey::FlipVertical) => "Flip V",
            (Self::PtBr, TextKey::FlipVertical) => "Espelhar V",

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

            (Self::En, TextKey::ClearLayer) => "Clear Cel",
            (Self::PtBr, TextKey::ClearLayer) => "Limpar Quadro",

            (Self::En, TextKey::Timeline) => "Animation Timeline",
            (Self::PtBr, TextKey::Timeline) => "Linha do Tempo",

            (Self::En, TextKey::AddFrame) => "+ Frame",
            (Self::PtBr, TextKey::AddFrame) => "+ Quadro",

            (Self::En, TextKey::DuplicateFrame) => "Duplicate",
            (Self::PtBr, TextKey::DuplicateFrame) => "Duplicar",

            (Self::En, TextKey::DeleteFrame) => "Delete",
            (Self::PtBr, TextKey::DeleteFrame) => "Excluir",

            (Self::En, TextKey::NewKeyframe) => "+ Keyframe",
            (Self::PtBr, TextKey::NewKeyframe) => "+ Chave",

            (Self::En, TextKey::FrameLabel) => "Frame",
            (Self::PtBr, TextKey::FrameLabel) => "Quadro",

            (Self::En, TextKey::ResetView) => "Fit View",
            (Self::PtBr, TextKey::ResetView) => "Ajustar Zoom",

            (Self::En, TextKey::LayerDefaultName) => "Layer",
            (Self::PtBr, TextKey::LayerDefaultName) => "Camada",

            (Self::En, TextKey::SwapColors) => "Swap FG/BG",
            (Self::PtBr, TextKey::SwapColors) => "Trocar Cores",

            (Self::En, TextKey::Apply) => "Apply",
            (Self::PtBr, TextKey::Apply) => "Aplicar",

            (Self::En, TextKey::Cancel) => "Cancel",
            (Self::PtBr, TextKey::Cancel) => "Cancelar",

            (Self::En, TextKey::Deselect) => "Deselect",
            (Self::PtBr, TextKey::Deselect) => "Desmarcar",

            (Self::En, TextKey::Copy) => "Copy",
            (Self::PtBr, TextKey::Copy) => "Copiar",

            (Self::En, TextKey::Cut) => "Cut",
            (Self::PtBr, TextKey::Cut) => "Recortar",

            (Self::En, TextKey::Paste) => "Paste",
            (Self::PtBr, TextKey::Paste) => "Colar",

            (Self::En, TextKey::TextTool) => "Text",
            (Self::PtBr, TextKey::TextTool) => "Texto",

            (Self::En, TextKey::MirrorX) => "Mirror X",
            (Self::PtBr, TextKey::MirrorX) => "Espelhar X",

            (Self::En, TextKey::MirrorY) => "Mirror Y",
            (Self::PtBr, TextKey::MirrorY) => "Espelhar Y",

            (Self::En, TextKey::Stabilizer) => "Stabilizer",
            (Self::PtBr, TextKey::Stabilizer) => "Estabilizador",

            (Self::En, TextKey::Pressure) => "Pressure",
            (Self::PtBr, TextKey::Pressure) => "Pressão",

            (Self::En, TextKey::PressureSize) => "P.Size",
            (Self::PtBr, TextKey::PressureSize) => "P.Tam",

            (Self::En, TextKey::PressureOpacity) => "P.Opacity",
            (Self::PtBr, TextKey::PressureOpacity) => "P.Opac",

            (Self::En, TextKey::FontSize) => "Font Size",
            (Self::PtBr, TextKey::FontSize) => "Fonte",

            (Self::En, TextKey::TextInputLabel) => "Type text...",
            (Self::PtBr, TextKey::TextInputLabel) => "Digite o texto...",

            (Self::En, TextKey::Rename) => "Rename",
            (Self::PtBr, TextKey::Rename) => "Renomear",

            (Self::En, TextKey::QuickPalette) => "Quick Palette",
            (Self::PtBr, TextKey::QuickPalette) => "Paleta Rápida",

            (Self::En, TextKey::SelectAll) => "Select All",
            (Self::PtBr, TextKey::SelectAll) => "Selecionar Tudo",

            (Self::En, TextKey::Settings) => "Settings",
            (Self::PtBr, TextKey::Settings) => "Configurações",

            (Self::En, TextKey::ShortcutsTab) => "Shortcuts",
            (Self::PtBr, TextKey::ShortcutsTab) => "Atalhos",

            (Self::En, TextKey::GeneralTab) => "General",
            (Self::PtBr, TextKey::GeneralTab) => "Geral",

            (Self::En, TextKey::SearchShortcuts) => "Filter shortcuts...",
            (Self::PtBr, TextKey::SearchShortcuts) => "Filtrar atalhos...",

            (Self::En, TextKey::PressKeyPrompt) => "Press key...",
            (Self::PtBr, TextKey::PressKeyPrompt) => "Pressione tecla...",

            (Self::En, TextKey::ResetDefaults) => "Reset Defaults",
            (Self::PtBr, TextKey::ResetDefaults) => "Restaurar Padrão",

            (Self::En, TextKey::ZoomIn) => "Zoom In",
            (Self::PtBr, TextKey::ZoomIn) => "Aumentar Zoom",

            (Self::En, TextKey::ZoomOut) => "Zoom Out",
            (Self::PtBr, TextKey::ZoomOut) => "Diminuir Zoom",

            (Self::En, TextKey::BrushSizeDown) => "Decrease Brush Size",
            (Self::PtBr, TextKey::BrushSizeDown) => "Diminuir Pincel",

            (Self::En, TextKey::BrushSizeUp) => "Increase Brush Size",
            (Self::PtBr, TextKey::BrushSizeUp) => "Aumentar Pincel",

            (Self::En, TextKey::PlayPause) => "Play / Pause",
            (Self::PtBr, TextKey::PlayPause) => "Reproduzir / Pausar",

            (Self::En, TextKey::DeleteSelection) => "Delete Selection",
            (Self::PtBr, TextKey::DeleteSelection) => "Apagar Seleção",

            (Self::En, TextKey::PaletteLabel) => "Palette",
            (Self::PtBr, TextKey::PaletteLabel) => "Paleta",

            (Self::En, TextKey::AddSwatch) => "Add current color to palette",
            (Self::PtBr, TextKey::AddSwatch) => "Adicionar cor atual à paleta",

            (Self::En, TextKey::RemoveSwatch) => "Remove color",
            (Self::PtBr, TextKey::RemoveSwatch) => "Remover cor",

            (Self::En, TextKey::ReplaceSwatch) => "Replace with current color",
            (Self::PtBr, TextKey::ReplaceSwatch) => "Substituir pela cor atual",

            (Self::En, TextKey::ResetPalette) => "Reset Palette",
            (Self::PtBr, TextKey::ResetPalette) => "Restaurar Paleta",

            (Self::En, TextKey::DragHoldHint) => {
                "Drag right edge to adjust Hold; drag cell to reorder"
            }
            (Self::PtBr, TextKey::DragHoldHint) => {
                "Arraste a borda direita para duração; arraste a célula para reordenar"
            }

            (Self::En, TextKey::Pixelated) => "Pixelated (No AA)",
            (Self::PtBr, TextKey::Pixelated) => "Pixelado (Sem Meio-tom)",

            (Self::En, TextKey::PixelatedShort) => "Pixelated",
            (Self::PtBr, TextKey::PixelatedShort) => "Pixelado",

            (Self::En, TextKey::PixelatedTooltip) => {
                "Disable smooth edge halftones for crisp pixel-art strokes"
            }
            (Self::PtBr, TextKey::PixelatedTooltip) => {
                "Desativa a suavização de borda (meio-tom) para traços pixelados nítidos"
            }

            (Self::En, TextKey::FileMenu) => "File",
            (Self::PtBr, TextKey::FileMenu) => "Arquivo",

            (Self::En, TextKey::NewProject) => "New Project...",
            (Self::PtBr, TextKey::NewProject) => "Novo Projeto...",

            (Self::En, TextKey::OpenProject) => "Open Project...",
            (Self::PtBr, TextKey::OpenProject) => "Abrir Projeto...",

            (Self::En, TextKey::SaveProject) => "Save",
            (Self::PtBr, TextKey::SaveProject) => "Salvar",

            (Self::En, TextKey::SaveProjectAs) => "Save As...",
            (Self::PtBr, TextKey::SaveProjectAs) => "Salvar Como...",

            (Self::En, TextKey::ImportImage) => "Import Image Layer...",
            (Self::PtBr, TextKey::ImportImage) => "Importar Imagem como Camada...",

            (Self::En, TextKey::ImportAudio) => "Import Audio Track...",
            (Self::PtBr, TextKey::ImportAudio) => "Importar Áudio...",

            (Self::En, TextKey::ExportMenu) => "Export...",
            (Self::PtBr, TextKey::ExportMenu) => "Exportar...",

            (Self::En, TextKey::Create) => "Create",
            (Self::PtBr, TextKey::Create) => "Criar",

            (Self::En, TextKey::Width) => "Width",
            (Self::PtBr, TextKey::Width) => "Largura",

            (Self::En, TextKey::Height) => "Height",
            (Self::PtBr, TextKey::Height) => "Altura",

            (Self::En, TextKey::BackgroundLabel) => "Background",
            (Self::PtBr, TextKey::BackgroundLabel) => "Fundo",

            (Self::En, TextKey::WhiteBg) => "White",
            (Self::PtBr, TextKey::WhiteBg) => "Branco",

            (Self::En, TextKey::TransparentBg) => "Transparent",
            (Self::PtBr, TextKey::TransparentBg) => "Transparente",

            (Self::En, TextKey::ExportFormat) => "Format",
            (Self::PtBr, TextKey::ExportFormat) => "Formato",

            (Self::En, TextKey::FormatPng) => "Single Frame (PNG)",
            (Self::PtBr, TextKey::FormatPng) => "Quadro Atual (PNG)",

            (Self::En, TextKey::FormatPngSeq) => "PNG Image Sequence",
            (Self::PtBr, TextKey::FormatPngSeq) => "Sequência de Imagens (PNG)",

            (Self::En, TextKey::FormatGif) => "Animated GIF",
            (Self::PtBr, TextKey::FormatGif) => "GIF Animado",

            (Self::En, TextKey::FormatMp4) => "Video (MP4 / FFmpeg)",
            (Self::PtBr, TextKey::FormatMp4) => "Vídeo (MP4 / FFmpeg)",

            (Self::En, TextKey::FormatWav) => "Audio Track (WAV)",
            (Self::PtBr, TextKey::FormatWav) => "Faixa de Áudio (WAV)",

            (Self::En, TextKey::ExportScale) => "Scale",
            (Self::PtBr, TextKey::ExportScale) => "Escala",

            (Self::En, TextKey::NearestScale) => "Crisp Pixel Scale (Nearest)",
            (Self::PtBr, TextKey::NearestScale) => "Escala Pixelada Nítida (Nearest)",

            (Self::En, TextKey::ExpandHolds) => "Expand Frame Holds",
            (Self::PtBr, TextKey::ExpandHolds) => "Expandir Duração dos Quadros (Hold)",

            (Self::En, TextKey::IncludeAudio) => "Include Audio Track",
            (Self::PtBr, TextKey::IncludeAudio) => "Incluir Faixa de Áudio",

            (Self::En, TextKey::FfmpegMissing) => {
                "FFmpeg was not found in PATH (required for MP4 export)"
            }
            (Self::PtBr, TextKey::FfmpegMissing) => {
                "FFmpeg não encontrado no PATH (necessário para exportar MP4)"
            }

            (Self::En, TextKey::ExportAction) => "Export",
            (Self::PtBr, TextKey::ExportAction) => "Exportar",

            (Self::En, TextKey::SoundPanel) => "Audio",
            (Self::PtBr, TextKey::SoundPanel) => "Som",

            (Self::En, TextKey::NoAudioLoaded) => {
                "No audio track loaded — click Import to add WAV, MP3, OGG or FLAC"
            }
            (Self::PtBr, TextKey::NoAudioLoaded) => {
                "Nenhum áudio carregado — clique em Importar para adicionar WAV, MP3, OGG ou FLAC"
            }

            (Self::En, TextKey::Volume) => "Volume",
            (Self::PtBr, TextKey::Volume) => "Volume",

            (Self::En, TextKey::Mute) => "Mute",
            (Self::PtBr, TextKey::Mute) => "Silenciar",

            (Self::En, TextKey::AudioOffset) => "Offset (frames)",
            (Self::PtBr, TextKey::AudioOffset) => "Atraso (quadros)",

            (Self::En, TextKey::RemoveAudio) => "Remove Audio",
            (Self::PtBr, TextKey::RemoveAudio) => "Remover Áudio",

            (Self::En, TextKey::LoopLabel) => "Loop",
            (Self::PtBr, TextKey::LoopLabel) => "Loop",

            (Self::En, TextKey::PresetsLabel) => "Presets",
            (Self::PtBr, TextKey::PresetsLabel) => "Predefinições",

            (Self::En, TextKey::UpdatesTitle) => "Updates",
            (Self::PtBr, TextKey::UpdatesTitle) => "Atualizações",

            (Self::En, TextKey::CheckUpdates) => "Check for Updates",
            (Self::PtBr, TextKey::CheckUpdates) => "Verificar Atualizações",

            (Self::En, TextKey::CheckingUpdates) => "Checking for updates...",
            (Self::PtBr, TextKey::CheckingUpdates) => "Verificando atualizações...",

            (Self::En, TextKey::UpToDate) => "You are on the latest version",
            (Self::PtBr, TextKey::UpToDate) => "Você já está na versão mais recente",

            (Self::En, TextKey::UpdateAvailable) => "Update available",
            (Self::PtBr, TextKey::UpdateAvailable) => "Atualização disponível",

            (Self::En, TextKey::DownloadInstall) => "Download & Install",
            (Self::PtBr, TextKey::DownloadInstall) => "Baixar e Instalar",

            (Self::En, TextKey::DownloadingUpdate) => "Downloading update...",
            (Self::PtBr, TextKey::DownloadingUpdate) => "Baixando atualização...",

            (Self::En, TextKey::RestartToUpdate) => "Restart & Apply Update",
            (Self::PtBr, TextKey::RestartToUpdate) => "Reiniciar e Atualizar",

            (Self::En, TextKey::OpenRelease) => "Open on GitHub",
            (Self::PtBr, TextKey::OpenRelease) => "Abrir no GitHub",

            (Self::En, TextKey::AudioPreview) => "Listen",
            (Self::PtBr, TextKey::AudioPreview) => "Ouvir",

            (Self::En, TextKey::AudioScrub) => "Scrub",
            (Self::PtBr, TextKey::AudioScrub) => "Ouvir ao Arrastar",

            (Self::En, TextKey::AudioAlignFrame) => "Align to Frame",
            (Self::PtBr, TextKey::AudioAlignFrame) => "Alinhar ao Quadro",

            (Self::En, TextKey::AudioTrimIn) => "In",
            (Self::PtBr, TextKey::AudioTrimIn) => "Início",

            (Self::En, TextKey::AudioTrimOut) => "Out",
            (Self::PtBr, TextKey::AudioTrimOut) => "Fim",

            (Self::En, TextKey::AudioResetTrim) => "Reset Trim",
            (Self::PtBr, TextKey::AudioResetTrim) => "Resetar Corte",

            (Self::En, TextKey::LockAspect) => "Lock Aspect",
            (Self::PtBr, TextKey::LockAspect) => "Travar Proporção",

            (Self::En, TextKey::SwapOrientation) => "Swap Width / Height",
            (Self::PtBr, TextKey::SwapOrientation) => "Inverter Largura / Altura",

            (Self::En, TextKey::RatioFree) => "Free",
            (Self::PtBr, TextKey::RatioFree) => "Livre",

            (Self::En, TextKey::CategoryVideo) => "Animation / Video",
            (Self::PtBr, TextKey::CategoryVideo) => "Animação / Vídeo",

            (Self::En, TextKey::CategorySocial) => "Social / Vertical",
            (Self::PtBr, TextKey::CategorySocial) => "Social / Vertical",

            (Self::En, TextKey::CategoryPixel) => "Pixel Art",
            (Self::PtBr, TextKey::CategoryPixel) => "Pixel Art",

            (Self::En, TextKey::DarkBg) => "Dark",
            (Self::PtBr, TextKey::DarkBg) => "Escuro",

            (Self::En, TextKey::CustomBg) => "Custom",
            (Self::PtBr, TextKey::CustomBg) => "Cor",

            (Self::En, TextKey::PreviewLabel) => "Canvas Preview",
            (Self::PtBr, TextKey::PreviewLabel) => "Prévia do Canvas",

            (Self::En, TextKey::LandscapeLabel) => "Landscape",
            (Self::PtBr, TextKey::LandscapeLabel) => "Paisagem",

            (Self::En, TextKey::PortraitLabel) => "Portrait",
            (Self::PtBr, TextKey::PortraitLabel) => "Retrato",

            (Self::En, TextKey::SquareLabel) => "Square",
            (Self::PtBr, TextKey::SquareLabel) => "Quadrado",

            (Self::En, TextKey::UnsavedChangesTitle) => "Unsaved Changes",
            (Self::PtBr, TextKey::UnsavedChangesTitle) => "Alterações Não Salvas",

            (Self::En, TextKey::UnsavedChangesBody) => {
                "You have unsaved changes in the current project. Do you want to save before continuing?"
            }
            (Self::PtBr, TextKey::UnsavedChangesBody) => {
                "Você tem alterações não salvas no projeto atual. Deseja salvar antes de continuar?"
            }

            (Self::En, TextKey::SaveAndContinue) => "Save",
            (Self::PtBr, TextKey::SaveAndContinue) => "Salvar",

            (Self::En, TextKey::DiscardChanges) => "Discard",
            (Self::PtBr, TextKey::DiscardChanges) => "Descartar",

            (Self::En, TextKey::UsageStatsTitle) => "Usage Time",
            (Self::PtBr, TextKey::UsageStatsTitle) => "Tempo de Uso",

            (Self::En, TextKey::TotalAppTime) => "Total time in app",
            (Self::PtBr, TextKey::TotalAppTime) => "Tempo total no aplicativo",

            (Self::En, TextKey::CurrentSessionTime) => "Current session",
            (Self::PtBr, TextKey::CurrentSessionTime) => "Sessão atual",

            (Self::En, TextKey::LayoutTab) => "Layout",
            (Self::PtBr, TextKey::LayoutTab) => "Layout",

            (Self::En, TextKey::LayoutMenu) => "Layout",
            (Self::PtBr, TextKey::LayoutMenu) => "Layout",

            (Self::En, TextKey::DrawingOnlyMode) => "Drawing-only mode (hide animation)",
            (Self::PtBr, TextKey::DrawingOnlyMode) => "Modo só desenho (ocultar animação)",

            (Self::En, TextKey::AnimationTools) => "Animation (Timeline & Audio)",
            (Self::PtBr, TextKey::AnimationTools) => "Animação (Timeline e Áudio)",

            (Self::En, TextKey::ShowToolDock) => "Left Tool Dock",
            (Self::PtBr, TextKey::ShowToolDock) => "Barra de Ferramentas (Esquerda)",

            (Self::En, TextKey::ShowRightDock) => "Right Studio Dock",
            (Self::PtBr, TextKey::ShowRightDock) => "Painel Direito",

            (Self::En, TextKey::ShowColorPanel) => "Color Selector",
            (Self::PtBr, TextKey::ShowColorPanel) => "Seletor de Cores",

            (Self::En, TextKey::ShowLayersPanel) => "Layers Panel",
            (Self::PtBr, TextKey::ShowLayersPanel) => "Painel de Camadas",

            (Self::En, TextKey::ShowPresetsPanel) => "Brush Presets",
            (Self::PtBr, TextKey::ShowPresetsPanel) => "Predefinições de Pincel",

            (Self::En, TextKey::ShowStatusBar) => "Bottom Status Bar",
            (Self::PtBr, TextKey::ShowStatusBar) => "Barra de Status (Inferior)",

            (Self::En, TextKey::ResetLayout) => "Reset Layout",
            (Self::PtBr, TextKey::ResetLayout) => "Restaurar Layout",

            (Self::En, TextKey::ResizeHint) => "Drag panel edges or the Layers splitter to resize.",
            (Self::PtBr, TextKey::ResizeHint) => {
                "Arraste as bordas dos painéis ou a divisória de Camadas para redimensionar."
            }

            (Self::En, TextKey::PenTab) => "Pen & Pressure",
            (Self::PtBr, TextKey::PenTab) => "Caneta e Pressão",

            (Self::En, TextKey::PressureSource) => "Input Source",
            (Self::PtBr, TextKey::PressureSource) => "Fonte de Pressão",

            (Self::En, TextKey::PressureTargets) => "Modulate with Pressure",
            (Self::PtBr, TextKey::PressureTargets) => "Modular com a Pressão",

            (Self::En, TextKey::PressureHardness) => "Hardness",
            (Self::PtBr, TextKey::PressureHardness) => "Dureza",

            (Self::En, TextKey::PressureMinSize) => "Minimum Size",
            (Self::PtBr, TextKey::PressureMinSize) => "Tamanho Mínimo",

            (Self::En, TextKey::PressureMinOpacity) => "Minimum Opacity",
            (Self::PtBr, TextKey::PressureMinOpacity) => "Opacidade Mínima",

            (Self::En, TextKey::PressureCurve) => "Sensitivity Curve (Gamma)",
            (Self::PtBr, TextKey::PressureCurve) => "Curva de Sensibilidade (Gama)",

            (Self::En, TextKey::PressureSmoothing) => "Pressure Smoothing",
            (Self::PtBr, TextKey::PressureSmoothing) => "Suavização da Pressão",

            (Self::En, TextKey::CurveSoft) => "Light Touch",
            (Self::PtBr, TextKey::CurveSoft) => "Toque Leve",

            (Self::En, TextKey::CurveLinear) => "Linear",
            (Self::PtBr, TextKey::CurveLinear) => "Linear",

            (Self::En, TextKey::CurveHeavy) => "Firm Touch",
            (Self::PtBr, TextKey::CurveHeavy) => "Mão Firme",

            (Self::En, TextKey::PressureTestPad) => "Live Test Pad (draw with pen or mouse)",
            (Self::PtBr, TextKey::PressureTestPad) => {
                "Área de Teste ao Vivo (risque com caneta ou mouse)"
            }

            (Self::En, TextKey::PressureRaw) => "Raw",
            (Self::PtBr, TextKey::PressureRaw) => "Bruta",

            (Self::En, TextKey::PressureApplied) => "Output",
            (Self::PtBr, TextKey::PressureApplied) => "Saída",

            (Self::En, TextKey::ResetPenDefaults) => "Reset Pen Defaults",
            (Self::PtBr, TextKey::ResetPenDefaults) => "Restaurar Caneta",

            (Self::En, TextKey::MagicWand) => "Magic Wand",
            (Self::PtBr, TextKey::MagicWand) => "Varinha Mágica",

            (Self::En, TextKey::Contiguous) => "Contiguous",
            (Self::PtBr, TextKey::Contiguous) => "Contíguo",

            (Self::En, TextKey::AllLayers) => "All Layers",
            (Self::PtBr, TextKey::AllLayers) => "Todas Camadas",

            (Self::En, TextKey::InvertSelection) => "Invert",
            (Self::PtBr, TextKey::InvertSelection) => "Inverter",

            (Self::En, TextKey::GrowSelection) => "+Grow",
            (Self::PtBr, TextKey::GrowSelection) => "+Expandir",

            (Self::En, TextKey::ShrinkSelection) => "-Shrink",
            (Self::PtBr, TextKey::ShrinkSelection) => "-Contrair",

            (Self::En, TextKey::FeatherSelection) => "Feather",
            (Self::PtBr, TextKey::FeatherSelection) => "Suavizar",

            (Self::En, TextKey::AlphaToSelection) => "Alpha -> Sel",
            (Self::PtBr, TextKey::AlphaToSelection) => "Alfa -> Sel.",

            (Self::En, TextKey::Perspective) => "Perspective",
            (Self::PtBr, TextKey::Perspective) => "Perspectiva",

            (Self::En, TextKey::CenterOnCanvas) => "Center",
            (Self::PtBr, TextKey::CenterOnCanvas) => "Centralizar",

            (Self::En, TextKey::FitToCanvas) => "Fit Canvas",
            (Self::PtBr, TextKey::FitToCanvas) => "Ajustar",

            (Self::En, TextKey::Smudge) => "Smudge / Blur",
            (Self::PtBr, TextKey::Smudge) => "Borrão / Desfoque",

            (Self::En, TextKey::BlurBrush) => "Blur",
            (Self::PtBr, TextKey::BlurBrush) => "Desfoque",

            (Self::En, TextKey::ShapeTool) => "Shapes",
            (Self::PtBr, TextKey::ShapeTool) => "Formas",

            (Self::En, TextKey::GradientTool) => "Gradient",
            (Self::PtBr, TextKey::GradientTool) => "Gradiente",

            (Self::En, TextKey::BrushTipLabel) => "Tip",
            (Self::PtBr, TextKey::BrushTipLabel) => "Ponta",

            (Self::En, TextKey::TipRound) => "Round",
            (Self::PtBr, TextKey::TipRound) => "Redonda",

            (Self::En, TextKey::TipCalligraphy) => "Calligraphy",
            (Self::PtBr, TextKey::TipCalligraphy) => "Caligrafia",

            (Self::En, TextKey::TipChalk) => "Chalk / Charcoal",
            (Self::PtBr, TextKey::TipChalk) => "Giz / Carvão",

            (Self::En, TextKey::TipSplatter) => "Splatter",
            (Self::PtBr, TextKey::TipSplatter) => "Respingo",

            (Self::En, TextKey::TipAngle) => "Angle",
            (Self::PtBr, TextKey::TipAngle) => "Ângulo",

            (Self::En, TextKey::TipRoundness) => "Flatness",
            (Self::PtBr, TextKey::TipRoundness) => "Achat.",

            (Self::En, TextKey::TipScatter) => "Scatter",
            (Self::PtBr, TextKey::TipScatter) => "Dispersão",

            (Self::En, TextKey::ShapeRect) => "Rect",
            (Self::PtBr, TextKey::ShapeRect) => "Retângulo",

            (Self::En, TextKey::ShapeEllipse) => "Ellipse",
            (Self::PtBr, TextKey::ShapeEllipse) => "Elipse",

            (Self::En, TextKey::ShapePolygon) => "Polygon",
            (Self::PtBr, TextKey::ShapePolygon) => "Polígono",

            (Self::En, TextKey::ShapeBezier) => "Bézier",
            (Self::PtBr, TextKey::ShapeBezier) => "Bézier",

            (Self::En, TextKey::ShapeFill) => "Fill",
            (Self::PtBr, TextKey::ShapeFill) => "Preencher",

            (Self::En, TextKey::ShapeStroke) => "Outline",
            (Self::PtBr, TextKey::ShapeStroke) => "Contorno",

            (Self::En, TextKey::GradientLinear) => "Linear",
            (Self::PtBr, TextKey::GradientLinear) => "Linear",

            (Self::En, TextKey::GradientRadial) => "Radial",
            (Self::PtBr, TextKey::GradientRadial) => "Radial",

            (Self::En, TextKey::GradientTransparent) => "To Transparent",
            (Self::PtBr, TextKey::GradientTransparent) => "Transparente",

            (Self::En, TextKey::ExpandFill) => "Expand",
            (Self::PtBr, TextKey::ExpandFill) => "Expandir",

            (Self::En, TextKey::RadialSymmetry) => "Radial",
            (Self::PtBr, TextKey::RadialSymmetry) => "Radial",

            (Self::En, TextKey::Kaleidoscope) => "Kaleidoscope",
            (Self::PtBr, TextKey::Kaleidoscope) => "Caleidoscópio",

            (Self::En, TextKey::PixelGrid) => "Pixel Grid",
            (Self::PtBr, TextKey::PixelGrid) => "Grade Pixel",

            (Self::En, TextKey::PerspectiveGuide) => "Perspective",
            (Self::PtBr, TextKey::PerspectiveGuide) => "Perspectiva",

            (Self::En, TextKey::GuidesMenu) => "Guides",
            (Self::PtBr, TextKey::GuidesMenu) => "Guias",

            (Self::En, TextKey::AddGroup) => "New Group",
            (Self::PtBr, TextKey::AddGroup) => "Novo Grupo",
            (Self::En, TextKey::GroupDefaultName) => "Group",
            (Self::PtBr, TextKey::GroupDefaultName) => "Grupo",
            (Self::En, TextKey::ClipMask) => "Clipping Mask",
            (Self::PtBr, TextKey::ClipMask) => "Máscara de Recorte",
            (Self::En, TextKey::PutInGroup) => "Move into Group",
            (Self::PtBr, TextKey::PutInGroup) => "Mover para Grupo",
            (Self::En, TextKey::RemoveFromGroup) => "Remove from Group",
            (Self::PtBr, TextKey::RemoveFromGroup) => "Tirar do Grupo",
            (Self::En, TextKey::RasterizeText) => "Rasterize Text",
            (Self::PtBr, TextKey::RasterizeText) => "Rasterizar Texto",
            (Self::En, TextKey::EditText) => "Edit Text",
            (Self::PtBr, TextKey::EditText) => "Editar Texto",
            (Self::En, TextKey::TextLayerHint) => {
                "Type directly on canvas — Enter adds new line, Ctrl+Enter or Esc finishes"
            }
            (Self::PtBr, TextKey::TextLayerHint) => {
                "Digite direto no canvas — Enter quebra linha, Ctrl+Enter ou Esc finaliza"
            }
            (Self::En, TextKey::TextLayerReadOnly) => {
                "Text layer — switch to Text tool (T) to edit or Rasterize to paint"
            }
            (Self::PtBr, TextKey::TextLayerReadOnly) => {
                "Camada de texto — use Texto (T) para editar ou Rasterize para pintar"
            }
            (Self::En, TextKey::TextDefaultName) => "Text",
            (Self::PtBr, TextKey::TextDefaultName) => "Texto",
            (Self::En, TextKey::BezierHint) => {
                "Unlimited clicks — Backspace undoes last point, Enter finishes, Esc cancels"
            }
            (Self::PtBr, TextKey::BezierHint) => {
                "Cliques ilimitados — Backspace remove o último ponto, Enter finaliza, Esc cancela"
            }
            (Self::En, TextKey::ConfirmEnter) => "Finish (Enter)",
            (Self::PtBr, TextKey::ConfirmEnter) => "Finalizar (Enter)",
            (Self::En, TextKey::SymmetryCenter) => "Symmetry Axis",
            (Self::PtBr, TextKey::SymmetryCenter) => "Eixo de Simetria",
            (Self::En, TextKey::ResetSymmetry) => "Reset Axis",
            (Self::PtBr, TextKey::ResetSymmetry) => "Redefinir Eixo",

            (Self::En, TextKey::FiltersMenu) => "Filters",
            (Self::PtBr, TextKey::FiltersMenu) => "Filtros",
            (Self::En, TextKey::FilterHsl) => "Hue / Saturation / Lightness...",
            (Self::PtBr, TextKey::FilterHsl) => "Matiz / Saturação / Luminosidade...",
            (Self::En, TextKey::FilterBrightnessContrast) => "Brightness / Contrast...",
            (Self::PtBr, TextKey::FilterBrightnessContrast) => "Brilho / Contraste...",
            (Self::En, TextKey::FilterGaussianBlur) => "Gaussian Blur...",
            (Self::PtBr, TextKey::FilterGaussianBlur) => "Desfoque Gaussiano...",
            (Self::En, TextKey::FilterInvert) => "Invert Colors",
            (Self::PtBr, TextKey::FilterInvert) => "Inverter Cores",
            (Self::En, TextKey::FilterAutoOutline) => "Auto Outline...",
            (Self::PtBr, TextKey::FilterAutoOutline) => "Contorno Automático...",
            (Self::En, TextKey::Hue) => "Hue",
            (Self::PtBr, TextKey::Hue) => "Matiz",
            (Self::En, TextKey::Saturation) => "Saturation",
            (Self::PtBr, TextKey::Saturation) => "Saturação",
            (Self::En, TextKey::Lightness) => "Lightness",
            (Self::PtBr, TextKey::Lightness) => "Luminosidade",
            (Self::En, TextKey::Brightness) => "Brightness",
            (Self::PtBr, TextKey::Brightness) => "Brilho",
            (Self::En, TextKey::Contrast) => "Contrast",
            (Self::PtBr, TextKey::Contrast) => "Contraste",
            (Self::En, TextKey::BlurRadius) => "Radius",
            (Self::PtBr, TextKey::BlurRadius) => "Raio",
            (Self::En, TextKey::OutlineWidth) => "Outline Width",
            (Self::PtBr, TextKey::OutlineWidth) => "Espessura",
            (Self::En, TextKey::OutlineColor) => "Outline Color",
            (Self::PtBr, TextKey::OutlineColor) => "Cor do Contorno",

            (Self::En, TextKey::HintMove) => {
                "Move / Transform (V): drag selection, scale edges/corners (Shift locks ratio), Ctrl+Drag corner for perspective"
            }
            (Self::PtBr, TextKey::HintMove) => {
                "Mover / Transformar (V): arraste a seleção, escale bordas/cantos (Shift trava proporção) ou Ctrl+Canto para perspectiva"
            }
            (Self::En, TextKey::HintRectSelect) => {
                "Rectangle Select (M): drag to select a rectangular region"
            }
            (Self::PtBr, TextKey::HintRectSelect) => {
                "Seleção Retangular (M): arraste para selecionar uma região retangular"
            }
            (Self::En, TextKey::HintLasso) => {
                "Freehand Lasso (L): draw a custom outline to select pixels inside it"
            }
            (Self::PtBr, TextKey::HintLasso) => {
                "Laço Livre (L): desenhe um contorno livre para selecionar a área interna"
            }
            (Self::En, TextKey::HintMagicWand) => {
                "Magic Wand (W): click to select areas of similar color (adjust Tolerance & All Layers above)"
            }
            (Self::PtBr, TextKey::HintMagicWand) => {
                "Varinha Mágica (W): clique para selecionar cores parecidas (ajuste Tolerância e Todas Camadas acima)"
            }
            (Self::En, TextKey::HintBrush) => {
                "Brush (B): paint freehand strokes with stabilizer, pressure curve and textured brush tips"
            }
            (Self::PtBr, TextKey::HintBrush) => {
                "Pincel (B): desenhe traços livres com estabilizador, pressão da caneta e pontas texturizadas"
            }
            (Self::En, TextKey::HintSmudge) => {
                "Smudge / Blur (N): blend colors smoothly across strokes or soften sharp edges"
            }
            (Self::PtBr, TextKey::HintSmudge) => {
                "Borrar / Desfocar (N): misture cores existentes no desenho ou suavize bordas"
            }
            (Self::En, TextKey::HintEraser) => {
                "Eraser (E): erase pixels back to transparency on the active layer"
            }
            (Self::PtBr, TextKey::HintEraser) => {
                "Borracha (E): apaga pixels da camada ativa deixando transparente"
            }
            (Self::En, TextKey::HintBucket) => {
                "Paint Bucket (F): fill regions with solid color (supports Expand to prevent white fringes)"
            }
            (Self::PtBr, TextKey::HintBucket) => {
                "Balde de Tinta (F): preenche áreas com cor sólida (Expandir fecha bordas suaves)"
            }
            (Self::En, TextKey::HintGradient) => {
                "Gradient (G): drag across canvas for smooth Linear or Radial color transitions"
            }
            (Self::PtBr, TextKey::HintGradient) => {
                "Degradê (G): arraste no canvas para criar transições suaves Linear ou Radial"
            }
            (Self::En, TextKey::HintShape) => {
                "Shapes (U): Rect, Ellipse, Polygon, or Pen/Bézier (click = corner, drag = curve, Alt = break handle, click 1st point = close, Enter = commit)"
            }
            (Self::PtBr, TextKey::HintShape) => {
                "Formas (U): Retângulo, Elipse, Polígono ou Caneta/Bézier (clique = reto, arraste = curva, Alt = quebrar alça, clicar no 1º ponto = fechar, Enter = confirmar)"
            }
            (Self::En, TextKey::HintRuler) => {
                "Line / Ruler: drag straight lines cleanly, or snap automatically to Perspective vanishing points"
            }
            (Self::PtBr, TextKey::HintRuler) => {
                "Linha / Régua: trace linhas perfeitamente retas ou alinhe aos pontos de fuga de Perspectiva"
            }
            (Self::En, TextKey::HintEyedropper) => {
                "Eyedropper (I): sample any visible color on the canvas (quick shortcut: Ctrl/Alt+Click)"
            }
            (Self::PtBr, TextKey::HintEyedropper) => {
                "Conta-gotas (I): captura qualquer cor visível no canvas (atalho rápido: Ctrl/Alt+Clique)"
            }
            (Self::En, TextKey::HintTextTool) => {
                "Text Tool (T): click anywhere to create an editable Text layer and type directly on canvas"
            }
            (Self::PtBr, TextKey::HintTextTool) => {
                "Ferramenta Texto (T): clique no canvas para criar uma camada de Texto e digitar direto na tela"
            }
            (Self::En, TextKey::HintAlphaLock) => {
                "Alpha Lock: locks transparent pixels so you only color inside existing artwork"
            }
            (Self::PtBr, TextKey::HintAlphaLock) => {
                "Travar Alfa: bloqueia áreas transparentes para você sombrear ou pintar só dentro do desenho"
            }
            (Self::En, TextKey::HintContentLock) => {
                "Content Lock: locks the whole layer against painting, erasing or moving"
            }
            (Self::PtBr, TextKey::HintContentLock) => {
                "Travar Conteúdo: protege a camada inteira contra pintura, borracha e alterações"
            }
            (Self::En, TextKey::HintClipMask) => {
                "Clipping Mask: clips this layer's visibility strictly to the opaque pixels of the layer below"
            }
            (Self::PtBr, TextKey::HintClipMask) => {
                "Máscara de Recorte: recorta esta camada para aparecer apenas dentro da camada logo abaixo"
            }
            (Self::En, TextKey::HintGroup) => {
                "Create a Layer Group folder to organize layers, toggle visibility and blend them together"
            }
            (Self::PtBr, TextKey::HintGroup) => {
                "Cria uma Pasta/Grupo para organizar camadas e controlar opacidade, visibilidade e blend juntas"
            }
            (Self::En, TextKey::HintMirrorX) => {
                "Horizontal Mirror symmetry (drag the cyan circle handle on canvas to reposition the axis)"
            }
            (Self::PtBr, TextKey::HintMirrorX) => {
                "Simetria Espelho Horizontal (arraste o círculo azul no canvas para mover o eixo)"
            }
            (Self::En, TextKey::HintMirrorY) => {
                "Vertical Mirror symmetry (drag the cyan circle handle on canvas to reposition the axis)"
            }
            (Self::PtBr, TextKey::HintMirrorY) => {
                "Simetria Espelho Vertical (arraste o círculo azul no canvas para mover o eixo)"
            }
            (Self::En, TextKey::HintGuides) => {
                "Open Symmetry axis position/reset, Radial/Kaleidoscope, Pixel Grid and Perspective guides"
            }
            (Self::PtBr, TextKey::HintGuides) => {
                "Abrir opções de posição/redefinir eixo de Simetria, Radial, Grade Pixel e Perspectiva"
            }
            (Self::En, TextKey::HintFilters) => {
                "Apply live-preview Hue/Saturation, Brightness/Contrast, Blur, Invert or Auto Outline filters"
            }
            (Self::PtBr, TextKey::HintFilters) => {
                "Aplicar Matiz/Saturação, Brilho/Contraste, Desfoque, Inverter ou Contorno com prévia ao vivo"
            }
            (Self::En, TextKey::HintClearLayer) => "Clear all pixels from the current cel (Delete)",
            (Self::PtBr, TextKey::HintClearLayer) => {
                "Limpa todo o conteúdo da célula/camada atual (Delete)"
            }
            (Self::En, TextKey::HintStabilizer) => {
                "Stroke Stabilizer: smooths hand jitter for cleaner lineart (0% = raw, higher = smoother)"
            }
            (Self::PtBr, TextKey::HintStabilizer) => {
                "Estabilizador: suaviza tremores da mão para lineart mais limpa (maior = traço mais estável)"
            }
            (Self::En, TextKey::HintPressure) => {
                "Pressure source: choose Stylus Pen, Stroke Velocity, Auto or Off"
            }
            (Self::PtBr, TextKey::HintPressure) => {
                "Fonte de pressão: escolha Caneta Digitalizadora, Velocidade, Automático ou Desligada"
            }
            (Self::En, TextKey::HintBlendMode) => {
                "Layer Blend Mode: changes how this layer's colors combine with layers underneath"
            }
            (Self::PtBr, TextKey::HintBlendMode) => {
                "Modo de Mesclagem: define como as cores desta camada reagem com as camadas abaixo"
            }
            (Self::En, TextKey::HintOnionSkin) => {
                "Onion Skin: shows translucent ghosts of the previous and next animation frames"
            }
            (Self::PtBr, TextKey::HintOnionSkin) => {
                "Papel Cebola: exibe fantasmas translúcidos do quadro anterior e do próximo na animação"
            }
            (Self::En, TextKey::HintAddLayer) => {
                "Create a new empty raster layer above the active layer"
            }
            (Self::PtBr, TextKey::HintAddLayer) => {
                "Cria uma nova camada de desenho vazia acima da camada selecionada"
            }
            (Self::En, TextKey::HintAddTextLayer) => {
                "Switch to Text tool (T) to type directly on a dedicated editable Text layer"
            }
            (Self::PtBr, TextKey::HintAddTextLayer) => {
                "Ativa a ferramenta Texto (T) para digitar direto no canvas em uma camada própria de Texto"
            }
            (Self::En, TextKey::HintSwapColors) => "Swap Foreground and Background colors (X)",
            (Self::PtBr, TextKey::HintSwapColors) => "Inverte a cor principal e secundária (X)",

            (Self::En, TextKey::BrushOptionsLabel) => "Options",
            (Self::PtBr, TextKey::BrushOptionsLabel) => "Opções",
            (Self::En, TextKey::RefineLabel) => "Refine",
            (Self::PtBr, TextKey::RefineLabel) => "Refinar",
            (Self::En, TextKey::OutlinePixelated) => "Pixelated (No Halftones)",
            (Self::PtBr, TextKey::OutlinePixelated) => "Pixelado (Sem Meio-tom)",
            (Self::En, TextKey::OutlinePosLabel) => "Position",
            (Self::PtBr, TextKey::OutlinePosLabel) => "Posição",
            (Self::En, TextKey::OutlineOutside) => "Outside",
            (Self::PtBr, TextKey::OutlineOutside) => "Externo",
            (Self::En, TextKey::OutlineCenter) => "Center",
            (Self::PtBr, TextKey::OutlineCenter) => "Centralizado",
            (Self::En, TextKey::OutlineInside) => "Inside",
            (Self::PtBr, TextKey::OutlineInside) => "Interno",
            (Self::En, TextKey::ClosedPath) => "Close Path",
            (Self::PtBr, TextKey::ClosedPath) => "Fechar Caminho",

            // Phase 4: Viewport Rotation & Mirror View
            (Self::En, TextKey::MirrorView) => "Mirror View",
            (Self::PtBr, TextKey::MirrorView) => "Espelhar Visualização",
            (Self::En, TextKey::HintMirrorView) => {
                "Flip the canvas view horizontally without changing pixels"
            }
            (Self::PtBr, TextKey::HintMirrorView) => {
                "Espelha a visualização da tela horizontalmente sem alterar os pixels"
            }
            (Self::En, TextKey::ViewAngle) => "Angle",
            (Self::PtBr, TextKey::ViewAngle) => "Ângulo",
            (Self::En, TextKey::ResetRotation) => "Reset Rotation",
            (Self::PtBr, TextKey::ResetRotation) => "Zerar Rotação",
            (Self::En, TextKey::HintRotateView) => {
                "Rotate view (Shift+Middle-Drag or R+Drag). Click to reset to 0°"
            }
            (Self::PtBr, TextKey::HintRotateView) => {
                "Girar visualização (Shift+Botão do Meio ou R+Arrastar). Clique para zerar"
            }

            // Phase 4: Multi-Document Tabs
            (Self::En, TextKey::NewTab) => "New Tab",
            (Self::PtBr, TextKey::NewTab) => "Nova Aba",
            (Self::En, TextKey::CloseTab) => "Close Tab",
            (Self::PtBr, TextKey::CloseTab) => "Fechar Aba",
            (Self::En, TextKey::UntitledTab) => "Untitled",
            (Self::PtBr, TextKey::UntitledTab) => "Sem título",

            // Phase 4: Reference Image Panel
            (Self::En, TextKey::ReferencePanel) => "Reference Image",
            (Self::PtBr, TextKey::ReferencePanel) => "Imagem de Referência",
            (Self::En, TextKey::LoadReference) => "Load Image",
            (Self::PtBr, TextKey::LoadReference) => "Abrir Imagem",
            (Self::En, TextKey::PasteReference) => "Paste",
            (Self::PtBr, TextKey::PasteReference) => "Colar",
            (Self::En, TextKey::ClearReference) => "Clear",
            (Self::PtBr, TextKey::ClearReference) => "Limpar",
            (Self::En, TextKey::ResetRefView) => "Reset",
            (Self::PtBr, TextKey::ResetRefView) => "Ajustar",
            (Self::En, TextKey::RefGrayscale) => "Grayscale",
            (Self::PtBr, TextKey::RefGrayscale) => "Escala de Cinza",
            (Self::En, TextKey::RefPickHint) => {
                "Drag to pan · Scroll to zoom · Alt+Click or Right-Click picks color"
            }
            (Self::PtBr, TextKey::RefPickHint) => {
                "Arraste para mover · Roda para zoom · Alt+Clique ou Botão Direito captura a cor"
            }
            (Self::En, TextKey::ShowReferencePanel) => "Reference Panel",
            (Self::PtBr, TextKey::ShowReferencePanel) => "Painel de Referência",

            // Phase 4: Visual History Panel
            (Self::En, TextKey::HistoryPanel) => "History",
            (Self::PtBr, TextKey::HistoryPanel) => "Histórico",
            (Self::En, TextKey::InitialState) => "Initial State",
            (Self::PtBr, TextKey::InitialState) => "Estado Inicial",
            (Self::En, TextKey::ShowHistoryPanel) => "History Panel",
            (Self::PtBr, TextKey::ShowHistoryPanel) => "Painel de Histórico",
            (Self::En, TextKey::HistoryJumpHint) => "Click any step to jump to that state",
            (Self::PtBr, TextKey::HistoryJumpHint) => {
                "Clique em qualquer etapa para voltar ou avançar até ela"
            }

            // Phase 4: Palette Manager
            (Self::En, TextKey::PaletteMenu) => "Palette",
            (Self::PtBr, TextKey::PaletteMenu) => "Paleta",
            (Self::En, TextKey::ImportPalette) => "Import (.hex / .gpl)...",
            (Self::PtBr, TextKey::ImportPalette) => "Importar (.hex / .gpl)...",
            (Self::En, TextKey::ExportPaletteHex) => "Export .hex...",
            (Self::PtBr, TextKey::ExportPaletteHex) => "Exportar .hex...",
            (Self::En, TextKey::ExportPaletteGpl) => "Export .gpl...",
            (Self::PtBr, TextKey::ExportPaletteGpl) => "Exportar .gpl...",
            (Self::En, TextKey::ExtractPalette) => "Extract from Canvas",
            (Self::PtBr, TextKey::ExtractPalette) => "Extrair da Tela",

            // Phase 4: Autosave & Crash Recovery
            (Self::En, TextKey::RecoveryTitle) => "Recover Unsaved Session?",
            (Self::PtBr, TextKey::RecoveryTitle) => "Recuperar Sessão Anterior?",
            (Self::En, TextKey::RecoveryBody) => {
                "An automatic recovery snapshot was found from a previous session that did not close cleanly."
            }
            (Self::PtBr, TextKey::RecoveryBody) => {
                "Foi encontrado um backup automático de uma sessão anterior que não foi fechada normalmente."
            }
            (Self::En, TextKey::RestoreSession) => "Restore",
            (Self::PtBr, TextKey::RestoreSession) => "Restaurar",
            (Self::En, TextKey::DiscardRecovery) => "Discard",
            (Self::PtBr, TextKey::DiscardRecovery) => "Descartar",
            (Self::En, TextKey::AutosaveNotice) => "Autosave restored",
            (Self::PtBr, TextKey::AutosaveNotice) => "Backup automático restaurado",

            // Text font & Reference window polish
            (Self::En, TextKey::FontFamily) => "Font",
            (Self::PtBr, TextKey::FontFamily) => "Fonte",
            (Self::En, TextKey::DefaultFont) => "Default",
            (Self::PtBr, TextKey::DefaultFont) => "Padrão",
            (Self::En, TextKey::LoadFont) => "Load .ttf / .otf...",
            (Self::PtBr, TextKey::LoadFont) => "Carregar .ttf / .otf...",
            (Self::En, TextKey::RefWindowOpacity) => "Window",
            (Self::PtBr, TextKey::RefWindowOpacity) => "Janela",
            (Self::En, TextKey::RefPickColor) => "Eyedropper",
            (Self::PtBr, TextKey::RefPickColor) => "Conta-gotas",
            (Self::En, TextKey::PresetCalligraphy) => "Calligraphy",
            (Self::PtBr, TextKey::PresetCalligraphy) => "Caligrafia",
            (Self::En, TextKey::PresetCharcoal) => "Charcoal",
            (Self::PtBr, TextKey::PresetCharcoal) => "Carvão",
            (Self::En, TextKey::PresetFineliner) => "Fineliner",
            (Self::PtBr, TextKey::PresetFineliner) => "Caneta Fina",
            (Self::En, TextKey::PresetPixel) => "Pixel Pen",
            (Self::PtBr, TextKey::PresetPixel) => "Caneta Pixel",
            (Self::En, TextKey::PressureMenu) => "Pressure",
            (Self::PtBr, TextKey::PressureMenu) => "Pressão",
            (Self::En, TextKey::SearchFontHint) => "Search font...",
            (Self::PtBr, TextKey::SearchFontHint) => "Pesquisar fonte...",

            // Appearance & Theme System (v2.0.1)
            (Self::En, TextKey::AppearanceTab) => "Appearance",
            (Self::PtBr, TextKey::AppearanceTab) => "Aparência",
            (Self::En, TextKey::BaseThemeLabel) => "Base Theme",
            (Self::PtBr, TextKey::BaseThemeLabel) => "Tema Base",
            (Self::En, TextKey::ThemeDarkSlate) => "Studio Dark",
            (Self::PtBr, TextKey::ThemeDarkSlate) => "Escuro Padrão",
            (Self::En, TextKey::ThemeOledBlack) => "OLED Black",
            (Self::PtBr, TextKey::ThemeOledBlack) => "OLED Preto",
            (Self::En, TextKey::ThemeNightRose) => "Night Rose",
            (Self::PtBr, TextKey::ThemeNightRose) => "Rosa Noite",
            (Self::En, TextKey::ThemeWarmMocha) => "Warm Mocha",
            (Self::PtBr, TextKey::ThemeWarmMocha) => "Café Quente",
            (Self::En, TextKey::ThemeLightStudio) => "Light Studio",
            (Self::PtBr, TextKey::ThemeLightStudio) => "Claro Studio",
            (Self::En, TextKey::AccentColorLabel) => "Accent Color",
            (Self::PtBr, TextKey::AccentColorLabel) => "Cor de Destaque",
            (Self::En, TextKey::ThemePreviewLabel) => "Live Preview",
            (Self::PtBr, TextKey::ThemePreviewLabel) => "Prévia ao Vivo",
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
    MoveTransform,
    RectSelect,
    LassoSelect,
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
    BlendModeLabel,
    AlphaLock,
    LockLayer,
    MergeDown,
    FlipHorizontal,
    FlipVertical,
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
    NewKeyframe,
    FrameLabel,
    ResetView,
    LayerDefaultName,
    SwapColors,
    Apply,
    Cancel,
    Deselect,
    Copy,
    Cut,
    Paste,
    TextTool,
    MirrorX,
    MirrorY,
    Stabilizer,
    Pressure,
    PressureSize,
    PressureOpacity,
    FontSize,
    TextInputLabel,
    Rename,
    QuickPalette,
    SelectAll,
    Settings,
    ShortcutsTab,
    GeneralTab,
    SearchShortcuts,
    PressKeyPrompt,
    ResetDefaults,
    ZoomIn,
    ZoomOut,
    BrushSizeDown,
    BrushSizeUp,
    PlayPause,
    DeleteSelection,
    PaletteLabel,
    AddSwatch,
    RemoveSwatch,
    ReplaceSwatch,
    ResetPalette,
    DragHoldHint,
    Pixelated,
    PixelatedShort,
    PixelatedTooltip,
    FileMenu,
    NewProject,
    OpenProject,
    SaveProject,
    SaveProjectAs,
    ImportImage,
    ImportAudio,
    ExportMenu,
    Create,
    Width,
    Height,
    BackgroundLabel,
    WhiteBg,
    TransparentBg,
    ExportFormat,
    FormatPng,
    FormatPngSeq,
    FormatGif,
    FormatMp4,
    FormatWav,
    ExportScale,
    NearestScale,
    ExpandHolds,
    IncludeAudio,
    FfmpegMissing,
    ExportAction,
    SoundPanel,
    NoAudioLoaded,
    Volume,
    Mute,
    AudioOffset,
    RemoveAudio,
    LoopLabel,
    PresetsLabel,
    UpdatesTitle,
    CheckUpdates,
    CheckingUpdates,
    UpToDate,
    UpdateAvailable,
    DownloadInstall,
    DownloadingUpdate,
    RestartToUpdate,
    OpenRelease,
    AudioPreview,
    AudioScrub,
    AudioAlignFrame,
    AudioTrimIn,
    AudioTrimOut,
    AudioResetTrim,
    LockAspect,
    SwapOrientation,
    RatioFree,
    CategoryVideo,
    CategorySocial,
    CategoryPixel,
    DarkBg,
    CustomBg,
    PreviewLabel,
    LandscapeLabel,
    PortraitLabel,
    SquareLabel,
    UnsavedChangesTitle,
    UnsavedChangesBody,
    SaveAndContinue,
    DiscardChanges,
    UsageStatsTitle,
    TotalAppTime,
    CurrentSessionTime,
    LayoutTab,
    LayoutMenu,
    DrawingOnlyMode,
    AnimationTools,
    ShowToolDock,
    ShowRightDock,
    ShowColorPanel,
    ShowLayersPanel,
    ShowPresetsPanel,
    ShowStatusBar,
    ResetLayout,
    ResizeHint,
    PenTab,
    PressureSource,
    PressureTargets,
    PressureHardness,
    PressureMinSize,
    PressureMinOpacity,
    PressureCurve,
    PressureSmoothing,
    CurveSoft,
    CurveLinear,
    CurveHeavy,
    PressureTestPad,
    PressureRaw,
    PressureApplied,
    ResetPenDefaults,
    MagicWand,
    Contiguous,
    AllLayers,
    InvertSelection,
    GrowSelection,
    ShrinkSelection,
    FeatherSelection,
    AlphaToSelection,
    Perspective,
    CenterOnCanvas,
    FitToCanvas,
    Smudge,
    BlurBrush,
    ShapeTool,
    GradientTool,
    BrushTipLabel,
    TipRound,
    TipCalligraphy,
    TipChalk,
    TipSplatter,
    TipAngle,
    TipRoundness,
    TipScatter,
    ShapeRect,
    ShapeEllipse,
    ShapePolygon,
    ShapeBezier,
    ShapeFill,
    ShapeStroke,
    GradientLinear,
    GradientRadial,
    GradientTransparent,
    ExpandFill,
    RadialSymmetry,
    Kaleidoscope,
    PixelGrid,
    PerspectiveGuide,
    GuidesMenu,
    AddGroup,
    GroupDefaultName,
    ClipMask,
    PutInGroup,
    RemoveFromGroup,
    RasterizeText,
    EditText,
    TextLayerHint,
    TextLayerReadOnly,
    TextDefaultName,
    BezierHint,
    ConfirmEnter,
    SymmetryCenter,
    ResetSymmetry,
    FiltersMenu,
    FilterHsl,
    FilterBrightnessContrast,
    FilterGaussianBlur,
    FilterInvert,
    FilterAutoOutline,
    Hue,
    Saturation,
    Lightness,
    Brightness,
    Contrast,
    BlurRadius,
    OutlineWidth,
    OutlineColor,
    HintMove,
    HintRectSelect,
    HintLasso,
    HintMagicWand,
    HintBrush,
    HintSmudge,
    HintEraser,
    HintBucket,
    HintGradient,
    HintShape,
    HintRuler,
    HintEyedropper,
    HintTextTool,
    HintAlphaLock,
    HintContentLock,
    HintClipMask,
    HintGroup,
    HintMirrorX,
    HintMirrorY,
    HintGuides,
    HintFilters,
    HintClearLayer,
    HintStabilizer,
    HintPressure,
    HintBlendMode,
    HintOnionSkin,
    HintAddLayer,
    HintAddTextLayer,
    HintSwapColors,
    BrushOptionsLabel,
    RefineLabel,
    OutlinePixelated,
    OutlinePosLabel,
    OutlineOutside,
    OutlineCenter,
    OutlineInside,
    ClosedPath,
    MirrorView,
    HintMirrorView,
    ViewAngle,
    ResetRotation,
    HintRotateView,
    NewTab,
    CloseTab,
    UntitledTab,
    ReferencePanel,
    LoadReference,
    PasteReference,
    ClearReference,
    ResetRefView,
    RefGrayscale,
    RefPickHint,
    ShowReferencePanel,
    HistoryPanel,
    InitialState,
    ShowHistoryPanel,
    HistoryJumpHint,
    PaletteMenu,
    ImportPalette,
    ExportPaletteHex,
    ExportPaletteGpl,
    ExtractPalette,
    RecoveryTitle,
    RecoveryBody,
    RestoreSession,
    DiscardRecovery,
    AutosaveNotice,
    FontFamily,
    DefaultFont,
    LoadFont,
    RefWindowOpacity,
    RefPickColor,
    PresetCalligraphy,
    PresetCharcoal,
    PresetFineliner,
    PresetPixel,
    PressureMenu,
    SearchFontHint,
    AppearanceTab,
    BaseThemeLabel,
    ThemeDarkSlate,
    ThemeOledBlack,
    ThemeNightRose,
    ThemeWarmMocha,
    ThemeLightStudio,
    AccentColorLabel,
    ThemePreviewLabel,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn translations_differ_for_localized_labels() {
        assert_eq!(Language::En.text(TextKey::Play), "Play");
        assert_eq!(Language::PtBr.text(TextKey::Play), "Reproduzir");
        assert_eq!(Language::En.text(TextKey::AlphaLock), "Alpha Lock");
        assert_eq!(Language::PtBr.text(TextKey::AlphaLock), "Travar Alfa");
    }

    #[test]
    fn toggle_switches_between_en_and_pt_br() {
        assert_eq!(Language::En.toggle(), Language::PtBr);
        assert_eq!(Language::PtBr.toggle(), Language::En);
    }
}
