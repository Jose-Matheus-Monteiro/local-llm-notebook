use crate::platform::process::RunningProcess;
use anyhow::{Context, Result, ensure};
use semver::Version;
use std::collections::BTreeMap;
use std::env;
use std::fs::{self, File, OpenOptions};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::task::Poll;
use std::time::Duration;

const NAME: &str = env!("CARGO_PKG_NAME");
const REPOSITORY: &str = concat!(env!("CARGO_PKG_REPOSITORY"), ".git");
const MAX_TAG_OUTPUT: u64 = 1024 * 1024;
pub const INSTALLED_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, PartialEq, Eq)]
pub struct Release {
    pub version: Version,
    revision: String,
}

pub fn run(check_only: bool) -> Result<()> {
    let current = Version::parse(INSTALLED_VERSION)?;
    let published = read_release(release_process(REPOSITORY)?.wait()?)?;
    if published.version <= current {
        println!(
            "Versão instalada · {current}. Última publicação · {}.",
            published.version
        );
        return Ok(());
    }
    if check_only {
        println!("Atualização disponível · {current} → {}", published.version);
        return Ok(());
    }

    install_published(&published)?;
    println!("Reabra o painel e reinicie os clientes MCP para carregar a nova versão.");
    Ok(())
}

pub fn install_published(release: &Release) -> Result<PathBuf> {
    let executable = env::current_exe().context("Não foi possível localizar o executável atual")?;
    if install_release(&executable, REPOSITORY, release)? {
        println!("Atualizado para {}.", release.version);
    } else {
        println!("O executável já está atualizado.");
    }
    Ok(executable)
}

pub struct StartupCheck {
    installed: Version,
    process: RunningProcess,
}

impl StartupCheck {
    pub fn start() -> Result<Self> {
        Ok(Self {
            installed: Version::parse(INSTALLED_VERSION)?,
            process: release_process(REPOSITORY)?,
        })
    }

    pub fn poll(&mut self) -> Result<Poll<Option<Release>>> {
        match self.process.poll()? {
            None => Ok(Poll::Pending),
            Some(output) => {
                let release = read_release(output)?;
                Ok(Poll::Ready(
                    (release.version > self.installed).then_some(release),
                ))
            }
        }
    }
}

fn release_process(repository: &str) -> Result<RunningProcess> {
    RunningProcess::configured(
        Command::new("git")
            .args(["ls-remote", "--tags", repository, "refs/tags/v*"])
            .env("GIT_TERMINAL_PROMPT", "0"),
        Duration::from_secs(25),
        MAX_TAG_OUTPUT,
    )
    .context("Não foi possível consultar as versões publicadas")
}

fn read_release(mut output: File) -> Result<Release> {
    let mut tags = String::new();
    (&mut output)
        .take(MAX_TAG_OUTPUT + 1)
        .read_to_string(&mut tags)?;
    ensure!(
        tags.len() as u64 <= MAX_TAG_OUTPUT,
        "A lista de versões excedeu o limite"
    );
    parse_releases(&tags).context("Nenhuma versão estável publicada")
}

fn parse_releases(tags: &str) -> Option<Release> {
    let mut releases = BTreeMap::new();
    for line in tags.lines() {
        let Some((revision, reference)) = line.split_once('\t') else {
            continue;
        };
        if !matches!(revision.len(), 40 | 64)
            || !revision.bytes().all(|byte| byte.is_ascii_hexdigit())
        {
            continue;
        }
        let Some(tag) = reference.strip_prefix("refs/tags/v") else {
            continue;
        };
        let peeled = tag.strip_suffix("^{}");
        let Ok(version) = Version::parse(peeled.unwrap_or(tag)) else {
            continue;
        };
        if !version.pre.is_empty() || !version.build.is_empty() {
            continue;
        }
        // For an annotated tag the peeled ref identifies the commit, not the tag object.
        let revisions = releases.entry(version).or_insert((None, None));
        if peeled.is_some() {
            revisions.1 = Some(revision);
        } else {
            revisions.0 = Some(revision);
        }
    }
    releases
        .into_iter()
        .next_back()
        .and_then(|(version, (tag, peeled))| {
            peeled.or(tag).map(|revision| Release {
                version,
                revision: revision.to_owned(),
            })
        })
}

fn install_release(executable: &Path, repository: &str, release: &Release) -> Result<bool> {
    let parent = executable
        .parent()
        .context("Não foi possível localizar a pasta do executável")?;
    let lock = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(parent.join(format!(".{NAME}-update.lock")))
        .context("Não foi possível preparar a atualização na pasta do executável")?;
    lock.try_lock()
        .context("Já existe uma atualização em andamento nesta instalação")?;

    let installed =
        binary_version(executable).context("Não foi possível verificar a instalação atual")?;
    if installed >= release.version {
        return Ok(false);
    }
    println!(
        "Atualizando de {installed} para {}. Compilando a versão publicada…",
        release.version
    );
    let staging = tempfile::Builder::new()
        .prefix(&format!(".{NAME}-update-"))
        .tempdir_in(parent)?;
    let status = cargo_command()
        .args([
            "install",
            "--git",
            repository,
            "--rev",
            &release.revision,
            "--locked",
            "--bin",
            NAME,
            "--root",
        ])
        .arg(staging.path())
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::null())
        .status()
        .context("Não foi possível executar o Cargo. Confira a instalação do Rust no README")?;
    ensure!(status.success(), "A compilação da atualização falhou");
    let executable_name = format!("{NAME}{}", env::consts::EXE_SUFFIX);
    let candidate = staging.path().join("bin").join(executable_name);
    let prepared =
        binary_version(&candidate).context("Não foi possível verificar o executável baixado")?;
    ensure!(
        prepared == release.version,
        "A versão compilada não corresponde à publicação escolhida"
    );
    File::open(&candidate)?.sync_all()?;
    fs::rename(&candidate, executable).context("Não foi possível substituir o executável atual")?;
    Ok(true)
}

fn binary_version(executable: &Path) -> Result<Version> {
    let output = Command::new(executable)
        .arg("--version")
        .stdin(Stdio::null())
        .output()?;
    ensure!(output.status.success(), "Falha ao executar --version");
    let text = std::str::from_utf8(&output.stdout)?;
    let (name, version) = text.trim().split_once(' ').context("Versão inválida")?;
    ensure!(name == NAME, "Executável inesperado");
    Ok(Version::parse(version)?)
}

fn cargo_command() -> Command {
    let bin = env::var_os("CARGO_HOME")
        .map(PathBuf::from)
        .or_else(|| dirs::home_dir().map(|home| home.join(".cargo")))
        .map(|home| home.join("bin"));

    if let Some(bin) = bin {
        let suffix = env::consts::EXE_SUFFIX;
        let rustup = bin.join(format!("rustup{suffix}"));
        if rustup.is_file() {
            let mut command = Command::new(rustup);
            command.args(["run", "stable", "cargo"]);
            return command;
        }
        let cargo = bin.join(format!("cargo{suffix}"));
        if cargo.is_file() {
            return Command::new(cargo);
        }
    }
    Command::new("cargo")
}

#[cfg(test)]
mod tests {
    use super::parse_releases;
    use semver::Version;

    #[test]
    fn newest_stable_tag_uses_its_peeled_commit() {
        let old = "1".repeat(40);
        let tag = "2".repeat(40);
        let revision = "3".repeat(40);
        let other = "4".repeat(40);
        let tags = format!(
            "{old}\trefs/tags/v0.9.0\n{tag}\trefs/tags/v0.10.0\n{revision}\trefs/tags/v0.10.0^{{}}\n{other}\trefs/tags/v1.0.0-rc.1\n"
        );
        let release = parse_releases(&tags).unwrap();
        assert_eq!(release.version, Version::new(0, 10, 0));
        assert_eq!(release.revision, revision);
    }
}
