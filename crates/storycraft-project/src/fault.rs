//! The steps of the save protocol, and the crash-injection hook (`fault-injection` feature).

/// A point of the save protocol where a crash can be injected (ADR-003 section 11: C0 to C9).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Step {
    Validated,
    BackupWritten,
    JournalBeforeCommit,
    JournalCommitted,
    TempWritten,
    TempSynced,
    Renamed,
    DirSynced,
    BeforeCommit,
    Committed,
}

impl Step {
    /// The steps in protocol order: `ALL[n]` is crash point `Cn`.
    pub const ALL: [Step; 10] = [
        Step::Validated,
        Step::BackupWritten,
        Step::JournalBeforeCommit,
        Step::JournalCommitted,
        Step::TempWritten,
        Step::TempSynced,
        Step::Renamed,
        Step::DirSynced,
        Step::BeforeCommit,
        Step::Committed,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Step::Validated => "validated",
            Step::BackupWritten => "backup-written",
            Step::JournalBeforeCommit => "journal-before-commit",
            Step::JournalCommitted => "journal-committed",
            Step::TempWritten => "temp-written",
            Step::TempSynced => "temp-synced",
            Step::Renamed => "renamed",
            Step::DirSynced => "dir-synced",
            Step::BeforeCommit => "before-commit",
            Step::Committed => "committed",
        }
    }

    pub fn from_name(s: &str) -> Option<Step> {
        Step::ALL.into_iter().find(|st| st.name() == s)
    }
}

/// The armed fault of a project: an `Option<Fault>` with the feature, nothing without it.
#[cfg(feature = "fault-injection")]
pub(crate) type Slot = Option<Fault>;
#[cfg(not(feature = "fault-injection"))]
pub(crate) type Slot = ();

/// Reach `step`: fires the armed fault if it is set for this step, otherwise does nothing.
/// A free function over the slot so it can run while a transaction borrows the connection.
#[cfg(feature = "fault-injection")]
pub(crate) fn reach(slot: &mut Slot, step: Step) -> crate::error::Result<()> {
    match *slot {
        Some(f) if f.at == step => {
            *slot = None;
            match f.mode {
                FaultMode::Error => Err(crate::error::Error::Injected(step)),
                FaultMode::Abort => std::process::abort(),
            }
        }
        _ => Ok(()),
    }
}

#[cfg(not(feature = "fault-injection"))]
pub(crate) fn reach(_: &mut Slot, _: Step) -> crate::error::Result<()> {
    Ok(())
}

/// What an injected fault does when its step is reached.
#[cfg(feature = "fault-injection")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FaultMode {
    /// Return `Error::Injected`; the caller drops the project, rolling back any open transaction.
    Error,
    /// `process::abort()`: the real thing, used from a child process.
    Abort,
}

/// A one-shot fault: fires the next time the protocol reaches `at`.
#[cfg(feature = "fault-injection")]
#[derive(Clone, Copy, Debug)]
pub struct Fault {
    pub at: Step,
    pub mode: FaultMode,
}

/// Stop a migration after `after_statements` statements of a version.
#[cfg(feature = "fault-injection")]
#[derive(Clone, Copy, Debug)]
pub struct MigrationFault {
    pub after_statements: usize,
    pub mode: FaultMode,
}
