use base64::{Engine, engine::general_purpose::STANDARD};
use std::io::{self, Seek, SeekFrom, Write};
use std::process::{Command, Stdio};

pub(super) fn copy(citation: &str) -> io::Result<()> {
    let citation = crate::terminal::one_line(citation);
    if native_copy(&citation)? {
        return Ok(());
    }
    let encoded = STANDARD.encode(citation);
    let mut output = io::stdout().lock();
    write!(output, "\x1b]52;c;{encoded}\x1b\\")?;
    output.flush()
}

fn native_copy(text: &str) -> io::Result<bool> {
    let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some();
    let x11 = std::env::var_os("DISPLAY").is_some();
    let candidates: [(&str, &[&str], bool); 4] = [
        ("wl-copy", &[], wayland),
        ("xclip", &["-selection", "clipboard"], x11),
        ("xsel", &["--clipboard", "--input"], x11),
        ("pbcopy", &[], cfg!(target_os = "macos")),
    ];
    for (program, args, supported) in candidates {
        if !supported {
            continue;
        }
        let mut input = tempfile::tempfile()?;
        input.write_all(text.as_bytes())?;
        input.seek(SeekFrom::Start(0))?;
        if Command::new(program)
            .args(args)
            .stdin(input)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
        {
            return Ok(true);
        }
    }
    Ok(false)
}
