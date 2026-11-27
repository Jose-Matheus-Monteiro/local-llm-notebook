use std::io::{self, IsTerminal};
use std::path::Path;

pub(crate) mod indexing;
pub(crate) mod mascot;

pub(crate) fn one_line(text: &str) -> String {
    text.chars()
        .filter(|&character| visible_character(character))
        .collect()
}

pub(crate) fn readable(text: &str) -> String {
    text.chars()
        .filter(|&character| character == '\n' || character == '\t' || visible_character(character))
        .collect()
}

fn visible_character(character: char) -> bool {
    !character.is_control()
        && !matches!(character, '\u{061c}' | '\u{200e}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

pub fn styled(text: &str, code: &str) -> String {
    if io::stdout().is_terminal() && std::env::var_os("NO_COLOR").is_none() {
        format!("\x1b[{code}m{text}\x1b[0m")
    } else {
        text.to_owned()
    }
}

pub fn heading(section: &str) {
    println!(
        "{}  {}\n",
        styled(concat!("◆  ", env!("CARGO_PKG_NAME")), "1;96"),
        styled(section, "90")
    );
}

pub(crate) fn file_label(path: &str) -> String {
    if crate::model::is_web_address(path) {
        return one_line(path);
    }
    one_line(
        Path::new(path)
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or(path),
    )
}

#[cfg(test)]
mod tests {
    use super::{one_line, readable};

    #[test]
    fn strips_terminal_and_directional_controls_only_from_display() {
        assert_eq!(
            one_line("relatório\u{202e}doc\x1b\n.pdf"),
            "relatóriodoc.pdf"
        );
        assert_eq!(readable("Olá\n\tVocê\x07"), "Olá\n\tVocê");
    }
}
