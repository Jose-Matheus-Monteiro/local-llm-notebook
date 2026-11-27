use super::files::app_data_dir;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io::{ErrorKind, Read, Write};
use std::path::Path;

pub const FILE_NAME: &str = "ui-theme.json";

#[derive(Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ColorTheme {
    #[default]
    Dark,
    Light,
}

impl ColorTheme {
    pub fn label(self) -> &'static str {
        match self {
            Self::Dark => "Escuro",
            Self::Light => "Claro",
        }
    }

    pub fn alternate(self) -> Self {
        match self {
            Self::Dark => Self::Light,
            Self::Light => Self::Dark,
        }
    }

    pub fn read(path: &Path) -> Result<Option<Self>> {
        let file = match File::open(path) {
            Ok(file) => file,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error).context("Falha ao ler o tema do painel"),
        };
        serde_json::from_reader(file.take(256))
            .map(Some)
            .context("Tema do painel inválido")
    }

    pub fn load() -> Result<Self> {
        Ok(Self::read(&app_data_dir()?.join(FILE_NAME))?.unwrap_or_default())
    }

    pub fn save(self) -> Result<()> {
        let directory = app_data_dir()?;
        fs::create_dir_all(&directory)?;
        let mut file = tempfile::NamedTempFile::new_in(&directory)?;
        serde_json::to_writer(file.as_file_mut(), &self)?;
        writeln!(file.as_file_mut())?;
        file.as_file().sync_all()?;
        file.persist(directory.join(FILE_NAME))
            .context("Falha ao salvar o tema do painel")?;
        Ok(())
    }
}
