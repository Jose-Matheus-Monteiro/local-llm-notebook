use crate::platform::files::app_data_dir;
use anyhow::{Context, Result, ensure};
use std::fs::{self, OpenOptions};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use walkdir::WalkDir;

pub(crate) const DIRECTORY: &str = "hybrid-e5-small";
pub(crate) const LOCK: &str = ".hybrid-setup.lock";
pub(crate) const INVENTORY: &str = "installed-files.json";
const REVISION: &str = "fd1525a9fd15316a2d503bf26ab031a61d056e98";
const WEIGHTS_SHA256: &str = "1a55775f53449dac10a2bcbc312469fac40b96d53198c407081a831f81c98477";
const FILES: &[&str] = &[
    "config.json",
    "modules.json",
    "1_Pooling/config.json",
    "sentence_bert_config.json",
    "tokenizer.json",
    "tokenizer_config.json",
    "special_tokens_map.json",
    "sentencepiece.bpe.model",
    "model.safetensors",
];

pub(crate) struct Runtime {
    pub(crate) python: PathBuf,
    pub(crate) model: PathBuf,
}

impl Runtime {
    fn at(root: &Path) -> Self {
        let python = if cfg!(windows) {
            "venv/Scripts/python.exe"
        } else {
            "venv/bin/python"
        };
        Self {
            python: root.join(python),
            model: root.join("model"),
        }
    }

    fn is_complete(&self) -> bool {
        self.python.is_file() && FILES.iter().all(|file| self.model.join(file).is_file())
    }
}

pub(crate) fn installed() -> Option<Runtime> {
    let root = app_data_dir().ok()?.join(DIRECTORY);
    if !root.symlink_metadata().ok()?.is_dir()
        || !root.join(INVENTORY).symlink_metadata().ok()?.is_file()
    {
        return None;
    }
    let runtime = Runtime::at(&root);
    runtime.is_complete().then_some(runtime)
}

pub(crate) fn install() -> Result<()> {
    let data = app_data_dir()?;
    fs::create_dir_all(&data)?;
    let lock = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .read(true)
        .open(data.join(LOCK))?;
    lock.try_lock()
        .context("Já existe uma instalação ou desinstalação em andamento")?;
    if installed().is_some() {
        return Ok(());
    }
    let root = data.join(DIRECTORY);
    ensure!(
        !root.exists() && !root.is_symlink(),
        "Já existem arquivos em {}. Consulte uninstall --dry-run antes de reinstalar.",
        root.display()
    );
    let mut staging = tempfile::Builder::new();
    staging.prefix(".hybrid-");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        staging.permissions(fs::Permissions::from_mode(0o700));
    }
    let staging = staging.tempdir_in(&data)?;
    let runtime = Runtime::at(staging.path());
    let python = if cfg!(windows) { "python" } else { "python3" };

    println!("Preparando o ambiente Python da busca híbrida…");
    run(
        Command::new(python)
            .args(["-I", "-m", "venv"])
            .arg(staging.path().join("venv")),
        "Não foi possível criar o ambiente Python. No Ubuntu/Debian, instale python3-venv.",
    )?;

    println!("Instalando o PyTorch para CPU…");
    pip(
        &runtime,
        if cfg!(target_os = "macos") {
            "https://pypi.org/simple"
        } else {
            "https://download.pytorch.org/whl/cpu"
        },
        &["--no-deps", "torch==2.7.1"],
    )?;
    pip(
        &runtime,
        "https://pypi.org/simple",
        &[
            "torch==2.7.1",
            "sentence-transformers==5.1.2",
            "transformers==4.57.3",
        ],
    )?;

    println!("Baixando o modelo multilíngue multilingual-e5-small…");
    for file in FILES {
        let local = runtime.model.join(file);
        fs::create_dir_all(local.parent().context("Caminho do modelo inválido")?)?;
        let remote = format!(
            "https://huggingface.co/intfloat/multilingual-e5-small/resolve/{REVISION}/{file}"
        );
        run(
            Command::new("curl")
                .args([
                    "--disable",
                    "--proto",
                    "=https",
                    "--proto-redir",
                    "=https",
                    "--tlsv1.2",
                    "--fail",
                    "--location",
                    "--silent",
                    "--show-error",
                    "--retry",
                    "3",
                    "--connect-timeout",
                    "30",
                    "--max-time",
                    "900",
                    "--output",
                ])
                .arg(local)
                .arg(remote),
            "Falha ao baixar um arquivo do modelo local",
        )?;
    }

    println!("Testando o modelo em modo offline…");
    run(
        Command::new(&runtime.python)
            .args([
                "-I",
                "-c",
                r#"
import hashlib
import sys

digest = hashlib.sha256()
with open(sys.argv[1], "rb") as weights:
    for block in iter(lambda: weights.read(1024 * 1024), b""):
        digest.update(block)
sys.exit(digest.hexdigest() != sys.argv[2])
"#,
            ])
            .arg(runtime.model.join("model.safetensors"))
            .arg(WEIGHTS_SHA256),
        "A soma SHA-256 dos pesos do modelo não corresponde à esperada",
    )?;
    crate::store::verify_encoder(&runtime)?;
    let paths = WalkDir::new(staging.path())
        .min_depth(1)
        .into_iter()
        .map(|entry| Ok(entry?.path().strip_prefix(staging.path())?.to_path_buf()))
        .collect::<Result<Vec<_>>>()?;
    serde_json::to_writer(fs::File::create(staging.path().join(INVENTORY))?, &paths)?;
    fs::rename(staging.path(), &root)?;
    Ok(())
}

fn pip(runtime: &Runtime, index: &str, packages: &[&str]) -> Result<()> {
    let config = if cfg!(windows) { "NUL" } else { "/dev/null" };
    run(
        Command::new(&runtime.python)
            .args([
                "-I",
                "-m",
                "pip",
                "--isolated",
                "install",
                "--no-cache-dir",
                "--no-input",
                "--only-binary=:all:",
                "--index-url",
                index,
            ])
            .args(packages)
            .env("PIP_CONFIG_FILE", config),
        "Falha ao instalar as dependências da busca híbrida",
    )
}

fn run(command: &mut Command, message: &str) -> Result<()> {
    let status = command
        .stdin(Stdio::null())
        .status()
        .context(message.to_owned())?;
    ensure!(status.success(), "{message} ({status})");
    Ok(())
}
