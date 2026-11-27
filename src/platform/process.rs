use anyhow::{Result, bail, ensure};
use std::fs::File;
use std::io::{ErrorKind, Read, Seek};
use std::process::{Command, Stdio};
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
    let mut stdout = tempfile::tempfile()?;
    let mut stderr = tempfile::tempfile()?;
    let tool = command.get_program().to_string_lossy().into_owned();
    let mut child = command
        .env_clear()
        .envs(std::env::vars_os().filter(|(key, _)| {
            let key = key.to_string_lossy();
            ENVIRONMENT
                .iter()
                .any(|name| key.eq_ignore_ascii_case(name))
        }))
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
    let deadline = Instant::now() + timeout;
    let result = (|| -> Result<_> {
        loop {
            ensure!(
                stdout.metadata()?.len() <= limit,
                "A saída de {tool} excedeu o limite"
            );
            ensure!(
                stderr.metadata()?.len() <= 4 * 1024 * 1024,
                "A saída de diagnóstico de {tool} excedeu o limite"
            );
            if let Some(status) = child.try_wait()? {
                break Ok(status);
            }
            ensure!(
                Instant::now() < deadline,
                "{tool} excedeu o tempo de processamento"
            );
            std::thread::sleep(Duration::from_millis(25));
        }
    })();
    if result.is_err() {
        let _ = child.kill();
        let _ = child.wait();
    }
    if !result?.success() {
        stderr.rewind()?;
        let mut details = Vec::new();
        stderr.take(2048).read_to_end(&mut details)?;
        bail!(
            "Falha em {tool}: {}",
            String::from_utf8_lossy(&details).trim()
        );
    }
    stdout.rewind()?;
    Ok(stdout)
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
                .args(["-c", "if printenv LOCAL_NOTEBOOK_TEST_SECRET >/dev/null; then printf inherited; else printf unset; fi"])
                .env("LOCAL_NOTEBOOK_TEST_SECRET", "private"),
            Duration::from_secs(2),
            1024,
        )
        .unwrap();
        let mut text = String::new();
        output.read_to_string(&mut text).unwrap();
        assert_eq!(text, "unset");
    }
}
