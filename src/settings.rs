use crate::platform::{environment, files::app_data_dir};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::str::FromStr;

pub const PDF_OCR_ENV: &str = "LOCAL_LLM_NOTEBOOK_PDF_OCR";
pub const OCR_LANG_ENV: &str = "LOCAL_LLM_NOTEBOOK_OCR_LANG";
pub const ASR_LANG_ENV: &str = "LOCAL_LLM_NOTEBOOK_ASR_LANG";
pub const WHISPER_MODEL_ENV: &str = "LOCAL_LLM_NOTEBOOK_WHISPER_MODEL";
pub const CHUNK_RANGE: std::ops::RangeInclusive<usize> = 256..=4000;
pub const FRAME_INTERVAL_RANGE: std::ops::RangeInclusive<u64> = 5..=300;
pub const MAX_VIDEO_FRAMES: u64 = 36;

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum PdfOcr {
    #[default]
    Auto,
    All,
    Off,
}

impl PdfOcr {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::All => "all",
            Self::Off => "off",
        }
    }
}

impl FromStr for PdfOcr {
    type Err = anyhow::Error;

    fn from_str(value: &str) -> Result<Self> {
        match value {
            "auto" => Ok(Self::Auto),
            "all" => Ok(Self::All),
            "off" => Ok(Self::Off),
            _ => anyhow::bail!("{PDF_OCR_ENV} deve ser auto, all ou off"),
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct IndexSettings {
    pub pdf_ocr: PdfOcr,
    pub ocr_languages: String,
    pub asr_language: String,
    pub whisper_model: Option<PathBuf>,
    pub chunk_size: usize,
    pub chunk_overlap: usize,
    pub video_ocr: bool,
    pub video_interval_secs: u64,
}

impl Default for IndexSettings {
    fn default() -> Self {
        Self {
            pdf_ocr: PdfOcr::Auto,
            ocr_languages: "por+eng".to_owned(),
            asr_language: "auto".to_owned(),
            whisper_model: None,
            chunk_size: 1000,
            chunk_overlap: 120,
            video_ocr: true,
            video_interval_secs: 30,
        }
    }
}

impl IndexSettings {
    pub fn with_environment(mut self) -> Result<Self> {
        if let Some(mode) = environment::text(PDF_OCR_ENV) {
            self.pdf_ocr = mode.parse()?;
        }
        if let Some(languages) = environment::text(OCR_LANG_ENV) {
            self.ocr_languages = languages;
        }
        if let Some(language) = environment::text(ASR_LANG_ENV) {
            self.asr_language = language;
        }
        if let Some(path) = environment::value(WHISPER_MODEL_ENV) {
            self.whisper_model = Some(PathBuf::from(path));
        }
        self.validate()?;
        Ok(self)
    }

    pub fn validate(&self) -> Result<()> {
        ensure!(
            CHUNK_RANGE.contains(&self.chunk_size),
            "Tamanho do trecho deve estar entre 256 e 4.000 caracteres."
        );
        ensure!(
            self.chunk_overlap < self.chunk_size / 2,
            "Sobreposição deve ser menor que a metade do tamanho do trecho."
        );
        ensure!(
            FRAME_INTERVAL_RANGE.contains(&self.video_interval_secs),
            "Intervalo de vídeo deve estar entre 5 e 300 segundos."
        );
        ensure!(
            valid_option(&self.ocr_languages),
            "Informe os idiomas do OCR, como por ou por+eng."
        );
        ensure!(
            valid_option(&self.asr_language),
            "Informe o idioma da transcrição, como auto ou pt."
        );
        ensure!(
            self.whisper_model
                .as_ref()
                .is_none_or(|path| !path.as_os_str().is_empty()),
            "Informe um caminho válido para o modelo Whisper."
        );
        Ok(())
    }

    pub fn resolved_whisper_model(&self) -> Result<PathBuf> {
        if let Some(path) = &self.whisper_model {
            return Ok(path.clone());
        }
        let models = app_data_dir()
            .context("Informe o caminho do modelo Whisper")?
            .join("models");
        let base = models.join("ggml-base.bin");
        let tiny = models.join("ggml-tiny.bin");
        Ok(if !base.is_file() && tiny.is_file() {
            tiny
        } else {
            base
        })
    }
}

fn valid_option(value: &str) -> bool {
    !value.trim().is_empty() && value.len() <= 256 && !value.chars().any(char::is_control)
}
