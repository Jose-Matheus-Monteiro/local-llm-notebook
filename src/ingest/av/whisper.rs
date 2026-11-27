use super::ffmpeg::decode_wav;
use crate::ingest::subtitles::parse_srt;
use crate::model::{MAX_TEXT, Section, SpeechStats};
use crate::platform::{
    files::{app_data_dir, read_text},
    process::run,
};
use anyhow::{Context, Result, ensure};
use std::{
    env,
    fs::{self, File},
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

const AUDIO_WINDOW_MS: u64 = 15 * 60 * 1000;

pub(super) fn transcribe(path: &Path, duration: u64) -> Result<(Vec<Section>, SpeechStats)> {
    let data = app_data_dir().ok();
    let model = env::var_os("LOCAL_NOTEBOOK_WHISPER_MODEL")
        .map(PathBuf::from)
        .or_else(|| {
            data.as_ref().map(|dir| {
                let models = dir.join("models");
                let base = models.join("ggml-base.bin");
                let tiny = models.join("ggml-tiny.bin");
                if !base.is_file() && tiny.is_file() {
                    tiny
                } else {
                    base
                }
            })
        })
        .context("Informe LOCAL_NOTEBOOK_WHISPER_MODEL")?;
    let tool = env::var_os("LOCAL_NOTEBOOK_WHISPER_BIN")
        .or_else(|| {
            let bundled = data?.join("bin/whisper-cli");
            bundled.is_file().then(|| bundled.into_os_string())
        })
        .unwrap_or_else(|| "whisper-cli".into());
    ensure!(
        model.is_file(),
        "Modelo Whisper ausente em {}. Configure LOCAL_NOTEBOOK_WHISPER_MODEL",
        model.display()
    );
    let language = env::var("LOCAL_NOTEBOOK_ASR_LANG").unwrap_or_else(|_| "auto".into());
    let temporary = tempfile::tempdir()?;
    let wav = temporary.path().join("audio.wav");
    let prefix = temporary.path().join("transcricao");
    let mut sections = Vec::new();
    for offset in (0..duration).step_by(AUDIO_WINDOW_MS as usize) {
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
                .args(["-l", &language, "-osrt", "-of"])
                .arg(&prefix),
            Duration::from_secs(1800),
            MAX_TEXT,
        )?;
        let text = read_text(File::open(srt).context("O Whisper não gerou a transcrição SRT")?)?;
        sections.extend(parse_srt(&text, offset)?);
    }
    let stats = SpeechStats {
        model,
        language,
        segments: sections.len(),
    };
    Ok((sections, stats))
}
