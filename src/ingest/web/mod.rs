mod html;
mod http;

pub(crate) use http::parse;

use super::pdf;
use crate::model::{Extraction, ExtractionMethod, FileStage, IndexedWeb, Section};
use crate::settings::IndexSettings;
use anyhow::{Result, ensure};
use encoding_rs::{Encoding, UTF_8, WINDOWS_1252};
use std::borrow::Cow;
use std::io::Write;

pub struct WebDocument {
    pub extraction: Extraction,
    pub bytes: u64,
    pub origin: IndexedWeb,
}

pub fn extract(
    source: &str,
    settings: &IndexSettings,
    progress: &mut dyn FnMut(FileStage),
) -> Result<WebDocument> {
    progress(FileStage::Downloading);
    let page = http::download(parse(source)?)?;
    let media_type = page
        .content_type
        .split(';')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    let bytes = page.bytes.len() as u64;
    let (extraction, title, media_type) = if media_type == "application/pdf"
        || page.bytes.starts_with(b"%PDF-")
    {
        let mut temporary = tempfile::Builder::new().suffix(".pdf").tempfile()?;
        temporary.write_all(&page.bytes)?;
        temporary.flush()?;
        (
            pdf::sections(temporary.path(), settings, progress)?,
            None,
            "application/pdf",
        )
    } else {
        progress(FileStage::Reading);
        let is_html = matches!(media_type.as_str(), "text/html" | "application/xhtml+xml");
        ensure!(
            is_html || media_type == "text/plain",
            "Formato de link não suportado. Use uma página HTML, um texto simples ou um PDF público"
        );
        let text = decode(&page.bytes, &page.content_type, is_html);
        let (title, text, media_type) = if is_html {
            let (title, text) = html::article(&text);
            (title, text, "text/html")
        } else {
            ensure!(!text.contains('\0'), "O link contém dados binários");
            (
                None,
                text.replace("\r\n", "\n").replace('\r', "\n"),
                "text/plain",
            )
        };
        ensure!(!text.trim().is_empty(), "O link não retornou texto legível");
        (
            Extraction {
                sections: vec![Section::text(text, None)],
                method: ExtractionMethod::WebText,
                used_placeholder: false,
            },
            title,
            media_type,
        )
    };
    Ok(WebDocument {
        extraction,
        bytes,
        origin: IndexedWeb {
            final_url: page.url.into(),
            title,
            media_type,
        },
    })
}

fn decode<'a>(bytes: &'a [u8], content_type: &str, is_html: bool) -> Cow<'a, str> {
    let header = content_type
        .split(';')
        .skip(1)
        .filter_map(|part| part.split_once('='))
        .find_map(|(key, value)| {
            key.trim()
                .eq_ignore_ascii_case("charset")
                .then(|| Encoding::for_label(value.trim().trim_matches(['\'', '"']).as_bytes()))
                .flatten()
        });
    let meta = || {
        is_html
            .then(|| {
                let head = String::from_utf8_lossy(&bytes[..bytes.len().min(2048)]);
                html::meta_charset(&head).and_then(|label| Encoding::for_label(label.as_bytes()))
            })
            .flatten()
    };
    let encoding = Encoding::for_bom(bytes)
        .map(|(encoding, _)| encoding)
        .or(header)
        .or_else(meta)
        .unwrap_or_else(|| {
            if std::str::from_utf8(bytes).is_ok() {
                UTF_8
            } else {
                WINDOWS_1252
            }
        });
    encoding.decode(bytes).0
}
