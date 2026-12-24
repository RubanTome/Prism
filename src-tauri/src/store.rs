use prism_core::LightingState;
use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::{mpsc, Mutex, PoisonError},
    thread::JoinHandle,
    time::Duration,
};

/// How long the lighting must stay unchanged before it is written to disk.
const QUIET: Duration = Duration::from_millis(400);

/// Saves the lighting in the background, once per burst of changes.
pub struct Store {
    path: PathBuf,
    writer: Mutex<Option<(mpsc::Sender<LightingState>, JoinHandle<()>)>>,
}

impl Store {
    pub fn open(dir: PathBuf) -> Self {
        let path = dir.join("lighting.json");
        let (sender, receiver) = mpsc::channel::<LightingState>();
        let target = path.clone();
        let thread = std::thread::spawn(move || {
            while let Ok(mut state) = receiver.recv() {
                while let Ok(newer) = receiver.recv_timeout(QUIET) {
                    state = newer;
                }
                if let Err(e) = write(&target, &state) {
                    eprintln!("could not save the lighting: {e}");
                }
            }
        });
        Self {
            path,
            writer: Mutex::new(Some((sender, thread))),
        }
    }

    /// Falls back to the defaults when the file is missing or unreadable.
    pub fn load(&self) -> LightingState {
        fs::read(&self.path)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<LightingState>(&bytes).ok())
            .unwrap_or_default()
            .sanitized()
    }

    pub fn save(&self, state: LightingState) {
        let writer = self.writer.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((sender, _)) = writer.as_ref() {
            let _ = sender.send(state);
        }
    }

    /// Writes what is pending and stops saving. Call before exiting.
    pub fn flush(&self) {
        let writer = self
            .writer
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let Some((sender, thread)) = writer {
            drop(sender);
            let _ = thread.join();
        }
    }
}

/// Goes through a temporary file so a crash cannot leave a half-written one.
fn write(path: &Path, state: &LightingState) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let temporary = path.with_extension("tmp");
    fs::write(&temporary, serde_json::to_vec_pretty(state)?)?;
    fs::rename(temporary, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_last_state_and_survives_a_damaged_file() {
        let dir = std::env::temp_dir().join(format!("prism-store-{}", std::process::id()));
        let store = Store::open(dir.clone());
        assert_eq!(store.load(), LightingState::default());

        let mut state = LightingState::default();
        store.save(state.clone());
        state.power = false;
        store.save(state.clone());
        store.flush();
        assert_eq!(store.load(), state);

        fs::write(dir.join("lighting.json"), "{ damaged").unwrap();
        assert_eq!(store.load(), LightingState::default());
        fs::remove_dir_all(dir).unwrap();
    }
}
