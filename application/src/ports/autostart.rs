//! Starting lazymum when the user logs in to the computer.

/// Starting lazymum automatically failed or couldn't be checked, with the system's message.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct AutostartError(pub String);

/// Whether the operating system starts lazymum at login. The system keeps that setting, not lazymum.
pub trait Autostart: Send + Sync {
    /// Whether lazymum starts when the user logs in.
    fn is_enabled(&self) -> Result<bool, AutostartError>;

    /// Makes lazymum start when the user logs in, or stops that.
    fn set_enabled(&self, is_enabled: bool) -> Result<(), AutostartError>;
}
