use super::cancellation;
use anyhow::{Context, Result, bail, ensure};
use std::fs::File;
use std::io::{ErrorKind, Read, Seek};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

pub fn run(command: &mut Command, timeout: Duration, limit: u64) -> Result<File> {
    run_with_input(command, None, timeout, limit)
}

pub fn run_with_input(
    command: &mut Command,
    input: Option<File>,
    timeout: Duration,
    limit: u64,
) -> Result<File> {
    cancellation::check()?;
    const ENVIRONMENT: &[&str] = &[
        "PATH",
        "LANG",
        "LC_ALL",
        "LC_CTYPE",
        "TMPDIR",
        "TMP",
        "TEMP",
        "SYSTEMROOT",
        "WINDIR",
        "LD_LIBRARY_PATH",
        "DYLD_LIBRARY_PATH",
        "TESSDATA_PREFIX",
        "OMP_NUM_THREADS",
        "CUDA_VISIBLE_DEVICES",
        "HIP_VISIBLE_DEVICES",
    ];
    command
        .env_clear()
        .envs(std::env::vars_os().filter(|(key, _)| {
            let key = key.to_string_lossy();
            ENVIRONMENT
                .iter()
                .any(|name| key.eq_ignore_ascii_case(name))
        }));
    RunningProcess::start(command, input, timeout, limit)?.wait()
}

pub struct RunningProcess {
    child: Child,
    stdout: Option<File>,
    stderr: File,
    tool: String,
    deadline: Instant,
    limit: u64,
    finished: bool,
}

impl RunningProcess {
    pub fn configured(command: &mut Command, timeout: Duration, limit: u64) -> Result<Self> {
        Self::start(command, None, timeout, limit)
    }

    fn start(
        command: &mut Command,
        input: Option<File>,
        timeout: Duration,
        limit: u64,
    ) -> Result<Self> {
        let stdout = tempfile::tempfile()?;
        let stderr = tempfile::tempfile()?;
        let tool = command.get_program().to_string_lossy().into_owned();
        let child = command
            .stdin(input.map_or_else(Stdio::null, Stdio::from))
            .stdout(stdout.try_clone()?)
            .stderr(stderr.try_clone()?)
            .spawn()
            .map_err(|error| match error.kind() {
                ErrorKind::NotFound => {
                    anyhow::anyhow!("Ferramenta local não encontrada: {tool}. Consulte o README")
                }
                _ => anyhow::Error::from(error).context(format!("Falha ao executar {tool}")),
            })?;
        Ok(Self {
            child,
            stdout: Some(stdout),
            stderr,
            tool,
            deadline: Instant::now() + timeout,
            limit,
            finished: false,
        })
    }

    pub fn poll(&mut self) -> Result<Option<File>> {
        let stdout = self
            .stdout
            .as_ref()
            .context("A saída do processo já foi lida")?;
        let status = self.child.try_wait()?;
        self.finished = status.is_some();
        ensure!(
            stdout.metadata()?.len() <= self.limit,
            "A saída de {} excedeu o limite",
            self.tool
        );
        ensure!(
            self.stderr.metadata()?.len() <= 4 * 1024 * 1024,
            "A saída de diagnóstico de {} excedeu o limite",
            self.tool
        );
        let Some(status) = status else {
            ensure!(
                Instant::now() < self.deadline,
                "{} excedeu o tempo de processamento",
                self.tool
            );
            return Ok(None);
        };
        if !status.success() {
            self.stderr.rewind()?;
            let mut details = Vec::new();
            (&mut self.stderr).take(2048).read_to_end(&mut details)?;
            bail!(
                "Falha em {}: {}",
                self.tool,
                String::from_utf8_lossy(&details).trim()
            );
        }
        let mut stdout = self
            .stdout
            .take()
            .context("A saída do processo já foi lida")?;
        stdout.rewind()?;
        Ok(Some(stdout))
    }

    pub fn wait(mut self) -> Result<File> {
        loop {
            cancellation::check()?;
            if let Some(output) = self.poll()? {
                return Ok(output);
            }
            std::thread::sleep(Duration::from_millis(25));
        }
    }
}

impl Drop for RunningProcess {
    fn drop(&mut self) {
        if !self.finished {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

pub fn available(tool: &str, flag: &str) -> bool {
    run(Command::new(tool).arg(flag), Duration::from_secs(5), 65536).is_ok()
}

#[cfg(all(test, unix))]
mod tests {
    use super::run;
    use std::{io::Read, process::Command, time::Duration};

    #[test]
    fn subprocess_receives_only_allowed_environment() {
        let mut output = run(
            Command::new("/bin/sh")
                .args(["-c", "if printenv LOCAL_LLM_NOTEBOOK_TEST_SECRET >/dev/null; then printf inherited; else printf unset; fi"])
                .env("LOCAL_LLM_NOTEBOOK_TEST_SECRET", "private"),
            Duration::from_secs(2),
            1024,
        )
        .unwrap();
        let mut text = String::new();
        output.read_to_string(&mut text).unwrap();
        assert_eq!(text, "unset");
    }
}
