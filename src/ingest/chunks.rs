pub const CHUNK_SIZE: usize = 1000;
pub const OVERLAP: usize = 120;

pub struct Chunk<'a> {
    pub text: &'a str,
    pub line_start: usize,
    pub line_end: usize,
}

pub fn chunks(text: &str) -> impl Iterator<Item = Chunk<'_>> {
    let mut remaining = text;
    let mut line = 1;
    std::iter::from_fn(move || {
        while !remaining.is_empty() {
            let mut end = remaining.len();
            if let Some((boundary, _)) = remaining.char_indices().nth(CHUNK_SIZE) {
                end = boundary;
                let middle = remaining.char_indices().nth(CHUNK_SIZE / 2).unwrap().0;
                if let Some(offset) = remaining[middle..end].rfind([' ', '\n']) {
                    end = middle + offset + 1;
                }
            }
            let window = &remaining[..end];
            let next = if end == remaining.len() {
                end
            } else {
                window.char_indices().rev().nth(OVERLAP - 1).unwrap().0
            };
            let window_line = line;
            line += remaining[..next].matches('\n').count();
            remaining = &remaining[next..];
            let content = window.trim();
            if !content.is_empty() {
                let first = window.len() - window.trim_start().len();
                let line_start = window_line + window[..first].matches('\n').count();
                return Some(Chunk {
                    text: content,
                    line_start,
                    line_end: line_start + content.matches('\n').count(),
                });
            }
        }
        None
    })
}
