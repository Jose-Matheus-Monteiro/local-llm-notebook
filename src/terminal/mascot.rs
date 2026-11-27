use crate::platform::environment;
use std::time::Duration;

pub(crate) const FRAME_TIME: Duration = Duration::from_millis(120);

const TRACKS: [&str; 4] = [".. ...", " .. ..", ".. ...", ". ...."];

pub(crate) struct Portrait {
    pub(crate) width: u16,
    pub(crate) height: u16,
    frames: &'static str,
}

pub(crate) const LARGE: Portrait = Portrait {
    width: 96,
    height: 16,
    frames: include_str!("mascot/large.txt"),
};

pub(crate) const MEDIUM: Portrait = Portrait {
    width: 58,
    height: 10,
    frames: include_str!("mascot/medium.txt"),
};

pub(crate) const SMALL: Portrait = Portrait {
    width: 28,
    height: 6,
    frames: include_str!("mascot/small.txt"),
};

impl Portrait {
    pub(crate) fn lines(&self, step: usize) -> impl Iterator<Item = String> {
        let width = usize::from(self.width);
        self.frames
            .split("\n\n")
            .nth(step)
            .unwrap_or_default()
            .lines()
            .map(move |line| format!("{line:<width$}"))
    }
}

pub(crate) fn motion_enabled() -> bool {
    environment::value("LOCAL_LLM_NOTEBOOK_NO_ANIMATION").is_none_or(|value| value != "1")
        && !std::env::var_os("TERM").is_some_and(|term| term == "dumb")
}

pub(crate) fn frame(elapsed: Duration) -> usize {
    (elapsed.as_millis() / FRAME_TIME.as_millis() % TRACKS.len() as u128) as usize
}

pub(crate) fn tracks(frame: usize) -> &'static str {
    TRACKS[frame]
}
