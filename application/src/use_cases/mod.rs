//! What the user can do, each use case working on domain aggregates through the ports.

pub mod backup_run;
pub mod configuration;
pub mod interrupted_runs;

/// The kinds of stored items a use case can look for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntityKind {
    /// A source group.
    SourceGroup,
    /// A destination group.
    DestinationGroup,
    /// A backup plan.
    Plan,
}
