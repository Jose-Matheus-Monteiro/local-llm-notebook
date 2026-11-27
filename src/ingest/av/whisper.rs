use super::ffmpeg::decode_wav;
use crate::ingest::subtitles::parse_srt;
use crate::model::{FileStage, MAX_TEXT, Section, SpeechStats};
use crate::platform::{
    environment,
    files::{app_data_dir, read_text},
    process::run,
};
use crate::settings::IndexSettings;
use anyhow::{Context, Result, ensure};
use std::{
    fs::{self, File},
    path::Path,
    process::Command,
    time::Duration,
};

const AUDIO_WINDOW_MS: u64 = 15 * 60 * 1000;

pub(super) fn transcribe(
    path: &Path,
    duration: u64,
    settings: &IndexSettings,
    progress: &mut dyn FnMut(FileStage),
) -> Result<(Vec<Section>, SpeechStats)> {
    let data = app_data_dir().ok();
    let model = settings.resolved_whisper_model()?;
    let tool = environment::value("LOCAL_LLM_NOTEBOOK_WHISPER_BIN")
        .or_else(|| {
            let bundled = data?.join("bin/whisper-cli");
            bundled.is_file().then(|| bundled.into_os_string())
        })
        .unwrap_or_else(|| "whisper-cli".into());
    ensure!(
        model.is_file(),
        "Modelo Whisper ausente em {}. Ajuste o modelo nas configurações ou em LOCAL_LLM_NOTEBOOK_WHISPER_MODEL",
        model.display()
    );
    let language = &settings.asr_language;
    let temporary = tempfile::tempdir()?;
    let wav = temporary.path().join("audio.wav");
    let prefix = temporary.path().join("transcricao");
    let mut sections = Vec::new();
    for offset in (0..duration).step_by(AUDIO_WINDOW_MS as usize) {
        progress(FileStage::AudioWindow {
            window: offset / AUDIO_WINDOW_MS + 1,
            total: duration.div_ceil(AUDIO_WINDOW_MS),
        });
        decode_wav(path, &wav, offset, (duration - offset).min(AUDIO_WINDOW_MS))?;
        if wav.metadata()?.len() <= 100 {
            continue;
        }
        let srt = prefix.with_extension("srt");
        if srt.try_exists()? {
            fs::remove_file(&srt)?;
        }
        run(
            Command::new(&tool)
                .arg("-m")
                .arg(&model)
                .arg("-f")
                .arg(&wav)
                .args(["-l", language, "-osrt", "-of"])
                .arg(&prefix),
            Duration::from_secs(1800),
            MAX_TEXT,
        )?;
        let text = read_text(File::open(srt).context("O Whisper não gerou a transcrição SRT")?)?;
        sections.extend(parse_srt(&text, offset)?);
    }
    let stats = SpeechStats {
        model,
        language: language.clone(),
        segments: sections.len(),
    };
    Ok((sections, stats))
}
