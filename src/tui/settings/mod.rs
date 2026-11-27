mod view;

use crate::platform::appearance::{ColorTheme, Language};
pub(super) use view::draw;

use crate::platform::{environment, files::input_path};
use crate::settings::{
    ASR_LANG_ENV, IndexSettings, OCR_LANG_ENV, PDF_OCR_ENV, PdfOcr, WHISPER_MODEL_ENV,
};
use crate::store::Notebook;
use anyhow::{Context, Result};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::path::PathBuf;

#[derive(Clone, Copy)]
enum Field {
    PdfOcr,
    OcrLanguages,
    SpeechLanguage,
    WhisperModel,
    ChunkSize,
    ChunkOverlap,
    VideoOcr,
    VideoInterval,
}

const FIELDS: [Field; 8] = [
    Field::PdfOcr,
    Field::OcrLanguages,
    Field::SpeechLanguage,
    Field::WhisperModel,
    Field::ChunkSize,
    Field::ChunkOverlap,
    Field::VideoOcr,
    Field::VideoInterval,
];
const INPUT_LIMIT: usize = 16384;

impl Field {
    fn label(self, language: Language) -> &'static str {
        match self {
            Self::PdfOcr => language.text("OCR de PDF", "PDF OCR"),
            Self::OcrLanguages => language.text("Idiomas do OCR", "OCR languages"),
            Self::SpeechLanguage => language.text("Idioma da fala", "Speech language"),
            Self::WhisperModel => language.text("Modelo Whisper", "Whisper model"),
            Self::ChunkSize => language.text("Tamanho dos trechos", "Chunk size"),
            Self::ChunkOverlap => language.text("Sobreposição", "Chunk overlap"),
            Self::VideoOcr => language.text("OCR de vídeo", "Video OCR"),
            Self::VideoInterval => language.text("Intervalo de vídeo", "Video frame interval"),
        }
    }

    fn description(self, language: Language) -> &'static str {
        match self {
            Self::PdfOcr => {
                language.text("Auto analisa páginas vazias ou com imagens quando o Tesseract está disponível. All analisa todas as páginas e pode demorar mais. Off usa só o texto nativo. Reindexe os PDFs afetados.", "Auto scans blank pages or pages with images when Tesseract is available. All scans every page and may take longer. Off uses the embedded text. Reindex affected PDFs.")
            }
            Self::OcrLanguages => {
                language.text("Use os idiomas instalados no Tesseract, como por ou por+eng. Isso altera o texto reconhecido em imagens, PDFs e quadros de vídeo. Reindexe os arquivos que passaram por OCR.", "Use installed Tesseract languages, such as eng or por+eng. This controls text recognition in images, PDFs and video frames. Reindex files that use OCR.")
            }
            Self::SpeechLanguage => {
                language.text("Auto detecta o idioma. Use um código como pt para fixar português. Isso altera a transcrição da fala. Reindexe áudios e vídeos com fala.", "Auto detects the language. Use a code such as en to require English. This affects speech recognition. Reindex audio and video with speech.")
            }
            Self::WhisperModel => {
                language.text("Informe o caminho de um modelo GGML local para transcrição. Vazio procura base e depois tiny no diretório de dados. Modelos maiores tendem a exigir mais memória. Reindexe áudios e vídeos com fala.", "Enter the path to a local GGML model for transcription. Leave it blank to look for base, then tiny, in the data directory. Larger models tend to use more memory. Reindex audio and video with speech.")
            }
            Self::ChunkSize => {
                language.text("Limite de 256 a 4.000 caracteres por trecho. Menores localizam passagens mais específicas, enquanto maiores levam mais contexto. Reindexe os arquivos para dividir o texto novamente.", "Use 256 to 4,000 characters per chunk. Smaller chunks locate tighter passages. Larger ones provide more context. Reindex to split the text again.")
            }
            Self::ChunkOverlap => {
                language.text("Caracteres repetidos entre trechos vizinhos para preservar contexto na divisão. Aceita 0 até um valor menor que metade do trecho. Mais sobreposição pode aumentar o índice. Reindexe os arquivos para aplicar.", "Repeat characters between neighboring chunks to retain context. Use 0 to less than half the chunk size. More overlap may grow the index. Reindex to apply.")
            }
            Self::VideoOcr => {
                language.text("Extrai texto visível em quadros com o Tesseract. Desligar pode acelerar a importação, e a transcrição da fala continua. Reindexe os vídeos afetados.", "Extract visible text from frames with Tesseract. Turning this off may speed up imports, while speech transcription continues. Reindex affected videos.")
            }
            Self::VideoInterval => {
                language.text("Intervalo mínimo de 5 a 300 segundos entre quadros. Um intervalo menor pode captar textos que mudam rápido. O limite de 36 quadros pode aumentar o intervalo efetivo. Reindexe os vídeos afetados.", "Use 5 to 300 seconds between frames. Shorter intervals can capture fast-changing text. The 36-frame limit may increase the effective interval. Reindex affected videos.")
            }
        }
    }

    fn environment(self) -> Option<String> {
        let key = match self {
            Self::PdfOcr => PDF_OCR_ENV,
            Self::OcrLanguages => OCR_LANG_ENV,
            Self::SpeechLanguage => ASR_LANG_ENV,
            Self::WhisperModel => WHISPER_MODEL_ENV,
            _ => return None,
        };
        let (name, value) = environment::configured(key)?;
        (matches!(self, Self::WhisperModel) || value.to_str().is_some()).then_some(name)
    }

    fn value(self, settings: &IndexSettings, language: Language) -> String {
        match self {
            Self::PdfOcr => settings.pdf_ocr.as_str().to_owned(),
            Self::OcrLanguages => settings.ocr_languages.clone(),
            Self::SpeechLanguage => settings.asr_language.clone(),
            Self::WhisperModel => settings
                .whisper_model
                .as_ref()
                .map(|path| path.to_string_lossy().into_owned())
                .unwrap_or_default(),
            Self::ChunkSize => settings.chunk_size.to_string(),
            Self::ChunkOverlap => settings.chunk_overlap.to_string(),
            Self::VideoOcr => if settings.video_ocr {
                language.text("Ligado", "On")
            } else {
                language.text("Desligado", "Off")
            }
            .to_owned(),
            Self::VideoInterval => settings.video_interval_secs.to_string(),
        }
    }

    fn display(self, settings: &IndexSettings, language: Language) -> String {
        let value = self.value(settings, language);
        if matches!(self, Self::WhisperModel) && value.is_empty() {
            language.text("Automático", "Automatic").to_owned()
        } else {
            value
        }
    }

    fn edit(self, settings: &mut IndexSettings, value: &str, language: Language) -> Result<()> {
        match self {
            Self::OcrLanguages => settings.ocr_languages = value.to_owned(),
            Self::SpeechLanguage => settings.asr_language = value.to_owned(),
            Self::WhisperModel => {
                settings.whisper_model = if value.is_empty() {
                    None
                } else {
                    Some(std::path::absolute(input_path(PathBuf::from(value)))?)
                };
            }
            Self::ChunkSize => {
                settings.chunk_size = value.parse().context(language.text(
                    "Informe um número de caracteres.",
                    "Enter a character count.",
                ))?
            }
            Self::ChunkOverlap => {
                settings.chunk_overlap = value.parse().context(language.text(
                    "Informe um número de caracteres.",
                    "Enter a character count.",
                ))?
            }
            Self::VideoInterval => {
                settings.video_interval_secs = value.parse().context(language.text(
                    "Informe o intervalo em segundos.",
                    "Enter the interval in seconds.",
                ))?
            }
            Self::PdfOcr | Self::VideoOcr => return Ok(()),
        }
        Ok(())
    }
}

pub(super) struct SettingsScreen {
    saved: IndexSettings,
    draft: IndexSettings,
    environment: IndexSettings,
    scope_label: Option<String>,
    color_theme: ColorTheme,
    language: Language,
    selected: usize,
    editing: Option<String>,
    message: String,
    has_error: bool,
    detail_scroll: u16,
    detail_height: u16,
}

pub(super) enum Action {
    Stay,
    Back,
    OpenScope,
    SaveTheme(ColorTheme),
    SaveLanguage(Language),
}

impl SettingsScreen {
    pub(super) fn is_editing(&self) -> bool {
        self.editing.is_some()
    }

    pub(super) fn has_changes(&self) -> bool {
        self.draft != self.saved
    }

    pub(super) fn new(
        saved: IndexSettings,
        scope_label: Option<&str>,
        color_theme: ColorTheme,
        language: Language,
    ) -> Result<Self> {
        Ok(Self {
            draft: saved.clone(),
            environment: saved.clone().with_environment()?,
            saved,
            scope_label: scope_label.map(str::to_owned),
            color_theme,
            language,
            selected: 0,
            editing: None,
            message: String::new(),
            has_error: false,
            detail_scroll: 0,
            detail_height: 1,
        })
    }

    fn field(&self) -> Option<Field> {
        let offset = self.theme_position() + 2;
        self.selected.checked_sub(offset).map(|index| FIELDS[index])
    }

    fn theme_position(&self) -> usize {
        usize::from(self.scope_label.is_some())
    }

    fn theme_selected(&self) -> bool {
        self.selected == self.theme_position()
    }

    fn language_selected(&self) -> bool {
        self.selected == self.theme_position() + 1
    }

    pub(super) fn language_saved(&mut self, language: Language, scope_label: &str) {
        self.language = language;
        if let Some(label) = &mut self.scope_label {
            *label = scope_label.to_owned();
        }
        self.notify(
            language.text("Idioma salvo.", "Language saved.").to_owned(),
            false,
        );
    }

    pub(super) fn theme_saved(&mut self, theme: ColorTheme) {
        self.color_theme = theme;
        self.notify(
            match self.language {
                Language::Pt => {
                    format!("Tema {} salvo.", theme.label(self.language).to_lowercase())
                }
                Language::En => format!("{} theme saved.", theme.label(self.language)),
            },
            false,
        );
    }

    pub(super) fn scope_saved(&mut self, label: &str) {
        self.scope_label = Some(label.to_owned());
        self.notify(
            self.language
                .text(
                    "Escopo salvo. Vale para as próximas buscas.",
                    "Search scope saved for future searches.",
                )
                .to_owned(),
            false,
        );
    }

    pub(super) fn paste(&mut self, text: &str) {
        if let Some(value) = &mut self.editing {
            for ch in text.chars().filter(|ch| !ch.is_control()) {
                if value.len() + ch.len_utf8() > INPUT_LIMIT {
                    break;
                }
                value.push(ch);
            }
        }
    }

    pub(super) fn key(
        &mut self,
        key: KeyEvent,
        notebook: &Notebook,
        has_documents: bool,
    ) -> Action {
        let language = self.language;
        let field = self.field();
        if let (Some(field), Some(value)) = (field, &mut self.editing) {
            match key.code {
                KeyCode::Esc => self.editing = None,
                KeyCode::Enter => match field.edit(&mut self.draft, value.trim(), language) {
                    Ok(()) => {
                        self.editing = None;
                        self.message.clear();
                    }
                    Err(error) => self.notify(error.to_string(), true),
                },
                KeyCode::Backspace => {
                    value.pop();
                }
                KeyCode::Char('u') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                    value.clear()
                }
                KeyCode::Char(ch)
                    if !key
                        .modifiers
                        .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
                        && value.len() + ch.len_utf8() <= INPUT_LIMIT
                        && !ch.is_control() =>
                {
                    value.push(ch);
                }
                _ => (),
            }
            return Action::Stay;
        }
        let selected_before = self.selected;
        let last_field = FIELDS.len() + self.theme_position() + 1;
        match key.code {
            KeyCode::Esc => return Action::Back,
            KeyCode::Up => self.selected = self.selected.saturating_sub(1),
            KeyCode::Down => self.selected = (self.selected + 1).min(last_field),
            KeyCode::Home => self.selected = 0,
            KeyCode::End => self.selected = last_field,
            KeyCode::PageUp => {
                self.detail_scroll = self.detail_scroll.saturating_sub(self.detail_height)
            }
            KeyCode::PageDown => {
                self.detail_scroll = self.detail_scroll.saturating_add(self.detail_height)
            }
            KeyCode::Enter if self.language_selected() => {
                return Action::SaveLanguage(self.language.alternate());
            }
            KeyCode::Enter if self.theme_selected() => {
                return Action::SaveTheme(self.color_theme.alternate());
            }
            KeyCode::Enter => {
                let Some(field) = field else {
                    return Action::OpenScope;
                };
                if field.environment().is_some() {
                    return Action::Stay;
                }
                self.message.clear();
                self.detail_scroll = 0;
                match field {
                    Field::PdfOcr => {
                        self.draft.pdf_ocr = match self.draft.pdf_ocr {
                            PdfOcr::Auto => PdfOcr::All,
                            PdfOcr::All => PdfOcr::Off,
                            PdfOcr::Off => PdfOcr::Auto,
                        };
                    }
                    Field::VideoOcr => self.draft.video_ocr = !self.draft.video_ocr,
                    _ => self.editing = Some(field.value(&self.draft, language)),
                }
            }
            KeyCode::Char('s') if self.draft != self.saved => {
                match notebook.save_index_settings(&self.saved, &self.draft) {
                    Ok(()) => {
                        self.saved = self.draft.clone();
                        let message = if has_documents {
                            language.text(
                                "Salvo. Reindexe os arquivos afetados para aplicar as mudanças.",
                                "Saved. Reindex affected files to apply these changes.",
                            )
                        } else {
                            language.text(
                                "Salvo. Os ajustes valem para a próxima importação.",
                                "Saved. These settings apply to the next import.",
                            )
                        };
                        self.notify(message.to_owned(), false);
                    }
                    Err(error) => self.notify(error.to_string(), true),
                }
            }
            _ => (),
        }
        if self.selected != selected_before {
            self.detail_scroll = 0;
        }
        Action::Stay
    }

    pub(super) fn notify(&mut self, message: String, has_error: bool) {
        self.message = message;
        self.has_error = has_error;
    }
}
