use std::fs;
use std::io;
use std::sync::{Arc, Mutex, Weak, mpsc};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use crate::{Error, Settings, SettingsStore};

#[cfg(test)]
mod tests;

const REFRESH_INTERVAL: Duration = Duration::from_millis(250);

/// A background reader shared by native input sessions in one process.
pub struct SettingsSnapshot {
    current: Arc<Mutex<Option<Settings>>>,
    stop: mpsc::Sender<()>,
    worker: Option<JoinHandle<()>>,
}

impl SettingsSnapshot {
    pub fn for_user() -> Option<Arc<Self>> {
        static SHARED: Mutex<Weak<SettingsSnapshot>> = Mutex::new(Weak::new());
        let mut shared = SHARED.lock().ok()?;
        if let Some(snapshot) = shared.upgrade() {
            return Some(snapshot);
        }
        let snapshot = Arc::new(Self::start(SettingsStore::for_user().ok()?).ok()?);
        *shared = Arc::downgrade(&snapshot);
        Some(snapshot)
    }

    fn start(store: SettingsStore) -> io::Result<Self> {
        let current = Arc::new(Mutex::new(None));
        let published = current.clone();
        let (stop, stopped) = mpsc::channel();
        let worker = thread::Builder::new()
            .name("axrime-settings-reader".into())
            .spawn(move || {
                let mut previous = None;
                loop {
                    if let Ok(source) = read_regular_source(&store)
                        && previous.as_ref() != Some(&source)
                    {
                        let settings = source
                            .as_deref()
                            .map_or_else(|| Ok(Settings::default()), Settings::parse);
                        previous = Some(source);
                        if let Ok(settings) = settings {
                            *published.lock().unwrap() = Some(settings);
                        }
                    }
                    if stopped.recv_timeout(REFRESH_INTERVAL)
                        != Err(mpsc::RecvTimeoutError::Timeout)
                    {
                        break;
                    }
                }
            })?;
        Ok(Self {
            current,
            stop,
            worker: Some(worker),
        })
    }

    /// Get the last valid settings without waiting for either disk or the publisher.
    pub fn current(&self) -> Option<Settings> {
        self.current.try_lock().ok()?.clone()
    }
}

impl Drop for SettingsSnapshot {
    fn drop(&mut self) {
        let _ = self.stop.send(());
        // Fcitx can unload its addon. The Windows TSF server stays loaded and
        // may release the last service on an application's UI thread.
        if !cfg!(windows)
            && let Some(worker) = self.worker.take()
        {
            let _ = worker.join();
        }
    }
}

fn read_regular_source(store: &SettingsStore) -> Result<Option<String>, Error> {
    match fs::metadata(store.path()) {
        Ok(metadata) if metadata.is_file() => store.read_source(),
        Ok(_) => Err(store.io_error(io::Error::new(
            io::ErrorKind::InvalidInput,
            "expected a regular file",
        ))),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(store.io_error(error)),
    }
}
