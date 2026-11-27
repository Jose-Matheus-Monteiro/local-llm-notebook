use crate::model::{MAX_IMAGE, timestamp};
use crate::platform::process::{run, run_with_input};
use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use std::{fs::File, io::Read, path::Path, process::Command, time::Duration};

const LOCAL_FORMATS: &str = "aac,aiff,asf,avi,matroska,webm,mov,mp4,m4a,mpeg,mpegts,mpegtsraw,mp3,flac,wav,ogg,image2,jpeg_pipe,png_pipe,webp_pipe,tiff_pipe,bmp_pipe";

#[derive(Deserialize)]
struct Stream {
    codec_type: String,
    duration: Option<String>,
    disposition: Option<StreamDisposition>,
}
#[derive(Deserialize)]
struct StreamDisposition {
    attached_pic: Option<u8>,
}
#[derive(Deserialize)]
struct MediaFormat {
    duration: Option<String>,
}
#[derive(Deserialize)]
struct Probe {
    streams: Vec<Stream>,
    format: Option<MediaFormat>,
}

fn seconds_to_ms(value: &str) -> Option<u64> {
    let seconds: f64 = value.parse().ok()?;
    (seconds.is_finite() && seconds > 0.0).then(|| (seconds * 1000.0).ceil() as u64)
}

fn ffmpeg() -> Command {
    let mut command = Command::new("ffmpeg");
    command.args(["-hide_banner", "-loglevel", "error", "-nostdin"]);
    command
}

fn local_formats(command: &mut Command) -> &mut Command {
    command.args([
        "-protocol_whitelist",
        "file,pipe",
        "-format_whitelist",
        LOCAL_FORMATS,
    ])
}

pub fn frame(
    path: &Path,
    input: Option<File>,
    at: u64,
    pixels: u32,
    video: bool,
) -> Result<Vec<u8>> {
    let mut command = ffmpeg();
    if video {
        command.args(["-ss", &timestamp(at)]);
    }
    let scale = format!("scale={pixels}:{pixels}:force_original_aspect_ratio=decrease");
    let mut image = Vec::new();
    let output = run_with_input(
        local_formats(&mut command).arg("-i").arg(path).args([
            "-map",
            "0:V:0",
            "-frames:v",
            "1",
            "-vf",
            &scale,
            "-threads",
            "1",
            "-c:v",
            "png",
            "-f",
            "image2pipe",
            "pipe:1",
        ]),
        input,
        Duration::from_secs(45),
        MAX_IMAGE,
    )?;
    output.take(MAX_IMAGE + 1).read_to_end(&mut image)?;
    ensure!(
        image.starts_with(b"\x89PNG\r\n\x1a\n"),
        "Nenhuma imagem disponível nessa posição"
    );
    Ok(image)
}

pub(super) struct MediaInfo {
    pub(super) duration: u64,
    pub(super) audio: bool,
    pub(super) video: bool,
}

pub(super) fn inspect(path: &Path) -> Result<MediaInfo> {
    let output = run(
        local_formats(Command::new("ffprobe").args(["-v", "error"]))
            .args([
                "-show_entries",
                "format=duration:stream=codec_type,duration:stream_disposition=attached_pic",
                "-of",
                "json",
            ])
            .arg(path),
        Duration::from_secs(45),
        1024 * 1024,
    )?;
    let probe: Probe =
        serde_json::from_reader(output).context("Não foi possível ler os metadados da mídia")?;
    let duration = probe
        .format
        .and_then(|item| seconds_to_ms(item.duration.as_deref()?))
        .or_else(|| {
            probe
                .streams
                .iter()
                .filter_map(|s| seconds_to_ms(s.duration.as_deref()?))
                .max()
        })
        .context("Duração da mídia indisponível")?;
    let audio = probe.streams.iter().any(|s| s.codec_type == "audio");
    let video = probe.streams.iter().any(|s| {
        s.codec_type == "video" && s.disposition.as_ref().and_then(|d| d.attached_pic) != Some(1)
    });
    Ok(MediaInfo {
        duration,
        audio,
        video,
    })
}

pub(super) fn decode_wav(path: &Path, wav: &Path, offset: u64, length: u64) -> Result<()> {
    run(
        local_formats(ffmpeg().args(["-y", "-ss", &timestamp(offset)]))
            .arg("-i")
            .arg(path)
            .args([
                "-t",
                &timestamp(length),
                "-map",
                "0:a:0",
                "-vn",
                "-sn",
                "-dn",
                "-ar",
                "16000",
                "-ac",
                "1",
                "-c:a",
                "pcm_s16le",
            ])
            .arg(wav),
        Duration::from_secs(180),
        1024 * 1024,
    )?;
    Ok(())
}
