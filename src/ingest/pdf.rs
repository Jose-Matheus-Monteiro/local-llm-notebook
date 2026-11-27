use super::ocr::{normalized, ocr_png};
use crate::model::{Extraction, ExtractionMethod, FileStage, MAX_TEXT, OcrStats, Section};
use crate::platform::{
    files::read_text,
    process::{available, run, run_with_input},
};
use crate::settings::{IndexSettings, PdfOcr};
use anyhow::{Result, bail, ensure};
use std::fs::File;
use std::io::Read;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

pub fn render_page_from(file: File, page: usize, pixels: u32, limit: u64) -> Result<Vec<u8>> {
    render_page(Path::new("-"), Some(file), page, pixels, limit)
}

fn render_page(
    path: &Path,
    input: Option<File>,
    page: usize,
    pixels: u32,
    limit: u64,
) -> Result<Vec<u8>> {
    ensure!(
        page > 0 && page <= i32::MAX as usize,
        "Informe uma página válida a partir de 1"
    );
    let page = page.to_string();
    let mut image = Vec::new();
    run_with_input(
        Command::new("pdftoppm")
            .args([
                "-f",
                &page,
                "-l",
                &page,
                "-scale-to",
                &pixels.to_string(),
                "-png",
                "-singlefile",
            ])
            .arg(path),
        input,
        Duration::from_secs(45),
        limit,
    )?
    .read_to_end(&mut image)?;
    ensure!(
        image.starts_with(b"\x89PNG\r\n\x1a\n"),
        "A página solicitada não existe ou não pôde ser renderizada"
    );
    Ok(image)
}

pub fn sections(
    path: &Path,
    settings: &IndexSettings,
    progress: &mut dyn FnMut(FileStage),
) -> Result<Extraction> {
    progress(FileStage::Reading);
    let raw = read_text(run(
        Command::new("pdftotext")
            .args(["-enc", "UTF-8"])
            .arg(path)
            .arg("-"),
        Duration::from_secs(90),
        MAX_TEXT,
    )?)?;
    let pages: Vec<_> = raw
        .strip_suffix('\u{c}')
        .unwrap_or(&raw)
        .split('\u{c}')
        .collect();
    let mode = settings.pdf_ocr;
    let use_ocr =
        mode == PdfOcr::All || (mode == PdfOcr::Auto && available("tesseract", "--version"));
    let mut image_pages = std::collections::HashSet::new();
    if use_ocr && mode == PdfOcr::Auto {
        let images = read_text(run(
            Command::new("pdfimages").arg("-list").arg(path),
            Duration::from_secs(60),
            MAX_TEXT,
        )?)?;
        image_pages.extend(
            images
                .lines()
                .filter_map(|line| line.split_whitespace().next()?.parse::<usize>().ok()),
        );
    }
    let mut sections = Vec::new();
    let mut bytes = 0u64;
    let page_count = pages.len();
    let mut native_pages = 0;
    let mut ocr = use_ocr.then(|| OcrStats {
        language: settings.ocr_languages.clone(),
        scanned: 0,
        with_text: 0,
    });
    for (index, native) in pages.into_iter().enumerate() {
        crate::platform::cancellation::check()?;
        let page = index + 1;
        native_pages += usize::from(!native.trim().is_empty());
        bytes += native.len() as u64;
        sections.push(Section::text(native.to_owned(), Some(page)));
        if let Some(stats) = &mut ocr
            && (mode == PdfOcr::All || native.trim().is_empty() || image_pages.contains(&page))
        {
            progress(FileStage::PdfOcr {
                page,
                total: page_count,
            });
            let recognized = ocr_png(
                &render_page(path, None, page, 2200, 16 * 1024 * 1024)?,
                "11",
                &stats.language,
            )?;
            let existing = format!(" {} ", normalized(native));
            let additional = recognized
                .lines()
                .filter(|line| {
                    let candidate = normalized(line);
                    !candidate.is_empty() && !existing.contains(&format!(" {candidate} "))
                })
                .collect::<Vec<_>>()
                .join("\n");
            bytes += additional.len() as u64;
            ensure!(bytes <= MAX_TEXT, "O texto extraído excede 32 MiB");
            stats.scanned += 1;
            stats.with_text += usize::from(!additional.is_empty());
            sections.push(Section::text(additional, Some(page)));
        }
    }
    let mut used_placeholder = false;
    if sections.iter().all(|s| s.text.trim().is_empty()) {
        if use_ocr {
            sections.push(Section::text("PDF sem texto reconhecível.".into(), Some(1)));
            used_placeholder = true;
        } else if mode != PdfOcr::Off {
            bail!("O PDF precisa de OCR. Instale Tesseract e indexe novamente");
        }
    }
    Ok(Extraction {
        sections,
        method: ExtractionMethod::Pdf {
            pages: page_count,
            native_pages,
            ocr_mode: mode.as_str().to_owned(),
            ocr,
        },
        used_placeholder,
    })
}
