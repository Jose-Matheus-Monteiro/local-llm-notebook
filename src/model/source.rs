use std::{borrow::Cow, path::PathBuf};

#[derive(Clone, PartialEq, Eq, Hash)]
pub enum ImportSource {
    Local(PathBuf),
    Web(String),
}

impl From<PathBuf> for ImportSource {
    fn from(path: PathBuf) -> Self {
        if let Some(url) = path.to_str().filter(|value| is_web_address(value)) {
            Self::Web(url.to_owned())
        } else {
            Self::Local(path)
        }
    }
}

impl ImportSource {
    pub fn label(&self) -> Cow<'_, str> {
        match self {
            Self::Local(path) => path.to_string_lossy(),
            Self::Web(url) => Cow::Borrowed(url),
        }
    }
}

pub fn is_web_address(value: &str) -> bool {
    value.split_once("://").is_some_and(|(scheme, _)| {
        scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https")
    })
}
