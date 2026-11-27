use ratatui::style::Color;
use std::io::{self, Write};

pub(super) struct TerminalBackground {
    original: Option<String>,
    applied: Option<Color>,
}

impl TerminalBackground {
    pub(super) fn capture(color: Color) -> Self {
        let original = if matches!(color, Color::Rgb(..)) {
            query_background()
        } else {
            None
        };
        Self {
            original,
            applied: None,
        }
    }

    pub(super) fn apply(&mut self, color: Color) {
        if self.original.is_none() || self.applied == Some(color) {
            return;
        }
        if let Color::Rgb(red, green, blue) = color {
            let value = format!("#{red:02x}{green:02x}{blue:02x}");
            self.applied = Some(color);
            let _ = set_background(&value);
        }
    }
}

impl Drop for TerminalBackground {
    fn drop(&mut self) {
        if let (Some(original), Some(_)) = (&self.original, self.applied) {
            let _ = set_background(original);
        }
    }
}

fn set_background(value: &str) -> io::Result<()> {
    let mut output = io::stdout().lock();
    write!(output, "\x1b]11;{value}\x1b\\")?;
    output.flush()
}

#[cfg(target_os = "linux")]
fn query_background() -> Option<String> {
    use rustix::event::{PollFd, PollFlags, Timespec, poll};
    use std::{
        env,
        time::{Duration, Instant},
    };

    if env::var_os("GNOME_TERMINAL_SCREEN").is_none()
        || ["TMUX", "STY", "SSH_TTY"]
            .into_iter()
            .any(|name| env::var_os(name).is_some())
    {
        return None;
    }
    {
        let mut output = io::stdout().lock();
        output.write_all(b"\x1b]11;?\x1b\\").ok()?;
        output.flush().ok()?;
    }
    // Read the OSC response directly while the terminal is in raw mode.
    let input = io::stdin().lock();
    let mut fds = [PollFd::new(&input, PollFlags::IN)];
    let mut response = Vec::new();
    let deadline = Instant::now() + Duration::from_millis(120);
    while response.len() < 256 {
        let remaining = deadline.checked_duration_since(Instant::now())?;
        let timeout = Timespec {
            tv_sec: 0,
            tv_nsec: remaining.subsec_nanos().into(),
        };
        if poll(&mut fds, Some(&timeout)).ok()? == 0 || !fds[0].revents().contains(PollFlags::IN) {
            break;
        }
        let mut buffer = [0; 64];
        let count = rustix::io::read(&input, &mut buffer[..]).ok()?;
        if count == 0 {
            break;
        }
        response.extend_from_slice(&buffer[..count]);
        if let Some(color) = parse_background(&response) {
            return Some(color.to_owned());
        }
    }
    None
}

#[cfg(not(target_os = "linux"))]
fn query_background() -> Option<String> {
    None
}

#[cfg(target_os = "linux")]
fn parse_background(response: &[u8]) -> Option<&str> {
    let response = std::str::from_utf8(response).ok()?;
    let (_, payload) = response.split_once("\x1b]11;")?;
    let end = payload
        .find('\x07')
        .into_iter()
        .chain(payload.find("\x1b\\"))
        .min()?;
    let value = &payload[..end];
    let mut channels = value.strip_prefix("rgb:")?.split('/');
    for _ in 0..3 {
        let channel = channels.next()?;
        if !(1..=4).contains(&channel.len())
            || !channel.bytes().all(|byte| byte.is_ascii_hexdigit())
        {
            return None;
        }
    }
    channels.next().is_none().then_some(value)
}
