mod ffmpeg;
mod whisper;

use super::ocr::{language, normalized, ocr_png};
use crate::model::{Extraction, ExtractionMethod, Kind, MAX_MEDIA_MS, OcrStats, Section};
use crate::platform::process::available;
use anyhow::{Result, ensure};
pub use ffmpeg::frame;
use std::path::Path;
use whisper::transcribe;

const MAX_VIDEO_FRAMES: u64 = 36;

pub fn sections(path: &Path, kind: Kind) -> Result<Extraction> {
    let info = ffmpeg::inspect(path)?;
    let duration = info.duration;
    ensure!(duration <= MAX_MEDIA_MS, "A mídia excede 4 horas");
    let audio = info.audio;
    let video = kind == Kind::Video && info.video;
    ensure!(audio || video, "Nenhuma faixa de áudio ou vídeo encontrada");
    let (mut sections, speech) = if audio {
        let (sections, stats) = transcribe(path, duration)?;
        (sections, Some(stats))
    } else {
        (Vec::new(), None)
    };
    let mut ocr = None;
    if video && (!audio || available("tesseract", "--version")) {
        let mut stats = OcrStats {
            language: language(),
            scanned: 0,
            with_text: 0,
        };
        let interval = duration.div_ceil(MAX_VIDEO_FRAMES).max(30_000);
        let mut last = String::new();
        for at in (0..duration).step_by(interval as usize) {
            let text = ocr_png(&frame(path, None, at, 1600, true)?, "11", &stats.language)?;
            let content = normalized(&text);
            stats.scanned += 1;
            if !content.is_empty() && content != last {
                sections.push(Section::timed(text, at, at));
                stats.with_text += 1;
            }
            last = content;
        }
        ocr = Some(stats);
    }
    let used_placeholder = sections.is_empty();
    if used_placeholder {
        sections.push(Section::timed(
            "Mídia sem fala ou texto reconhecível.".into(),
            0,
            duration,
        ));
    }
    sections.sort_by_key(|section| section.time);
    Ok(Extraction {
        sections,
        method: ExtractionMethod::Media {
            kind,
            duration_ms: duration,
            speech,
            ocr,
        },
        used_placeholder,
    })
}
