use crate::model::{Kind, MAX_TEXT};
use anyhow::{Context, Result, ensure};
use std::fs::{self, File, Metadata};
use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};

pub fn source_limit(kind: Kind) -> u64 {
    if kind.timed() {
        2 * 1024 * 1024 * 1024
    } else {
        MAX_TEXT
    }
}

pub fn check_metadata(metadata: &Metadata, kind: Kind) -> Result<()> {
    ensure!(metadata.is_file(), "Selecione um arquivo regular");
    let label = if kind.timed() { "2 GiB" } else { "32 MiB" };
    ensure!(
        metadata.len() <= source_limit(kind),
        "O arquivo excede {label}"
    );
    Ok(())
}

pub fn check_source(path: &Path, kind: Kind) -> Result<()> {
    check_metadata(&fs::metadata(path)?, kind)
}

/// Opens the indexed path once. On Unix each component is resolved from an
/// already opened directory, and neither directory nor file symlinks are followed.
pub fn open_indexed(path: &Path, kind: Kind) -> Result<File> {
    ensure!(
        path.is_absolute(),
        "O caminho indexado precisa ser absoluto"
    );
    let file = open_without_links(path).context(
        "Falha ao abrir o arquivo indexado; verifique o caminho e reindexe se necessário",
    )?;
    check_metadata(&file.metadata()?, kind)?;
    Ok(file)
}

#[cfg(unix)]
fn open_without_links(path: &Path) -> Result<File> {
    use rustix::fs::{Mode, OFlags, open, openat};
    use std::path::Component;

    let mut components = path.components().peekable();
    ensure!(
        components.next() == Some(Component::RootDir),
        "Caminho inválido"
    );
    let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC | OFlags::NONBLOCK;
    let mut parent = open("/", flags | OFlags::DIRECTORY, Mode::empty())?;
    while let Some(component) = components.next() {
        let Component::Normal(name) = component else {
            anyhow::bail!("Caminho indexado inválido");
        };
        if components.peek().is_none() {
            return Ok(File::from(openat(&parent, name, flags, Mode::empty())?));
        }
        parent = openat(&parent, name, flags | OFlags::DIRECTORY, Mode::empty())?;
    }
    anyhow::bail!("O caminho indexado precisa identificar um arquivo")
}

#[cfg(not(unix))]
fn open_without_links(path: &Path) -> Result<File> {
    ensure!(fs::canonicalize(path)? == path, "O caminho indexado mudou");
    ensure!(
        fs::symlink_metadata(path)?.is_file(),
        "Selecione um arquivo regular"
    );
    let file = File::open(path)?;
    ensure!(
        fs::canonicalize(path)? == path,
        "O caminho indexado mudou durante a abertura"
    );
    Ok(file)
}

pub fn read_text(reader: impl Read) -> Result<String> {
    let mut text = String::new();
    reader
        .take(MAX_TEXT + 1)
        .read_to_string(&mut text)
        .context("Falha ao ler texto em UTF-8")?;
    ensure!(
        text.len() as u64 <= MAX_TEXT,
        "O texto extraído excede 32 MiB"
    );
    Ok(text)
}

pub fn default_db() -> Result<PathBuf> {
    Ok(app_data_dir()?.join("index.sqlite3"))
}

pub fn app_data_dir() -> Result<PathBuf> {
    let root = dirs::data_local_dir().context("Não encontrei uma pasta de dados. Informe --db.")?;
    resolve_app_data_dir(&root)
}

fn resolve_app_data_dir(root: &Path) -> Result<PathBuf> {
    let current = root.join(env!("CARGO_PKG_NAME"));
    let legacy = root.join("local-notebook");
    if !current.try_exists()? && legacy.is_dir() {
        Ok(legacy)
    } else {
        Ok(current)
    }
}

pub(crate) fn input_path(path: PathBuf) -> PathBuf {
    if let Ok(relative) = path.strip_prefix("~")
        && let Some(home) = dirs::home_dir()
    {
        return home.join(relative);
    }
    path
}

pub fn resolve_source(path: &Path) -> Result<PathBuf> {
    match fs::canonicalize(path) {
        Ok(path) => Ok(path),
        Err(error) if error.kind() == ErrorKind::NotFound => {
            let absolute = std::path::absolute(path)?;
            let mut components = PathBuf::new();
            for component in absolute.components() {
                match component {
                    std::path::Component::ParentDir => {
                        components.pop();
                    }
                    _ => components.push(component),
                }
            }
            for ancestor in components.ancestors() {
                if let Ok(parent) = fs::canonicalize(ancestor) {
                    return Ok(parent.join(components.strip_prefix(ancestor)?));
                }
            }
            Ok(components)
        }
        Err(error) => Err(error.into()),
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::{Kind, open_indexed};
    use std::fs;
    use std::io::Read;
    use std::os::unix::fs::symlink;

    #[test]
    fn indexed_visual_open_rejects_links_and_keeps_the_open_file() {
        let temporary = tempfile::tempdir().unwrap();
        let root = temporary.path().canonicalize().unwrap();
        let folder = root.join("indexed");
        let outside = root.join("outside");
        fs::create_dir(&folder).unwrap();
        fs::create_dir(&outside).unwrap();
        let original = folder.join("page.pdf");
        let other = outside.join("page.pdf");
        fs::write(&original, "indexado").unwrap();
        fs::write(&other, "fora do índice").unwrap();
        let mut handle = open_indexed(&original, Kind::Pdf).unwrap();

        fs::remove_file(&original).unwrap();
        symlink(&other, &original).unwrap();
        assert!(open_indexed(&original, Kind::Pdf).is_err());
        let mut text = String::new();
        handle.read_to_string(&mut text).unwrap();
        assert_eq!(text, "indexado");

        fs::remove_dir_all(&folder).unwrap();
        symlink(outside, folder).unwrap();
        assert!(open_indexed(&original, Kind::Pdf).is_err());
    }
}

#[cfg(test)]
mod data_directory_tests {
    use super::resolve_app_data_dir;

    #[test]
    fn keeps_the_previous_data_directory_when_no_new_directory_exists() {
        let directory = tempfile::tempdir().unwrap();
        let current = directory.path().join(env!("CARGO_PKG_NAME"));
        let legacy = directory.path().join("local-notebook");
        assert_eq!(resolve_app_data_dir(directory.path()).unwrap(), current);
        std::fs::create_dir(&legacy).unwrap();
        assert_eq!(resolve_app_data_dir(directory.path()).unwrap(), legacy);
        std::fs::create_dir(&current).unwrap();
        assert_eq!(resolve_app_data_dir(directory.path()).unwrap(), current);
    }
}
