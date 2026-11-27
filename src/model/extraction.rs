use super::{Kind, Section};
use std::path::PathBuf;
use std::time::Duration;

pub struct Extraction {
    pub sections: Vec<Section>,
    pub method: ExtractionMethod,
    pub used_placeholder: bool,
}

pub enum ExtractionMethod {
    WebText,
    Text {
        lines: usize,
    },
    Docx {
        paragraphs: usize,
    },
    Pdf {
        pages: usize,
        native_pages: usize,
        ocr_mode: String,
        ocr: Option<OcrStats>,
    },
    Image {
        language: String,
    },
    Media {
        kind: Kind,
        duration_ms: u64,
        video_ocr_enabled: bool,
        video_interval_ms: Option<u64>,
        speech: Option<SpeechStats>,
        ocr: Option<OcrStats>,
    },
}

pub struct OcrStats {
    pub language: String,
    pub scanned: usize,
    pub with_text: usize,
}

pub struct SpeechStats {
    pub model: PathBuf,
    pub language: String,
    pub segments: usize,
}

pub struct IndexedStats {
    pub chunks: usize,
    pub chunk_size: usize,
    pub chunk_overlap: usize,
    pub source_bytes: u64,
    pub characters: usize,
    pub elapsed: Duration,
    pub replaced: bool,
    pub used_placeholder: bool,
    pub web: Option<Box<IndexedWeb>>,
    pub method: ExtractionMethod,
}

pub struct IndexedWeb {
    pub final_url: String,
    pub title: Option<String>,
    pub media_type: &'static str,
}
