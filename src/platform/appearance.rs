use super::files::app_data_dir;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::fs::{self, File};
use std::io::{ErrorKind, Read, Write};
use std::path::Path;

pub const FILE_NAME: &str = "ui-theme.json";
pub const LANGUAGE_FILE: &str = "ui-language.json";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    #[default]
    Pt,
    En,
}

impl Language {
    pub const fn text<'a>(self, portuguese: &'a str, english: &'a str) -> &'a str {
        match self {
            Self::Pt => portuguese,
            Self::En => english,
        }
    }

    pub fn alternate(self) -> Self {
        match self {
            Self::Pt => Self::En,
            Self::En => Self::Pt,
        }
    }

    pub fn label(self) -> &'static str {
        self.text("Português", "English")
    }

    pub fn load() -> Result<Self> {
        Ok(Self::read(&app_data_dir()?.join(LANGUAGE_FILE))?.unwrap_or_default())
    }

    pub fn read(path: &Path) -> Result<Option<Self>> {
        read_preference(path)
    }

    pub fn save(self) -> Result<()> {
        save_preference(LANGUAGE_FILE, &self)
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ColorTheme {
    #[default]
    Dark,
    Light,
}

impl ColorTheme {
    pub fn label(self, language: Language) -> &'static str {
        match self {
            Self::Dark => language.text("Escuro", "Dark"),
            Self::Light => language.text("Claro", "Light"),
        }
    }

    pub fn alternate(self) -> Self {
        match self {
            Self::Dark => Self::Light,
            Self::Light => Self::Dark,
        }
    }

    pub fn read(path: &Path) -> Result<Option<Self>> {
        read_preference(path)
    }

    pub fn load() -> Result<Self> {
        Ok(Self::read(&app_data_dir()?.join(FILE_NAME))?.unwrap_or_default())
    }

    pub fn save(self) -> Result<()> {
        save_preference(FILE_NAME, &self)
    }
}

fn read_preference<T: DeserializeOwned>(path: &Path) -> Result<Option<T>> {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error).context("Falha ao ler a preferência do painel"),
    };
    serde_json::from_reader(file.take(256))
        .map(Some)
        .context("Preferência do painel inválida")
}

fn save_preference(file_name: &str, value: &impl Serialize) -> Result<()> {
    let directory = app_data_dir()?;
    fs::create_dir_all(&directory)?;
    let mut file = tempfile::NamedTempFile::new_in(&directory)?;
    serde_json::to_writer(file.as_file_mut(), value)?;
    writeln!(file.as_file_mut())?;
    file.as_file().sync_all()?;
    file.persist(directory.join(file_name))
        .context("Falha ao salvar a preferência do painel")?;
    Ok(())
}
