use crate::model::{ExtractionMethod, ImportOutcome, IndexedStats, Kind, timestamp};
use crate::platform::appearance::Language;
use crate::terminal::{file_label, one_line};

pub(super) fn describe(outcome: &ImportOutcome, language: Language) -> Vec<String> {
    match outcome {
        ImportOutcome::Indexed(stats) => indexed(stats, language),
        ImportOutcome::Unchanged => vec![
            language
                .text("Arquivo sem alterações", "File unchanged")
                .to_owned(),
        ],
        ImportOutcome::Removed => vec![
            language
                .text(
                    "Removido do índice na sincronização da pasta",
                    "Removed from the index while syncing the folder",
                )
                .to_owned(),
        ],
        ImportOutcome::Failed(error) => vec![localized!(
            language,
            "Falha · {}",
            "Error · {}",
            one_line(error)
        )],
    }
}

fn indexed(stats: &IndexedStats, language: Language) -> Vec<String> {
    let action = if stats.replaced {
        language.text("Reindexado", "Reindexed")
    } else {
        language.text("Indexado", "Indexed")
    };
    let mut lines = vec![
        localized!(
            language,
            "{action} · {} trecho(s)",
            "{action} · {} excerpt(s)",
            stats.chunks
        ),
        localized!(
            language,
            "Arquivo · {} bytes",
            "File · {} bytes",
            stats.source_bytes
        ),
        localized!(
            language,
            "Texto extraído · {} caracteres",
            "Extracted text · {} characters",
            stats.characters
        ),
        localized!(
            language,
            "Tempo de processamento · {:.3} s",
            "Processing time · {:.3} s",
            stats.elapsed.as_secs_f64()
        ),
        String::new(),
    ];
    if let Some(web) = &stats.web {
        if let Some(title) = &web.title {
            lines.push(localized!(
                language,
                "Título · {}",
                "Title · {}",
                one_line(title)
            ));
        }
        lines.push(localized!(
            language,
            "Origem web · {}",
            "Web source · {}",
            web.media_type
        ));
        lines.push(localized!(
            language,
            "URL final · {}",
            "Final URL · {}",
            one_line(&web.final_url)
        ));
    }
    match &stats.method {
        ExtractionMethod::WebText => lines.push(
            language
                .text("Extração · texto da página", "Extraction · page text")
                .to_owned(),
        ),
        ExtractionMethod::Text { lines: count } => {
            lines.push(localized!(
                language,
                "Extração · texto UTF-8 · {count} linha(s)",
                "Extraction · UTF-8 text · {count} line(s)"
            ));
        }
        ExtractionMethod::Docx { paragraphs } => {
            lines.push(localized!(
                language,
                "Extração · DOCX · {paragraphs} parágrafo(s)",
                "Extraction · DOCX · {paragraphs} paragraph(s)"
            ));
        }
        ExtractionMethod::Pdf {
            pages,
            native_pages,
            ocr_mode,
            ocr,
        } => {
            lines.push(localized!(
                language,
                "Extração · PDF via Poppler · {pages} página(s)",
                "Extraction · PDF via Poppler · {pages} page(s)"
            ));
            lines.push(localized!(
                language,
                "Páginas com texto nativo · {native_pages}/{pages}",
                "Pages with embedded text · {native_pages}/{pages}"
            ));
            match ocr {
                Some(ocr) => {
                    lines.push(format!(
                        "OCR · Tesseract · {ocr_mode} · {}",
                        one_line(&ocr.language)
                    ));
                    lines.push(localized!(
                        language,
                        "Páginas analisadas por OCR · {}/{pages}",
                        "Pages scanned with OCR · {}/{pages}",
                        ocr.scanned
                    ));
                    lines.push(localized!(
                        language,
                        "Páginas com texto adicional do OCR · {}",
                        "Pages with additional OCR text · {}",
                        ocr.with_text
                    ));
                }
                None if ocr_mode == "off" => lines.push(
                    language
                        .text("OCR de PDF · desligado", "PDF OCR · off")
                        .to_owned(),
                ),
                None => lines.push(
                    language
                        .text(
                            "OCR de PDF · Tesseract indisponível no modo auto",
                            "PDF OCR · Tesseract unavailable in auto mode",
                        )
                        .to_owned(),
                ),
            }
        }
        ExtractionMethod::Image {
            language: ocr_language,
        } => {
            lines.push(localized!(
                language,
                "Extração · imagem via Tesseract · {}",
                "Extraction · image via Tesseract · {}",
                one_line(ocr_language)
            ));
        }
        ExtractionMethod::Media {
            kind,
            duration_ms,
            video_ocr_enabled,
            video_interval_ms,
            speech,
            ocr,
        } => {
            let kind_label = if *kind == Kind::Video {
                language.text("vídeo", "video")
            } else {
                language.text("áudio", "audio")
            };
            lines.push(localized!(
                language,
                "Extração · {kind_label} via FFmpeg",
                "Extraction · {kind_label} via FFmpeg"
            ));
            lines.push(localized!(
                language,
                "Duração da mídia · {}",
                "Media duration · {}",
                timestamp(*duration_ms)
            ));
            if let Some(speech) = speech {
                let model = file_label(&speech.model.to_string_lossy());
                lines.push(localized!(
                    language,
                    "Transcrição · Whisper.cpp · {model}",
                    "Transcription · Whisper.cpp · {model}"
                ));
                lines.push(localized!(
                    language,
                    "Idioma da fala · {}",
                    "Speech language · {}",
                    one_line(&speech.language)
                ));
                lines.push(localized!(
                    language,
                    "Segmentos transcritos · {}",
                    "Transcribed segments · {}",
                    speech.segments
                ));
            }
            if let Some(ocr) = ocr {
                lines.push(localized!(
                    language,
                    "OCR de vídeo · Tesseract · {}",
                    "Video OCR · Tesseract · {}",
                    one_line(&ocr.language)
                ));
                lines.push(localized!(
                    language,
                    "Quadros analisados · {}",
                    "Frames scanned · {}",
                    ocr.scanned
                ));
                lines.push(localized!(
                    language,
                    "Quadros com texto aproveitado · {}",
                    "Frames with usable text · {}",
                    ocr.with_text
                ));
            }
            if let Some(interval) = video_interval_ms {
                lines.push(localized!(
                    language,
                    "Intervalo efetivo de OCR · {:.1} s",
                    "Effective OCR interval · {:.1} s",
                    *interval as f64 / 1000.0
                ));
            } else if *kind == Kind::Video && !video_ocr_enabled {
                lines.push(
                    language
                        .text("OCR de vídeo · desligado", "Video OCR · off")
                        .to_owned(),
                );
            }
        }
    }
    if stats.used_placeholder {
        lines.push(
            language
                .text(
                    "Conteúdo indexado · aviso de ausência de texto reconhecível",
                    "Indexed content · no recognizable text",
                )
                .to_owned(),
        );
    }
    lines.extend([
        String::new(),
        language
            .text(
                "Busca local · SQLite FTS5 / BM25",
                "Local search · SQLite FTS5 / BM25",
            )
            .to_owned(),
        localized!(
            language,
            "Trechos · até {} caracteres · sobreposição de {}",
            "Chunks · up to {} characters · overlap of {}",
            stats.chunk_size,
            stats.chunk_overlap
        ),
    ]);
    lines
}
