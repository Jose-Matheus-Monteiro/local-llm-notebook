use crate::model::{Extraction, ExtractionMethod, MAX_TEXT, Section};
use crate::platform::{files::read_text, process::run};
use anyhow::{Result, ensure};
use std::env;
use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;
use std::process::Command;
use std::time::Duration;
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

pub fn language() -> String {
    env::var("LOCAL_NOTEBOOK_OCR_LANG").unwrap_or_else(|_| "por+eng".into())
}

fn ocr_command(input: &Path, psm: &str, language: &str) -> Result<String> {
    let output = run(
        Command::new("tesseract")
            .arg(input)
            .args(["stdout", "-l", language, "--psm", psm]),
        Duration::from_secs(90),
        MAX_TEXT,
    )?;
    read_text(output).map(|text| text.replace('\u{c}', "\n"))
}

pub fn ocr_png(bytes: &[u8], psm: &str, language: &str) -> Result<String> {
    let mut file = tempfile::Builder::new().suffix(".png").tempfile()?;
    file.write_all(bytes)?;
    file.flush()?;
    ocr_command(file.path(), psm, language)
}

pub fn image_sections(path: &Path) -> Result<Extraction> {
    let mut header = [0; 12];
    File::open(path)?.read_exact(&mut header)?;
    let format = header.starts_with(b"\x89PNG\r\n\x1a\n")
        || header.starts_with(b"\xff\xd8\xff")
        || header.starts_with(b"BM")
        || [b"II*\0", b"MM\0*", b"II+\0", b"MM\0+"]
            .iter()
            .any(|magic| header.starts_with(*magic))
        || (header.starts_with(b"RIFF") && &header[8..] == b"WEBP");
    ensure!(format, "O conteúdo do arquivo não é uma imagem suportada");
    let language = language();
    let text = ocr_command(path, "11", &language)?;
    let used_placeholder = text.trim().is_empty();
    Ok(Extraction {
        sections: vec![Section::text(
            if used_placeholder {
                "Imagem sem texto reconhecível.".into()
            } else {
                text
            },
            None,
        )],
        method: ExtractionMethod::Image { language },
        used_placeholder,
    })
}

pub fn normalized(text: &str) -> String {
    let clean: String = text
        .nfd()
        .filter(|ch| !is_combining_mark(*ch))
        .flat_map(char::to_lowercase)
        .map(|ch| if ch.is_alphanumeric() { ch } else { ' ' })
        .collect();
    clean.split_whitespace().collect::<Vec<_>>().join(" ")
}
