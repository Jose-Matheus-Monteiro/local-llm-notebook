use crate::platform::files::app_data_dir;
use crate::terminal::one_line;
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::fs::{self, DirBuilder, File, OpenOptions, TryLockError};
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize)]
pub struct ConnectedAgent {
    pub name: String,
    pub version: String,
    pub pid: u32,
}

pub struct AgentSession {
    path: PathBuf,
    _lease: File,
}

impl AgentSession {
    pub fn register(name: &str, version: &str) -> Result<Self> {
        Self::create(&sessions_dir()?, name, version)
    }

    fn create(directory: &Path, name: &str, version: &str) -> Result<Self> {
        let mut builder = DirBuilder::new();
        builder.recursive(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.create(directory)?;
        let mut pending = tempfile::Builder::new()
            .prefix("session-")
            .suffix(".tmp")
            .tempfile_in(directory)?;
        let name: String = one_line(name).trim().chars().take(96).collect();
        let version: String = one_line(version).trim().chars().take(48).collect();
        let agent = ConnectedAgent {
            name: if name.is_empty() {
                "Cliente MCP".into()
            } else {
                name
            },
            version,
            pid: std::process::id(),
        };
        serde_json::to_writer(pending.as_file_mut(), &agent)?;
        pending.as_file_mut().flush()?;
        // Publish after taking the shared lease. Readers may still read the
        // metadata on platforms where file locks also govern ordinary I/O.
        pending.as_file().lock_shared()?;
        let path = pending.path().with_extension("json");
        let lease = pending.persist_noclobber(&path)?;
        Ok(Self {
            path,
            _lease: lease,
        })
    }
}

impl Drop for AgentSession {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

fn sessions_dir() -> Result<PathBuf> {
    Ok(app_data_dir()?.join("mcp-sessions"))
}

pub fn connected() -> Result<Vec<ConnectedAgent>> {
    list(&sessions_dir()?)
}

fn list(directory: &Path) -> Result<Vec<ConnectedAgent>> {
    let entries = match fs::read_dir(directory) {
        Ok(entries) => entries,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error.into()),
    };
    let mut agents = Vec::new();
    for entry in entries {
        let entry = entry?;
        let path = entry.path();
        if !entry.file_type()?.is_file()
            || path.extension().is_none_or(|extension| extension != "json")
            || !entry.file_name().to_string_lossy().starts_with("session-")
        {
            continue;
        }
        let file = match OpenOptions::new().read(true).write(true).open(&path) {
            Ok(file) => file,
            Err(error) if error.kind() == ErrorKind::NotFound => continue,
            Err(error) => return Err(error.into()),
        };
        match file.try_lock() {
            Ok(()) => {
                let _ = fs::remove_file(path);
            }
            Err(TryLockError::WouldBlock) => {
                if let Ok(agent) = serde_json::from_reader(file.take(1024)) {
                    agents.push(agent);
                }
            }
            Err(TryLockError::Error(error)) => return Err(error.into()),
        }
    }
    agents.sort_by(|a: &ConnectedAgent, b| (&a.name, a.pid).cmp(&(&b.name, b.pid)));
    Ok(agents)
}
