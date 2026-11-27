mod ffmpeg;
mod whisper;

use super::ocr::{normalized, ocr_png};
use crate::model::{Kind, MAX_MEDIA_MS, Section};
use crate::platform::process::available;
use anyhow::{Result, ensure};
pub use ffmpeg::frame;
use std::path::Path;
use whisper::transcribe;

const MAX_VIDEO_FRAMES: u64 = 36;

pub fn sections(path: &Path, kind: Kind) -> Result<Vec<Section>> {
    let info = ffmpeg::inspect(path)?;
    let duration = info.duration;
    ensure!(duration <= MAX_MEDIA_MS, "A mídia excede 4 horas");
    let audio = info.audio;
    let video = kind == Kind::Video && info.video;
    ensure!(audio || video, "Nenhuma faixa de áudio ou vídeo encontrada");
    let mut sections = if audio {
        transcribe(path, duration)?
    } else {
        Vec::new()
    };
    if video && (!audio || available("tesseract", "--version")) {
        let interval = duration.div_ceil(MAX_VIDEO_FRAMES).max(30_000);
        let mut last = String::new();
        for at in (0..duration).step_by(interval as usize) {
            let text = ocr_png(&frame(path, None, at, 1600, true)?, "11")?;
            let content = normalized(&text);
            if !content.is_empty() && content != last {
                sections.push(Section::timed(text, at, at));
            }
            last = content;
        }
    }
    if sections.is_empty() {
        sections.push(Section::timed(
            "Mídia sem fala ou texto reconhecível.".into(),
            0,
            duration,
        ));
    }
    sections.sort_by_key(|section| section.time);
    Ok(sections)
}
