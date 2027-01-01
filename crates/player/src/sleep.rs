use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone)]
pub struct SleepTimer {
    inner: Arc<Mutex<Option<Instant>>>,
}

impl SleepTimer {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(None)),
        }
    }

    pub fn arm(&self, minutes: u64) {
        *self.inner.lock().expect("sleep") =
            Some(Instant::now() + Duration::from_secs(minutes * 60));
    }

    pub fn clear(&self) {
        *self.inner.lock().expect("sleep") = None;
    }

    pub fn expired(&self) -> bool {
        self.inner
            .lock()
            .expect("sleep")
            .is_some_and(|deadline| Instant::now() >= deadline)
    }
}

impl Default for SleepTimer {
    fn default() -> Self {
        Self::new()
    }
}
