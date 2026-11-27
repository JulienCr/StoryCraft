//! Crash points that live inside `storycraft_fs::atomic_write`: C4 (temp-written), C5 (temp-synced), C6 (renamed).

use std::path::Path;

use storycraft_fs::{Stage, fault};

use crate::error::{Error, Result};
use crate::fault::{Fault, FaultMode, Step};

/// An armed in-write crash. Dropping it disarms `storycraft-fs`.
pub(crate) struct Armed {
    _guard: fault::Guard,
    step: Step,
    mode: FaultMode,
}

impl Armed {
    /// Turn the injected write error into the crash it stands for.
    pub(crate) fn fire(self) -> Result<()> {
        match self.mode {
            FaultMode::Abort => std::process::abort(),
            FaultMode::Error => Err(Error::Injected(self.step)),
        }
    }
}

/// Arm `storycraft-fs` for writes of `target` when the fault sits on one of its stages.
pub(crate) fn arm(slot: &Option<Fault>, target: &Path) -> Option<Armed> {
    let f = (*slot)?;
    let stage = match f.at {
        Step::TempWritten => Stage::TempWritten,
        Step::TempSynced => Stage::TempSynced,
        Step::Renamed => Stage::Renamed,
        _ => return None,
    };
    let name = target.file_name()?.to_str()?;
    Some(Armed { _guard: fault::crash_after_on(stage, name), step: f.at, mode: f.mode })
}
