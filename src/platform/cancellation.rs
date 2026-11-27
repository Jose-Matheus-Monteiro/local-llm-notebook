use anyhow::Result;
use std::cell::RefCell;
use std::sync::{
    Arc,
    atomic::{AtomicU8, Ordering},
};

const ACTIVE: u8 = 0;
const CANCELLED: u8 = 1;
const COMMITTING: u8 = 2;

#[derive(Debug)]
pub(crate) struct Cancelled;

impl std::fmt::Display for Cancelled {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Indexação cancelada")
    }
}

impl std::error::Error for Cancelled {}

#[derive(Clone, Default)]
pub(crate) struct Cancellation(Arc<AtomicU8>);

thread_local! {
    static CURRENT: RefCell<Option<Cancellation>> = const { RefCell::new(None) };
}

impl Cancellation {
    // The import worker owns this thread for the lifetime of one import.
    pub(crate) fn activate(self) {
        CURRENT.with(|current| *current.borrow_mut() = Some(self));
    }

    pub(crate) fn request(&self) {
        let _ = self
            .0
            .compare_exchange(ACTIVE, CANCELLED, Ordering::Relaxed, Ordering::Relaxed);
    }

    pub(crate) fn requested(&self) -> bool {
        self.0.load(Ordering::Relaxed) == CANCELLED
    }
}

pub(crate) fn check() -> Result<()> {
    if CURRENT.with(|current| {
        current
            .borrow()
            .as_ref()
            .is_some_and(Cancellation::requested)
    }) {
        return Err(Cancelled.into());
    }
    Ok(())
}

pub(crate) fn begin_commit() -> Result<()> {
    CURRENT.with(|current| {
        if let Some(token) = current.borrow().as_ref() {
            token
                .0
                .compare_exchange(ACTIVE, COMMITTING, Ordering::Relaxed, Ordering::Relaxed)
                .map_err(|_| Cancelled)?;
        }
        Ok(())
    })
}
