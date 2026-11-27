pub(crate) mod av;
mod chunks;
mod ocr;
pub(crate) mod pdf;
mod subtitles;
pub(crate) mod web;

use crate::model::{Extraction, ExtractionMethod, FileStage, Kind, Section};
use crate::platform::files::{self, read_text};
use crate::settings::IndexSettings;
use anyhow::{Context, Result, ensure};
pub use chunks::chunks;
use std::fs::File;
use std::path::Path;
use zip::ZipArchive;

const WORD: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";

pub fn supported(path: &Path) -> bool {
    Kind::from_path(path).is_some()
}

fn docx_text(file: File) -> Result<(String, usize)> {
    let mut archive = ZipArchive::new(file).context("DOCX inválido")?;
    let entry = archive
        .by_name("word/document.xml")
        .context("O DOCX não tem corpo de texto")?;
    let xml = read_text(entry)?;
    let document = roxmltree::Document::parse(&xml).context("XML inválido no DOCX")?;
    let paragraphs: Vec<String> = document
        .descendants()
        .filter(|node| node.has_tag_name((WORD, "p")))
        .map(|paragraph| {
            paragraph
                .descendants()
                .filter(|node| node.has_tag_name((WORD, "t")))
                .filter_map(|node| node.text())
                .collect()
        })
        .collect();
    Ok((paragraphs.join("\n"), paragraphs.len()))
}

pub fn extract(
    path: &Path,
    settings: &IndexSettings,
    progress: &mut dyn FnMut(FileStage),
) -> Result<Extraction> {
    let kind = Kind::from_path(path).context("Formato de arquivo não suportado")?;
    files::check_source(path, kind)?;
    match kind {
        Kind::Pdf => pdf::sections(path, settings, progress),
        Kind::Image => {
            progress(FileStage::ImageOcr);
            ocr::image_sections(path, &settings.ocr_languages)
        }
        Kind::Audio | Kind::Video => av::sections(path, kind, settings, progress),
        Kind::Docx => {
            progress(FileStage::Reading);
            let (text, paragraphs) = docx_text(File::open(path)?)?;
            Ok(Extraction {
                sections: vec![Section::text(text, None)],
                method: ExtractionMethod::Docx { paragraphs },
                used_placeholder: false,
            })
        }
        Kind::Text => {
            progress(FileStage::Reading);
            let text = read_text(File::open(path)?)?;
            ensure!(!text.contains('\0'), "O arquivo contém dados binários");
            let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
            let text = text.replace("\r\n", "\n").replace('\r', "\n");
            let lines = text.lines().count();
            Ok(Extraction {
                sections: vec![Section::text(text, None)],
                method: ExtractionMethod::Text { lines },
                used_placeholder: false,
            })
        }
    }
}
