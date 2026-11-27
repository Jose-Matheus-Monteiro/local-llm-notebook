use scraper::{ElementRef, Html, Node, Selector};

pub(super) fn meta_charset(input: &str) -> Option<String> {
    let document = Html::parse_fragment(input);
    let selector = Selector::parse("meta[charset]").expect("seletor estático");
    document
        .select(&selector)
        .find_map(|meta| meta.attr("charset").map(str::to_owned))
}

pub(super) fn article(input: &str) -> (Option<String>, String) {
    let document = Html::parse_document(input);
    let title = Selector::parse("title").expect("seletor estático");
    let title = document
        .select(&title)
        .next()
        .map(|node| {
            node.text()
                .collect::<String>()
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
        })
        .filter(|text| !text.is_empty())
        .map(|text| text.chars().take(180).collect());
    for selector in ["main, [role=main]", "article", "body"] {
        let selector = Selector::parse(selector).expect("seletor estático");
        if let Some(text) = document
            .select(&selector)
            .next()
            .map(visible_text)
            .filter(|text| !text.is_empty())
        {
            return (title, text);
        }
    }
    (title, String::new())
}

fn visible_text(root: ElementRef<'_>) -> String {
    let mut pending = vec![Some(*root)];
    let mut text = String::new();
    while let Some(node) = pending.pop() {
        let Some(node) = node else {
            break_line(&mut text);
            continue;
        };
        match node.value() {
            Node::Text(content) => {
                for ch in content.chars() {
                    if ch.is_whitespace() {
                        if !text.is_empty() && !text.ends_with([' ', '\n']) {
                            text.push(' ');
                        }
                    } else if !ch.is_control() {
                        text.push(ch);
                    }
                }
            }
            Node::Element(element) => {
                let name = element.name();
                if matches!(
                    name,
                    "script"
                        | "style"
                        | "noscript"
                        | "template"
                        | "svg"
                        | "nav"
                        | "footer"
                        | "aside"
                        | "form"
                        | "iframe"
                        | "button"
                ) || element.attr("hidden").is_some()
                    || element
                        .attr("aria-hidden")
                        .is_some_and(|attr| attr.eq_ignore_ascii_case("true"))
                {
                    continue;
                }
                if matches!(
                    name,
                    "article"
                        | "blockquote"
                        | "br"
                        | "div"
                        | "h1"
                        | "h2"
                        | "h3"
                        | "h4"
                        | "h5"
                        | "h6"
                        | "header"
                        | "hr"
                        | "li"
                        | "main"
                        | "p"
                        | "pre"
                        | "section"
                        | "td"
                        | "th"
                        | "tr"
                        | "dt"
                        | "dd"
                ) {
                    break_line(&mut text);
                    pending.push(None);
                }
                pending.extend(node.children().rev().map(Some));
            }
            _ => (),
        }
    }
    text.truncate(text.trim_end().len());
    text
}

fn break_line(text: &mut String) {
    if text.ends_with(' ') {
        text.pop();
    }
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
}

#[cfg(test)]
mod tests {
    use super::{article, meta_charset};

    #[test]
    fn selects_main_text_and_keeps_paragraphs_without_scripts_or_navigation() {
        let (title, text) = article(
            r#"
          <title>Guia &amp; FAQ</title><nav>menu secreto</nav>
          <main><h1>Primeiro tópico</h1><p>Use <strong>esta</strong> opção.</p>
          <script>token descartado</script><p hidden>invisível</p>
          <aside>menu lateral</aside><p>Última&nbsp;linha</p></main>"#,
        );
        assert_eq!(title.as_deref(), Some("Guia & FAQ"));
        assert_eq!(text, "Primeiro tópico\nUse esta opção.\nÚltima linha");
        assert_eq!(
            meta_charset("<meta charset='windows-1252'>").as_deref(),
            Some("windows-1252")
        );
    }
}
