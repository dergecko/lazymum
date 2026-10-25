//! Starting lazymum at login through the operating system: the registry's `Run` key on Windows,
//! an XDG autostart file on Linux.

use application::ports::autostart::{Autostart, AutostartError};
use auto_launch::{AutoLaunch, AutoLaunchBuilder, LinuxLaunchMode, WindowsEnableMode};

/// [`Autostart`] of this computer for the running lazymum program.
#[derive(Debug, Clone)]
pub struct SystemAutostart {
    /// The running program, or why it couldn't be found.
    program: Result<String, String>,
}

impl SystemAutostart {
    /// Autostart for the program that is running, for the current user only.
    pub fn for_this_program() -> Self {
        let program = std::env::current_exe()
            .map(|program| program.to_string_lossy().into_owned())
            .map_err(|error| error.to_string());
        Self { program }
    }

    fn launcher(&self) -> Result<AutoLaunch, AutostartError> {
        let program = self
            .program
            .as_ref()
            .map_err(|message| AutostartError(message.clone()))?;
        AutoLaunchBuilder::new()
            .set_app_name("lazymum")
            .set_app_path(program)
            .set_windows_enable_mode(WindowsEnableMode::CurrentUser)
            .set_linux_launch_mode(LinuxLaunchMode::XdgAutostart)
            .build()
            .map_err(|error| AutostartError(error.to_string()))
    }
}

impl Autostart for SystemAutostart {
    fn is_enabled(&self) -> Result<bool, AutostartError> {
        self.launcher()?
            .is_enabled()
            .map_err(|error| AutostartError(error.to_string()))
    }

    fn set_enabled(&self, is_enabled: bool) -> Result<(), AutostartError> {
        let launcher = self.launcher()?;
        let result = if is_enabled {
            launcher.enable()
        } else {
            launcher.disable()
        };
        result.map_err(|error| AutostartError(error.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Only reads, so the test leaves the computer's autostart alone.
    #[test]
    fn should_tell_whether_the_program_starts_at_login() {
        let autostart = SystemAutostart::for_this_program();

        assert!(autostart.is_enabled().is_ok(), "{autostart:?}");
    }
}
