pub struct Chunk<'a> {
    pub text: &'a str,
    pub line_start: usize,
    pub line_end: usize,
}

pub fn chunks(text: &str, size: usize, overlap: usize) -> impl Iterator<Item = Chunk<'_>> {
    let mut remaining = text;
    let mut line = 1;
    std::iter::from_fn(move || {
        while !remaining.is_empty() {
            let mut end = remaining.len();
            if let Some((boundary, _)) = remaining.char_indices().nth(size) {
                end = boundary;
                let middle = remaining.char_indices().nth(size / 2).unwrap().0;
                if let Some(offset) = remaining[middle..end].rfind([' ', '\n']) {
                    end = middle + offset + 1;
                }
            }
            let window = &remaining[..end];
            let next = if end == remaining.len() || overlap == 0 {
                end
            } else {
                window.char_indices().rev().nth(overlap - 1).unwrap().0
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

#[cfg(test)]
mod tests {
    use super::chunks;

    #[test]
    fn configurable_windows_work_with_zero_or_positive_overlap_on_unicode_text() {
        let text = format!("{}{}", "á".repeat(256), "ç".repeat(20));
        let without = chunks(&text, 256, 0).collect::<Vec<_>>();
        assert_eq!(without[0].text.chars().count(), 256);
        assert_eq!(without[1].text, "ç".repeat(20));
        let overlapping = chunks(&text, 256, 15).collect::<Vec<_>>();
        assert_eq!(
            overlapping[1].text,
            format!("{}{}", "á".repeat(15), "ç".repeat(20))
        );
    }
}
