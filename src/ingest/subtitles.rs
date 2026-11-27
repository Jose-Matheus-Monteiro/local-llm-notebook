use crate::model::Section;
use anyhow::{Context, Result, ensure};

fn parse_timestamp(value: &str) -> Option<u64> {
    let mut parts = value.trim().split([':', ',', '.']);
    let h: u64 = parts.next()?.parse().ok()?;
    let m: u64 = parts.next()?.parse().ok()?;
    let s: u64 = parts.next()?.parse().ok()?;
    let ms: u64 = parts.next()?.parse().ok()?;
    (h <= 4 && m < 60 && s < 60 && ms < 1000 && parts.next().is_none())
        .then(|| h * 3_600_000 + m * 60_000 + s * 1000 + ms)
}

pub fn parse_srt(text: &str, offset: u64) -> Result<Vec<Section>> {
    let normalized = text.replace("\r\n", "\n");
    let mut sections = Vec::new();
    for block in normalized
        .trim()
        .split("\n\n")
        .filter(|block| !block.trim().is_empty())
    {
        let mut lines = block.lines();
        let timing = lines.find_map(|line| line.split_once("-->"));
        let (start, end) = timing
            .and_then(|(a, b)| Some((parse_timestamp(a)?, parse_timestamp(b)?)))
            .context("O Whisper retornou um segmento SRT sem tempo válido")?;
        ensure!(end >= start, "O Whisper retornou um segmento SRT invertido");
        let content = lines.collect::<Vec<_>>().join(" ");
        if !content.trim().is_empty() {
            sections.push(Section::timed(
                content.trim().to_owned(),
                offset + start,
                offset + end,
            ));
        }
    }
    Ok(sections)
}

#[cfg(test)]
mod tests {
    use super::parse_srt;
    use crate::model::timestamp;

    #[test]
    fn subtitle_timestamps_include_the_audio_window_offset() {
        let sections = parse_srt(
            "1\r\n00:00:01,250 --> 00:00:04,010\r\nPrimeira linha\r\nSegunda linha\r\n\r\n",
            900_000,
        )
        .unwrap();
        assert_eq!(sections[0].time, Some((901_250, 904_010)));
        assert_eq!(sections[0].text, "Primeira linha Segunda linha");
        assert_eq!(timestamp(901_250), "00:15:01.250");
    }

    #[test]
    fn rejects_corrupted_subtitle_timing() {
        assert!(parse_srt("1\n00:00:02,000 --> 00:00:01,000\nTexto", 0).is_err());
        assert!(parse_srt("1\n00:65:00,000 --> 00:65:03,000\nTexto", 0).is_err());
    }
}
