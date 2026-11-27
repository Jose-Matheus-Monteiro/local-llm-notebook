#!/usr/bin/env bash
set -euo pipefail
umask 077

fail() {
    printf 'Erro: %s\n' "$*" >&2
    exit 1
}

step() {
    printf '\n==> %s\n' "$*"
}

usage() {
    printf '%s\n' 'Uso: bash install.sh [--no-path] [--no-hybrid]' \
        'Instala o local-llm-notebook com busca híbrida, PDF, OCR, áudio e vídeo no Linux com APT.' \
        '--no-hybrid pula a instalação inicial do modelo de busca.' \
        'LOCAL_LLM_NOTEBOOK_INSTALL_PREFIX permite escolher o prefixo (padrão: ~/.local).'
}

update_path=1
install_hybrid=1
for option in "$@"; do
    case $option in
        --no-path) update_path=0 ;;
        --no-hybrid) install_hybrid=0 ;;
        --help|-h) usage; exit 0 ;;
        *) usage >&2; exit 1 ;;
    esac
done
[[ $(uname -s) == Linux ]] || fail 'O instalador automático requer Linux. Veja a instalação manual no README.'
(( EUID != 0 )) || fail 'Execute como usuário normal. O instalador pede sudo apenas para o APT.'

repo='https://github.com/Jose-Matheus-Monteiro/local-llm-notebook.git'
whisper_version='1.9.6'
whisper_sha='7ab15dc88022d2425ad94dcffd8abbf1b6d7018089b4e48d6b40780738e0b445'
model_sha='be07e048e1e599ad46341c8d2a135645097a538221678b7acdd1b1919c6e1b21'
prefix=${LOCAL_LLM_NOTEBOOK_INSTALL_PREFIX:-${LOCAL_NOTEBOOK_INSTALL_PREFIX:-"$HOME/.local"}}
data_home=${XDG_DATA_HOME:-"$HOME/.local/share"}
data_root="$data_home/local-llm-notebook"
if [[ ! -e $data_root && -d "$data_home/local-notebook" ]]; then
    data_root="$data_home/local-notebook"
fi
[[ $prefix == /* && $data_root == /* ]] || fail 'Use caminhos absolutos para o prefixo e o diretório de dados.'
bin="$prefix/bin"
cargo_dir=${CARGO_HOME:-"$HOME/.cargo"}
script_dir=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd -P)
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT

has_system_tools() {
    local tool languages
    for tool in cc c++ make cmake git curl sha256sum pdftotext pdftoppm pdfimages ffmpeg ffprobe tesseract; do
        command -v "$tool" >/dev/null || return 1
    done
    if (( install_hybrid )); then
        python3 -I -m venv "$work/python-check" >/dev/null 2>&1 || return 1
    fi
    languages=$(tesseract --list-langs 2>/dev/null) || return 1
    grep -Fxq por <<< "$languages" && grep -Fxq eng <<< "$languages"
}

if ! has_system_tools; then
    command -v apt-get >/dev/null && command -v sudo >/dev/null ||
        fail 'Instale os requisitos do README ou use Ubuntu/Debian com apt-get e sudo.'
    step 'Instalando os pacotes de sistema'
    hybrid_packages=()
    if (( install_hybrid )); then
        hybrid_packages=(python3 python3-venv)
    fi
    sudo apt-get update
    sudo apt-get install -y --no-install-recommends \
        build-essential ca-certificates cmake curl git poppler-utils ffmpeg \
        tesseract-ocr tesseract-ocr-por tesseract-ocr-eng "${hybrid_packages[@]}"
    has_system_tools || fail 'Algum requisito de sistema ainda está indisponível.'
fi

download() {
    curl --proto '=https' --proto-redir '=https' --tlsv1.2 --fail --location --silent --show-error \
        --retry 3 --output "$2" "$1"
}

verify_file() {
    printf '%s  %s\n' "$1" "$2" | sha256sum --check --status ||
        fail "O arquivo $(basename -- "$2") não corresponde à soma de verificação esperada."
}

install_file() {
    local staged
    staged=$(mktemp "$2.XXXXXX")
    if ! (install -m "$3" -- "$1" "$staged" && mv -fT -- "$staged" "$2"); then
        rm -f -- "$staged"
        fail "Não foi possível instalar $2."
    fi
}

export PATH="$cargo_dir/bin:$PATH"
rust_is_compatible() {
    local release
    release=$("$@" --version 2>/dev/null) || return 1
    [[ $release =~ ^rustc[[:space:]]+([0-9]+)\.([0-9]+)\. ]] || return 1
    (( BASH_REMATCH[1] > 1 || (BASH_REMATCH[1] == 1 && BASH_REMATCH[2] >= 89) ))
}

if ! command -v rustup >/dev/null && { ! rust_is_compatible rustc || ! cargo --version >/dev/null 2>&1; }; then
    step 'Instalando o Rust estável'
    download https://sh.rustup.rs "$work/rustup.sh"
    sh "$work/rustup.sh" -y --profile minimal --default-toolchain stable --no-modify-path
fi

cargo_command=(cargo)
if command -v rustup >/dev/null; then
    if ! rust_is_compatible rustup run stable rustc || ! rustup run stable cargo --version >/dev/null 2>&1; then
        step 'Preparando o Rust estável'
        rustup toolchain install stable --profile minimal
    fi
    cargo_command=(rustup run stable cargo)
fi

mkdir -p -- "$bin" "$data_root/bin" "$data_root/models"
if [[ ! -x "$data_root/bin/whisper-cli" ]] && ! command -v whisper-cli >/dev/null; then
    step "Compilando Whisper.cpp $whisper_version"
    download "https://codeload.github.com/ggml-org/whisper.cpp/tar.gz/refs/tags/v$whisper_version" "$work/whisper.tar.gz"
    verify_file "$whisper_sha" "$work/whisper.tar.gz"
    mkdir "$work/whisper"
    tar -xzf "$work/whisper.tar.gz" --strip-components=1 -C "$work/whisper"
    cmake -S "$work/whisper" -B "$work/whisper-build" -DCMAKE_BUILD_TYPE=Release \
        -DBUILD_SHARED_LIBS=OFF -DWHISPER_BUILD_SERVER=OFF -DWHISPER_BUILD_TESTS=OFF
    cmake --build "$work/whisper-build" --target whisper-cli --parallel 2
    install_file "$work/whisper-build/bin/whisper-cli" "$data_root/bin/whisper-cli" 0755
fi

if [[ ! -s "$data_root/models/ggml-base.bin" && ! -s "$data_root/models/ggml-tiny.bin" ]]; then
    step 'Baixando o modelo Whisper tiny multilíngue'
    download https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-tiny.bin "$work/ggml-tiny.bin"
    verify_file "$model_sha" "$work/ggml-tiny.bin"
    install_file "$work/ggml-tiny.bin" "$data_root/models/ggml-tiny.bin" 0600
fi

step 'Compilando e instalando o local-llm-notebook'
source_options=(--git "$repo" --branch main)
if [[ -f "$script_dir/Cargo.toml" && -f "$script_dir/src/main.rs" ]]; then
    source_options=(--path "$script_dir")
fi
"${cargo_command[@]}" install "${source_options[@]}" --locked --root "$work/app"
"$work/app/bin/local-llm-notebook" --version
if (( install_hybrid )); then
    step 'Preparando a busca híbrida local'
    "$work/app/bin/local-llm-notebook" setup-hybrid
fi
install_file "$work/app/bin/local-llm-notebook" "$bin/local-llm-notebook" 0755

add_path() {
    local profile=$1
    if [[ -L $profile ]] || [[ -e $profile && ! -f $profile ]]; then
        printf 'Ajuste o PATH manualmente em %s.\n' "$profile" >&2
        return
    fi
    if [[ -f $profile ]] && grep -Fq -e '# local-llm-notebook: ~/.local/bin' -e '# local-notebook: ~/.local/bin' "$profile"; then
        return
    fi
    cat >> "$profile" <<'PATH_BLOCK'

# local-llm-notebook: ~/.local/bin
case ":$PATH:" in
    *":$HOME/.local/bin:"*) ;;
    *) export PATH="$HOME/.local/bin:$PATH" ;;
esac
PATH_BLOCK
}

if (( update_path )) && [[ $prefix == "$HOME/.local" ]]; then
    login_shell=${SHELL:-}
    add_path "$HOME/.profile"
    if [[ -e "$HOME/.bash_profile" ]]; then add_path "$HOME/.bash_profile"; fi
    if [[ -e "$HOME/.bash_login" ]]; then add_path "$HOME/.bash_login"; fi
    if [[ ${login_shell##*/} == bash || -e "$HOME/.bashrc" ]]; then add_path "$HOME/.bashrc"; fi
    zsh_profile="${ZDOTDIR:-$HOME}/.zshrc"
    if [[ ${login_shell##*/} == zsh || -e "$zsh_profile" ]]; then add_path "$zsh_profile"; fi
fi

printf '\nInstalado em %s\n' "$bin/local-llm-notebook"
printf 'Abra um novo terminal e execute local-llm-notebook start.\n'
if [[ ":$PATH:" != *":$bin:"* ]]; then
    printf 'Neste terminal, execute: export PATH=%q:$PATH\n' "$bin"
fi
