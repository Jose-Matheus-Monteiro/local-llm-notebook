use super::state::App;
use crate::platform::appearance::Language;
use crate::store::storage_usage;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant};

pub(super) struct Resources {
    memory: Option<u64>,
    disk: Option<(u64, bool)>,
    pending_disk: Option<Receiver<(u64, bool)>>,
    storage_revision: Option<u64>,
    next_memory: Instant,
    next_disk: Instant,
}

impl Resources {
    pub(super) fn new() -> Self {
        let now = Instant::now();
        Self {
            memory: None,
            disk: None,
            pending_disk: None,
            storage_revision: None,
            next_memory: now,
            next_disk: now,
        }
    }

    pub(super) fn refresh(&mut self, app: &App) {
        let now = Instant::now();
        if now >= self.next_memory {
            self.memory = resident_memory();
            self.next_memory = now + Duration::from_secs(2);
        }
        if let Some(pending) = &self.pending_disk {
            self.disk = match pending.try_recv() {
                Ok(usage) => Some(usage),
                Err(TryRecvError::Disconnected) => None,
                Err(TryRecvError::Empty) => return,
            };
            self.pending_disk = None;
        }
        if self.storage_revision == Some(app.storage_revision) && now < self.next_disk {
            return;
        }

        let (catalog, notebook) = app.storage_sources();
        let (sender, receiver) = mpsc::channel();
        let worker = std::thread::Builder::new().spawn(move || {
            let _ = sender.send(storage_usage(catalog.as_ref(), notebook.as_ref()));
        });
        self.next_disk = now + Duration::from_secs(15);
        self.storage_revision = Some(app.storage_revision);
        self.pending_disk = worker.ok().map(|_| receiver);
    }

    pub(super) fn wait(&self, now: Instant) -> Duration {
        let disk_wait = if self.pending_disk.is_some() {
            Duration::from_millis(100)
        } else {
            self.next_disk.saturating_duration_since(now)
        };
        self.next_memory
            .saturating_duration_since(now)
            .min(disk_wait)
    }

    pub(super) fn memory(&self, language: Language) -> String {
        self.memory
            .map(size)
            .unwrap_or_else(|| unavailable(language))
    }

    pub(super) fn disk(&self, language: Language) -> String {
        match self.disk {
            Some((bytes, true)) => {
                localized!(language, "{} (parcial)", "{} (partial)", size(bytes))
            }
            Some((bytes, false)) => size(bytes),
            None if self.pending_disk.is_some() => {
                language.text("Calculando…", "Calculating…").to_owned()
            }
            None => unavailable(language),
        }
    }
}

pub(super) fn size(bytes: u64) -> String {
    const KIB: u64 = 1024;
    for (factor, suffix) in [
        (KIB.pow(4), "TiB"),
        (KIB.pow(3), "GiB"),
        (KIB.pow(2), "MiB"),
        (KIB, "KiB"),
    ] {
        if bytes >= factor {
            return format!("{:.1} {suffix}", bytes as f64 / factor as f64);
        }
    }
    format!("{bytes} B")
}

fn unavailable(language: Language) -> String {
    language.text("Indisponível", "Unavailable").to_owned()
}

#[cfg(target_os = "linux")]
fn resident_memory() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let line = status
        .lines()
        .find_map(|line| line.strip_prefix("VmRSS:"))?;
    let kib = line.split_whitespace().next()?.parse::<u64>().ok()?;
    kib.checked_mul(1024)
}

#[cfg(not(target_os = "linux"))]
fn resident_memory() -> Option<u64> {
    None
}
