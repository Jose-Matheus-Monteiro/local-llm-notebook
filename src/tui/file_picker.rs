use crate::platform::appearance::Language;
use anyhow::{Context, Result, ensure};
use std::fs::File;
use std::io::{ErrorKind, Read, Seek, SeekFrom};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::task::Poll;

const MAX_PATH_BYTES: usize = 32 * 1024;

#[derive(Clone, Copy)]
pub(super) enum Selection {
    File,
    Folder,
}

pub(super) struct FilePicker {
    child: Child,
    output: File,
    selection: Selection,
}

impl FilePicker {
    pub(super) fn start(selection: Selection, language: Language) -> Result<Self> {
        let desktop = ["DISPLAY", "WAYLAND_DISPLAY"]
            .into_iter()
            .any(|name| std::env::var_os(name).is_some_and(|value| !value.is_empty()));
        ensure!(
            cfg!(target_os = "linux") && desktop,
            "{}",
            language.text(
                "Seletor gráfico indisponível. Digite ou cole o caminho.",
                "Graphical picker unavailable. Type or paste the path.",
            )
        );
        let (title, directory) = match selection {
            Selection::File => (language.text("Selecionar arquivo", "Select a file"), false),
            Selection::Folder => (language.text("Selecionar pasta", "Select a folder"), true),
        };
        let output = tempfile::tempfile()?;
        let mut command = Command::new("zenity");
        command
            .arg("--file-selection")
            .arg("--title")
            .arg(title)
            .stdin(Stdio::null())
            .stdout(output.try_clone()?)
            .stderr(Stdio::null());
        if directory {
            command.arg("--directory");
        }
        let child = command.spawn().map_err(|error| {
            if error.kind() == ErrorKind::NotFound {
                anyhow::anyhow!(
                    "{}",
                    language.text(
                        "Zenity ausente. Digite ou cole o caminho.",
                        "Zenity is missing. Type or paste the path.",
                    )
                )
            } else {
                error.into()
            }
        })?;
        Ok(Self {
            child,
            output,
            selection,
        })
    }

    pub(super) fn poll(&mut self, language: Language) -> Result<Poll<Option<PathBuf>>> {
        let Some(status) = self.child.try_wait()? else {
            return Ok(Poll::Pending);
        };
        if status.code() == Some(1) {
            return Ok(Poll::Ready(None));
        }
        ensure!(
            status.success(),
            "{}",
            language.text("Falha no seletor gráfico.", "The graphical picker failed.")
        );
        self.output.seek(SeekFrom::Start(0))?;
        let mut output = Vec::new();
        (&mut self.output)
            .take(MAX_PATH_BYTES as u64 + 1)
            .read_to_end(&mut output)?;
        ensure!(output.len() <= MAX_PATH_BYTES, "{}", invalid_path(language));
        // Zenity adds one newline. Preserve spaces and newlines in the path itself.
        let bytes = output.strip_suffix(b"\n").unwrap_or(&output);
        let path = PathBuf::from(std::str::from_utf8(bytes).context(invalid_path(language))?);
        ensure!(path.is_absolute(), "{}", invalid_path(language));
        let valid = match self.selection {
            Selection::File => path.is_file(),
            Selection::Folder => path.is_dir(),
        };
        ensure!(valid, "{}", invalid_path(language));
        Ok(Poll::Ready(Some(path)))
    }
}

impl Drop for FilePicker {
    fn drop(&mut self) {
        if matches!(self.child.try_wait(), Ok(None) | Err(_)) {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

fn invalid_path(language: Language) -> &'static str {
    language.text(
        "O seletor não retornou um caminho local válido.",
        "The picker did not return a valid local path.",
    )
}
