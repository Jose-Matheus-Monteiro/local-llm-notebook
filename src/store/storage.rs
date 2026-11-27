use super::{Catalog, Notebook};
use crate::model::is_web_address;
use crate::platform::files::app_data_dir;
use std::collections::HashSet;
use std::fs::{self, Metadata};
use std::io::ErrorKind;
use std::path::Path;

pub fn storage_usage(catalog: Option<&Catalog>, active: Option<&Notebook>) -> (u64, bool) {
    let mut usage = StorageUsage::default();
    match std::env::current_exe() {
        Ok(path) => usage.add(&path),
        Err(_) => usage.partial = true,
    }
    match app_data_dir() {
        Ok(path) => usage.add_data(&path),
        Err(_) => usage.partial = true,
    }
    if let Some(active) = active {
        usage.add_index(active);
    }
    if let Some(catalog) = catalog {
        match catalog.list() {
            Ok(records) => {
                for record in records {
                    if active.is_none_or(|active| active.path() != record.notebook.path()) {
                        usage.add_index(&record.notebook);
                    }
                }
            }
            Err(_) => usage.partial = true,
        }
    }
    (usage.bytes, usage.partial)
}

#[cfg(unix)]
type FileId = (u64, u64);
#[cfg(not(unix))]
type FileId = std::path::PathBuf;

#[derive(Default)]
struct StorageUsage {
    bytes: u64,
    seen: HashSet<FileId>,
    partial: bool,
}

impl StorageUsage {
    fn add(&mut self, path: &Path) {
        match fs::metadata(path) {
            Ok(meta) if meta.is_file() => {
                if let Some(id) = file_id(path, &meta) {
                    if self.seen.insert(id) {
                        self.bytes = self.bytes.saturating_add(allocated_bytes(&meta));
                    }
                } else {
                    self.partial = true;
                }
            }
            Ok(_) => (),
            Err(error) if error.kind() == ErrorKind::NotFound => (),
            Err(_) => self.partial = true,
        }
    }

    fn add_data(&mut self, root: &Path) {
        match root.try_exists() {
            Ok(false) => return,
            Err(_) => {
                self.partial = true;
                return;
            }
            Ok(true) => (),
        }
        for entry in walkdir::WalkDir::new(root).follow_root_links(false) {
            match entry {
                Ok(entry) if entry.file_type().is_file() => self.add(entry.path()),
                Ok(_) => (),
                Err(_) => self.partial = true,
            }
        }
    }

    fn add_index(&mut self, notebook: &Notebook) {
        self.add(notebook.path());
        for suffix in ["-wal", "-shm", "-journal"] {
            let mut path = notebook.path().as_os_str().to_owned();
            path.push(suffix);
            self.add(Path::new(&path));
        }
        match notebook.list() {
            Ok(documents) => {
                for document in documents {
                    let path = Path::new(&document.path);
                    if path.is_absolute() && !is_web_address(&document.path) {
                        self.add(path);
                    }
                }
            }
            Err(_) => self.partial = true,
        }
        match notebook.index_settings() {
            Ok(settings) => {
                let model = crate::platform::environment::value(crate::settings::WHISPER_MODEL_ENV)
                    .map(std::path::PathBuf::from)
                    .or(settings.whisper_model);
                if let Some(model) = model {
                    self.add(&model);
                }
            }
            Err(_) => self.partial = true,
        }
    }
}

#[cfg(unix)]
fn file_id(_: &Path, meta: &Metadata) -> Option<FileId> {
    use std::os::unix::fs::MetadataExt;
    Some((meta.dev(), meta.ino()))
}

#[cfg(not(unix))]
fn file_id(path: &Path, _: &Metadata) -> Option<FileId> {
    fs::canonicalize(path).ok()
}

#[cfg(unix)]
fn allocated_bytes(meta: &Metadata) -> u64 {
    use std::os::unix::fs::MetadataExt;
    meta.blocks().saturating_mul(512)
}

#[cfg(not(unix))]
fn allocated_bytes(meta: &Metadata) -> u64 {
    meta.len()
}
