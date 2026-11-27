use crate::hybrid;
use crate::platform::{appearance, environment};
use crate::store::{Catalog, Notebook};
use crate::terminal::one_line;
use anyhow::{Context, Result, ensure};
use std::collections::BTreeSet;
use std::env;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, ErrorKind, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

const APP: &str = env!("CARGO_PKG_NAME");
const LEGACY: &str = "local-notebook";
const MODEL_SHA: &str = "be07e048e1e599ad46341c8d2a135645097a538221678b7acdd1b1919c6e1b21";

#[derive(Default, PartialEq, Eq)]
struct Plan {
    files: BTreeSet<PathBuf>,
    locks: BTreeSet<PathBuf>,
    directories: BTreeSet<PathBuf>,
    profiles: BTreeSet<PathBuf>,
    cargo: BTreeSet<(PathBuf, &'static str)>,
    hybrid_roots: BTreeSet<PathBuf>,
    hybrid_files: BTreeSet<PathBuf>,
    hybrid_directories: BTreeSet<PathBuf>,
}

pub fn run(dry_run: bool, interactive: bool) -> Result<()> {
    let plan = Plan::discover()?;
    if plan.files.is_empty()
        && plan.cargo.is_empty()
        && plan.profiles.is_empty()
        && plan.directories.is_empty()
    {
        println!("Nenhum arquivo gerenciado encontrado.");
        return Ok(());
    }
    for path in &plan.files {
        println!("Remover · {}", display(path));
    }
    for root in &plan.hybrid_roots {
        println!(
            "Remover arquivos instalados da busca híbrida · {}",
            display(root)
        );
    }
    for (root, name) in &plan.cargo {
        println!("Desinstalar via Cargo · {name} · {}", display(root));
    }
    for path in &plan.profiles {
        println!("Retirar bloco de PATH do instalador · {}", display(path));
    }
    for path in plan.directories.iter().rev() {
        println!("Remover se vazia · {}", display(path));
    }
    if dry_run {
        return Ok(());
    }
    ensure!(
        interactive,
        "Use um terminal para confirmar ou --dry-run para consultar."
    );
    println!("Feche o painel, os clientes MCP e qualquer indexação ou atualização em andamento.");
    print!("Digite DESINSTALAR para confirmar a remoção permanente dos dados exibidos: ");
    io::stdout().flush()?;
    let mut response = String::new();
    io::stdin().lock().take(128).read_line(&mut response)?;
    if response.trim() != "DESINSTALAR" {
        println!("Desinstalação cancelada.");
        return Ok(());
    }
    ensure!(
        plan == Plan::discover()?,
        "Os arquivos mudaram. Revise o plano novamente."
    );
    let _leases = plan.lock()?;
    plan.apply()?;
    println!("Desinstalação concluída. Os arquivos originais foram preservados.");
    Ok(())
}

impl Plan {
    fn discover() -> Result<Self> {
        let mut plan = Self::default();
        let data = dirs::data_local_dir().context("Não encontrei a pasta de dados do usuário.")?;
        let home = dirs::home_dir().context("Não encontrei a pasta do usuário.")?;
        for name in [APP, LEGACY] {
            plan.add_data(&data.join(name))?;
        }
        let mut roots = BTreeSet::from([home.join(".local")]);
        roots.insert(env::var_os("CARGO_HOME").map_or_else(|| home.join(".cargo"), PathBuf::from));
        if let Some(prefix) =
            environment::value("LOCAL_LLM_NOTEBOOK_INSTALL_PREFIX").map(PathBuf::from)
        {
            roots.insert(prefix);
        }
        if let Some((bin, root)) = env::current_exe()
            .ok()
            .as_deref()
            .and_then(installed_parent)
            && let Some(name) = [APP, LEGACY]
                .into_iter()
                .find(|name| bin.file_name().and_then(|file| file.to_str()) == Some(*name))
        {
            plan.add_binary(root, name)?;
        }
        for root in roots {
            for name in [APP, LEGACY] {
                plan.add_binary(&root, name)?;
            }
        }
        let zsh_dir = env::var_os("ZDOTDIR")
            .filter(|value| !value.is_empty())
            .map(PathBuf::from);
        for path in [
            home.join(".profile"),
            home.join(".bash_profile"),
            home.join(".bash_login"),
            home.join(".bashrc"),
            zsh_dir.as_ref().unwrap_or(&home).join(".zshrc"),
        ] {
            if path.is_absolute() && regular(&path)? && cleaned_profile(&path)?.is_some() {
                plan.profiles.insert(path);
            }
        }
        Ok(plan)
    }

    fn add_data(&mut self, data: &Path) -> Result<()> {
        ensure!(
            data.is_absolute(),
            "O diretório de dados precisa ser absoluto."
        );
        if !is_directory(data)? {
            return Ok(());
        }
        self.directories.insert(data.to_path_buf());
        self.add_hybrid(data)?;
        self.add_index(&data.join("index.sqlite3"))?;
        let notebooks = data.join("notebooks");
        if is_directory(&notebooks)? {
            for entry in fs::read_dir(&notebooks)? {
                let entry = entry?;
                if entry
                    .file_name()
                    .to_str()
                    .is_some_and(Catalog::is_notebook_filename)
                {
                    self.add_index(&entry.path())?;
                }
            }
            self.directories.insert(notebooks);
        }
        let scope = data.join("search-scope.json");
        if regular(&scope)?
            && serde_json::from_reader::<_, crate::store::SearchScope>(
                File::open(&scope)?.take(1024),
            )
            .is_ok()
        {
            self.files.insert(scope);
        }
        let theme = data.join(appearance::FILE_NAME);
        if regular(&theme)?
            && appearance::ColorTheme::read(&theme)
                .ok()
                .flatten()
                .is_some()
        {
            self.files.insert(theme);
        }
        let language = data.join(appearance::LANGUAGE_FILE);
        if regular(&language)?
            && appearance::Language::read(&language)
                .ok()
                .flatten()
                .is_some()
        {
            self.files.insert(language);
        }
        let models = data.join("models");
        if is_directory(&models)? {
            let model = models.join("ggml-tiny.bin");
            if regular(&model)? && bundled_model(&model) {
                self.files.insert(model);
            }
            self.directories.insert(models);
        }
        let tools = data.join("bin");
        if is_directory(&tools)? {
            let binary = tools.join("whisper-cli");
            if is_executable(&binary)? {
                self.files.insert(binary);
            }
            self.directories.insert(tools);
        }
        let sessions = data.join("mcp-sessions");
        if is_directory(&sessions)? {
            for entry in fs::read_dir(&sessions)? {
                let entry = entry?;
                let path = entry.path();
                if entry.file_name().to_str().is_some_and(is_session_file) && regular(&path)? {
                    let file = File::open(&path)?;
                    let empty_temp = path.extension().is_some_and(|ext| ext == "tmp")
                        && file.metadata()?.len() == 0;
                    if empty_temp
                        || serde_json::from_reader::<_, crate::agents::ConnectedAgent>(
                            file.take(1024),
                        )
                        .is_ok()
                    {
                        self.add_file(path, true)?;
                    }
                }
            }
            self.directories.insert(sessions);
        }
        Ok(())
    }

    fn add_hybrid(&mut self, data: &Path) -> Result<()> {
        self.add_file(data.join(hybrid::LOCK), true)?;
        let root = data.join(hybrid::DIRECTORY);
        let inventory = root.join(hybrid::INVENTORY);
        if !is_directory(&root)? || !regular(&inventory)? {
            return Ok(());
        }
        let paths: BTreeSet<PathBuf> =
            serde_json::from_reader(File::open(&inventory)?.take(8 * 1024 * 1024))
                .context("Inventário inválido da busca híbrida")?;
        let entries = walkdir::WalkDir::new(&root)
            .into_iter()
            .filter_entry(|entry| {
                entry.depth() == 0
                    || entry
                        .path()
                        .strip_prefix(&root)
                        .is_ok_and(|path| paths.contains(path))
            });
        for entry in entries {
            let entry = entry?;
            let kind = entry.file_type();
            if kind.is_dir() {
                self.hybrid_directories.insert(entry.into_path());
            } else if kind.is_file() || kind.is_symlink() {
                self.hybrid_files.insert(entry.into_path());
            }
        }
        self.hybrid_files.insert(inventory);
        self.hybrid_roots.insert(root);
        Ok(())
    }

    fn add_index(&mut self, path: &Path) -> Result<()> {
        if regular(path)? && Notebook::new(path.to_owned())?.is_index().unwrap_or(false) {
            self.files.insert(path.to_owned());
            for suffix in ["-wal", "-shm", "-journal"] {
                let mut sidecar = path.as_os_str().to_owned();
                sidecar.push(suffix);
                self.add_file(sidecar.into(), false)?;
            }
        }
        Ok(())
    }

    fn add_binary(&mut self, root: &Path, name: &'static str) -> Result<()> {
        if !root.is_absolute() || !is_directory(&root.join("bin"))? {
            return Ok(());
        }
        let root = root.canonicalize()?;
        let bin = root.join("bin");
        self.add_file(bin.join(format!(".{name}-update.lock")), true)?;
        let executable = bin.join(name);
        if !is_executable(&executable)? {
            return Ok(());
        }
        if cargo_tracks(&root, name)? {
            self.cargo.insert((root, name));
        } else {
            self.files.insert(executable);
        }
        Ok(())
    }

    fn add_file(&mut self, path: PathBuf, lock: bool) -> Result<()> {
        if regular(&path)? {
            if lock {
                self.locks.insert(path.clone());
            }
            self.files.insert(path);
        }
        Ok(())
    }

    fn lock(&self) -> Result<Vec<File>> {
        self.locks
            .iter()
            .map(|path| {
                let file = OpenOptions::new().read(true).write(true).open(path)?;
                file.try_lock().with_context(|| {
                    format!("Feche o processo que está usando {}", display(path))
                })?;
                Ok(file)
            })
            .collect()
    }

    fn apply(&self) -> Result<()> {
        for (root, package) in &self.cargo {
            let status = Command::new("cargo")
                .args(["uninstall", "--root"])
                .arg(root)
                .args(["--bin", package])
                .arg(package)
                .status()
                .context("O Cargo é necessário para remover esta instalação.")?;
            ensure!(
                status.success(),
                "O Cargo não conseguiu desinstalar {package}."
            );
        }
        for path in &self.hybrid_files {
            fs::remove_file(path)?;
        }
        remove_empty_dirs(&self.hybrid_directories)?;
        for path in &self.files {
            ensure!(regular(path)?, "Arquivo alterado: {}", display(path));
            fs::remove_file(path)
                .with_context(|| format!("Não foi possível remover {}", display(path)))?;
        }
        for path in &self.profiles {
            if let Some(content) = cleaned_profile(path)? {
                let mut file =
                    tempfile::NamedTempFile::new_in(path.parent().context("Perfil sem pasta")?)?;
                file.as_file()
                    .set_permissions(fs::symlink_metadata(path)?.permissions())?;
                file.write_all(&content)?;
                file.persist(path)?;
            }
        }
        remove_empty_dirs(&self.directories)
    }
}

fn remove_empty_dirs(directories: &BTreeSet<PathBuf>) -> Result<()> {
    for path in directories.iter().rev() {
        match fs::remove_dir(path) {
            Ok(()) => (),
            Err(error)
                if matches!(
                    error.kind(),
                    ErrorKind::DirectoryNotEmpty | ErrorKind::NotFound
                ) => {}
            Err(error) => return Err(error.into()),
        }
    }
    Ok(())
}

fn installed_parent(executable: &Path) -> Option<(&Path, &Path)> {
    let bin = executable.parent()?;
    (bin.file_name()? == "bin").then_some((executable, bin.parent()?))
}

fn cargo_tracks(root: &Path, name: &str) -> Result<bool> {
    let path = root.join(".crates2.json");
    if !regular(&path)? {
        return Ok(false);
    }
    let registry: serde_json::Value = serde_json::from_reader(File::open(path)?)?;
    Ok(registry["installs"].as_object().is_some_and(|installs| {
        installs.iter().any(|(id, metadata)| {
            id.split(' ').next() == Some(name)
                && metadata["bins"]
                    .as_array()
                    .is_some_and(|bins| bins.iter().any(|bin| bin.as_str() == Some(name)))
        })
    }))
}

fn is_session_file(name: &str) -> bool {
    let Some((id, extension)) = name
        .strip_prefix("session-")
        .and_then(|name| name.split_once('.'))
    else {
        return false;
    };
    matches!(extension, "json" | "tmp")
        && id.len() == 6
        && id.bytes().all(|byte| byte.is_ascii_alphanumeric())
}

fn bundled_model(path: &Path) -> bool {
    Command::new("sha256sum")
        .arg("--")
        .arg(path)
        .output()
        .is_ok_and(|output| {
            output.status.success() && output.stdout.starts_with(MODEL_SHA.as_bytes())
        })
}

fn cleaned_profile(path: &Path) -> Result<Option<Vec<u8>>> {
    ensure!(regular(path)?, "Perfil alterado: {}", display(path));
    let original = fs::read(path)?;
    let mut content = original.clone();
    for name in [APP, LEGACY] {
        let block = format!(
            concat!(
                "\n# {}: ~/.local/bin\n",
                "case \":$PATH:\" in\n",
                "    *\":$HOME/.local/bin:\"*) ;;\n",
                "    *) export PATH=\"$HOME/.local/bin:$PATH\" ;;\n",
                "esac\n",
            ),
            name
        );
        if let Some(start) = content
            .windows(block.len())
            .position(|window| window == block.as_bytes())
        {
            content.drain(start..start + block.len());
        }
    }
    Ok((content != original).then_some(content))
}

fn regular(path: &Path) -> Result<bool> {
    path_type(path, fs::Metadata::is_file)
}

fn is_executable(path: &Path) -> Result<bool> {
    path_type(path, |metadata| {
        metadata.is_file() && metadata.permissions().mode() & 0o111 != 0
    })
}

fn is_directory(path: &Path) -> Result<bool> {
    path_type(path, fs::Metadata::is_dir)
}

fn path_type(path: &Path, matches: fn(&fs::Metadata) -> bool) -> Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(metadata) => Ok(matches(&metadata)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error.into()),
    }
}

fn display(path: &Path) -> String {
    one_line(&path.to_string_lossy())
}
