use crate::ingest::{av::frame, pdf::render_page_from};
use crate::model::{Kind, MAX_IMAGE, MAX_MEDIA_MS, Visual, is_web_address};
use crate::platform::files;
use crate::store::Notebook;
use anyhow::{Context, Result, bail, ensure};
use std::fs::File;
use std::io::{Read, Seek};
use std::path::Path;

pub fn open(
    notebook: &Notebook,
    path: &str,
    page: Option<usize>,
    at: Option<u64>,
) -> Result<Visual> {
    ensure!(
        !is_web_address(path),
        "Links indexados podem ser consultados como texto na busca"
    );
    ensure!(
        notebook.contains_document(path)?,
        "Use o caminho exato de um arquivo retornado na busca"
    );
    render(Path::new(path), page, at)
}

fn render(path: &Path, page: Option<usize>, at: Option<u64>) -> Result<Visual> {
    let kind = Kind::from_path(path).context("Formato visual não suportado")?;
    ensure!(
        at.is_none_or(|ms| ms <= MAX_MEDIA_MS),
        "Informe um instante de até 4 horas"
    );
    let (bytes, mime) = match kind {
        Kind::Pdf if at.is_none() => {
            let page = page.context("Informe a página do PDF")?;
            let file = files::open_indexed(path, kind)?;
            (render_page_from(file, page, 1700, MAX_IMAGE)?, "image/png")
        }
        Kind::Video if page.is_none() => {
            let at = at.context("Informe o instante do vídeo em milissegundos")?;
            let file = files::open_indexed(path, kind)?;
            (frame_from_file(file, kind, at)?, "image/png")
        }
        Kind::Image if page.is_none() && at.is_none() => {
            let mut file = files::open_indexed(path, kind)?;
            let mut bytes = Vec::new();
            (&mut file).take(MAX_IMAGE + 1).read_to_end(&mut bytes)?;
            if bytes.len() as u64 <= MAX_IMAGE && bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
                (bytes, "image/png")
            } else if bytes.len() as u64 <= MAX_IMAGE && bytes.starts_with(b"\xff\xd8\xff") {
                (bytes, "image/jpeg")
            } else {
                file.rewind()?;
                (frame_from_file(file, kind, 0)?, "image/png")
            }
        }
        _ => bail!(
            "Use página para PDF, instante em milissegundos para vídeo e apenas o caminho para imagem"
        ),
    };
    Ok(Visual { bytes, mime })
}

#[cfg(target_os = "linux")]
fn frame_from_file(file: File, kind: Kind, at: u64) -> Result<Vec<u8>> {
    // FFmpeg opens the inherited descriptor as a seekable file, even if the
    // original path is renamed or replaced while the request is running.
    frame(
        Path::new("/proc/self/fd/0"),
        Some(file),
        at,
        1500,
        kind == Kind::Video,
    )
}

#[cfg(not(target_os = "linux"))]
fn frame_from_file(file: File, kind: Kind, at: u64) -> Result<Vec<u8>> {
    let mut temporary = tempfile::NamedTempFile::new()?;
    let limit = files::source_limit(kind);
    let bytes = std::io::copy(&mut file.take(limit + 1), temporary.as_file_mut())?;
    ensure!(
        bytes <= limit,
        "O arquivo excedeu o tamanho máximo durante a abertura"
    );
    frame(temporary.path(), None, at, 1500, kind == Kind::Video)
}
