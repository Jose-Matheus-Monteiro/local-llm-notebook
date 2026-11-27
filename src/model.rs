use crate::platform::appearance::Language;
mod extraction;
mod source;

pub use extraction::{
    Extraction, ExtractionMethod, IndexedStats, IndexedWeb, OcrStats, SpeechStats,
};
use schemars::JsonSchema;
use serde::Serialize;
pub use source::{ImportSource, is_web_address};
use std::path::Path;

pub const DEFAULT_LIMIT: u32 = 5;
pub const MAX_RESULTS: u32 = 10;
pub const MAX_QUERY_LENGTH: usize = 4000;
pub const MAX_TEXT: u64 = 32 * 1024 * 1024;
pub const MAX_IMAGE: u64 = 4 * 1024 * 1024;
pub const MAX_MEDIA_MS: u64 = 4 * 60 * 60 * 1000;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Text,
    Pdf,
    Docx,
    Image,
    Audio,
    Video,
}

impl Kind {
    pub fn from_path(path: &Path) -> Option<Self> {
        Some(
            match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
                "txt" | "md" | "markdown" | "rst" | "csv" | "tsv" | "log" => Self::Text,
                "pdf" => Self::Pdf,
                "docx" => Self::Docx,
                "png" | "jpg" | "jpeg" | "webp" | "tif" | "tiff" | "bmp" => Self::Image,
                "wav" | "mp3" | "m4a" | "aac" | "flac" | "ogg" | "opus" | "wma" | "aiff" => {
                    Self::Audio
                }
                "mp4" | "m4v" | "mov" | "mkv" | "webm" | "avi" | "mpeg" | "mpg" | "wmv"
                | "m2ts" => Self::Video,
                _ => return None,
            },
        )
    }

    pub fn timed(self) -> bool {
        matches!(self, Self::Audio | Self::Video)
    }
}

pub struct Section {
    pub page: Option<usize>,
    pub time: Option<(u64, u64)>,
    pub text: String,
}

impl Section {
    pub fn text(text: String, page: Option<usize>) -> Self {
        Self {
            page,
            time: None,
            text,
        }
    }
    pub fn timed(text: String, start: u64, end: u64) -> Self {
        Self {
            page: None,
            time: Some((start, end)),
            text,
        }
    }
}

pub struct Visual {
    pub bytes: Vec<u8>,
    pub mime: &'static str,
}

pub fn timestamp(ms: u64) -> String {
    let secs = ms / 1000;
    format!(
        "{:02}:{:02}:{:02}.{:03}",
        secs / 3600,
        (secs / 60) % 60,
        secs % 60,
        ms % 1000
    )
}

#[derive(Serialize, JsonSchema)]
pub struct SearchResult {
    pub path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notebook: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notebook_id: Option<String>,
    pub page: Option<usize>,
    pub line_start: Option<u64>,
    pub line_end: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end_ms: Option<u64>,
    pub text: String,
    pub citation: String,
}

impl SearchResult {
    pub fn citation_in(&self, language: Language) -> String {
        format!("{} · {}", self.path, self.location_in(language))
    }

    pub fn location(&self) -> String {
        self.location_in(Language::Pt)
    }

    pub fn location_in(&self, language: Language) -> String {
        if let Some(page) = self.page {
            return format!("{} {page}", language.text("Página", "Page"));
        }
        if let (Some(start), Some(end)) = (self.start_ms, self.end_ms) {
            return if start == end {
                timestamp(start)
            } else {
                format!("{}–{}", timestamp(start), timestamp(end))
            };
        }
        let kind = if is_web_address(&self.path) {
            None
        } else {
            Kind::from_path(Path::new(&self.path))
        };
        let unit = match kind {
            Some(Kind::Docx) => language.text("Parágrafos", "Paragraphs"),
            Some(Kind::Image) => language.text("Linhas OCR", "OCR lines"),
            _ => language.text("Linhas", "Lines"),
        };
        format!(
            "{unit} {}–{}",
            self.line_start.unwrap_or(1),
            self.line_end.unwrap_or(1)
        )
    }
}

#[derive(Serialize, JsonSchema)]
pub struct SearchResults {
    pub results: Vec<SearchResult>,
}

pub struct IndexedDocument {
    pub path: String,
    pub chunks: usize,
}

#[derive(Default)]
pub struct ImportReport {
    pub entries: Vec<ImportEntry>,
    pub indexed: usize,
    pub chunks: usize,
    pub removed: usize,
    pub unchanged: usize,
    pub failed: usize,
}

impl ImportReport {
    pub fn add(&mut self, entry: ImportEntry) {
        match entry.outcome {
            ImportOutcome::Indexed(ref stats) => {
                self.indexed += 1;
                self.chunks += stats.chunks;
            }
            ImportOutcome::Unchanged => self.unchanged += 1,
            ImportOutcome::Removed => self.removed += 1,
            ImportOutcome::Failed(_) => self.failed += 1,
        }
        self.entries.push(entry);
    }
}

pub struct ImportEntry {
    pub path: String,
    pub outcome: ImportOutcome,
}

pub enum ImportOutcome {
    Indexed(IndexedStats),
    Unchanged,
    Removed,
    Failed(String),
}

pub enum ImportUpdate {
    Progress(ImportProgress),
    Entry(ImportEntry),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum FileStage {
    Checking,
    Reading,
    Downloading,
    InspectingMedia,
    ImageOcr,
    PdfOcr { page: usize, total: usize },
    AudioWindow { window: u64, total: u64 },
    VideoOcr { frame: u64, total: u64 },
    Writing,
}

impl FileStage {
    pub fn label(self, language: Language) -> String {
        let (label, position) = match self {
            Self::Checking => (language.text("Verificando arquivo", "Checking file"), None),
            Self::Reading => (language.text("Extraindo texto", "Extracting text"), None),
            Self::Downloading => (
                language.text("Baixando conteúdo", "Downloading content"),
                None,
            ),
            Self::InspectingMedia => (language.text("Analisando mídia", "Inspecting media"), None),
            Self::ImageOcr => (language.text("OCR da imagem", "Image OCR"), None),
            Self::PdfOcr { page, total } => (
                language.text("OCR da página", "Page OCR"),
                Some((page as u64, total as u64)),
            ),
            Self::AudioWindow { window, total } => (
                language.text("Processando áudio · janela", "Processing audio · window"),
                Some((window, total)),
            ),
            Self::VideoOcr { frame, total } => (
                language.text("OCR do quadro", "Frame OCR"),
                Some((frame, total)),
            ),
            Self::Writing => (
                language.text(
                    "Dividindo e gravando trechos",
                    "Splitting and saving excerpts",
                ),
                None,
            ),
        };
        if let Some((current, total)) = position {
            format!("{label} {current}/{total}")
        } else {
            label.to_owned()
        }
    }
}

#[derive(Clone, Default, PartialEq, Eq)]
pub enum ImportProgress {
    #[default]
    Discovering,
    Indexing {
        path: ImportSource,
        stage: FileStage,
        completed: usize,
        total: usize,
    },
    Cleaning {
        total: usize,
    },
    Embedding {
        total: usize,
    },
    Saving {
        total: usize,
    },
}
