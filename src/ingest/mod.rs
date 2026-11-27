pub(crate) mod av;
mod chunks;
mod ocr;
pub(crate) mod pdf;
mod subtitles;

use crate::model::{Kind, Section};
use crate::platform::files::{self, read_text};
use anyhow::{Context, Result, ensure};
pub use chunks::chunks;
use std::fs::File;
use std::path::Path;
use zip::ZipArchive;

const WORD: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";

pub fn supported(path: &Path) -> bool {
    Kind::from_path(path).is_some()
}

fn docx_text(file: File) -> Result<String> {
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
    Ok(paragraphs.join("\n"))
}

pub fn extract(path: &Path) -> Result<Vec<Section>> {
    let kind = Kind::from_path(path).context("Formato de arquivo não suportado")?;
    files::check_source(path, kind)?;
    match kind {
        Kind::Pdf => pdf::sections(path),
        Kind::Image => ocr::image_sections(path),
        Kind::Audio | Kind::Video => av::sections(path, kind),
        Kind::Docx => Ok(vec![Section::text(docx_text(File::open(path)?)?, None)]),
        Kind::Text => {
            let text = read_text(File::open(path)?)?;
            ensure!(!text.contains('\0'), "O arquivo contém dados binários");
            let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
            Ok(vec![Section::text(
                text.replace("\r\n", "\n").replace('\r', "\n"),
                None,
            )])
        }
    }
}
