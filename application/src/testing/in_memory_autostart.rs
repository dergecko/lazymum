//! Autostart a test switches and can make fail.

use std::sync::Mutex;

use crate::ports::autostart::{Autostart, AutostartError};

/// [`Autostart`] in memory, off at first.
#[derive(Debug, Default)]
pub struct InMemoryAutostart {
    is_enabled: Mutex<bool>,
    failure: Mutex<Option<String>>,
}

impl InMemoryAutostart {
    /// Makes every later call fail with `message`, like a system that refuses.
    pub fn fail_with(&self, message: &str) {
        *self.failure.lock().unwrap() = Some(message.to_string());
    }

    fn check_failure(&self) -> Result<(), AutostartError> {
        match self.failure.lock().unwrap().clone() {
            Some(message) => Err(AutostartError(message)),
            None => Ok(()),
        }
    }
}

impl Autostart for InMemoryAutostart {
    fn is_enabled(&self) -> Result<bool, AutostartError> {
        self.check_failure()?;
        Ok(*self.is_enabled.lock().unwrap())
    }

    fn set_enabled(&self, is_enabled: bool) -> Result<(), AutostartError> {
        self.check_failure()?;
        *self.is_enabled.lock().unwrap() = is_enabled;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_remember_whether_it_is_enabled_until_told_to_fail() {
        let autostart = InMemoryAutostart::default();
        assert_eq!(autostart.is_enabled(), Ok(false));

        autostart.set_enabled(true).unwrap();
        assert_eq!(autostart.is_enabled(), Ok(true));

        autostart.fail_with("access denied");
        assert_eq!(
            autostart.is_enabled(),
            Err(AutostartError("access denied".to_string()))
        );
    }
}
