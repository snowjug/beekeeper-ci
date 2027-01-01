//! The readings that take two looks (loads, speeds, a file's growth), kept between the panel's looks and voice's
//! questions, so that both get them at once.

use std::path::Path;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use beekeeper_core::panel::downloads::{Arrived, Downloads};
use beekeeper_core::panel::{Disk, Download, Program, Sensors};

use super::programs::Programs;
use super::sensors::Sampler;

/// Long enough for a partial file to be seen coming.
const SETTLE: Duration = Duration::from_secs(2);

#[derive(Default)]
pub struct Probes {
    sampler: Mutex<Sampler>,
    programs: Mutex<Programs>,
    downloads: Mutex<Option<Downloads>>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Probes {
    pub fn sensors(&self) -> Sensors {
        lock(&self.sampler).sample()
    }

    pub fn disks(&self) -> Vec<Disk> {
        lock(&self.sampler).disks()
    }

    pub fn busiest(&self, count: usize) -> Vec<Program> {
        lock(&self.programs).busiest(count)
    }

    /// For the glass's list, which sorts itself by processor or by memory.
    pub fn busiest_and_heaviest(&self, count: usize) -> Vec<Program> {
        lock(&self.programs).busiest_and_heaviest(count)
    }

    /// The files coming into `folder`. With `settle`, a first look waits for a second one, which can tell them apart
    /// from the files that are there.
    pub fn downloads(&self, folder: &Path, settle: bool) -> Vec<Download> {
        let mut kept = lock(&self.downloads);
        let first = kept.is_none();
        let tracker = kept.get_or_insert_with(|| Downloads::new(folder));
        let coming = tracker.sample(Instant::now());
        if first && settle {
            std::thread::sleep(SETTLE);
            return tracker.sample(Instant::now());
        }
        coming
    }

    /// The files that have arrived since the last call.
    pub fn arrived(&self) -> Vec<Arrived> {
        lock(&self.downloads)
            .as_mut()
            .map_or_else(Vec::new, Downloads::arrived)
    }
}
