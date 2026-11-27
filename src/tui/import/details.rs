use crate::ingest::{CHUNK_SIZE, OVERLAP};
use crate::model::{ExtractionMethod, ImportOutcome, IndexedStats, Kind, timestamp};
use crate::terminal::{file_label, one_line};

pub(super) fn describe(outcome: &ImportOutcome) -> Vec<String> {
    match outcome {
        ImportOutcome::Indexed(stats) => indexed(stats),
        ImportOutcome::Removed => vec!["Removido do índice na sincronização da pasta".to_owned()],
        ImportOutcome::Failed(error) => vec![format!("Falha · {}", one_line(error))],
    }
}

fn indexed(stats: &IndexedStats) -> Vec<String> {
    let action = if stats.replaced {
        "Reindexado"
    } else {
        "Indexado"
    };
    let mut lines = vec![
        format!("{action} · {} trecho(s)", stats.chunks),
        format!("Arquivo · {} bytes", stats.source_bytes),
        format!("Texto extraído · {} caracteres", stats.characters),
        format!(
            "Tempo de processamento · {:.3} s",
            stats.elapsed.as_secs_f64()
        ),
        String::new(),
    ];
    match &stats.method {
        ExtractionMethod::Text { lines: count } => {
            lines.push(format!("Extração · texto UTF-8 · {count} linha(s)"));
        }
        ExtractionMethod::Docx { paragraphs } => {
            lines.push(format!("Extração · DOCX · {paragraphs} parágrafo(s)"));
        }
        ExtractionMethod::Pdf {
            pages,
            native_pages,
            ocr_mode,
            ocr,
        } => {
            lines.push(format!("Extração · PDF via Poppler · {pages} página(s)"));
            lines.push(format!("Páginas com texto nativo · {native_pages}/{pages}"));
            match ocr {
                Some(ocr) => {
                    lines.push(format!(
                        "OCR · Tesseract · {ocr_mode} · {}",
                        one_line(&ocr.language)
                    ));
                    lines.push(format!(
                        "Páginas analisadas por OCR · {}/{pages}",
                        ocr.scanned
                    ));
                    lines.push(format!(
                        "Páginas com texto adicional do OCR · {}",
                        ocr.with_text
                    ));
                }
                None if ocr_mode == "off" => lines.push("OCR de PDF · desligado".to_owned()),
                None => lines.push("OCR de PDF · Tesseract indisponível no modo auto".to_owned()),
            }
        }
        ExtractionMethod::Image { language } => {
            lines.push(format!(
                "Extração · imagem via Tesseract · {}",
                one_line(language)
            ));
        }
        ExtractionMethod::Media {
            kind,
            duration_ms,
            speech,
            ocr,
        } => {
            let kind = if *kind == Kind::Video {
                "vídeo"
            } else {
                "áudio"
            };
            lines.push(format!("Extração · {kind} via FFmpeg"));
            lines.push(format!("Duração da mídia · {}", timestamp(*duration_ms)));
            if let Some(speech) = speech {
                let model = file_label(&speech.model.to_string_lossy());
                lines.push(format!("Transcrição · Whisper.cpp · {model}"));
                lines.push(format!("Idioma da fala · {}", one_line(&speech.language)));
                lines.push(format!("Segmentos transcritos · {}", speech.segments));
            }
            if let Some(ocr) = ocr {
                lines.push(format!(
                    "OCR de vídeo · Tesseract · {}",
                    one_line(&ocr.language)
                ));
                lines.push(format!("Quadros analisados · {}", ocr.scanned));
                lines.push(format!("Quadros com texto aproveitado · {}", ocr.with_text));
            }
        }
    }
    if stats.used_placeholder {
        lines.push("Conteúdo indexado · aviso de ausência de texto reconhecível".to_owned());
    }
    lines.extend([
        String::new(),
        "Busca local · SQLite FTS5 / BM25".to_owned(),
        format!("Trechos · até {CHUNK_SIZE} caracteres · sobreposição de {OVERLAP}"),
    ]);
    lines
}
