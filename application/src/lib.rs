//! Use cases, ports and the engine that orchestrates backups.

pub mod engine;
pub mod ports;
#[cfg(any(test, feature = "testing"))]
#[allow(
    clippy::unwrap_used,
    reason = "test support shared with other crates' tests"
)]
pub mod testing;
pub mod use_cases;
